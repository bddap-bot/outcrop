"""Run from the repository root: python3 video/join.py <out.mp4> [first half] [second half]. See video/README.md."""

import subprocess
import sys

from cut import CODA, GROW, TAIL
from part2 import FADE_IN

HALVES = ["docs/explainer-part1.mp4", "docs/explainer-part2.mp4"]
FPS = 30
# The first half's closing picture dissolves into the second half once it has grown to fill the frame.
DISSOLVE = CODA - GROW
# The music comes in under the first half's last sentence, this far before its last word ends, and swells over the coda.
UNDER = 4.0
MUSIC_LEAD = UNDER + TAIL + CODA
# The second half's first seconds play under the first half's closing picture, its fade from black among them.
HIDDEN = MUSIC_LEAD - DISSOLVE
assert HIDDEN >= FADE_IN


def video_length(path):
    probe = subprocess.run(
        ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=duration", "-of", "csv=p=0", path],
        check=True,
        capture_output=True,
        text=True,
    )
    return float(probe.stdout)


def graph(halves):
    first = video_length(halves[0])
    ms = round((first - MUSIC_LEAD) * 1000)
    return ";".join(
        [
            f"[0:v]fps={FPS},settb=AVTB[v0]",
            f"[1:v]trim=start={HIDDEN},setpts=PTS-STARTPTS,fps={FPS},settb=AVTB[v1]",
            f"[v0][v1]xfade=transition=fade:duration={DISSOLVE}:offset={first - DISSOLVE},format=yuv420p[v]",
            "[0:a]aformat=sample_rates=48000:channel_layouts=stereo[a0]",
            f"[1:a]aformat=sample_rates=48000:channel_layouts=stereo,afade=t=in:d={MUSIC_LEAD}:curve=qsin,adelay={ms}:all=1[a1]",
            "[a0][a1]amix=inputs=2:normalize=0:duration=longest[a]",
        ]
    )


def command(out, *extra, halves=HALVES):
    return (
        ["ffmpeg", "-loglevel", "error", "-y", "-i", halves[0], "-i", halves[1]]
        + ["-filter_complex", graph(halves), "-map", "[v]", "-map", "[a]", *extra]
        + ["-c:v", "libx264", "-preset", "slow", "-crf", "18", "-maxrate", "8M", "-bufsize", "16M"]
        + ["-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", out]
    )


if __name__ == "__main__":
    subprocess.run(command(sys.argv[1], halves=sys.argv[2:] or HALVES), check=True)
