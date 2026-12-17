"""Run from the repository root: python3 video/join.py <out.mp4>. See video/README.md."""

import subprocess
import sys

HALVES = ["docs/explainer-part1.mp4", "docs/explainer-part2.mp4"]
W, H, FPS = 3840, 2160, 30
# The first half's last word ends 0.8 s before its last frame; its picture fades to black over that silence, and the
# second half fades in from black.
FADE_OUT = 0.8


def video_length(path):
    probe = subprocess.run(
        ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=duration", "-of", "csv=p=0", path],
        check=True,
        capture_output=True,
        text=True,
    )
    return float(probe.stdout)


def graph():
    black = video_length(HALVES[0]) - 1 / FPS
    return ";".join(
        [
            f"[0:v]scale={W}:{H}:flags=lanczos,fps={FPS},setsar=1,fade=t=out:st={black - FADE_OUT}:d={FADE_OUT}[v0]",
            "[0:a]aformat=channel_layouts=stereo[a0]",
            "[v0][a0][1:v][1:a]concat=n=2:v=1:a=1[v][a]",
        ]
    )


def command(out, *extra):
    return (
        ["ffmpeg", "-loglevel", "error", "-y", "-i", HALVES[0], "-i", HALVES[1]]
        + ["-filter_complex", graph(), "-map", "[v]", "-map", "[a]", *extra]
        + ["-c:v", "libx264", "-preset", "slow", "-crf", "18", "-maxrate", "8M", "-bufsize", "16M"]
        + ["-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", out]
    )


if __name__ == "__main__":
    subprocess.run(command(sys.argv[1]), check=True)
