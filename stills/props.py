import math
import os
import random

import bpy
from mathutils import Euler, Vector
from shots import SHRUBS, blender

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


def plant(groves, assets_dir):
    rng = random.Random(3)
    deps = bpy.context.evaluated_depsgraph_get()
    shrubs = []
    for cx, cz, radius, count in groves:
        for _ in range(count):
            r = radius * math.sqrt(rng.random())
            angle = rng.random() * math.tau
            start = blender((cx + r * math.cos(angle), 50, cz + r * math.sin(angle)))
            hit, at, normal, _, _, _ = bpy.context.scene.ray_cast(deps, start, Vector((0, 0, -1)))
            if not hit or normal.z < 0.7 or at.z > 4:
                continue
            ob = asset_object(assets_dir, *rng.choice(SHRUBS)).copy()
            ob.location = at - Vector((0, 0, 0.06))
            ob.rotation_euler = Euler((0, 0, rng.random() * math.tau))
            ob.scale = (rng.uniform(0.09, 0.36),) * 3
            shrubs.append(ob)
    for ob in shrubs:
        bpy.context.scene.collection.objects.link(ob)
