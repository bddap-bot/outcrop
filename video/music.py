"""Synthesize the second half's music: python3 video/music.py out.flac"""

import subprocess
import sys

RATE = 48000
CHORD = 10.0
CHORDS = [
    "D2 A2 F#3 E4", "B2 F#3 D4 A4", "G2 D3 B3 F#4", "A2 E3 B3 E4",
    "D2 A2 F#3 E4", "B2 F#3 D4 A4", "G2 D3 B3 F#4", "A2 E3 C#4 E4",
    "G2 D3 B3 A4", "D3 A3 F#4 E5", "B2 F#3 D4 A4", "G2 D3 B3 F#4",
    "E3 B3 D4 G4", "A2 E3 B3 E4", "G2 D3 B3 F#4", "D2 A2 F#3 E4",
]
MELODY = [
    (21, "F#5"), (24, "E5"), (27, "A4"), (41, "D5"), (44, "B4"), (47, "A4"),
    (81, "A5"), (84, "F#5"), (87, "E5"), (101, "D5"), (104, "E5"), (107, "B4"),
    (121, "F#5"), (124, "E5"), (127, "D5"), (141, "A4"), (145, "D5"),
]
TAIL = 12.0


def hz(name):
    semitone = "C D EF G A B".index(name[0]) + name.count("#") + 12 * int(name[-1]) - 57
    return 440 * 2 ** (semitone / 12)


def voice(i, f, start, length, gain, attack, pan):
    ms = round(start * 1000)
    left, right = gain * (1 - pan), gain * pan
    return (
        f"sine=f={f:.4f}:d={length}:r={RATE},"
        f"afade=t=in:d={attack}:curve=qsin,afade=t=out:st={length - attack}:d={attack}:curve=qsin,"
        f"pan=stereo|c0={left:.4f}*c0|c1={right:.4f}*c0,adelay={ms}|{ms}[v{i}]"
    )


def graph():
    parts = []
    for c, chord in enumerate(CHORDS):
        last = c == len(CHORDS) - 1
        length = CHORD + 5 + (TAIL if last else 0)
        for k, note in enumerate(chord.split()):
            f = hz(note)
            g = 0.16 if k == 0 else 0.11
            pan = 0.3 + 0.4 * k / 3
            for detune, share in ((1.0, 1.0), (1.004, 0.7), (2.0, 0.12)):
                parts.append((f * detune, c * CHORD, length, g * share, 4.5, pan))
    for t, note in MELODY:
        parts.append((hz(note), t, 6, 0.06, 2.5, 0.6))
        parts.append((hz(note) * 1.002, t + 0.35, 6, 0.03, 2.5, 0.4))
    chains = [voice(i, *p) for i, p in enumerate(parts)]
    mix = "".join(f"[v{i}]" for i in range(len(parts)))
    total = len(CHORDS) * CHORD + 5 + TAIL
    return ";".join(chains) + (
        f";{mix}amix=inputs={len(parts)}:normalize=0:duration=longest,"
        "lowpass=f=2400,aecho=0.8:0.6:120|310|570:0.35|0.25|0.15,"
        f"atrim=0:{total},afade=t=out:st={total - 8}:d=8,"
        f"loudnorm=I=-20:TP=-3:LRA=11,aresample={RATE}[out]"
    )


if __name__ == "__main__":
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", "-filter_complex", graph(), "-map", "[out]",
         "-sample_fmt", "s16", sys.argv[1]],
        check=True,
    )
