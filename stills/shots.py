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
    "arch1": "--kind arch --seed 1",
    "hoodoos77": "--kind hoodoos --seed 77",
    "tor42": "--kind tor --seed 42",
    "dome12p": "--kind dome --seed 12 --patch -3.5,-3.1,-0.5,-0.1,6.0,0.01",
    "tor42p": "--kind tor --seed 42 --patch 1.6,-1.6,4.6,1.4,4.0,0.01",
    "butte15p": "--kind butte --seed 15 --patch 1.5,0.8,4.5,3.8,8.7,0.012",
}

SHRUBS = [("shrub_01", "shrub_01_a_LOD0"), ("shrub_02", "shrub_02_b_LOD0"), ("shrub_04", "shrub_04_c_LOD0"), ("searsia_lucida", "searsia_lucida_a_LOD0"), ("searsia_lucida", "searsia_lucida_d_LOD0")]

SHOTS = {
    "storm": {
        "formation": "butte15",
        "camera": {"eye": (40.0, 0.45, 30.0), "look": (-7.2, 4.5, 9.6), "lens": 24, "fstop": 11, "standing": True},
        "sun": {"az": 87.0, "el": 7.0},
        "sky": {"aerosol": 2.0},
        "haze": {"density": 0.0002, "height": 400.0},
        "clouds": {"cover": 1.1, "height": 1500.0, "colour": (0.14, 0.15, 0.18), "gap": (10.0, 10.0, 500.0), "seed": 11.0, "scale": 0.00025},
        "wet": 0.8,
        "props": [
            {"kind": "puddle", "at": (33.0, 25.0), "radius": 3.0},
            {"kind": "puddle", "at": (27.0, 21.5), "radius": 2.0},
            {"kind": "person", "at": (22.0, 15.0), "facing": 220.0, "stance": "stand"},
        ],
        "grade": {"exposure": -0.6, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "colonnade": {
        "formation": "columns6",
        "camera": {"eye": (52.0, 0.9, 52.0), "look": (0.0, 6.0, 15.0), "lens": 35, "fstop": 11, "standing": True},
        "sun": {"az": 70.0, "el": 12.0},
        "sky": {"aerosol": 2.5},
        "haze": {"density": 0.0005, "height": 300.0, "anisotropy": 0.7},
        "props": [
            {"kind": "tent", "at": (44.0, 42.0), "facing": 220.0},
            {"kind": "person", "at": (41.0, 40.0), "facing": 250.0, "stance": "point"},
            {"kind": "person", "at": (41.6, 41.1), "facing": 240.0, "stance": "stand", "jacket": (0.12, 0.28, 0.5), "height": 1.66, "body": "GEO-body_female_realistic"},
            {"kind": "scatter", "around": (50.0, 44.0), "radius": 3.0, "count": 2, "seed": 3, "avoid": [(52.0, 52.0), (44.0, 42.0)], "clear": 2.5, "kinds": SHRUBS},
            {"kind": "birds", "centre": (20.0, 22.0, 10.0), "count": 5, "spread": 10.0},
        ],
        "grade": {"exposure": -1.9, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "rays": {
        "formation": "hoodoos77",
        "camera": {"eye": (30.0, 0.7, 20.0), "look": (-5.0, 4.5, 7.0), "lens": 35, "fstop": 11, "standing": True},
        "sun": {"az": 200.0, "el": 7.0},
        "sky": {"aerosol": 3.0},
        "haze": {"density": 0.0015, "height": 200.0, "anisotropy": 0.8, "colour": (0.95, 0.85, 0.7),
                 "fog": {"top": 14.0, "depth": 12.0, "density": 0.007, "scale": 0.03}},
        "clouds": {"cover": 0.2, "height": 2400.0, "seed": 7.0},
        "props": [
            {"kind": "person", "at": (15.0, 10.0), "facing": 215.0, "stance": "walk"},
            {"kind": "birds", "centre": (-5.0, 16.0, -8.0), "count": 4, "spread": 8.0},
        ],
        "grade": {"exposure": -1.8, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "arch": {
        "formation": "arch1",
        "camera": {"eye": (14.0, 0.35, 22.0), "look": (-1.0, 3.5, 0.0), "lens": 35, "fstop": 11, "standing": True},
        "sun": {"az": 75.0, "el": 1.8},
        "sky": {"aerosol": 4.0},
        "haze": {"density": 0.0003, "height": 300.0},
        "clouds": {"cover": 0.6, "height": 2600.0, "seed": 2.0},
        "wet": 0.5,
        "props": [
            {"kind": "puddle", "at": (10.0, 16.0), "radius": 3.0},
            {"kind": "person", "at": (-0.4, 0.5), "from": 2.5, "facing": 60.0, "stance": "stand"},
        ],
        "grade": {"exposure": -1.4, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "night": {
        "formation": "tor42",
        "camera": {"eye": (-20.0, 0.7, -12.0), "look": (3.0, 7.0, 6.0), "lens": 20, "fstop": 8, "standing": True},
        "sun": {"az": 140.0, "el": 22.0},
        "sky": {},
        "night": {"pole": (0.55, 0.35, 0.76), "moon": 0.25, "band": 0.02, "width": 0.2, "stars": 2.0},
        "props": [
            {"kind": "tent", "at": (-15.0, -4.0), "facing": 300.0, "lamp": 12.0, "colour": (0.9, 0.55, 0.1)},
            {"kind": "person", "at": (-13.0, -2.5), "facing": 40.0, "stance": "stand"},
        ],
        "grade": {"exposure": 3.5, "look": "AgX - Medium High Contrast"},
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
        "camera": {"eye": (26.4, 6.0, 18.5), "look": (3.07, 6.5, 2.33), "distance": 2.0, "turn": (10.0, 5.0), "lens": 35, "fstop": 5.6},
        "sun": {"az": -40.0, "el": 8.0},
        "sky": {"aerosol": 2.0},
        "shrink": 4,
        "grade": {"exposure": -2.0, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "sheets": {
        "formation": "dome12p",
        "camera": {"eye": (-25.0, 4.0, -20.0), "look": (-2.0, 3.08, -1.6), "distance": 2.0, "turn": (-25.0, 25.0), "lens": 35, "fstop": 5.6},
        "sun": {"az": 20.0, "el": 15.0},
        "sky": {"aerosol": 2.0},
        "shrink": 4,
        "grade": {"exposure": -2.0, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
}
