"""The stills: each a formation, a camera, a sun, a sky, air and the things standing about, in the crate's coordinates
(metres, y up; the formation's axis through the origin)."""


def blender(p):
    """The crate's y-up metres, as Blender's z-up."""
    from mathutils import Vector

    return Vector((p[0], -p[2], p[1]))


def sun_rotation(az):
    """Blender's sky rotation for a sun standing toward the crate's azimuth `az` (degrees from +x toward +z)."""
    return 90.0 + az


# The picture's width and height in pixels, and the width of the film a lens throws it on, in millimetres.
SIZE = (3840, 2160)
FILM = 36.0


def scene(name, scale):
    """The arguments `outcrop scene` takes for a still: its formation, a cell for the rock out of frame, and its camera."""
    shot = SHOTS[name]
    c = shot["camera"]
    w, h = (int(v * scale) for v in SIZE)
    at = lambda p: ",".join(map(str, p))  # noqa: E731
    off = " ".join(f"--{k} {c[k]}" for k in ("shift", "rise", "roll") if k in c)
    return f"{shot['formation']} --voxel 0.1 --eye {at(c['eye'])} --look {at(c['look'])} --focal {c['lens'] / FILM} --w {w} --h {h} {off}"


SHRUBS = [("shrub_01", "shrub_01_a_LOD0"), ("shrub_02", "shrub_02_b_LOD0"), ("shrub_04", "shrub_04_c_LOD0"), ("searsia_lucida", "searsia_lucida_a_LOD0"), ("searsia_lucida", "searsia_lucida_d_LOD0")]

SHOTS = {
    "butte": {
        "formation": "--kind butte --seed 15",
        "camera": {"eye": (40, 4, 30), "look": (0, 4.65, 0), "lens": 195},
        "sun": {"az": 102, "el": 9},
        "sky": {"aerosol": 2},
        "haze": {"density": 0.0004, "height": 150},
        "groves": [(6, 2, 1.6, 12), (3, 6, 1.3, 6)],
        "grade": {"exposure": -2.1, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "colonnade": {
        "formation": "--kind columns --seed 6",
        "camera": {"eye": (10, 6, 29), "look": (0, 3.9, 12), "lens": 71},
        "sun": {"az": -23, "el": 10},
        "sky": {"aerosol": 2.5},
        "haze": {"density": 0.00075, "height": 150},
        "groves": [(3, 10, 2, 16), (-1, 16, 2.2, 9)],
        "grade": {"exposure": -1.15, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "lichen": {
        "formation": "--kind tor --seed 42",
        "camera": {"eye": (4.475, 4.296, -0.527), "look": (3.083, 3.08, -0.09), "lens": 35},
        "sun": {"az": -60.0, "el": 9.0},
        "sky": {"aerosol": 2.0},
        "grade": {"exposure": -2.0, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
    "beds": {
        "formation": "--kind butte --seed 15",
        "camera": {"eye": (4.967, 6.932, 1.736), "look": (3.118, 6.499, 2.363), "lens": 58, "shift": -0.045, "rise": -0.07, "roll": 16},
        "sun": {"az": -52, "el": 12},
        "sky": {"aerosol": 2.0},
        "grade": {"exposure": -2.0, "look": "AgX - Medium High Contrast"},
        "batch": 32,
    },
}
