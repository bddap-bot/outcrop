"""Builds one still's scene in Blender from the crate's export and renders one batch of its samples.

blender -b --factory-startup --python-exit-code 1 -P stills/build.py -- <shot> <scene dir> <assets dir> <batch> <out.exr> [--scale s]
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


def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def image(path, colour):
    img = bpy.data.images.load(path, check_existing=True)
    img.colorspace_settings.name = "sRGB" if colour else "Non-Color"
    return img


def surface_material(name, albedo, normal, roughness):
    """The baked colour, and the baked world-space normal turned into Blender's axes."""
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    n, links = nt.nodes, nt.links
    bsdf = n["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = roughness
    bsdf.inputs["Specular IOR Level"].default_value = 0.25
    col = n.new("ShaderNodeTexImage")
    col.image = image(albedo, True)
    col.interpolation = "Cubic"
    links.new(col.outputs["Color"], bsdf.inputs["Base Color"])
    nrm = n.new("ShaderNodeTexImage")
    nrm.image = image(normal, False)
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
    return m


def piece(scene_dir, name, entry, roughness, cut=None):
    path = os.path.join(scene_dir, entry["mesh"])
    bpy.ops.wm.ply_import(filepath=path, forward_axis="NEGATIVE_Z", up_axis="Y")
    ob = bpy.context.selected_objects[0]
    ob.name = name
    ob.data.materials.append(
        surface_material(name, os.path.join(scene_dir, entry["albedo"]), os.path.join(scene_dir, entry["normal"]), roughness)
    )
    for poly in ob.data.polygons:
        poly.use_smooth = True
    if cut:
        remove_inside(ob, cut)
    return ob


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
    if "fog" in h:
        fog = h["fog"]
        low = n.new("ShaderNodeMapRange")
        low.inputs["From Min"].default_value = fog["top"]
        low.inputs["From Max"].default_value = fog["top"] - fog["depth"]
        low.inputs["To Max"].default_value = fog["density"]
        links.new(sep.outputs["Z"], low.inputs["Value"])
        noise = n.new("ShaderNodeTexNoise")
        noise.inputs["Scale"].default_value = fog.get("scale", 0.004)
        noise.inputs["Detail"].default_value = 6
        noise.inputs["Roughness"].default_value = 0.6
        links.new(geo.outputs["Position"], noise.inputs["Vector"])
        shape = n.new("ShaderNodeMapRange")
        shape.inputs["From Min"].default_value = 0.35
        shape.inputs["From Max"].default_value = 0.65
        links.new(noise.outputs["Fac"], shape.inputs["Value"])
        mul = n.new("ShaderNodeMath")
        mul.operation = "MULTIPLY"
        links.new(low.outputs[0], mul.inputs[0])
        links.new(shape.outputs[0], mul.inputs[1])
        add = n.new("ShaderNodeMath")
        add.operation = "ADD"
        links.new(d.outputs[0], add.inputs[0])
        links.new(mul.outputs[0], add.inputs[1])
        d = add
    links.new(d.outputs[0], vol.inputs["Density"])
    links.new(vol.outputs[0], n["Material Output"].inputs["Volume"])
    box.data.materials.append(m)


def clouds(shot):
    """A thin deck of cloud high over the land, broken where noise falls below its cover: sunlit from above, glowing
    through where it is thin, and throwing its shadows across the land."""
    c = shot.get("clouds")
    if not c:
        return
    bpy.ops.mesh.primitive_plane_add(size=80000, location=(0, 0, c.get("height", 2500.0)))
    deck = bpy.context.object
    deck.name = "clouds"
    m = bpy.data.materials.new("clouds")
    m.use_nodes = True
    nt = m.node_tree
    n, links = nt.nodes, nt.links
    n.remove(n["Principled BSDF"])
    geo = n.new("ShaderNodeNewGeometry")
    warp = n.new("ShaderNodeMapping")
    warp.inputs["Scale"].default_value = (1.0, c.get("stretch", 2.5), 1.0)
    warp.inputs["Rotation"].default_value = (0, 0, math.radians(c.get("heading", 30.0)))
    links.new(geo.outputs["Position"], warp.inputs["Vector"])
    noise = n.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = c.get("scale", 0.0004)
    noise.inputs["Detail"].default_value = 10
    noise.inputs["Roughness"].default_value = 0.62
    noise.noise_dimensions = "4D"
    noise.inputs["W"].default_value = c.get("seed", 0.0)
    links.new(warp.outputs[0], noise.inputs["Vector"])
    cover = n.new("ShaderNodeMapRange")
    cover.inputs["From Min"].default_value = 1.0 - c.get("cover", 0.4) * 0.9
    cover.inputs["From Max"].default_value = 1.0 - c.get("cover", 0.4) * 0.9 + 0.18
    links.new(noise.outputs["Fac"], cover.inputs["Value"])
    white = (*c.get("colour", (0.9, 0.9, 0.92)), 1)
    diffuse = n.new("ShaderNodeBsdfDiffuse")
    diffuse.inputs["Color"].default_value = white
    glow = n.new("ShaderNodeBsdfTranslucent")
    glow.inputs["Color"].default_value = white
    body = n.new("ShaderNodeMixShader")
    body.inputs["Fac"].default_value = 0.5
    links.new(diffuse.outputs[0], body.inputs[1])
    links.new(glow.outputs[0], body.inputs[2])
    clear = n.new("ShaderNodeBsdfTransparent")
    mix = n.new("ShaderNodeMixShader")
    links.new(cover.outputs[0], mix.inputs["Fac"])
    links.new(clear.outputs[0], mix.inputs[1])
    links.new(body.outputs[0], mix.inputs[2])
    links.new(mix.outputs[0], n["Material Output"].inputs["Surface"])
    deck.data.materials.append(m)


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
    cam.sensor_width = 36.0
    cam.sensor_fit = "HORIZONTAL"
    cam.clip_start = 0.05
    cam.clip_end = 100000.0
    ob = bpy.data.objects.new("camera", cam)
    bpy.context.scene.collection.objects.link(ob)
    eye, look = blender(c["eye"]), blender(c["look"])
    if "distance" in c:
        eye, look = facing(eye, look, c["distance"], c.get("turn", (0.0, 0.0)))
    if c.get("standing"):
        eye.z += ground_at(c["eye"][0], c["eye"][2])[0].z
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


def ground_at(x, z, land_only=False, top=3000.0):
    """The first land or rock a ray straight down meets over the crate's (x, z), and its normal; with `land_only`,
    (None, None) where that is rock."""
    deps = bpy.context.evaluated_depsgraph_get()
    start = blender((x, top, z))
    while True:
        hit, at, normal, _, ob, _ = bpy.context.scene.ray_cast(deps, start, Vector((0, 0, -1)))
        assert hit, f"nothing under {x}, {z}"
        if ob.name.startswith(("land", "rock", "patch")):
            break
        start = at - Vector((0, 0, 0.01))
    if land_only and not ob.name.startswith("land"):
        return None, None
    return at, normal


def props(shot, assets_dir):
    import props as p

    for item in shot.get("props", []):
        p.place(item, assets_dir, ground_at)


def settings(shot, batch, scale):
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
    w, h = shot.get("size", (3840, 2160))
    s.render.resolution_x = int(w * scale)
    s.render.resolution_y = int(h * scale)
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
        piece(scene_dir, key, entry, rough, cuts if key.startswith("rock") else None)
    world(shot)
    props(shot, assets_dir)
    haze(shot)
    clouds(shot)
    camera(shot)
    settings(shot, int(batch), scale)
    bpy.context.scene.render.filepath = out
    bpy.ops.render.render(write_still=True)


main()
