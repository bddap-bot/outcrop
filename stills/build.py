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


def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def image(path, colour, shrink=1):
    img = bpy.data.images.load(path, check_existing=True)
    img.colorspace_settings.name = "sRGB" if colour else "Non-Color"
    if shrink > 1:
        img.scale(img.size[0] // shrink, img.size[1] // shrink)
    return img


def surface_material(name, albedo, normal, roughness, reach=None, shrink=1, wet=0.0, ripples=False):
    """The baked colour, the baked world-space normal turned into Blender's axes, and with a `reach`, the surface moved
    along its normal by the height in the normal map's alpha, which spans `reach` metres either side of the mesh. Maps
    are shrunk by `shrink` where the view cannot resolve them. After rain (`wet` above 0) the surface is darker and
    glossy where water still films it, in patches as it dries. With `ripples`, open level sand is combed by the wind into
    ripples a hand apart, finer than its maps hold."""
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
    if wet:
        pos = n.new("ShaderNodeNewGeometry")
        patches = n.new("ShaderNodeTexNoise")
        patches.inputs["Scale"].default_value = 0.6
        patches.inputs["Detail"].default_value = 8
        links.new(pos.outputs["Position"], patches.inputs["Vector"])
        film = n.new("ShaderNodeMapRange")
        film.inputs["From Min"].default_value = 0.42 - 0.3 * wet
        film.inputs["From Max"].default_value = 0.5 - 0.3 * wet
        links.new(patches.outputs["Fac"], film.inputs["Value"])
        dark = n.new("ShaderNodeMix")
        dark.data_type = "RGBA"
        dark.blend_type = "MULTIPLY"
        dark.inputs["B"].default_value = (0.45, 0.45, 0.45, 1)
        links.new(film.outputs[0], dark.inputs["Factor"])
        links.new(col.outputs["Color"], dark.inputs["A"])
        links.new(dark.outputs["Result"], bsdf.inputs["Base Color"])
        gloss = n.new("ShaderNodeMapRange")
        gloss.inputs["To Min"].default_value = roughness
        gloss.inputs["To Max"].default_value = 0.12
        links.new(film.outputs[0], gloss.inputs["Value"])
        links.new(gloss.outputs[0], bsdf.inputs["Roughness"])
        bsdf.inputs["Specular IOR Level"].default_value = 0.5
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
    if ripples:
        sand_ripples(n, links, norm, bsdf)
    if reach:
        nrm.image.alpha_mode = "CHANNEL_PACKED"
        disp = n.new("ShaderNodeDisplacement")
        disp.inputs["Midlevel"].default_value = 0.5
        disp.inputs["Scale"].default_value = 2.0 * reach
        links.new(nrm.outputs["Alpha"], disp.inputs["Height"])
        links.new(disp.outputs[0], n["Material Output"].inputs["Displacement"])
        m.displacement_method = "DISPLACEMENT"
    return m


def sand_ripples(n, links, norm, bsdf):
    """Ripples across the wind, their crests wandering and forking, on ground level enough for sand to lie in them."""
    pos = n.new("ShaderNodeNewGeometry")
    warp = n.new("ShaderNodeTexNoise")
    warp.inputs["Scale"].default_value = 0.53
    warp.inputs["Detail"].default_value = 6
    links.new(pos.outputs["Position"], warp.inputs["Vector"])
    sep = n.new("ShaderNodeSeparateXYZ")
    links.new(pos.outputs["Position"], sep.inputs[0])
    across = n.new("ShaderNodeMath")
    across.operation = "MULTIPLY_ADD"
    across.inputs[1].default_value = 0.8
    links.new(sep.outputs["X"], across.inputs[0])
    links.new(sep.outputs["Y"], across.inputs[2])
    wander = n.new("ShaderNodeMath")
    wander.operation = "MULTIPLY_ADD"
    wander.inputs[1].default_value = 1.4
    links.new(warp.outputs["Fac"], wander.inputs[0])
    links.new(across.outputs[0], wander.inputs[2])
    phase = n.new("ShaderNodeMath")
    phase.operation = "MULTIPLY"
    phase.inputs[1].default_value = 2 * math.pi / 0.11
    links.new(wander.outputs[0], phase.inputs[0])
    wave = n.new("ShaderNodeMath")
    wave.operation = "SINE"
    links.new(phase.outputs[0], wave.inputs[0])
    level = n.new("ShaderNodeSeparateXYZ")
    links.new(norm.outputs[0], level.inputs[0])
    flat = n.new("ShaderNodeMapRange")
    flat.inputs["From Min"].default_value = 0.96
    flat.inputs["From Max"].default_value = 0.995
    flat.inputs["To Max"].default_value = 0.5
    links.new(level.outputs["Z"], flat.inputs["Value"])
    # Where the wind scoured or the sand is coarse, ripples fade out.
    patchy = n.new("ShaderNodeTexNoise")
    patchy.inputs["Scale"].default_value = 0.08
    links.new(pos.outputs["Position"], patchy.inputs["Vector"])
    fade = n.new("ShaderNodeMapRange")
    fade.inputs["From Min"].default_value = 0.35
    fade.inputs["From Max"].default_value = 0.65
    links.new(patchy.outputs["Fac"], fade.inputs["Value"])
    strength = n.new("ShaderNodeMath")
    strength.operation = "MULTIPLY"
    links.new(flat.outputs[0], strength.inputs[0])
    links.new(fade.outputs[0], strength.inputs[1])
    bump = n.new("ShaderNodeBump")
    bump.inputs["Distance"].default_value = 0.004
    links.new(strength.outputs[0], bump.inputs["Strength"])
    links.new(wave.outputs[0], bump.inputs["Height"])
    links.new(norm.outputs[0], bump.inputs["Normal"])
    links.new(bump.outputs[0], bsdf.inputs["Normal"])


def piece(scene_dir, name, entry, roughness, cut=None, shrink=1, wet=0.0):
    path = os.path.join(scene_dir, entry["mesh"])
    bpy.ops.wm.ply_import(filepath=path, forward_axis="NEGATIVE_Z", up_axis="Y")
    ob = bpy.context.selected_objects[0]
    ob.name = name
    reach = entry.get("height_reach")
    ob.data.materials.append(
        surface_material(name, os.path.join(scene_dir, entry["albedo"]), os.path.join(scene_dir, entry["normal"]), roughness, reach, shrink, wet, name.startswith("land"))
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


def night(shot, w):
    """A moonlit night: stars of many brightnesses, the Milky Way's band broken by dust lanes, a faint glow along the
    horizon, and the moon as a dim blue-white sun at the shot's sun position."""
    nt = w.node_tree
    n, links = nt.nodes, nt.links
    sky = shot["night"]
    coord = n.new("ShaderNodeTexCoord")
    stars = n.new("ShaderNodeTexVoronoi")
    stars.inputs["Scale"].default_value = 1400.0
    links.new(coord.outputs["Generated"], stars.inputs["Vector"])
    point = n.new("ShaderNodeMapRange")
    point.inputs["From Min"].default_value = 0.09
    point.inputs["From Max"].default_value = 0.0
    links.new(stars.outputs["Distance"], point.inputs["Value"])
    rnd = n.new("ShaderNodeSeparateColor")
    links.new(stars.outputs["Color"], rnd.inputs["Color"])
    bright = n.new("ShaderNodeMath")
    bright.operation = "POWER"
    bright.inputs[1].default_value = 9.0
    links.new(rnd.outputs["Red"], bright.inputs[0])
    star = n.new("ShaderNodeMath")
    star.operation = "MULTIPLY"
    links.new(point.outputs[0], star.inputs[0])
    links.new(bright.outputs[0], star.inputs[1])
    gain = n.new("ShaderNodeMath")
    gain.operation = "MULTIPLY"
    gain.inputs[1].default_value = sky.get("stars", 0.6)
    links.new(star.outputs[0], gain.inputs[0])
    # The band: nearness to a great circle whose pole is `pole`, broken by dark lanes of dust.
    dot = n.new("ShaderNodeVectorMath")
    dot.operation = "DOT_PRODUCT"
    pole = Vector(sky.get("pole", (0.3, 0.5, 0.81))).normalized()
    dot.inputs[1].default_value = pole
    links.new(coord.outputs["Generated"], dot.inputs[0])
    across = n.new("ShaderNodeMath")
    across.operation = "MULTIPLY"
    across.inputs[1].default_value = 1.0 / sky.get("width", 0.16)
    links.new(dot.outputs["Value"], across.inputs[0])
    sq = n.new("ShaderNodeMath")
    sq.operation = "MULTIPLY"
    links.new(across.outputs[0], sq.inputs[0])
    links.new(across.outputs[0], sq.inputs[1])
    neg = n.new("ShaderNodeMath")
    neg.operation = "MULTIPLY"
    neg.inputs[1].default_value = -1.0
    links.new(sq.outputs[0], neg.inputs[0])
    band = n.new("ShaderNodeMath")
    band.operation = "EXPONENT"
    links.new(neg.outputs[0], band.inputs[0])
    dust = n.new("ShaderNodeTexNoise")
    dust.inputs["Scale"].default_value = 14.0
    dust.inputs["Detail"].default_value = 15.0
    dust.inputs["Roughness"].default_value = 0.65
    links.new(coord.outputs["Generated"], dust.inputs["Vector"])
    lanes = n.new("ShaderNodeMapRange")
    lanes.inputs["From Min"].default_value = 0.3
    lanes.inputs["From Max"].default_value = 0.7
    lanes.inputs["To Min"].default_value = 0.35
    links.new(dust.outputs["Fac"], lanes.inputs["Value"])
    glow = n.new("ShaderNodeMath")
    glow.operation = "MULTIPLY"
    links.new(band.outputs[0], glow.inputs[0])
    links.new(lanes.outputs[0], glow.inputs[1])
    milky = n.new("ShaderNodeMix")
    milky.data_type = "RGBA"
    milky.inputs["A"].default_value = (0.0, 0.0, 0.0, 1)
    milky.inputs["B"].default_value = (*[v * sky.get("band", 0.004) for v in (1.0, 0.9, 0.78)], 1)
    links.new(glow.outputs[0], milky.inputs["Factor"])
    sep = n.new("ShaderNodeSeparateXYZ")
    links.new(coord.outputs["Generated"], sep.inputs[0])
    low = n.new("ShaderNodeMapRange")
    low.inputs["From Min"].default_value = 0.25
    low.inputs["From Max"].default_value = 0.0
    links.new(sep.outputs["Z"], low.inputs["Value"])
    air = n.new("ShaderNodeMix")
    air.data_type = "RGBA"
    air.inputs["A"].default_value = (0.00035, 0.0005, 0.0009, 1)
    air.inputs["B"].default_value = (0.0012, 0.0016, 0.0016, 1)
    links.new(low.outputs[0], air.inputs["Factor"])
    total = n.new("ShaderNodeMix")
    total.data_type = "RGBA"
    total.blend_type = "ADD"
    total.inputs["Factor"].default_value = 1.0
    links.new(air.outputs["Result"], total.inputs["A"])
    links.new(milky.outputs["Result"], total.inputs["B"])
    final = n.new("ShaderNodeMix")
    final.data_type = "RGBA"
    final.blend_type = "ADD"
    final.inputs["Factor"].default_value = 1.0
    links.new(total.outputs["Result"], final.inputs["A"])
    # The band is thick with stars too faint to tell apart, and with brighter ones.
    crowd = n.new("ShaderNodeMath")
    crowd.operation = "MULTIPLY_ADD"
    crowd.inputs[1].default_value = 12.0
    crowd.inputs[2].default_value = 1.0
    links.new(band.outputs[0], crowd.inputs[0])
    starry = n.new("ShaderNodeMath")
    starry.operation = "MULTIPLY"
    links.new(gain.outputs[0], starry.inputs[0])
    links.new(crowd.outputs[0], starry.inputs[1])
    links.new(starry.outputs[0], final.inputs["B"])
    links.new(final.outputs["Result"], n["Background"].inputs["Color"])
    moon = bpy.data.lights.new("moon", "SUN")
    moon.energy = sky.get("moon", 0.03)
    moon.color = (0.75, 0.82, 1.0)
    moon.angle = math.radians(0.52)
    ob = bpy.data.objects.new("moon", moon)
    bpy.context.scene.collection.objects.link(ob)
    az, el = math.radians(shot["sun"]["az"]), math.radians(shot["sun"]["el"])
    toward = blender((math.cos(el) * math.cos(az), math.sin(el), math.cos(el) * math.sin(az)))
    ob.rotation_euler = (-toward).to_track_quat("-Z", "Y").to_euler()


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
    if "night" in shot:
        nt.nodes.remove(s)
        night(shot, w)
        return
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
        # A bank of fog lying in the low ground: `top` metres above the ground under the camera, thickening over `depth`.
        fog = h["fog"]
        c = shot["camera"]["eye"]
        floor = ground_at(c[0], c[2])[0].z
        low = n.new("ShaderNodeMapRange")
        low.inputs["From Min"].default_value = floor + fog["top"]
        low.inputs["From Max"].default_value = floor + fog["top"] - fog["depth"]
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
    if "gap" in c:
        # A break in the deck where the sun's line to a point on the ground crosses it, so that point is lit under a
        # sky otherwise overcast.
        az, el = math.radians(shot["sun"]["az"]), math.radians(shot["sun"]["el"])
        gx, gz, radius = c["gap"]
        toward = Vector((math.cos(el) * math.cos(az), math.sin(el), math.cos(el) * math.sin(az)))
        centre = blender(Vector((gx, 0.0, gz)) + toward * (c.get("height", 2500.0) / math.sin(el)))
        far = n.new("ShaderNodeVectorMath")
        far.operation = "DISTANCE"
        far.inputs[1].default_value = centre
        links.new(geo.outputs["Position"], far.inputs[0])
        open_ = n.new("ShaderNodeMapRange")
        open_.inputs["From Min"].default_value = radius * 0.5
        open_.inputs["From Max"].default_value = radius
        links.new(far.outputs["Value"], open_.inputs["Value"])
        shut = n.new("ShaderNodeMath")
        shut.operation = "MULTIPLY"
        links.new(cover.outputs[0], shut.inputs[0])
        links.new(open_.outputs[0], shut.inputs[1])
        cover = shut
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
        # Rain has run off the rock; it stands in the sand.
        wet = shot.get("wet", 0.0) if key.startswith("land") else 0.0
        piece(scene_dir, key, entry, rough, cuts if key.startswith("rock") else None, far, wet)
    world(shot)
    props(shot, assets_dir)
    haze(shot)
    clouds(shot)
    cam = camera(shot)
    settings(shot, int(batch), scale, region)
    displace_in_view(cam)
    bpy.context.scene.render.filepath = out
    bpy.ops.render.render(write_still=True)


main()
