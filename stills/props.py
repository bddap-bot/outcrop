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


def pose(body, tall, stance, rng):
    """Bends the base mesh out of its A-pose: the arms hang (one points ahead in `point`), and a walker's legs and arms
    swing in opposite pairs. The mesh faces -y with its feet at z 0."""
    from mathutils import Matrix

    swing = {"stand": 0.0, "walk": 16.0, "point": 4.0}[stance] * (0.8 + 0.4 * rng.random())

    def turn(co, pivot, axis, degrees, weight):
        if weight <= 0.0:
            return co
        return pivot + Matrix.Rotation(math.radians(degrees * weight), 3, axis) @ (co - pivot)

    def ease(a, b, x):
        t = min(max((x - a) / (b - a), 0.0), 1.0)
        return t * t * (3 - 2 * t)

    for v in body.data.vertices:
        co = v.co.copy()
        side = 1.0 if co.x > 0 else -1.0
        z = co.z / tall
        leg = ease(0.47, 0.40, z) * ease(0.0, 0.05, abs(co.x))
        if leg > 0:
            co = turn(co, Vector((side * 0.09 * tall / 1.7, 0, 0.48 * tall)), "X", side * swing, leg)
        arm = ease(0.155, 0.215, abs(co.x) / tall * 1.7) * ease(0.84, 0.78, z) * ease(0.35, 0.42, z)
        if arm > 0:
            shoulder = Vector((side * 0.19 * tall / 1.7, -0.01 * tall, 0.80 * tall))
            co = turn(co, shoulder, "Y", side * 21.0, arm)
            raise_ = -80.0 if stance == "point" and side > 0 else -side * swing * 1.2
            co = turn(co, shoulder, "X", raise_, arm)
        v.co = co


def person(item, assets_dir, ground_at):
    """A hiker: a body of human proportions in plain clothes, a hat and a pack on its back, coloured by height above its
    feet, standing, walking or pointing (`stance`)."""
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
    pose(body, tall, item.get("stance", "walk"), random.Random(item.get("seed", 0)))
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
    bpy.ops.mesh.primitive_cylinder_add(radius=0.17 * tall / 1.75, depth=0.008, vertices=24)
    brim = bpy.context.object
    brim.location = (0, 0, 0.955 * tall)
    brim.data.materials.append(plain("hat", item.get("hat", (0.25, 0.22, 0.17)), 0.9, sheen=0.3))
    brim.parent = body


def tent(item, assets_dir, ground_at):
    """A two-pole dome tent: a rounded square of nylon over two crossed poles, sagging between them, a vestibule on its
    door side, and guy lines out to pegs; lit from inside when it has a lamp."""
    at, _ = ground_at(*item["at"])
    size, high = item.get("size", 2.2), item.get("high", 1.15)
    rng = random.Random(item.get("seed", 5))
    n = 64
    verts, faces = [], []
    for i in range(n + 1):
        for j in range(n + 1):
            x, y = 2 * i / n - 1, 2 * j / n - 1
            r = (x ** 4 + y ** 4) ** 0.25
            a = math.atan2(y, x)
            sag = 1 - 0.13 * math.cos(2 * a) ** 2
            door = max(0.0, -y - 0.3) * max(0.0, 1 - abs(x) / 0.7)
            z = high * max(0.0, 1 - r * r) ** 0.62 * sag * (1 - 0.45 * door)
            wrinkle = 0.006 * math.sin(41 * x + 7 * y) * math.sin(37 * y - 3 * x) * min(1.0, z / high * 4)
            verts.append((x * size / 2 * (1 + 0.35 * door), y * size / 2 * (1 + 0.5 * door), max(z + wrinkle, 0.0)))
    for i in range(n):
        for j in range(n):
            k = i * (n + 1) + j
            faces.append((k, k + n + 1, k + n + 2, k + 1))
    mesh = bpy.data.meshes.new("tent")
    mesh.from_pydata(verts, [], faces)
    t = bpy.data.objects.new("tent", mesh)
    bpy.context.scene.collection.objects.link(t)
    for p in mesh.polygons:
        p.use_smooth = True
    colour = item.get("colour", (0.85, 0.32, 0.05))
    mat = plain("tent", colour, 0.55, sheen=0.4)
    mesh.materials.append(mat)
    stand(t, at, item.get("facing", 0.0), sink=0.02)
    pole_mat = plain("pole", (0.6, 0.6, 0.62), 0.3)
    for corner in (1, -1):
        pts = []
        for k in range(41):
            u = 2 * k / 40 - 1
            x, y = u * size / 2 * 0.97, corner * u * size / 2 * 0.97
            r = (2 * u ** 4) ** 0.25
            pts.append((x, y, high * 1.01 * max(0.0, 1 - r * r) ** 0.62 + 0.012))
        curve = bpy.data.curves.new("pole", "CURVE")
        curve.dimensions = "3D"
        curve.bevel_depth = 0.006
        sp = curve.splines.new("POLY")
        sp.points.add(len(pts) - 1)
        for q, (x, y, z) in zip(sp.points, pts):
            q.co = (x, y, z, 1)
        pole = bpy.data.objects.new("pole", curve)
        bpy.context.scene.collection.objects.link(pole)
        curve.materials.append(pole_mat)
        pole.parent = t
    line_mat = plain("line", (0.8, 0.8, 0.75), 0.6)
    for a in (0, 90, 180, 270):
        c, sn = math.cos(math.radians(a)), math.sin(math.radians(a))
        top = Vector((c * size / 2 * 0.62, sn * size / 2 * 0.62, high * 0.62))
        peg = Vector((c * size * 1.05, sn * size * 1.05, 0.0)) + Vector((rng.gauss(0, 0.1), rng.gauss(0, 0.1), 0))
        curve = bpy.data.curves.new("guy", "CURVE")
        curve.dimensions = "3D"
        curve.bevel_depth = 0.0015
        sp = curve.splines.new("POLY")
        sp.points.add(1)
        sp.points[0].co = (*top, 1)
        sp.points[1].co = (*peg, 1)
        g = bpy.data.objects.new("guy", curve)
        bpy.context.scene.collection.objects.link(g)
        curve.materials.append(line_mat)
        g.parent = t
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


def puddle(item, assets_dir, ground_at):
    """Rain standing in a hollow: a still water surface at a level a little above the lowest ground under it, so the
    land shapes its shore."""
    cx, cz = item["at"]
    r = item.get("radius", 3.0)
    ring = [(0.0, 0.0)] + [(1.6 * math.cos(a * math.tau / 12), 1.6 * math.sin(a * math.tau / 12)) for a in range(12)]
    lows = [p for p in (ground_at(cx + r * dx, cz + r * dz, land_only=True)[0] for dx, dz in ring) if p is not None]
    assert lows, f"no land under the puddle at {cx}, {cz}"
    level = min(p.z for p in lows) + item.get("depth", 0.05)
    bpy.ops.mesh.primitive_circle_add(vertices=64, radius=r * 1.6, fill_type="NGON", location=(blender((cx, 0, cz)).x, blender((cx, 0, cz)).y, level))
    w = bpy.context.object
    w.name = "water"
    m = bpy.data.materials.new("water")
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (0.02, 0.018, 0.015, 1)
    b.inputs["Roughness"].default_value = 0.015
    b.inputs["IOR"].default_value = 1.33
    b.inputs["Transmission Weight"].default_value = 0.0
    w.data.materials.append(m)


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
    {"person": person, "tent": tent, "scatter": scatter, "birds": birds, "puddle": puddle}[item["kind"]](item, assets_dir, ground_at)
