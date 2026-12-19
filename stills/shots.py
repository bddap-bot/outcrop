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
    "columns6p": "--kind columns --seed 6 --voxel 0.1 --patch 4.5,4.3,7.7,7.5,8.5,0.015",
    "tor42p": "--kind tor --seed 42 --az 0 --patch 1.6,-1.6,4.6,1.4,4.0,0.01",
    "butte15p": "--kind butte --seed 15 --patch 1.5,0.8,4.5,3.8,8.7,0.015",
    "arch1p": "--kind arch --seed 1 --patch 4.2,-4.6,7.2,-1.6,4.5,0.012",
    "hoodoos77": "--kind hoodoos --seed 77",
    "dome12": "--kind dome --seed 12",
}

SHOTS = {
    "colonnade": {
        "formation": "columns6p",
        "camera": {"eye": (9.1, 1.4, 70.5), "look": (11.0, 5.5, 0.0), "lens": 55, "fstop": 11, "standing": True},
        "sun": {"az": 105.0, "el": 9.0},
        "sky": {"aerosol": 2.0},
        "haze": {"density": 0.00025, "height": 400.0},
        "clouds": {"cover": 0.6, "height": 2200.0},
        "props": [
            {"kind": "person", "at": (14.5, 16.5), "facing": 250.0},
            {"kind": "person", "at": (15.6, 15.2), "facing": 230.0, "jacket": (0.12, 0.28, 0.5), "height": 1.68},
        ],
        "grade": {"exposure": -2.2, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "joints": {
        "formation": "columns6p",
        "camera": {"eye": (29.1, 6.0, 27.4), "look": (6.1, 5.95, 5.91), "distance": 2.4, "turn": (-55.0, 15.0), "lens": 35, "fstop": 8},
        "sun": {"az": 100.0, "el": 12.0},
        "sky": {"aerosol": 2.0},
        "grade": {"exposure": -2.6, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "arch": {
        "formation": "arch1p",
        "camera": {"eye": (21.8, 0.8, 33.8), "look": (-0.3, 2.6, 0.4), "lens": 50, "fstop": 11, "standing": True},
        "sun": {"az": -123.5, "el": 2.5},
        "sky": {"aerosol": 3.0},
        "haze": {"density": 0.00025, "height": 300.0, "anisotropy": 0.75},
        "props": [{"kind": "person", "at": (-0.4, 0.5), "from": 2.5, "facing": 60.0}],
        "grade": {"exposure": -2.0, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "butte": {
        "formation": "butte15p",
        "camera": {"eye": (45.0, 1.6, 54.0), "look": (0.0, 5.0, 0.0), "lens": 50, "fstop": 16, "standing": True},
        "sun": {"az": -30.0, "el": 18.0},
        "sky": {"aerosol": 1.5},
        "haze": {"density": 0.0003, "height": 500.0},
        "clouds": {"cover": 0.45, "height": 2600.0, "seed": 3.0},
        "props": [
            {"kind": "tent", "at": (17.0, 21.0), "facing": 40.0},
            {"kind": "person", "at": (19.5, 20.0), "facing": 220.0},
            {"kind": "person", "at": (20.2, 21.5), "facing": 200.0, "jacket": (0.12, 0.25, 0.45), "height": 1.65},
            {"kind": "scatter", "around": (36.5, 44.0), "radius": 7.0, "count": 6, "seed": 4, "avoid": [(45.0, 54.0)], "clear": 5.0,
             "kinds": [("quiver_tree_01", "quiver_tree_01_LOD0"), ("quiver_tree_02", "quiver_tree_02_LOD0"),
                       ("searsia_lucida", "searsia_lucida_a_LOD0"), ("dead_quiver_trunk", "dead_quiver_trunk_LOD0")]},
            {"kind": "birds", "centre": (0.0, 30.0, 0.0), "count": 5, "spread": 12.0},
        ],
        "grade": {"exposure": -2.8, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "hoodoos": {
        "formation": "hoodoos77",
        "camera": {"eye": (26.0, 1.0, 18.0), "look": (0.0, 3.0, 0.0), "lens": 35, "fstop": 11, "standing": True},
        "sun": {"az": -128.0, "el": 2.5},
        "sky": {"aerosol": 3.0},
        "haze": {"density": 0.0007, "height": 250.0, "anisotropy": 0.75},
        "clouds": {"cover": 0.3, "height": 2400.0, "seed": 7.0},
        "props": [
            {"kind": "person", "at": (10.0, 9.0), "facing": 215.0},
            {"kind": "birds", "centre": (-5.0, 16.0, -8.0), "count": 4, "spread": 8.0},
        ],
        "grade": {"exposure": -1.8, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "dusk": {
        "formation": "dome12",
        "camera": {"eye": (20.0, 0.7, 13.0), "look": (0.0, 2.4, 0.0), "lens": 40, "fstop": 8, "standing": True},
        "sun": {"az": -60.0, "el": -2.0},
        "sky": {"aerosol": 2.0},
        "haze": {"density": 0.0004, "height": 300.0},
        "props": [
            {"kind": "tent", "at": (8.0, 6.5), "facing": 30.0, "lamp": 30.0},
            {"kind": "person", "at": (9.5, 4.0), "facing": 250.0},
        ],
        "grade": {"exposure": 0.5, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "lichen": {
        "formation": "tor42p",
        "camera": {"eye": (16.1, 3.2, 0.0), "look": (3.1, 3.08, -0.09), "distance": 1.3, "turn": (55.0, 25.0), "lens": 35, "fstop": 8},
        "sun": {"az": -30.0, "el": 14.0},
        "sky": {"aerosol": 1.5},
        "grade": {"exposure": -2.6, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "beds": {
        "formation": "butte15p",
        "camera": {"eye": (26.4, 6.0, 18.5), "look": (3.07, 6.03, 2.33), "distance": 2.2, "turn": (50.0, 0.0), "lens": 35, "fstop": 8},
        "sun": {"az": -20.0, "el": 10.0},
        "sky": {"aerosol": 1.5},
        "grade": {"exposure": -2.6, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "pockets": {
        "formation": "arch1p",
        "camera": {"eye": (26.7, 2.0, 18.7), "look": (5.74, 1.95, -3.09), "distance": 1.6, "turn": (-50.0, 10.0), "lens": 35, "fstop": 8},
        "sun": {"az": 110.0, "el": 12.0},
        "sky": {"aerosol": 1.5},
        "grade": {"exposure": -2.6, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
}
