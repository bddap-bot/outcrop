"""Run from the repository root: python3 video/part2.py <out>. See video/README.md."""

import hashlib
import os
import subprocess
import sys
from pathlib import Path

import music
from cut import tool

DRAFT = bool(os.environ.get("DRAFT"))
W, H, SS = (960, 540, 1) if DRAFT else (3840, 2160, 2)
FPS = 30
FADE = 2.0
FADE_IN = 3.0
FADE_OUT = 8.0
# The repository's host refuses a file over 100 MB: 177 s at this cap and the music's 160 kb/s stay under it.
RATE = "4M"
LENGTH = music.LENGTH
# A cut on every second chord change, the moves dissolving into each other across it.
CUTS = [2 * music.CHORD * k for k in range(len(music.CHORDS) // 2 + 1)] + [LENGTH]

# One slow move per stretch between cuts: azimuths in degrees, zoom as the viewer's, heights of the eye in metres,
# the sun's azimuth from the move's first view.
MOVES = [
    dict(kind="arch", seed=1, az=25, to_az=45, zoom=0.75, to_zoom=0.5, sun=(50, 12), cloud=0.6, haze=0.0006),
    dict(kind="hoodoos", seed=77, az=85, to_az=62, zoom=0.5, to_zoom=0.4, height=1.2, sun=(75, 18), cloud=0.6),
    dict(kind="karst", seed=89, az=25, to_az=50, zoom=0.6, to_zoom=0.45, fov=45, sun=(70, 18), cloud=0.9),
    dict(kind="dome", seed=12, az=40, to_az=55, zoom=0.7, to_zoom=0.5, height=1.7, to_height=6, sun=(100, 9), cloud=0.5, haze=0.0012),
    dict(kind="hoodoos", seed=11, az=10, to_az=-10, zoom=0.45, to_zoom=0.33, height=1.2, to_height=3, sun=(70, 14), cloud=0.7),
    dict(kind="columns", seed=6, az=55, to_az=70, zoom=0.55, to_zoom=0.45, height=1.7, to_height=6, voxel=0.1, sun=(70, 12), cloud=0.8, haze=0.0012),
    dict(kind="butte", seed=4, az=55, to_az=30, zoom=0.45, to_zoom=0.3, sun=(80, 20), cloud=0.6),
    dict(kind="karst", seed=2, az=70, to_az=50, zoom=0.6, to_zoom=0.45, fov=45, sun=(-60, 15), cloud=0.8),
    dict(kind="arch", seed=9, az=40, to_az=25, zoom=0.8, to_zoom=0.55, height=1.7, to_height=3, sun=(30, 15), cloud=0.7, haze=0.001),
]
assert len(MOVES) == len(CUTS) - 1


def span(i):
    """Where move `i` starts and ends on the track, overlapping its neighbours by half a dissolve each."""
    return max(CUTS[i] - FADE / 2, 0), min(CUTS[i + 1] + FADE / 2, LENGTH)


def frames(i):
    a, b = span(i)
    return round((b - a) * FPS)


def fly(m, n, fd):
    s = m.get
    return [
        tool("OUTCROP", "outcrop"), "fly",
        "--kind", m["kind"], "--seed", str(m["seed"]), "--voxel", str(s("voxel", 0.06)),
        "--w", str(W), "--h", str(H), "--ss", str(SS), "--frames", str(n), "--out", f"/dev/fd/{fd}",
        "--az", str(m["az"]), "--to-az", str(m["to_az"]), "--zoom", str(m["zoom"]), "--to-zoom", str(m["to_zoom"]),
        "--eye-height", str(s("height", 1.7)), "--to-eye-height", str(s("to_height", s("height", 1.7))),
        "--fov", str(s("fov", 35)), "--sun-az", str(m["sun"][0]), "--sun-el", str(m["sun"][1]),
        "--cloud", str(m["cloud"]), "--haze", str(s("haze", 0.0008)),
    ]


def clip(i):
    """A move's clip, named for everything that renders it, so a changed move or size renders again."""
    key = hashlib.sha256(" ".join(fly(MOVES[i], frames(i), 0)[1:]).encode()).hexdigest()[:12]
    return f"move-{i}-{key}.mkv"


def render(out):
    for i, m in enumerate(MOVES):
        path = out / clip(i)
        if path.exists():
            continue
        r, w = os.pipe()
        enc = subprocess.Popen(
            ["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}"]
            + ["-r", str(FPS), "-i", "-", "-pix_fmt", "yuv420p", "-c:v", "libx264", "-crf", "12", "-preset", "fast"]
            + [str(path) + ".part.mkv"],
            stdin=r,
        )
        os.close(r)
        gen = subprocess.run(fly(m, frames(i), w), pass_fds=(w,), stdout=sys.stderr)
        os.close(w)
        if enc.wait() or gen.returncode:
            raise RuntimeError(f"move {i}")
        os.rename(str(path) + ".part.mkv", path)


def contact(out):
    """Three frames a move, first, middle and last, one row per move."""
    rows = []
    for i in range(len(MOVES)):
        n = frames(i)
        picks = "+".join(f"eq(n\\,{k})" for k in (0, n // 2, n - 1))
        row = out / f"row-{i}.png"
        subprocess.run(
            ["ffmpeg", "-loglevel", "error", "-y", "-i", str(out / clip(i))]
            + ["-vf", f"select={picks},scale=640:-1,tile=3x1", "-frames:v", "1", str(row)],
            check=True,
        )
        rows.append(str(row))
    subprocess.run(["magick", *rows, "-append", str(out / "contact.jpg")], check=True)


def film(out, name, rate):
    track = out / "music.flac"
    if not track.exists():
        subprocess.run([sys.executable, "video/music.py", str(track)], check=True)
    graph, last = [], "[0:v]"
    for i in range(1, len(MOVES)):
        graph.append(f"{last}[{i}:v]xfade=transition=fade:duration={FADE}:offset={CUTS[i] - FADE / 2}[x{i}]")
        last = f"[x{i}]"
    graph.append(
        f"{last}trim=0:{LENGTH},fade=t=in:d={FADE_IN},fade=t=out:st={LENGTH - FADE_OUT}:d={FADE_OUT},format=yuv420p[v]"
    )
    inputs = [a for i in range(len(MOVES)) for a in ("-i", str(out / clip(i)))]
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", *inputs, "-i", str(track), "-filter_complex", ";".join(graph)]
        + ["-map", "[v]", "-map", f"{len(MOVES)}:a", "-c:v", "libx264", "-preset", "slow", "-crf", "20"]
        + ["-maxrate", rate, "-bufsize", "8M", "-c:a", "aac", "-b:a", "160k", "-shortest"]
        + ["-movflags", "+faststart", str(out / name)],
        check=True,
    )


if __name__ == "__main__":
    out = Path(sys.argv[1])
    out.mkdir(exist_ok=True, parents=True)
    render(out)
    if DRAFT:
        contact(out)
        film(out, "draft.mp4", "2M")
    else:
        film(out, "explainer-part2.mp4", RATE)
