"""Builds one still's scene in Blender from the crate's export and renders one batch of its samples.

blender -b --factory-startup --python-exit-code 1 -P stills/build.py -- <shot> <scene dir> <assets dir> <batch> <out.exr> [--scale s]
    [--region x0,y0,x1,y1]

--region renders only that part of the frame, as fractions of its width and height from the bottom left, to look at
a close view's detail at full size.
"""

import json
import math
import os
import sys

import bpy
from mathutils import Vector

sys.path.insert(0, os.path.dirname(__file__))
import shots  # noqa: E402
from shots import blender  # noqa: E402
import props


def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def image(path, colour, shrink=1):
    img = bpy.data.images.load(path, check_existing=True)
    img.colorspace_settings.name = "sRGB" if colour else "Non-Color"
    if shrink > 1:
        img.scale(img.size[0] // shrink, img.size[1] // shrink)
    return img


def surface_material(name, albedo, normal, roughness, reach=None, shrink=1):
    """The baked colour, the baked world-space normal turned into Blender's axes, and with a `reach`, the surface moved
    along its normal by the height in the normal map's alpha, which spans `reach` metres either side of the mesh."""
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    n, links = nt.nodes, nt.links
    bsdf = n["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = roughness
    bsdf.inputs["Specular IOR Level"].default_value = 0.25
    col = n.new("ShaderNodeTexImage")
    col.image = image(albedo, True, shrink)
    col.interpolation = "Cubic"
    links.new(col.outputs["Color"], bsdf.inputs["Base Color"])
    nrm = n.new("ShaderNodeTexImage")
    nrm.image = image(normal, False, shrink)
    nrm.interpolation = "Linear"
    unpack = n.new("ShaderNodeVectorMath")
    unpack.operation = "MULTIPLY_ADD"
    unpack.inputs[1].default_value = (2, 2, 2)
    unpack.inputs[2].default_value = (-1, -1, -1)
    links.new(nrm.outputs["Color"], unpack.inputs[0])
    sep = n.new("ShaderNodeSeparateXYZ")
    links.new(unpack.outputs[0], sep.inputs[0])
    flip = n.new("ShaderNodeMath")
    flip.operation = "MULTIPLY"
    flip.inputs[1].default_value = -1
    links.new(sep.outputs["Z"], flip.inputs[0])
    comb = n.new("ShaderNodeCombineXYZ")
    links.new(sep.outputs["X"], comb.inputs["X"])
    links.new(flip.outputs[0], comb.inputs["Y"])
    links.new(sep.outputs["Y"], comb.inputs["Z"])
    norm = n.new("ShaderNodeVectorMath")
    norm.operation = "NORMALIZE"
    links.new(comb.outputs[0], norm.inputs[0])
    links.new(norm.outputs[0], bsdf.inputs["Normal"])
    if reach:
        nrm.image.alpha_mode = "CHANNEL_PACKED"
        disp = n.new("ShaderNodeDisplacement")
        disp.inputs["Midlevel"].default_value = 0.5
        disp.inputs["Scale"].default_value = 2.0 * reach
        links.new(nrm.outputs["Alpha"], disp.inputs["Height"])
        links.new(disp.outputs[0], n["Material Output"].inputs["Displacement"])
        m.displacement_method = "DISPLACEMENT"
    return m


def piece(scene_dir, name, entry, roughness, cut=None, shrink=1):
    path = os.path.join(scene_dir, entry["mesh"])
    bpy.ops.wm.ply_import(filepath=path, forward_axis="NEGATIVE_Z", up_axis="Y")
    ob = bpy.context.selected_objects[0]
    ob.name = name
    reach = entry.get("height_reach")
    ob.data.materials.append(
        surface_material(name, os.path.join(scene_dir, entry["albedo"]), os.path.join(scene_dir, entry["normal"]), roughness, reach, shrink)
    )
    for poly in ob.data.polygons:
        poly.use_smooth = True
    if reach:
        ob["reach"] = reach
    if cut:
        remove_inside(ob, cut)
    return ob


def displace_in_view(cam):
    """Dices the faces of each piece with a height map that the camera frames to a few pixels and moves them by it, so
    the relief shadows itself and breaks the outline. Dicing costs memory per face diced, so the faces out of frame
    stay as they are, in a copy that still casts its shadows."""
    import bmesh
    from bpy_extras.object_utils import world_to_camera_view

    scene = bpy.context.scene
    for ob in [o for o in scene.objects if "reach" in o]:
        mw = ob.matrix_world
        seen = []
        for v in ob.data.vertices:
            q = world_to_camera_view(scene, cam, mw @ v.co)
            seen.append(q.z > 0 and -0.05 < q.x < 1.05 and -0.05 < q.y < 1.05)
        rest = ob.copy()
        rest.data = ob.data.copy()
        scene.collection.objects.link(rest)
        flat = ob.active_material.copy()
        flat.displacement_method = "BUMP"
        rest.data.materials[0] = flat
        for target, keep in ((ob, True), (rest, False)):
            bm = bmesh.new()
            bm.from_mesh(target.data)
            doomed = [f for f in bm.faces if any(seen[v.index] for v in f.verts) != keep]
            bmesh.ops.delete(bm, geom=doomed, context="FACES")
            bm.to_mesh(target.data)
            bm.free()
        sub = ob.modifiers.new("dice", "SUBSURF")
        sub.subdivision_type = "SIMPLE"
        sub.use_adaptive_subdivision = True
        sub.adaptive_space = "PIXEL"
        sub.adaptive_pixel_size = 2.0


def remove_inside(ob, boxes):
    """Deletes the faces of `ob` whose every corner lies in one of `boxes`, in the crate's coordinates, which the PLY
    importer keeps as the mesh's own under the object's turn to z up."""
    import bmesh

    bm = bmesh.new()
    bm.from_mesh(ob.data)

    def inside(v):
        q = v.co
        return any(all(lo[i] <= q[i] <= hi[i] for i in range(3)) for lo, hi in boxes)

    doomed = [f for f in bm.faces if all(inside(v) for v in f.verts)]
    bmesh.ops.delete(bm, geom=doomed, context="FACES")
    bm.to_mesh(ob.data)
    bm.free()


def world(shot):
    sky = shot["sky"]
    w = bpy.data.worlds.new("sky")
    bpy.context.scene.world = w
    w.use_nodes = True
    nt = w.node_tree
    s = nt.nodes.new("ShaderNodeTexSky")
    s.sky_type = "MULTIPLE_SCATTERING"
    s.sun_disc = True
    s.sun_size = math.radians(0.545)
    s.sun_elevation = math.radians(shot["sun"]["el"])
    s.sun_rotation = math.radians(shots.sun_rotation(shot["sun"]["az"]))
    s.altitude = sky.get("altitude", 300.0)
    s.air_density = sky.get("air", 1.0)
    s.aerosol_density = sky.get("aerosol", 1.0)
    s.ozone_density = sky.get("ozone", 1.0)
    bg = nt.nodes["Background"]
    bg.inputs["Strength"].default_value = sky.get("strength", 1.0)
    nt.links.new(s.outputs["Color"], bg.inputs["Color"])


def haze(shot):
    """Air with dust in it, thinning with height: what makes far land pale and blue and the light around a low sun glow."""
    h = shot.get("haze")
    if not h:
        return
    size = 40000.0
    bpy.ops.mesh.primitive_cube_add(size=1, location=(0, 0, h["height"] * 3 - 50))
    box = bpy.context.object
    box.name = "air"
    box.scale = (size, size, h["height"] * 6)
    m = bpy.data.materials.new("air")
    m.use_nodes = True
    nt = m.node_tree
    n, links = nt.nodes, nt.links
    n.remove(n["Principled BSDF"])
    vol = n.new("ShaderNodeVolumePrincipled")
    vol.inputs["Color"].default_value = (*h.get("colour", (0.82, 0.88, 1.0)), 1)
    vol.inputs["Anisotropy"].default_value = h.get("anisotropy", 0.55)
    geo = n.new("ShaderNodeNewGeometry")
    sep = n.new("ShaderNodeSeparateXYZ")
    links.new(geo.outputs["Position"], sep.inputs[0])
    over = n.new("ShaderNodeMath")
    over.operation = "MULTIPLY"
    over.inputs[1].default_value = -1.0 / h["height"]
    links.new(sep.outputs["Z"], over.inputs[0])
    e = n.new("ShaderNodeMath")
    e.operation = "EXPONENT"
    links.new(over.outputs[0], e.inputs[0])
    d = n.new("ShaderNodeMath")
    d.operation = "MULTIPLY"
    d.inputs[1].default_value = h["density"]
    links.new(e.outputs[0], d.inputs[0])
    links.new(d.outputs[0], vol.inputs["Density"])
    links.new(vol.outputs[0], n["Material Output"].inputs["Volume"])
    box.data.materials.append(m)


def facing(eye, look, distance, turn):
    """A close view: where the line from `eye` to `look` first meets the rock, and an eye `distance` out from there
    along the surface's mean normal around it, turned by `turn` (degrees about the vertical, then up)."""
    deps = bpy.context.evaluated_depsgraph_get()
    ahead = (look - eye).normalized()
    side = ahead.cross(Vector((0, 0, 1))).normalized()
    up = side.cross(ahead)
    hit = None
    normal = Vector()
    for i in range(-3, 4):
        for j in range(-3, 4):
            d = (look + side * (0.05 * i) + up * (0.05 * j) - eye).normalized()
            ok, at, n, *_ = bpy.context.scene.ray_cast(deps, eye, d)
            if ok:
                normal += n
                if i == 0 and j == 0:
                    hit = at
    assert hit is not None, "the close view's line meets no rock"
    normal.normalize()
    from mathutils import Matrix

    n = Matrix.Rotation(math.radians(turn[0]), 3, "Z") @ normal
    across = n.cross(Vector((0, 0, 1))).normalized()
    n = Matrix.Rotation(math.radians(turn[1]), 3, across) @ n
    return hit + n * distance, hit


def camera(shot):
    c = shot["camera"]
    cam = bpy.data.cameras.new("camera")
    cam.lens = c["lens"]
    cam.shift_x = c.get("shift", 0.0)
    cam.shift_y = c.get("rise", 0.0)
    cam.sensor_width = 36.0
    cam.sensor_fit = "HORIZONTAL"
    cam.clip_start = 0.05
    cam.clip_end = 100000.0
    ob = bpy.data.objects.new("camera", cam)
    bpy.context.scene.collection.objects.link(ob)
    eye, look = blender(c["eye"]), blender(c["look"])
    if "distance" in c:
        eye, look = facing(eye, look, c["distance"], c.get("turn", (0.0, 0.0)))
    ob.location = eye
    ob.rotation_euler = (look - eye).to_track_quat("-Z", "Y").to_euler()
    if "roll" in c:
        ob.rotation_euler.rotate_axis("Z", math.radians(c["roll"]))
    if "fstop" in c:
        cam.dof.use_dof = True
        cam.dof.aperture_fstop = c["fstop"]
        focus = blender(c["focus"]) if "focus" in c else look
        cam.dof.focus_distance = (focus - eye).length
    bpy.context.scene.camera = ob
    return ob


def settings(shot, batch, scale, region):
    s = bpy.context.scene
    s.render.engine = "CYCLES"
    cy = s.cycles
    cy.device = "CPU"
    cy.samples = shot["batch"]
    cy.use_adaptive_sampling = False
    cy.use_denoising = False
    cy.seed = batch
    cy.max_bounces = 8
    cy.diffuse_bounces = 4
    cy.glossy_bounces = 2
    cy.transmission_bounces = 8
    cy.volume_bounces = 2
    cy.transparent_max_bounces = 16
    cy.sample_clamp_indirect = 10.0
    cy.use_light_tree = True
    cy.max_subdivisions = 6
    w, h = shot.get("size", (3840, 2160))
    s.render.resolution_x = int(w * scale)
    s.render.resolution_y = int(h * scale)
    if region:
        s.render.use_border = True
        s.render.use_crop_to_border = True
        s.render.border_min_x, s.render.border_min_y, s.render.border_max_x, s.render.border_max_y = region
    vl = s.view_layers[0]
    vl.cycles.denoising_store_passes = True
    s.render.image_settings.media_type = "MULTI_LAYER_IMAGE"
    s.render.image_settings.file_format = "OPEN_EXR_MULTILAYER"
    s.render.image_settings.color_depth = "32"
    s.render.image_settings.exr_codec = "NONE"


def main():
    argv = sys.argv[sys.argv.index("--") + 1 :]
    name, scene_dir, assets_dir, batch, out = argv[:5]
    scale = float(argv[argv.index("--scale") + 1]) if "--scale" in argv else 1.0
    region = [float(v) for v in argv[argv.index("--region") + 1].split(",")] if "--region" in argv else None
    shot = shots.SHOTS[name]
    meta = json.load(open(os.path.join(scene_dir, "scene.json")))
    clear()
    pieces = meta["pieces"]
    # The coarse rock gives way to a patch a few of the patch's cells inside the patch's sides and top, so the two
    # overlap there by about half a coarse cell and no crack opens between them.
    cuts = [
        ((b[0] + m, b[1] - 1, b[2] + m), (b[3] - m, b[4] - m, b[5] - m))
        for e in pieces.values()
        if "box" in e
        for b, m in [(e["box"], 4 * e["voxel"] + 0.5 * meta["voxel"])]
    ]
    rough = shot.get("roughness", 0.9)
    for key, entry in pieces.items():
        # A close view's rock and land past its patch need far fewer texels than they were baked with.
        far = 1 if key.startswith("patch") else shot.get("shrink", 1)
        piece(scene_dir, key, entry, rough, cuts if key.startswith("rock") else None, far)
    world(shot)

    if "groves" in shot:
        props.plant(shot["groves"], assets_dir)
    haze(shot)
    cam = camera(shot)
    settings(shot, int(batch), scale, region)
    displace_in_view(cam)
    bpy.context.scene.render.filepath = out
    bpy.ops.render.render(write_still=True)


main()
