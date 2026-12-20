"""The stills: each a formation, a camera, a sun, a sky, air and the things standing about, in the crate's coordinates
(metres, y up; the formation's axis through the origin)."""


def blender(p):
    """The crate's y-up metres, as Blender's z-up."""
    from mathutils import Vector

    return Vector((p[0], -p[2], p[1]))


def sun_rotation(az):
    """Blender's sky rotation for a sun standing toward the crate's azimuth `az` (degrees from +x toward +z)."""
    return 90.0 + az


# Each scene the crate exports (`outcrop scene`): its arguments, a patch being a box of ground meshed again finer for a
# close view, x0,z0,x1,z1 then its top and cell.
SCENES = {
    "columns6": "--kind columns --seed 6 --voxel 0.1",
    "butte15": "--kind butte --seed 15",
    "tor42p": "--kind tor --seed 42 --patch 1.6,-1.6,4.6,1.4,4.0,0.01",
    "butte15p": "--kind butte --seed 15 --patch 1.5,0.8,4.5,3.8,8.7,0.012",
}

SHRUBS = [("shrub_01", "shrub_01_a_LOD0"), ("shrub_02", "shrub_02_b_LOD0"), ("shrub_04", "shrub_04_c_LOD0"), ("searsia_lucida", "searsia_lucida_a_LOD0"), ("searsia_lucida", "searsia_lucida_d_LOD0")]

SHOTS = {
    "butte": {
        "formation": "butte15",
        "camera": {"eye": (40, 4, 30), "look": (0, 4.65, 0), "lens": 195, "fstop": 11},
        "sun": {"az": 102, "el": 9},
        "sky": {"aerosol": 2},
        "haze": {"density": 0.0004, "height": 150},
        "groves": [(6, 2, 1.6, 12), (3, 6, 1.3, 6)],
        "grade": {"exposure": -2.1, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "colonnade": {
        "formation": "columns6",
        "camera": {"eye": (10, 6, 29), "look": (0, 3.9, 12), "lens": 71, "fstop": 11},
        "sun": {"az": -23, "el": 10},
        "sky": {"aerosol": 2.5},
        "haze": {"density": 0.00075, "height": 150},
        "groves": [(3, 10, 2, 16), (-1, 16, 2.2, 9)],
        "grade": {"exposure": -1.15, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "lichen": {
        "formation": "tor42p",
        "camera": {"eye": (16.1, 3.2, 0.0), "look": (3.1, 3.08, -0.09), "distance": 1.9, "turn": (10.0, 20.0), "lens": 35, "fstop": 5.6},
        "sun": {"az": -60.0, "el": 9.0},
        "sky": {"aerosol": 2.0},
        "shrink": 4,
        "grade": {"exposure": -2.0, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "beds": {
        "formation": "butte15p",
        "camera": {"eye": (26.4, 6.0, 18.5), "look": (3.07, 6.5, 2.33), "distance": 2.0, "turn": (32.0, 18.0), "lens": 58, "shift": -0.045, "rise": -0.07, "roll": 16, "fstop": 11},
        "sun": {"az": -52, "el": 12},
        "sky": {"aerosol": 2.0},
        "shrink": 4,
        "grade": {"exposure": -2.0, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
}
