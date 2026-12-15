"""Run from the repository root with the narrator's model files and an output directory."""

import json
import math
import re
import subprocess
import sys
import wave
from functools import cache
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

W, H, FPS = 1280, 720, 24
VOICE = "kokoro", "am_michael"
SAY = {"butte": "bute", "cuesta": "kwesta"}
CUES = {
    1: ["And the further"],
    2: ["Right on the skin", "Half a metre"],
    3: ["Round off"],
    4: ["The arch uses"],
    6: ["Keep the beds", "Tip them", "For a granite"],
    7: ["Then the beds", "Slots open", "Weathering"],
    8: ["Granite sheds", "In limestone"],
    9: ["Narrow down where"],
    10: ["Which way", "Extend the faces"],
    11: ["Around one", "Join their four"],
    12: ["Watch the light"],
    13: ["Even with", "The long column"],
    14: ["If it's big"],
}
night = "#101d2b"
stone = "#b76a42"
gold = "#ffbb72"
mint = "#74f2d3"
white = "#fff4dc"
sky = "#80caff"
slate = "#32465a"
lines = [
    s[2:]
    for s in Path("video/script.md").read_text().splitlines()
    if s.startswith("> ")
]


def sentences(line):
    return re.split(r"(?<=[.?!]) ", line)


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
    cues = {}
    for n, line in enumerate(lines, 1):
        parts, starts = [], []
        for sentence in sentences(line):
            for word, spoken in SAY.items():
                sentence = re.sub(rf"\b{word}\b", spoken, sentence)
            audio, rate = say(sentence)
            gap = numpy.zeros(round(rate * 0.3), numpy.float32)
            if parts:
                parts.append(gap)
            starts.append(max(0, sum(map(len, parts)) - len(gap) / 2) / rate)
            parts.append(audio)
        cues[n] = [
            starts[next(i for i, s in enumerate(sentences(line)) if s.startswith(a))]
            for a in CUES.get(n, [])
        ]
        with wave.open(str(out / f"{n}.wav"), "wb") as clip:
            clip.setparams((1, 2, rate, 0, "NONE", ""))
            clip.writeframes(
                (numpy.concatenate(parts).clip(-1, 1) * 32767).astype("<i2").tobytes()
            )
    (out / "cues.json").write_text(json.dumps(cues))


def ease(t, a=0, b=1):
    u = min(1, max(0, (t - a) / (b - a)))
    return u * u * (3 - 2 * u)


@cache
def font(size, serif):
    family = "DejaVu Serif" if serif else "DejaVu Sans"
    path = subprocess.check_output(["fc-match", "-f", "%{file}", family], text=True)
    return ImageFont.truetype(path, size)


def label(d, x, y, s, size=33, color=white, serif=False, anchor="lm"):
    d.text((x, y), s, color, font(size, serif), anchor=anchor)


def dot(d, x, y, r, c):
    d.ellipse((x - r, y - r, x + r, y + r), c, night, 2)


def heading(d, k, title, formula):
    label(d, 74, 80, k, 25, mint)
    label(d, 74, 172, title, 49, white, True)
    label(d, 74, 604, formula, 34, gold)


def field(d, n, t, cues):
    if n == 2:
        heading(
            d,
            "01    /    SIGNED DISTANCE",
            "Where is zero?",
            "distance to centre  −  2 m",
        )
        for r in range(330, 0, -55):
            d.ellipse(
                (826 - r, 360 - r, 826 + r, 360 + r),
                stone if r <= 220 else night,
                mint if r == 220 else slate,
                4 if r == 220 else 1,
            )
        x = (
            330
            - 110 * ease(t, cues[0], cues[0] + 0.06)
            - 55 * ease(t, cues[1], cues[1] + 0.06)
        )
        d.line((826, 360, 1156, 360), white, 2)
        d.line((1046, 360, 826 + x, 360), mint, 7)
        dot(d, 826, 360, 7, white)
        dot(d, 826 + x, 360, 12, gold)
        v = (x - 220) / 110
        label(d, 74, 357, "0 m" if not v else f"{v:+.2f} m", 75, sky if v > 0 else mint)
    elif n == 3:
        cx = 853
        a = 190 - 76 * ease(t, 0, 0.35)
        k = 122 * ease(t, cues[0], min(1, cues[0] + 0.3))
        heading(
            d,
            "02    /    UNION",
            "Either will do",
            "smooth min (a, b)" if k else "min (a, b)",
        )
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
                    value = (
                        min(p, q) - max(k - abs(p - q), 0) ** 2 / (4 * k)
                        if k
                        else min(p, q)
                    )
                    if value < 0:
                        lo = y
                    else:
                        hi = y
                top.append((cx + x, 360 - y))
            for curve in [top, [(x, 720 - y) for x, y in top]]:
                d.polygon(curve + [(curve[-1][0], 360), (curve[0][0], 360)], stone)
                d.line(curve, mint, 4)
        for sign, name in [(-1, "a"), (1, "b")]:
            label(d, cx + sign * a, 360, name, 49, white, True, "mm")
    else:
        heading(d, "03    /    DIFFERENCE", "A vote for air", "max (wall, −cutter)")
        d.rounded_rectangle((555, 145, 1185, 558), 65, stone, gold, 4)
        y = 690 - 230 * ease(t, 0.08, 0.53)
        d.ellipse((706, y - 174, 1034, y + 174), night, sky, 4)
        d.rectangle((540, 559, 1200, 720), night)
        if y < 530:
            label(d, 870, y, "+", 65, sky, False, "mm")


def beds(d, n, t):
    joint = n == 6
    heading(
        d,
        "05    /    STRUCTURE" if joint else "04    /    STRATA",
        "Across the beds" if joint else "A stripe in relief",
        "joints" if joint else "hard  /  soft  /  hard",
    )
    angle = 0.19 + 0.6 * (1 - t if joint else t)
    c, s = math.cos(angle), math.sin(angle)

    def point(x, y, z):
        return (870 + c * x - s * y, 371 + 0.38 * (s * x + c * y) - z)

    gap = 0 if joint else 68 * math.sin(math.pi * ease(t, 0.04, 0.54))
    retreat = 58 * (1 if joint else ease(t, 0.46, 0.86))
    for i in range(3):
        size = retreat if i == 1 else 0
        h = (i - 1) * (98 + gap)
        crack = 18 * ease(t, 0.07, 0.61) if joint else 0
        shift = 48 if i == 1 else -30
        for left, right in (
            [(-247 + size, shift - crack), (shift + crack, 247 - size)]
            if crack
            else [(-247 + size, 247 - size)]
        ):

            def rim(z):
                return [
                    point(x, y, z)
                    for x, y in [
                        (left, -146 + size),
                        (right, -146 + size),
                        (right, 146 - size),
                        (left, 146 - size),
                    ]
                ]

            base, cap = rim(h - 49), rim(h + 49)
            for j, colour in [(1, "#8d4535"), (2, "#d88c56")]:
                d.polygon(
                    [base[j], base[j + 1], cap[j + 1], cap[j]],
                    colour if i != 1 else "#884837",
                    night,
                    2,
                )
            d.polygon(cap, gold if i != 1 else "#cf7952", night, 2)


def corner(d, n, t, cues):
    avg = n == 10
    heading(
        d,
        "07    /    FACE DIRECTIONS" if avg else "06    /    SAMPLING",
        "A tiny chisel" if avg else "Find the skin",
        "nearest to both faces"
        if avg and t > cues[0]
        else "average"
        if avg
        else "−    stone      +    air",
    )
    d.polygon([(560, 627), (560, 445), (855, 150), (1150, 445), (1150, 627)], stone)
    for x in range(705, 1006, 300):
        if not avg and x > 555 + 2100 * t:
            continue
        d.line((x, 90, x, 650), slate, 2)
        for y in range(90, 651, 300):
            d.line((555, y, 1155, y), slate, 2)
            dot(d, x, y, 9, gold if y > 150 + abs(x - 855) else sky)
    # The two side crossings share the cell centred on the peak.
    d.rectangle((705, 90, 1005, 390), outline=white, width=3)
    for sign in [-1, 1]:
        x = 855 + sign * 150
        if avg or t > cues[0]:
            dot(d, x, 300, 11, mint)
        if avg:
            f = ease(t, cues[0], cues[1])
            d.line((x, 300, x + sign * f * 74, 300 - f * 74), sky, 5)
            g = ease(t, cues[1], 0.94)
            d.line((x, 300, x - sign * 150 * g, 300 - 150 * g), mint, 6)
    if avg:
        d.line((705, 300, 1005, 300), gold, 4)
        dot(d, 855, 300 - 150 * ease(t, cues[1], 0.94), 14, white)


def patch(d, t, cues):
    heading(
        d, "08    /    DUAL CONTOURING", "One crossing", "4 cells   /   2 triangles"
    )
    a = 0.12 + t * 0.30

    def p(x, y, z):
        return (
            865 + math.cos(a) * x - math.sin(a) * y,
            365 + 0.5 * (math.sin(a) * x + math.cos(a) * y) - z,
        )

    for i in [-210, 0, 210]:
        for j in [-210, 0, 210]:
            d.line([p(i, j, -112), p(i, j, 112)], "#62788b", 3)
            for z in [-112, 112]:
                d.line([p(i, -210, z), p(i, 210, z)], "#62788b", 3)
                d.line([p(-210, i, z), p(210, i, z)], "#62788b", 3)
    d.line([p(0, 0, -112), p(0, 0, 112)], sky, 5)
    points = [p(-105, -105, 22), p(105, -105, 38), p(105, 105, -22), p(-105, 105, -38)]
    if t > cues[1]:
        d.polygon(points, stone, gold, 4)
    if t > cues[1] + 0.14:
        d.line([points[1], points[3]], mint, 4)
    for j, q in enumerate(points):
        if t > cues[0] + j * 0.06:
            dot(d, *q, 11, white)
    d.line([p(0, 0, 0), p(0, 0, 112)], sky, 5)
    dot(d, *p(0, 0, 0), 13, mint)
    d.text((883, 336), "0", mint, font(30, False), stroke_width=3, stroke_fill=night)


def speed(d, t, cues):
    if t < cues[0]:
        heading(d, "09    /    COST", "Skip empty space", "fine samples near zero")
        d.ellipse((695, 190, 1035, 530), stone, mint, 4)
        for x in range(577, 1154, 72):
            for y in range(72, 649, 72):
                dot(d, x, y, 5, white)
                if (
                    abs(math.hypot(x - 865, y - 360) - 170) < 54
                    and t > (x - 577) / 2400
                ):
                    for u in range(-30, 36, 12):
                        for v in range(-30, 36, 12):
                            dot(d, x + u, y + v, 3, gold)
        return
    label(
        d,
        96,
        90,
        "09    /    CPU     •     15 cm cells     •     seed 3     •     16 busy threads",
        26,
        mint,
    )
    label(d, 96, 179, "Seconds to generate", 51, white, True)
    for j, (name, secs) in enumerate(
        [("Arch", [0.81, 0.63, 0.58]), ("Columns", [183.49, 31.02, 19.45])]
    ):
        start = cues[j]
        if t < start:
            continue
        y = 284 + j * 147
        label(d, 96, y, name, 34)
        label(d, 1180, y, ["2.07 s", "235.97 s"][j], 34, white, False, "rm")
        x = 96
        for duration, color in zip(secs, [gold, mint, sky]):
            end = x + duration * 4.5 * ease(t, start, start + 0.15)
            d.rectangle((x, y + 36, end, y + 77), color)
            x = end
    for x, s, c in [(96, "Field", gold), (437, "Meshing", mint), (805, "Shading", sky)]:
        label(d, x, 614, s, 31, c)


@cache
def still(name):
    return (
        Image.open(f"docs/stills/{name}.jpg")
        .convert("RGB")
        .resize((1536, 864), Image.Resampling.LANCZOS)
    )


def view(name, t):
    w = 1536 / (1 + 0.17 * ease(t))
    h = w * 9 / 16
    return still(name).resize(
        (W, H),
        Image.Resampling.BILINEAR,
        ((1536 - w) / 2, (864 - h) / 2, (1536 + w) / 2, (864 + h) / 2),
    )


def badge(im, name):
    d = ImageDraw.Draw(im)
    width = d.textlength(name, font(30, False))
    d.rectangle((54, 592, 98 + width, 660), night)
    label(d, 76, 626, name, 30, white)


@cache
def strip(name, count):
    src = Image.open(f"docs/{name}.jpg")
    w = src.width // count
    y = (src.height - w * 9 // 16) // 2
    return [
        src.crop((w * i, y, w * (i + 1), src.height - y)).resize(
            (W, H), Image.Resampling.LANCZOS
        )
        for i in range(count)
    ]


def wipe(frames, t, cues, names):
    i = sum(t >= cue for cue in cues)
    im = frames[i].copy()
    if i:
        x = round(W * ease(t, cues[i - 1], cues[i - 1] + 0.095))
        im.paste(frames[i - 1].crop((x, 0, W, H)), (x, 0))
        if x < W:
            ImageDraw.Draw(im).line((x, 0, x, H), mint, 4)
    badge(im, names[i])
    return im


def frame(n, t, cues):
    if n in [1, 14] or (n == 4 and t > cues[0]):
        im = view("arch", t if n != 4 else (t - cues[0]) / (1 - cues[0]))
        if n == 14 and t > cues[0]:
            badge(im, "One sample can rule out a whole block.")
        if n == 1 and t < cues[0]:
            d = ImageDraw.Draw(im)
            d.text(
                (64, 67),
                "How much is a hole worth?",
                white,
                font(55, True),
                stroke_width=3,
                stroke_fill=night,
            )
        return im
    if n == 7:
        hoodoos = (cues[2] + 1) / 2
        if t > hoodoos:
            im = view("hoodoos", 1 - (t - hoodoos) / (1 - hoodoos))
            badge(im, "Hoodoos")
            return im
        return wipe(
            strip("stages", 4),
            t,
            cues,
            ["Mass", "Strata", "Structure", "Weathering"],
        )
    if n == 12:
        return wipe(
            strip("detail", 2), t, cues, ["6 cm grid", "Same mesh   /   pixel detail"]
        )
    if n == 8 or (n == 6 and t > cues[0]):
        names, cues = (
            (["Columns", "Dome", "Karst"], [0] + cues)
            if n == 8
            else (["Butte", "Cuesta", "Tor"], cues)
        )
        i = sum(t >= a for a in cues) - 1
        im = view(names[i].lower(), (t - cues[i]) / ((cues + [1])[i + 1] - cues[i]))
        badge(im, names[i])
        return im
    im = Image.new("RGB", (W, H), night)
    d = ImageDraw.Draw(im)
    if n <= 4:
        field(d, n, t, cues)
    elif n <= 6:
        beds(d, n, t if n == 5 else t / cues[0])
    elif n <= 10:
        corner(d, n, t, cues)
    elif n == 11:
        patch(d, t, cues)
    elif n == 13:
        speed(d, t, cues)
    else:
        raise ValueError(n)
    return im


def render(out):
    counts = {}
    seconds = json.loads((out / "cues.json").read_text())
    with wave.open(str(out / "1.wav"), "rb") as first:
        rate = first.getframerate()
    with wave.open(str(out / "mix.wav"), "wb") as mix:
        lead = bytes(rate // 2)
        mix.setparams((1, 2, rate, 0, "NONE", ""))
        total = 0
        for n in range(1, len(lines) + 1):
            with wave.open(str(out / f"{n}.wav"), "rb") as src:
                assert src.getparams()[:3] == (1, 2, rate)
                length = src.getnframes()
                counts[n] = math.ceil((length / rate + 0.85) * FPS)
                total += counts[n]
                samples = round(total * rate / FPS) - mix.tell()
                mix.writeframes(
                    lead
                    + src.readframes(length)
                    + bytes(2 * (samples - length) - len(lead))
                )
    cmd = ["ffmpeg", "-loglevel", "error", "-y"]
    for n in [2, 3, 5, 9, 10, 11, 13, 1, 4, 6, 7, 8, 12, 14]:
        print(n, counts[n], flush=True)
        cues = [c * FPS / (counts[n] - 20) for c in seconds[str(n)]]
        with subprocess.Popen(
            cmd
            + [
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "-s",
                f"{W}x{H}",
                "-r",
                str(FPS),
                "-i",
                "-",
                "-pix_fmt",
                "yuv420p",
                "-c:v",
                "libx264",
                "-threads",
                "6",
                "-crf",
                "20",
                "-preset",
                "fast",
                out / f"{n}.mp4",
            ],
            stdin=subprocess.PIPE,
        ) as enc:
            for j in range(counts[n]):
                t = max(0, min(1, (j - 6) / (counts[n] - 20)))
                im = frame(n, t, cues)
                enc.stdin.write(im.tobytes())
        if enc.returncode:
            raise RuntimeError(n)
    listing = out / "shots.txt"
    listing.write_text("".join(f"file {n}.mp4\n" for n in counts))
    subprocess.run(
        cmd
        + [
            "-f",
            "concat",
            "-i",
            listing,
            "-i",
            out / "mix.wav",
            "-c:v",
            "copy",
            "-af",
            "loudnorm=I=-17:TP=-2:LRA=9",
            "-ar",
            "48000",
            "-c:a",
            "aac",
            "-b:a",
            "112k",
            "-movflags",
            "+faststart",
            out / "explainer-part1.mp4",
        ],
        check=True,
    )


if __name__ == "__main__":
    *files, directory = sys.argv[1:]
    out = Path(directory)
    out.mkdir(exist_ok=True, parents=True)
    voice(files, out)
    render(out)
