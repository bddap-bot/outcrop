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

sys.path.insert(0, os.path.dirname(__file__))
import shots  # noqa: E402
from shots import blender  # noqa: E402
import props


def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def image(path, colour):
    img = bpy.data.images.load(path, check_existing=True)
    img.colorspace_settings.name = "sRGB" if colour else "Non-Color"
    return img


def surface_material(name, albedo, normal, roughness):
    """The baked colour and the baked world-space normal turned into Blender's axes."""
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


def piece(scene_dir, name, entry, roughness):
    bpy.ops.wm.ply_import(filepath=os.path.join(scene_dir, entry["mesh"]), forward_axis="NEGATIVE_Z", up_axis="Y")
    ob = bpy.context.selected_objects[0]
    ob.name = name
    ob.data.materials.append(surface_material(name, os.path.join(scene_dir, entry["albedo"]), os.path.join(scene_dir, entry["normal"]), roughness))
    ob.data.shade_smooth()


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


def camera(shot):
    c = shot["camera"]
    cam = bpy.data.cameras.new("camera")
    cam.lens = c["lens"]
    cam.shift_x = c.get("shift", 0.0)
    cam.shift_y = c.get("rise", 0.0)
    cam.sensor_width = shots.FILM
    cam.sensor_fit = "HORIZONTAL"
    cam.clip_start = 0.05
    cam.clip_end = 100000.0
    ob = bpy.data.objects.new("camera", cam)
    bpy.context.scene.collection.objects.link(ob)
    eye, look = blender(c["eye"]), blender(c["look"])
    ob.location = eye
    ob.rotation_euler = (look - eye).to_track_quat("-Z", "Y").to_euler()
    if "roll" in c:
        ob.rotation_euler.rotate_axis("Z", math.radians(c["roll"]))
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
    w, h = shots.SIZE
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
    for key, entry in meta["pieces"].items():
        piece(scene_dir, key, entry, shot.get("roughness", 0.9))
    world(shot)

    if "groves" in shot:
        props.plant(shot["groves"], assets_dir)
    haze(shot)
    camera(shot)
    settings(shot, int(batch), scale, region)
    bpy.context.scene.render.filepath = out
    bpy.ops.render.render(write_still=True)


main()
