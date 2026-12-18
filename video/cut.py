"""Run from the repository root: python3 video/cut.py [narrator files] <out>. See video/README.md."""

import json
import math
import os
import re
import subprocess
import sys
import wave
from functools import cache
from pathlib import Path

W, H, FPS = 3840, 2160, 30
PAGE = 1280
S = W / PAGE
# Shot lengths stay on the 1/24 s grid the narration was first cut to, so the film's frame rate moves nothing in time.
GRID = 24
LEAD, TAIL, WIPE = 0.25, 0.6, 0.45
DRAFT = bool(os.environ.get("DRAFT"))
VOICE = "kokoro", "am_michael"
SAY = {"butte": "bute", "cuesta": "kwesta"}
night = "#101d2b"
stone = "#b76a42"
gold = "#ffbb72"
mint = "#74f2d3"
white = "#fff4dc"
sky = "#80caff"
slate = "#32465a"
script = Path("video/script.md").read_text().splitlines()
lines = [s[2:] for s in script if s.startswith("> ")]
titles = [s[3:] for s in script if s.startswith("## ")]


def sentences(line):
    return re.split(r"(?<=[.?!]) ", line)


# A build-up step: the rock after `stage`'s first `terms` terms, from the finished rock's camera.
def step(stage, terms, name):
    return ("render", stage, terms, name)


def cut(name, label, *args, stage, px, at=None, terms=None, beds=False):
    return ("slice", name, label, args, stage, px, at, terms, beds)


ALL = 99
FINISHED = step(4, ALL, "finished")
PROPORTION = [1.0, 1.3, 0.8, 1.22, 0.72, 1.12, 0.86]

# Per shot, one picture per sentence: a step, a slice, a diagram (a name drawn below), or None to hold the last.
SHOTS = [
    dict(panels=["hole", None, None, None, None]),
    dict(panels=["distance", "union", "blend", "difference", None, None]),
    dict(panels=["seeds", None, None, None, None, None]),
    dict(
        kind="arch",
        seed=9,
        panels=[
            cut("arch-mass", "the mass", "v", "long", 8, -0.5, 9, stage=1, px=0.02),
            None,
            cut("arch-beds", "bed number: soft beds dark", "v", "long", 8, -0.5, 9, stage=1, px=0.02, beds=True),
            cut("arch-worn", "soft beds worn back:  + 0.2 soft^1.5", "v", "long", 8, -0.5, 9, stage=2, px=0.02, beds=True),
            None,
            None,
        ],
    ),
    dict(
        kind="arch",
        seed=9,
        panels=[
            step(1, 0, "a rounded box"),
            step(1, 1, "+ lobes:  smooth min, k = 1.1"),
            step(1, 2, "+ warp:  0.9 m of noise"),
            step(1, ALL, "− an oval:  smooth max, k = 0.45"),
            step(2, ALL, "+ soft beds:  0.2 soft^1.5"),
            step(3, 1, "+ honeycomb in soft beds"),
            step(3, ALL, "+ scoops"),
            FINISHED,
        ],
    ),
    dict(
        kind="butte",
        seed=1,
        panels=[
            step(1, 0, "a box"),
            cut("butte-profile", "the profile: out from the cliff, against bed", "v", "long", 12, -0.5, 11, stage=1, terms=1, px=0.03),
            None,
            None,
            None,
            None,
            step(1, 1, "the profile swept around the plan"),
            step(1, 2, "+ clefts"),
            step(1, ALL, "+ warp"),
            step(2, ALL, "+ soft beds:  0.4 soft^1.5"),
        ],
    ),
    dict(
        kind="butte",
        seed=1,
        view=["--zoom", "0.55"],
        panels=[
            step(2, ALL, "the beds"),
            None,
            step(3, 1, "+ a face per block, cut in its own cell"),
            None,
            None,
            step(3, ALL, "+ cracks where joints meet the surface steeply"),
            FINISHED,
        ],
    ),
    dict(
        kind="tor",
        seed=0,
        view=["--zoom", "0.75"],
        panels=[
            step(1, ALL, "slabs of rounded blocks, joints shut"),
            None,
            None,
            step(2, ALL, "+ joints open, 3 to 9 cm"),
            step(3, 1, "+ short fractures"),
            step(3, ALL, "+ chipped corners"),
            step(4, ALL, "+ grain, colour and its swell"),
        ],
    ),
    dict(
        kind="cuesta",
        seed=2,
        view=["--az", "210"],
        panels=[
            step(1, 0, "a box, its beds tipped"),
            step(1, 1, "cut along the middle of a bed"),
            None,
            step(1, ALL, "+ warp"),
            step(2, ALL, "+ soft beds:  0.35 soft^1.5"),
            None,
            step(3, 1, "+ a face per block, chipped"),
            step(3, ALL, "+ cracks and short fractures"),
            FINISHED,
        ],
    ),
    dict(
        kind="hoodoos",
        seed=4,
        panels=[
            step(1, ALL, "a fin"),
            step(2, ALL, "+ drawn in at the soft beds"),
            step(3, 1, "spires:  rounded rectangles, narrowing upward"),
            None,
            step(3, 2, "+ necks at every soft bed"),
            step(3, 3, "+ rills:  noise 20 × taller than wide"),
            step(3, 4, "+ the wall and its slots"),
            step(3, ALL, "+ caps"),
            step(4, ALL, "finished, coloured:  the field × 0.35"),
        ],
    ),
    dict(
        kind="karst",
        seed=6,
        panels=[
            FINISHED,
            None,
            step(1, ALL, "a height map:  low domes"),
            step(2, ALL, "+ level grooves"),
            step(3, 1, "+ blades, crests 20 cm wide"),
            step(3, ALL, "+ clefts on seven joints in ten"),
            None,
            step(4, 1, "+ flutes, and colour"),
        ],
    ),
    dict(
        kind="dome",
        seed=0,
        panels=[
            step(1, ALL, "an ellipsoid"),
            step(2, ALL, "+ sixteen sheets, stripped"),
            cut("dome-sheets", "the flank: sheets stripped in arcs", "v", "long", 1.5, 0.5, 3.5, 0, 7, stage=2, px=0.005),
            None,
            None,
            step(3, 1, "+ the crown's sheet, broken into slabs"),
            step(3, 2, "+ slabs that slid"),
            step(3, ALL, "+ long joints"),
            step(4, ALL, "+ pits, grain and colour"),
        ],
    ),
    dict(
        kind="columns",
        seed=6,
        voxel=0.2,
        view=["--zoom", "0.8"],
        panels=[
            FINISHED,
            cut("columns-plan", "plan at 4 m: a Voronoi diagram", "h", 4, 4, 7.5, 4.75, stage=3, px=0.01),
            step(1, ALL, "the flow as one block"),
            step(2, ALL, "+ a column on every cell, to one top"),
            step(3, 1, "+ tilted cross joints"),
            step(3, 2, "+ lost drums near the face"),
            step(3, ALL, "+ the entablature, thin and crooked"),
        ],
    ),
    dict(
        kind="butte",
        seed=1,
        camera=(4, ALL),
        panels=[
            step(4, 2, "the bare rock, coloured"),
            None,
            step(4, 3, "+ a cone at the angle of repose"),
            step(4, 4, "+ its height wanders and gathers into cones"),
            step(4, 5, "+ a gentler toe"),
            step(4, 6, "+ lumps"),
            step(4, 7, "+ the biggest pieces"),
            step(4, 9, "+ two more sizes, each half the last"),
            step(4, ALL, "+ the smallest, partly buried"),
            ("other", "tor", 0, FINISHED, "a tor in its swell"),
        ],
    ),
    dict(panels=["corner", "detail", "push", None, None]),
]


def kokoro(model, voices):
    from kokoro_onnx import Kokoro

    tts = Kokoro(model, voices)
    return lambda sentence: tts.create(sentence, voice=VOICE[1], lang="en-us")


def velvet(weights):
    from velvet_tts import VelvetVoice

    tts = VelvetVoice(load_mode="tts", bundle="small", device="cpu", cache_dir=weights)
    tts.tts.use_voice(VOICE[1])

    def say(sentence):
        result = tts.tts.generate([sentence])
        return result.waveforms[0].numpy(), result.sample_rate

    return say


def voice(files, out):
    import numpy

    say = {"kokoro": kokoro, "velvet": velvet}[VOICE[0]](*files)
    starts = {}
    for n, line in enumerate(lines, 1):
        parts, at = [], []
        for sentence in sentences(line):
            for word, spoken in SAY.items():
                sentence = re.sub(rf"\b{word}\b", spoken, sentence)
            audio, rate = say(sentence)
            gap = numpy.zeros(round(rate * 0.3), numpy.float32)
            if parts:
                parts.append(gap)
            at.append(sum(map(len, parts)) / rate)
            parts.append(audio)
        starts[n] = at
        with wave.open(str(out / f"{n}.wav"), "wb") as clip:
            clip.setparams((1, 2, rate, 0, "NONE", ""))
            clip.writeframes(
                (numpy.concatenate(parts).clip(-1, 1) * 32767).astype("<i2").tobytes()
            )
    (out / "starts.json").write_text(json.dumps(starts))


def tool(env, name):
    return os.environ.get(env) or f"{os.environ.get('CARGO_TARGET_DIR', 'target')}/release/{name}"


def size():
    return (W // 2, H // 2) if DRAFT else (W, H)


def shot_of(n):
    s = SHOTS[n - 1]
    return s.get("kind"), s.get("seed"), s.get("voxel", 0.1)


def render_path(out, n, kind, seed, stage, terms):
    return out / "renders" / f"{n:02}-{kind}-{seed}-{stage}-{terms}.png"


def renders(out):
    (out / "renders").mkdir(exist_ok=True)
    w, h = size()
    viewer = tool("OUTCROP", "outcrop")
    eyes = {}

    def run(kind, seed, voxel, stage, terms, path, *extra):
        if path.exists():
            return
        extra = [str(e) for e in extra]
        args = [viewer, "render", "--kind", kind, "--seed", str(seed), "--voxel", str(voxel)]
        args += ["--stage", str(stage), "--terms", str(terms), "--w", str(w), "--h", str(h), "--ss", "2"]
        print(path.name, flush=True)
        subprocess.run(args + ["--out", str(path), *extra], check=True, stdout=subprocess.DEVNULL)

    def eye(n, kind, seed, voxel, camera, view):
        # Every step of a shot stands where the default camera, moved by `view`, stands for the rock at `camera`: its
        # beds worn back, or finished in the talus's shot.
        if n not in eyes:
            path = out / "renders" / f"camera-{n:02}.png"
            args = [viewer, "render", "--kind", kind, "--seed", str(seed), "--voxel", str(voxel)]
            args += ["--stage", str(camera[0]), "--terms", str(camera[1]), *view]
            args += ["--w", str(w), "--h", str(h), "--ss", "2", "--out", str(path)]
            said = subprocess.run(args, check=True, capture_output=True, text=True).stdout
            eyes[n] = ["--eye", re.search(r"eye at (\S+)", said).group(1), *view]
        return eyes[n]

    for s in range(8):
        run("arch", s, 0.12, 4, ALL, out / "renders" / f"seed-{s}.png")
    # The pair docs/render.sh draws for docs/detail.jpg, from its camera, at the film's width in that picture's 16:10.
    close = re.search(r"^close=\((.*)\)$", Path("docs/render.sh").read_text(), re.M).group(1).split()
    for on in [0, 1]:
        path = out / "renders" / f"detail-{on}.png"
        if not path.exists():
            args = [viewer, "render", "--voxel", "0.06", "--w", str(w), "--h", str(w * 5 // 8), "--ss", "2", *close]
            subprocess.run(args + ["--detail", str(on), "--out", str(path)], check=True, stdout=subprocess.DEVNULL)
    for n in range(1, len(SHOTS) + 1):
        kind, seed, voxel = shot_of(n)
        camera, view = SHOTS[n - 1].get("camera", (2, ALL)), SHOTS[n - 1].get("view", [])
        for p in SHOTS[n - 1]["panels"]:
            if p is None or isinstance(p, str):
                continue
            if p[0] == "other":
                _, k, s, (_, stage, terms, _), _ = p
                run(k, s, 0.1, stage, terms, render_path(out, 0, k, s, stage, terms), *eye(0, k, s, 0.1, (4, ALL), []))
            elif p[0] == "render":
                path = render_path(out, n, kind, seed, p[1], p[2])
                run(kind, seed, voxel, p[1], p[2], path, *eye(n, kind, seed, voxel, camera, view))
            else:
                slices(out, kind, seed, p)


def slices(out, kind, seed, p):
    _, name, _, plane, stage, px, at, terms, beds = p
    path = out / "renders" / f"{name}.png"
    if path.exists():
        return
    env = dict(os.environ, PX=str(px * PAGE / size()[0]), LINE=str(size()[0] / PAGE), AT=at or "0,0")
    if terms is not None:
        env["TERMS"] = str(terms)
    if beds:
        env["BEDS"] = "1"
    print(path.name, flush=True)
    args = [tool("SLICE", "slice"), kind, str(seed), str(stage), str(path), *map(str, plane)]
    subprocess.run(args, check=True, env=env)


def ease(t, a=0, b=1):
    u = min(1, max(0, (t - a) / (b - a)))
    return u * u * (3 - 2 * u)


@cache
def font(size, serif):
    from PIL import ImageFont

    family = "DejaVu Serif" if serif else "DejaVu Sans"
    path = subprocess.check_output(["fc-match", "-f", "%{file}", family], text=True)
    return ImageFont.truetype(path, size)


def scaled(v, k):
    return v * k if isinstance(v, (int, float)) else tuple(scaled(u, k) for u in v)


class Page:
    """Draws on an image in the units of a page PAGE wide, which the diagrams and captions are laid out on."""

    def __init__(self, im):
        from PIL import ImageDraw

        self.d, self.k = ImageDraw.Draw(im), im.width / PAGE

    def line(self, xy, fill, width=1):
        self.d.line(scaled(xy, self.k), fill, round(width * self.k))

    def ellipse(self, xy, fill=None, outline=None, width=1):
        self.d.ellipse(scaled(xy, self.k), fill, outline, round(width * self.k))

    def rectangle(self, xy, fill=None, outline=None, width=1):
        self.d.rectangle(scaled(xy, self.k), fill, outline, round(width * self.k))

    def rounded_rectangle(self, xy, radius, fill=None, outline=None, width=1):
        self.d.rounded_rectangle(scaled(xy, self.k), radius * self.k, fill, outline, round(width * self.k))

    def polygon(self, xy, fill):
        self.d.polygon(scaled(xy, self.k), fill)

    def text(self, xy, s, color, size, serif, anchor="la", stroke=0, stroke_fill=None):
        f = font(round(size * self.k), serif)
        self.d.text(scaled(xy, self.k), s, color, f, anchor, stroke_width=round(stroke * self.k), stroke_fill=stroke_fill)

    def textlength(self, s, size, serif=False):
        return self.d.textlength(s, font(round(size * self.k), serif)) / self.k


def label(d, x, y, s, size=33, color=white, serif=False, anchor="lm"):
    d.text((x, y), s, color, size, serif, anchor)


def dot(d, x, y, r, c):
    d.ellipse((x - r, y - r, x + r, y + r), c, night, 2)


def heading(d, k, title, formula):
    label(d, 74, 80, k, 25, mint)
    label(d, 74, 172, title, 49, white, True)
    label(d, 74, 604, formula, 34, gold)


def distance(d, u):
    heading(d, "SIGNED DISTANCE", "Where is zero?", "distance to centre  −  2 m")
    for r in range(330, 0, -55):
        d.ellipse(
            (826 - r, 360 - r, 826 + r, 360 + r),
            stone if r <= 220 else night,
            mint if r == 220 else slate,
            4 if r == 220 else 1,
        )
    x = 330 - 110 * ease(u, 0.15, 0.3) - 55 * ease(u, 0.5, 0.65)
    d.line((826, 360, 1156, 360), white, 2)
    d.line((1046, 360, 826 + x, 360), mint, 7)
    dot(d, 826, 360, 7, white)
    dot(d, 826 + x, 360, 12, gold)
    v = (x - 220) / 110
    label(d, 74, 357, "0 m" if not v else f"{v:+.2f} m", 75, sky if v > 0 else mint)


def union(d, u, smooth):
    cx = 853
    a = 114 if smooth else 190 - 76 * ease(u, 0, 0.5)
    k = 122 * ease(u, 0, 0.5) if smooth else 0
    heading(d, "UNION", "Either will do", "smooth min (a, b)" if smooth else "min (a, b)")
    for sign in [-1, 1]:
        x = cx + sign * a
        d.ellipse((x - 158, 202, x + 158, 518), stone, gold, 3)
    if a < 158:
        top = []
        for x in range(-265, 266):
            lo, hi = 0, 200
            for _ in range(10):
                y = (lo + hi) / 2
                p, q = math.hypot(x + a, y) - 158, math.hypot(x - a, y) - 158
                value = min(p, q) - max(k - abs(p - q), 0) ** 2 / (4 * k) if k else min(p, q)
                lo, hi = (y, hi) if value < 0 else (lo, y)
            top.append((cx + x, 360 - y))
        for curve in [top, [(x, 720 - y) for x, y in top]]:
            d.polygon(curve + [(curve[-1][0], 360), (curve[0][0], 360)], stone)
            d.line(curve, mint, 4)
    for sign, name in [(-1, "a"), (1, "b")]:
        label(d, cx + sign * a, 360, name, 49, white, True, "mm")


def difference(d, u):
    heading(d, "DIFFERENCE", "A vote for air", "max (wall, −cutter)")
    d.rounded_rectangle((555, 145, 1185, 558), 65, stone, gold, 4)
    y = 690 - 230 * ease(u, 0.08, 0.6)
    d.ellipse((706, y - 174, 1034, y + 174), night, sky, 4)
    d.rectangle((540, 559, 1200, 720), night)
    if y < 530:
        label(d, 870, y, "+", 65, sky, False, "mm")


def corner(d, u):
    heading(d, "THE MESH", "One vertex per cell", "faces' planes meet")
    d.polygon([(560, 627), (560, 445), (855, 150), (1150, 445), (1150, 627)], stone)
    for x in range(705, 1006, 300):
        if x > 555 + 1400 * u:
            continue
        d.line((x, 90, x, 650), slate, 2)
        for y in range(90, 651, 300):
            d.line((555, y, 1155, y), slate, 2)
            dot(d, x, y, 9, gold if y > 150 + abs(x - 855) else sky)
    d.rectangle((705, 90, 1005, 390), outline=white, width=3)
    for sign in [-1, 1]:
        x = 855 + sign * 150
        if u > 0.3:
            dot(d, x, 300, 11, mint)
        g = ease(u, 0.45, 0.8)
        d.line((x, 300, x - sign * 150 * g, 300 - 150 * g), mint, 6)
    dot(d, 855, 300 - 150 * ease(u, 0.45, 0.8), 14, white)


@cache
def image(path, w=W, h=H):
    from PIL import Image

    im = Image.open(path).convert("RGB")
    scale = min(w / im.width, h / im.height)
    fit = im.resize((round(im.width * scale), round(im.height * scale)), Image.Resampling.LANCZOS)
    canvas = Image.new("RGB", (w, h), night)
    canvas.paste(fit, ((w - fit.width) // 2, (h - fit.height) // 2))
    return canvas


def push(name, u, zoom=0.17):
    from PIL import Image

    src = image(f"docs/stills/{name}.jpg")
    w = W / (1 + zoom * ease(u))
    h = w * 9 / 16
    box = ((W - w) / 2, (H - h) / 2, (W + w) / 2, (H + h) / 2)
    return src.resize((W, H), Image.Resampling.BILINEAR, box)


def badge(im, text, top=False):
    d = Page(im)
    size = 26 if top else 30
    width = d.textlength(text, size)
    y = 40 if top else 626
    d.rectangle((54, y - 30, 98 + width, y + 30), night)
    label(d, 76, y, text, size, mint if top else white)


def seeds():
    from PIL import Image

    im = Image.new("RGB", (W, H), night)
    d = Page(im)
    for s in range(8):
        tile = image(f"{OUT}/renders/seed-{s}.png", round(316 * S), round(178 * S))
        x, y = 4 + (s % 4) * 318, 150 + (s // 4) * 250
        im.paste(tile, (round(x * S), round(y * S)))
        label(d, x + 8, y + 196, f"seed {s}", 22, white)
        label(d, x + 8, y + 224, f"form {s % 3}   colours {s % 5}   ×{PROPORTION[s % 7]}", 19, gold)
    label(d, 74, 80, "seed  mod 3  ·  mod 5  ·  mod 7", 30, mint)
    return im


OUT = "cut"


def panel_image(n, p, u):
    from PIL import Image

    kind, seed, _ = shot_of(n)
    if isinstance(p, str):
        if p == "hole":
            im = push("arch", u)
            if u < 0.3:
                Page(im).text((64, 67), "How much is a hole worth?", white, 55, True, stroke=3, stroke_fill=night)
            return im
        if p == "push":
            im = push("arch", u, 0.6)
            badge(im, "One sample can rule out a whole block.")
            return im
        if p == "seeds":
            return seeds()
        if p == "detail":
            half = Image.new("RGB", (W, H), night)
            left, right = [image(f"{OUT}/renders/detail-{on}.png", W, W * 5 // 8).crop(
                (0, (W * 5 // 8 - H) // 2, W, (W * 5 // 8 + H) // 2)) for on in [0, 1]]
            x = round(W * ease(u, 0.35, 0.6))
            half.paste(right)
            half.paste(left.crop((x, 0, W, H)), (x, 0))
            badge(half, "6 cm grid   /   same mesh, per-pixel detail")
            return half
        im = Image.new("RGB", (W, H), night)
        d = Page(im)
        {
            "distance": lambda: distance(d, u),
            "union": lambda: union(d, u, False),
            "blend": lambda: union(d, u, True),
            "difference": lambda: difference(d, u),
            "corner": lambda: corner(d, u),
        }[p]()
        return im
    if p[0] == "other":
        _, kind, seed, st, name = p
        im = image(str(render_path(Path(OUT), 0, kind, seed, st[1], st[2]))).copy()
        badge(im, name)
        return im
    if p[0] == "render":
        im = image(str(render_path(Path(OUT), n, kind, seed, p[1], p[2]))).copy()
        badge(im, p[3])
        return im
    im = image(f"{OUT}/renders/{p[1]}.png").copy()
    badge(im, p[2])
    return im


def timeline(n, starts):
    """When each panel comes on, as (start, its sentence, the panel); a held sentence adds none."""
    panels = SHOTS[n - 1]["panels"]
    spans = []
    for k, p in enumerate(panels):
        if p is not None:
            spans.append((LEAD + (starts[k] if k else 0), k, p))
    return spans


def frame(n, t, starts, length):
    from PIL import ImageDraw

    spans = timeline(n, starts)
    i = max(j for j, s in enumerate(spans) if s[0] <= t or j == 0)
    begin, _, p = spans[i]
    end = spans[i + 1][0] if i + 1 < len(spans) else length
    im = panel_image(n, p, min(1, max(0, (t - begin) / max(end - begin, 1e-3))))
    if i and t - begin < WIPE:
        before = spans[i - 1]
        prev_end = begin
        old = panel_image(n, before[2], min(1, (prev_end - before[0]) / max(prev_end - before[0], 1e-3)))
        x = round(W * ease(t - begin, 0, WIPE))
        im = im.copy()
        im.paste(old.crop((x, 0, W, H)), (x, 0))
        if x < W:
            ImageDraw.Draw(im).line((x, 0, x, H), mint, round(4 * S))
    if n > 1:
        im = im.copy()
        badge(im, titles[n - 1].upper(), top=True)
    return im


def durations(out):
    starts = json.loads((out / "starts.json").read_text())
    rate = None
    length = {}
    for n in range(1, len(lines) + 1):
        with wave.open(str(out / f"{n}.wav"), "rb") as src:
            rate = src.getframerate()
            length[n] = math.ceil((src.getnframes() / rate + LEAD + TAIL) * GRID) / GRID
    return {int(k): v for k, v in starts.items()}, length, rate


def contact(out):
    """One frame per sentence, a little after it starts, beside the sentence: the draft's check."""
    from PIL import Image

    starts, length, _ = durations(out)
    rows = []
    for n in range(1, len(lines) + 1):
        said = sentences(lines[n - 1])
        for k, sentence in enumerate(said):
            at = LEAD + starts[n][k] + WIPE + 0.3
            im = frame(n, at, starts[n], length[n]).resize((480, 270))
            row = Image.new("RGB", (1280, 280), "#1c1c1c")
            row.paste(im, (5, 5))
            d = Page(row)
            words, text, y = sentence.split(), "", 20
            label(d, 500, y, f"{n:02}.{k + 1}", 20, mint)
            for word in words:
                if d.textlength(text + " " + word, 20) > 740:
                    label(d, 560, y, text, 20)
                    text, y = word, y + 28
                else:
                    text = (text + " " + word).strip()
            label(d, 560, y, text, 20)
            rows.append(row)
    for i in range(0, len(rows), 8):
        sheet = Image.new("RGB", (1280, 280 * len(rows[i : i + 8])), "#1c1c1c")
        for j, row in enumerate(rows[i : i + 8]):
            sheet.paste(row, (0, 280 * j))
        sheet.save(out / f"contact-{i // 8:02}.jpg", quality=85)


def film(out):
    starts, length, rate = durations(out)
    begin = {n: sum(length[m] for m in range(1, n)) for n in range(1, len(lines) + 2)}
    with wave.open(str(out / "mix.wav"), "wb") as mix:
        mix.setparams((1, 2, rate, 0, "NONE", ""))
        for n in range(1, len(lines) + 1):
            with wave.open(str(out / f"{n}.wav"), "rb") as src:
                lead = bytes(2 * round(LEAD * rate))
                clip = src.readframes(src.getnframes())
                samples = round(begin[n + 1] * rate) - mix.tell()
                mix.writeframes(lead + clip + bytes(2 * samples - len(clip) - len(lead)))
    cmd = ["ffmpeg", "-loglevel", "error", "-y"]
    for n in range(1, len(lines) + 1):
        if (out / f"{n}.mp4").exists():
            continue
        first, end = round(begin[n] * FPS), round(begin[n + 1] * FPS)
        print(n, end - first, flush=True)
        enc = subprocess.Popen(
            cmd
            + ["-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-"]
            + ["-pix_fmt", "yuv420p", "-c:v", "libx264", "-threads", "6", "-crf", "23", "-preset", "slow"]
            + [str(out / f"{n}.mp4")],
            stdin=subprocess.PIPE,
        )
        for j in range(first, end):
            enc.stdin.write(frame(n, j / FPS - begin[n], starts[n], length[n]).tobytes())
        enc.stdin.close()
        if enc.wait():
            raise RuntimeError(n)
    listing = out / "shots.txt"
    listing.write_text("".join(f"file {n}.mp4\n" for n in range(1, len(lines) + 1)))
    subprocess.run(
        cmd
        + ["-f", "concat", "-i", str(listing), "-i", str(out / "mix.wav"), "-c:v", "copy"]
        + ["-af", "loudnorm=I=-17:TP=-2:LRA=9", "-ar", "48000", "-c:a", "aac", "-b:a", "112k"]
        + ["-movflags", "+faststart", str(out / "explainer-part1.mp4")],
        check=True,
    )


if __name__ == "__main__":
    *files, directory = sys.argv[1:]
    out = Path(directory)
    OUT = str(out)
    out.mkdir(exist_ok=True, parents=True)
    if not (out / "starts.json").exists():
        voice(files, out)
    if os.environ.get("VOICE_ONLY"):
        sys.exit()
    renders(out)
    contact(out) if DRAFT else film(out)
