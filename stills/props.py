"""What stands about in a still to give it scale: people, a tent, plants, birds. Positions are in the crate's
coordinates; things on the ground stand where a ray straight down first meets land or rock."""

import math
import os
import random

import bpy
from mathutils import Euler, Vector
from shots import blender

LOADED = {}


def asset_object(assets_dir, asset, name):
    """One object from a fetched asset's .blend, appended once and reused by every copy."""
    key = (asset, name)
    if key not in LOADED:
        path = os.path.join(assets_dir, asset, f"{asset}_2k.blend")
        with bpy.data.libraries.load(path, link=False) as (src, dst):
            assert name in src.objects, f"{asset} has no {name}: {list(src.objects)}"
            dst.objects = [name]
        LOADED[key] = dst.objects[0]
    return LOADED[key]


def copy_of(ob):
    c = ob.copy()
    bpy.context.scene.collection.objects.link(c)
    return c


def stand(ob, at, facing, scale=1.0, sink=0.0):
    ob.location = at - Vector((0, 0, sink))
    ob.rotation_euler = Euler((0, 0, math.radians(-facing)))
    ob.scale = (scale, scale, scale)


def plain(name, colour, roughness=0.8, sheen=0.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*colour, 1)
    b.inputs["Roughness"].default_value = roughness
    b.inputs["Sheen Weight"].default_value = sheen
    return m


def person(item, assets_dir, ground_at):
    """A walker: a body of human proportions in plain clothes, a pack on its back, coloured by height above its feet."""
    path = os.path.join(assets_dir, "human-base-meshes", "human-base-meshes-bundle-v1.4.1", "human_base_meshes_bundle.blend")
    key = ("human", item.get("body", "GEO-body_male_realistic"))
    if key not in LOADED:
        with bpy.data.libraries.load(path, link=False) as (src, dst):
            dst.objects = [key[1]]
        body = dst.objects[0]
        for mod in list(body.modifiers):
            if mod.type not in ("SUBSURF", "MIRROR"):
                body.modifiers.remove(mod)
        LOADED[key] = body
    body = copy_of(LOADED[key])
    body.data = body.data.copy()
    lo = min(v.co.z for v in body.data.vertices)
    hi = max(v.co.z for v in body.data.vertices)
    for v in body.data.vertices:
        v.co.z -= lo
    tall = hi - lo
    clothes = [
        ("skin", item.get("skin", (0.45, 0.30, 0.22)), 0.55),
        ("trousers", item.get("trousers", (0.10, 0.10, 0.11)), 0.95),
        ("jacket", item.get("jacket", (0.55, 0.06, 0.04)), 0.7),
        ("boots", (0.06, 0.05, 0.04), 0.8),
        ("hat", item.get("hat", (0.25, 0.22, 0.17)), 0.9),
    ]
    body.data.materials.clear()
    for name, colour, r in clothes:
        body.data.materials.append(plain(name, colour, r, sheen=0.3 if name != "skin" else 0.0))
    for poly in body.data.polygons:
        z = sum(body.data.vertices[i].co.z for i in poly.vertices) / len(poly.vertices) / tall
        x = abs(sum(body.data.vertices[i].co.x for i in poly.vertices) / len(poly.vertices)) / tall
        hand = x > 0.17 and z < 0.56
        if z > 0.925:
            poly.material_index = 4
        elif z > 0.84 or hand:
            poly.material_index = 0
        elif z < 0.07:
            poly.material_index = 3
        elif z < 0.5:
            poly.material_index = 1
        else:
            poly.material_index = 2
    at, _ = ground_at(*item["at"], top=item.get("from", 3000.0))
    stand(body, at, item.get("facing", 0.0), item.get("height", 1.75) / tall)
    bpy.ops.mesh.primitive_cube_add(size=1)
    pack = bpy.context.object
    verts = body.data.vertices
    toes = [v.co.y for v in verts if v.co.z < 0.04 * tall]
    back = 1.0 if sum(toes) / len(toes) < sum(v.co.y for v in verts) / len(verts) else -1.0
    chest = max(back * v.co.y for v in verts if 0.6 * tall < v.co.z < 0.75 * tall and abs(v.co.x) < 0.12 * tall)
    pack.scale = (0.32 * tall / 1.75, 0.24 * tall / 1.75, 0.5 * tall / 1.75)
    pack.location = (0, back * (chest + 0.12 * tall / 1.75), 0.66 * tall)
    bev = pack.modifiers.new("round", "BEVEL")
    bev.width = 0.08
    bev.segments = 4
    pack.data.materials.append(plain("pack", item.get("pack", (0.07, 0.08, 0.06)), 0.8, sheen=0.4))
    pack.parent = body


def tent(item, assets_dir, ground_at):
    """A two-pole dome tent: a squashed half sphere of nylon over two crossed poles, lit from inside when it has a lamp."""
    at, _ = ground_at(*item["at"])
    bpy.ops.mesh.primitive_uv_sphere_add(segments=48, ring_count=24, radius=1)
    t = bpy.context.object
    for v in t.data.vertices:
        v.co.z = max(v.co.z, 0.0)
    t.scale = (1.1, 0.75, 1.15)
    stand(t, at, item.get("facing", 0.0), sink=0.03)
    colour = item.get("colour", (0.85, 0.32, 0.05))
    mat = plain("tent", colour, 0.6, sheen=0.5)
    t.data.materials.append(mat)
    for p in t.data.polygons:
        p.use_smooth = True
    for turn in (45.0, -45.0):
        bpy.ops.mesh.primitive_torus_add(major_radius=1.01, minor_radius=0.012, major_segments=96, minor_segments=8)
        pole = bpy.context.object
        for v in pole.data.vertices:
            v.co.y = max(v.co.y, 0.0)
        pole.rotation_euler = (math.radians(90), 0, math.radians(turn))
        pole.data.materials.append(plain("pole", (0.05, 0.05, 0.05), 0.4))
        pole.parent = t
    if "lamp" in item:
        light = bpy.data.lights.new("lamp", "POINT")
        light.energy = item["lamp"]
        light.color = (1.0, 0.62, 0.3)
        light.shadow_soft_size = 0.1
        lo = bpy.data.objects.new("lamp", light)
        bpy.context.scene.collection.objects.link(lo)
        lo.location = at + Vector((0, 0, 0.5))
        nt = mat.node_tree
        bsdf = nt.nodes["Principled BSDF"]
        tr = nt.nodes.new("ShaderNodeBsdfTranslucent")
        tr.inputs["Color"].default_value = (*colour, 1)
        mix = nt.nodes.new("ShaderNodeMixShader")
        mix.inputs["Fac"].default_value = 0.5
        nt.links.new(bsdf.outputs[0], mix.inputs[1])
        nt.links.new(tr.outputs[0], mix.inputs[2])
        nt.links.new(mix.outputs[0], nt.nodes["Material Output"].inputs["Surface"])


def scatter(item, assets_dir, ground_at):
    """Plants of a few kinds strewn over the land around a point, none on rock and none nearer than `clear` to `avoid`."""
    rng = random.Random(item.get("seed", 1))
    cx, cz = item["around"]
    placed = 0
    tries = 0
    while placed < item["count"] and tries < item["count"] * 20:
        tries += 1
        r = item["radius"] * math.sqrt(rng.random())
        a = rng.random() * math.tau
        x, z = cx + r * math.cos(a), cz + r * math.sin(a)
        if any(math.hypot(x - ax, z - az) < item.get("clear", 0) for ax, az in item.get("avoid", [])):
            continue
        at, normal = ground_at(x, z, land_only=True)
        if at is None or normal.z < 0.85:
            continue
        asset, obj = rng.choice(item["kinds"])
        src = asset_object(assets_dir, asset, obj)
        lo, hi = item.get("scale", (0.7, 1.3))
        stand(copy_of(src), at, rng.random() * 360, lo + (hi - lo) * rng.random(), 0.04)
        placed += 1


def birds(item, assets_dir, ground_at):
    """A loose flock: each bird a dark gliding wing pair, wings bowed, at the size of a raven or a hawk."""
    rng = random.Random(item.get("seed", 2))
    mat = plain("bird", (0.03, 0.03, 0.03), 0.7)
    cx, cy, cz = item["centre"]
    for _ in range(item["count"]):
        span = item.get("span", 1.2) * (0.85 + 0.3 * rng.random())
        mesh = bpy.data.meshes.new("bird")
        h = span / 2
        verts = [(0, 0.35 * h, 0), (-h, -0.1 * h, 0.18 * h), (-0.35 * h, -0.05 * h, 0.04 * h), (0, -0.55 * h, 0),
                 (h, -0.1 * h, 0.18 * h), (0.35 * h, -0.05 * h, 0.04 * h)]
        mesh.from_pydata(verts, [], [(0, 1, 2), (0, 2, 3), (0, 3, 5), (0, 5, 4)])
        mesh.materials.append(mat)
        ob = bpy.data.objects.new("bird", mesh)
        bpy.context.scene.collection.objects.link(ob)
        s = item.get("spread", 20.0)
        p = Vector((cx + rng.gauss(0, s), cy + rng.gauss(0, s * 0.3), cz + rng.gauss(0, s)))
        ob.location = blender(p)
        heading = item.get("heading", 0.0) + rng.gauss(0, 25)
        ob.rotation_euler = Euler((rng.gauss(0, 0.15), rng.gauss(0, 0.3), math.radians(-heading)))


def place(item, assets_dir, ground_at):
    {"person": person, "tent": tent, "scatter": scatter, "birds": birds}[item["kind"]](item, assets_dir, ground_at)
