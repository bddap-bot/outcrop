"""Averages a still's batches, denoises the mean with its albedo and normal, and writes it as Radiance HDR.

python3 stills/finish.py <out.hdr> <batch.exr>...
"""

import os
import subprocess
import sys
import tempfile

import struct

import numpy as np

PASSES = {
    "color": ["ViewLayer.Combined.R", "ViewLayer.Combined.G", "ViewLayer.Combined.B"],
    "alb": ["ViewLayer.Denoising Albedo.R", "ViewLayer.Denoising Albedo.G", "ViewLayer.Denoising Albedo.B"],
    "nrm": ["ViewLayer.Denoising Normal.X", "ViewLayer.Denoising Normal.Y", "ViewLayer.Denoising Normal.Z"],
}


def read_exr(path):
    """The channels of an uncompressed scanline OpenEXR file, single- or multi-part, each as an array of rows."""
    data = open(path, "rb").read()
    magic, flags = struct.unpack_from("<iI", data, 0)
    assert magic == 20000630 and not flags & 0x200, "an uncompressed scanline OpenEXR file"
    multi = bool(flags & 0x1000)
    at = 8
    parts = []
    while True:
        attrs = {}
        while data[at] != 0:
            end = data.index(b"\0", at)
            name = data[at:end].decode()
            end2 = data.index(b"\0", end + 1)
            kind = data[end + 1 : end2].decode()
            (size,) = struct.unpack_from("<i", data, end2 + 1)
            value = data[end2 + 5 : end2 + 5 + size]
            attrs[name] = (kind, value)
            at = end2 + 5 + size
        at += 1
        parts.append(attrs)
        if not multi or data[at] == 0:
            break
    if multi:
        at += 1
    channels = {}
    shapes = []
    for attrs in parts:
        assert attrs["compression"][1][0] == 0, "uncompressed"
        x0, y0, x1, y1 = struct.unpack("<4i", attrs["dataWindow"][1])
        w, h = x1 - x0 + 1, y1 - y0 + 1
        raw = attrs["channels"][1]
        names, k = [], 0
        while raw[k] != 0:
            e = raw.index(b"\0", k)
            (pixel,) = struct.unpack_from("<i", raw, e + 1)
            names.append((raw[k:e].decode(), {0: "<u4", 1: "<f2", 2: "<f4"}[pixel]))
            k = e + 17
        shapes.append((w, h, y0, names))
    tables = []
    for w, h, _, _ in shapes:
        tables.append(struct.unpack_from(f"<{h}Q", data, at))
        at += 8 * h
    for part, ((w, h, y0, names), table) in enumerate(zip(shapes, tables)):
        out = {n: np.empty((h, w), np.float32) for n, _ in names}
        for off in table:
            o = off + (4 if multi else 0)
            y, size = struct.unpack_from("<ii", data, o)
            o += 8
            for n, t in names:
                row = np.frombuffer(data, t, w, o)
                out[n][y - y0] = row
                o += row.nbytes
        channels.update(out)
    return channels


def mean(paths):
    total = None
    for p in paths:
        c = read_exr(p)
        layers = {k: np.stack([c[n] for n in v], axis=-1).astype(np.float64) for k, v in PASSES.items()}
        total = layers if total is None else {k: total[k] + layers[k] for k in total}
    return {k: (v / len(paths)).astype(np.float32) for k, v in total.items()}


def write_pfm(path, a):
    h, w, _ = a.shape
    with open(path, "wb") as f:
        f.write(f"PF\n{w} {h}\n-1.0\n".encode())
        f.write(np.ascontiguousarray(a[::-1]).astype("<f4").tobytes())


def read_pfm(path):
    with open(path, "rb") as f:
        assert f.readline().strip() == b"PF"
        w, h = map(int, f.readline().split())
        scale = float(f.readline())
        data = np.frombuffer(f.read(), dtype="<f4" if scale < 0 else ">f4")
    return data.reshape(h, w, 3)[::-1]


def write_hdr(path, a):
    """Radiance RGBE, uncompressed scanlines."""
    h, w, _ = a.shape
    a = np.maximum(a, 0).astype(np.float64)
    top = a.max(axis=2)
    mant, exp = np.frexp(top)
    scale = np.where(top > 1e-32, mant * 256.0 / np.maximum(top, 1e-32), 0)
    rgbe = np.zeros((h, w, 4), np.uint8)
    rgbe[..., :3] = np.clip(a * scale[..., None], 0, 255).astype(np.uint8)
    rgbe[..., 3] = np.where(top > 1e-32, exp + 128, 0).astype(np.uint8)
    with open(path, "wb") as f:
        f.write(f"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {h} +X {w}\n".encode())
        f.write(rgbe.tobytes())


def main():
    out, paths = sys.argv[1], sys.argv[2:]
    layers = mean(paths)
    with tempfile.TemporaryDirectory() as tmp:
        for k, v in layers.items():
            write_pfm(os.path.join(tmp, f"{k}.pfm"), v)
        f = lambda k: os.path.join(tmp, f"{k}.pfm")  # noqa: E731
        subprocess.run(["oidnDenoise", "--hdr", f("color"), "--alb", f("alb"), "--nrm", f("nrm"), "-q", "high", "-o", f("out")], check=True)
        write_hdr(out, read_pfm(f("out")))
    print(f"{out}: {len(paths)} batches")


main()
