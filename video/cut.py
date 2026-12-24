"""Run from the repository root: python3 video/cut.py [narrator files] <out>. See video/README.md."""

import hashlib
import json
import math
import multiprocessing
import os
import re
import subprocess
import sys
import wave
from functools import cache, lru_cache
from pathlib import Path

W, H, FPS = 3840, 2160, 30
PAGE = 1280
S = W / PAGE
# Shot lengths stay on the 1/24 s grid the narration was first cut to, so the film's frame rate moves nothing in time.
GRID = 24
LEAD, TAIL, BREATH = 0.25, 0.6, 0.3
# The pause before a sentence that holds the last picture, and before one that brings a new picture, which dissolves in
# over that pause.
HOLD, TURN = 0.5, 0.9
# The last shot runs on after its last word, its picture growing to fill the frame, for the second half to open out of.
CODA, GROW = 5.0, 1.5
DRAFT = bool(os.environ.get("DRAFT"))
# Shots cut at once.
JOBS = int(os.environ.get("JOBS", 4))
VOICE = "kokoro", "bm_george"
# How the narrator says what the script writes: words it gets wrong, symbols and numbers, the way a person reads them aloud.
SAY = {
    "butte": "bute",
    "cuesta": "kwesta",
    "fBm": "F B M",
    "SplitMix64": "split mix sixty-four",
    "arêtes": "arettes",
    "tafoni": "tafohni",
    "Voronoi": "vorronoy",
    "Lipschitz": "lipshitz",
    "Hermite": "air meet",
    "fwidth": "F width",
    "k-th": "kay-th",
    "k": "kay",
    "h": "aitch",
}
DIGITS = "oh one two three four five six seven eight nine".split()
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


def spoken(sentence):
    """A sentence as the narrator is given it: every SAY respelling, and each decimal read digit by digit after the
    point, 0.22 as "point two two" and 1.05 as "one point oh five"."""
    for word, said in SAY.items():
        sentence = re.sub(rf"(?<![\w-]){re.escape(word)}(?![\w-])", said, sentence, flags=re.I)
    return re.sub(
        r"\b(\d+)\.(\d+)\b",
        lambda m: " ".join(
            ([] if m[1] == "0" else [DIGITS[int(m[1])] if len(m[1]) == 1 else m[1]]) + ["point"] + [DIGITS[int(d)] for d in m[2]]
        ),
        sentence,
    )


# A build-up step: the rock after `stage`'s first `terms` terms, from the shot's camera; `extra` goes to the viewer.
def step(stage, terms, *extra):
    return ("render", stage, terms, tuple(str(e) for e in extra))


def cut(name, *args, stage, px, at=None, terms=None, beds=False):
    return ("slice", name, args, stage, px, at, terms, beds)


def diagram(name):
    return ("diagram", name)


# Another formation from its own default camera, moved by `view`; `extra` goes to the viewer.
def other(kind, seed, stage, terms, view=(), extra=()):
    return ("other", kind, seed, stage, terms, tuple(view), tuple(extra))


# A formation from its own default camera, moved by `view`, meshed at `voxel` and drawn as triangles, as normals and
# shaded, side by side.
def passes(kind, seed, voxel, view=()):
    return ("passes", kind, seed, voxel, tuple(view))


# Lines of this repository's source: each anchor is text on exactly one line of `path`, taken with the rest of its
# statement or block.
def code(path, *anchors):
    return (path, anchors)


# `math` is text, or a function giving it when the film is cut.
def panel(picture, label, math, source, *more):
    return dict(picture=picture, label=label, math=math, code=(source, *more))


ALL = 99
FINISHED = step(4, ALL)
ARCH, JOINTED, SHAPE = "src/kinds/arch.rs", "src/kinds/jointed.rs", "src/shape.rs"
RECESS = code(JOINTED, "let recess = self.strata.blended(w, self.strata.coord(p), |_| 0.12,")
WARPED = code(JOINTED, "let warped = if stage.has(Stage::Mass, 2)")
CRACK = code(JOINTED, "let floor = self.solid(w, p - normal * at, stage, ask) + depth;", "(open.max((wall.gap - at.abs())")
REACH = code("src/mesh.rs", "let reach = steepest * 0.5 * BLOCK as f32", "lo < reach")
CELLS = code("src/kinds/tor.rs", "let shut = if split { r.range(0.03, 0.09) } else { 0.0 };")
BOUNDS = Path("docs/bounds.tsv")


def bounds():
    """Each family's bound, whether it is proven or measured, and the steepest gradient measured near its surface, from
    the generator's own table: kind, bound, mark, steepest, tab-separated."""
    if not BOUNDS.exists():
        return f"no {BOUNDS} yet: every bound unmeasured"
    said = []
    for line in BOUNDS.read_text().splitlines():
        fields = line.strip().split("\t")
        if not line.strip() or line.startswith("#") or fields[0] == "kind":
            continue
        if len(fields) != 4:
            raise ValueError(f"{BOUNDS}: {line!r} is not kind, bound, mark, steepest")
        kind, bound, mark, steepest = fields
        assert float(steepest) <= float(bound), f"{BOUNDS}: {kind} is steeper than its bound"
        said.append(f"{kind}: {float(steepest):.2f} ≤ {bound}, {mark}")
    return "\n".join(said)

# The block test is drawn on the plane of the mesher's grid level with the arch's opening, through both legs, under a
# slice of the field `SUB` pixels to the cell.
SECTION = dict(kind="arch", seed=9, cell=0.06, height=2.5)
SUB = 16
SAMPLES = re.compile(r"bound (\S+) per metre: (\d+) field samples skipping blocks, (\d+) sampling every node; (.+)")


def counts():
    """The bound, the viewer's count of the section's formation's field samples skipping blocks and at every node, and
    whether the two meshes are the same, or None before the cut has counted them."""
    path = Path(OUT) / "renders" / "samples.txt"
    if not path.exists():
        return None
    m = SAMPLES.search(path.read_text())
    return float(m[1]), int(m[2]), int(m[3]), m[4].strip()


def counted():
    c = counts()
    if c is None:
        return "not counted yet"
    _, skipping, every, same = c
    return f"arch, seed {SECTION['seed']}, {round(SECTION['cell'] * 100)} cm cell, field evaluations:\n{every:,} at every node\n{skipping:,} skipping blocks\n{every / skipping:.1f}× fewer; {same}"


# Per shot, one panel per sentence, or None to hold the last: a picture, its name, the math it adds and the code that
# adds it.
SHOTS = [
    dict(
        panels=[
            panel(diagram("hole"), "the arch, finished", "f(p) > 0 in the opening", code("src/lib.rs", "let rock = body.carve(w, self.unstretched(p), stage)")),
            None,
        ]
    ),
    dict(
        panels=[
            panel(diagram("distance"), "a disc's signed distance", "f(p) = k₀(k₀ − 1)/k₁ = |p| − r\n|∇f| ≤ 1", code(SHAPE, "let (k0, k1) = ((q / radii).length()", "k0 * (k0 - 1.0) / k1")),
            panel(diagram("union"), "union and difference", "min(a, b),  max(a, −b)", code(SHAPE, "return a.min(b);")),
            panel(
                diagram("blend"),
                "smooth union",
                "h = clamp(½ + (b − a)/2k, 0, 1)\nsmin = b + (a − b)h − k h(1 − h)\nsmin(a, a) = a − k/4",
                code(SHAPE, "pub fn smin(a: f32, b: f32, k: f32) -> f32 {"),
            ),
            panel(diagram("difference"), "smooth difference", "smax(a, b) = −smin(−a, −b)", code(SHAPE, "pub fn smax(a: f32, b: f32, k: f32) -> f32 {")),
        ]
    ),
    dict(
        panels=[
            panel(diagram("seeds"), "eight seeds", "form, palette, σ:\none stream each\nper kind", code(SHAPE, "pub fn control(kind: crate::Kind, seed: u64, c: Control) -> Rng {", "let salt = (kind as u64) << 8 | c as u64;", "Rng(seed.wrapping_mul(0xd1b5_4a32_d192_ed03) ^ salt.wrapping_mul(0x8cb9_2ba7_2f3d_8dd7))"), code("src/lib.rs", "shape::control(kind, seed, shape::Control::Proportion).range(0.72, 1.3)")),
            panel(diagram("seeds"), "one stream per seed", "SplitMix64", code("src/lib.rs", "let mut r = Rng(seed.wrapping_mul(0x2545_f491_4f6c_dd1d)"), code(SHAPE, "self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);", "z ^ (z >> 31)")),
            panel(diagram("seeds"), "height scaled by σ", "f(p) = min(σ, 1) f_kind(x, y/σ, z)", code("src/lib.rs", "let unstretched = |p: Vec3|", "let rock = body.carve(w, self.unstretched(p), stage)")),
            None,
        ]
    ),
    dict(
        kind="arch",
        seed=9,
        panels=[
            panel(
                cut("arch-beds", "v", "long", 8, -0.5, 9, stage=1, px=0.02, beds=True),
                "bed coordinate: soft beds dark",
                "b(p) = p·n̂ + A sin(ω p·d̂) + 0.12 N(0.35p)",
                code(SHAPE, "pub fn coord(&self, p: Vec3) -> f32 {"),
            ),
            None,
            panel(
                cut("arch-beds", "v", "long", 8, -0.5, 9, stage=1, px=0.02, beds=True),
                "hardness in runs",
                "P(switch) = 0.55 per bed\nhard ~ U(0.65, 1),  soft ~ U(0, 0.4)",
                code(SHAPE, "if r.f() < 0.55 {", "let hardness = if hard_run { r.range(0.65, 1.0) } else { r.range(0.0, 0.4) };"),
            ),
            panel(
                cut("arch-worn", "v", "long", 8, -0.5, 9, stage=2, px=0.02, beds=True),
                "soft beds recessed",
                "f ← f + ρ · soft(b)^1.5,  ρ = 0.2 m  (by eye)",
                code(ARCH, "let soft = self.strata.smooth_softness", "d += 0.2 * soft.powf(1.5);"),
                code(SHAPE, "let edge = (v + value(i - 1)) * 0.5;", "edge + (v - edge) * smoothstep(0.0, width, below)"),
            ),
            None,
        ],
    ),
    dict(
        kind="arch",
        seed=9,
        panels=[
            panel(step(1, 0), "a rounded box", "q = |p| − h + r\nrbox = |max(q, 0)| + min(max qᵢ, 0) − r", code(SHAPE, "pub fn rounded_box(p: Vec3, half: Vec3, r: f32) -> f32 {")),
            panel(
                step(1, 1),
                "+ lobes, smooth union k = 1.1",
                "τ = 1 + 0.35 S(−h_y, h_y, y)\nf = smin₁.₁(f, rbox(q_x, q_y, τq_z)/τ)",
                code(ARCH, "let taper = 1.0 + 0.35 * smoothstep(-l.half.y, l.half.y, local.y);", "l.half.min_element() * 0.85) / taper, 1.1);"),
            ),
            panel(
                step(1, 2),
                "+ domain warp",
                "p′ = Rᵀp + 0.9 · fbm₂(0.22p)",
                code(ARCH, "const WARP: f32 = 0.9;", "warp(p, 0.22, self.nseed) * WARP", "let pw = self.rot.transpose() * p + warped;"),
                code(SHAPE, "pub fn warp(p: Vec3, freq: f32, seed: u32) -> Vec3 {"),
            ),
            panel(
                step(1, ALL),
                "− the opening, smooth max k = 0.45",
                "k = ‖((x − c_x)/r_x, (y − c_y)/r_y)‖\nf = smax₀.₄₅(f, (1 − k) min(r_x, r_y))",
                code(ARCH, "let k = Vec2::new(rel.x / o.radii.x", "d = smax(d, (1.0 - k) * o.radii.min_element(), 0.45);"),
            ),
            panel(step(2, ALL), "+ soft beds", "f += 0.2 soft^1.5", code(ARCH, "d += 0.2 * soft.powf(1.5);")),
            panel(
                step(3, 1),
                "+ tafoni",
                "f += 0.3c · soft · S(−0.05, 0.3, N(0.35p))\n       · S(0.55, 0.15, W(1.5x, 2.3y, 1.5z))",
                code(ARCH, "if stage.has(Stage::Structure, 0) {", "perlin(p * 0.35, self.nseed ^ 61)", "worley(p * Vec3::new(1.5, 2.3, 1.5)", "d += 0.3 * self.cavities * soft * patch * smoothstep(0.55, 0.15, cells);"),
            ),
            panel(step(3, ALL), "+ scoops", "f += 0.28 S(0.5, 0.1, W(0.42p)) S(0.1, 0.4, N(0.2p))", code(ARCH, "if stage.has(Stage::Structure, 1) {", "d += 0.28 * smoothstep(0.5, 0.1, scoop) * smoothstep(0.1, 0.4, perlin(p * 0.2")),
            panel(FINISHED, "+ grain and colour", "f += 0.02 fbm₂(3p)", code(ARCH, "d += 0.02 * grain(p, self.nseed);"), code(SHAPE, "pub fn grain(p: Vec3, seed: u32) -> f32 {")),
        ],
    ),
    dict(
        kind="butte",
        seed=15,
        panels=[
            panel(step(1, 0), "the plan's rectangle, cut at the cap", "f = max(h, b − top)", code(JOINTED, "d = d.min(if stage.has(Stage::Mass, 0) { self.profile(w, h, b, p.top) }")),
            panel(
                cut("butte-profile", "v", "long", 12, -0.5, 11, stage=1, terms=1, px=0.03),
                "h, the distance out from the plan",
                "h = rect(Rᵀ(q − c), half, r)",
                code(SHAPE, "pub fn rect(p: Vec2, half: Vec2, r: f32) -> f32 {"),
                code(JOINTED, "let h = rect(p.turn.transpose() * (q - p.at), p.half, p.round)"),
            ),
            panel(
                cut("butte-profile", "v", "long", 12, -0.5, 11, stage=1, terms=1, px=0.03),
                "the profile, bed by bed",
                "soft: 26–36°\nhard: a lip at 70–82°, then 40–50°\nsoft over hard: a bench of 0.4–1.5 m",
                code(JOINTED, "let bench = r.range(0.4, 1.5);", "let lip = (at.y - bottom).min(r.range(0.25, 0.6));", "r.range(70.0f32, 82.0)", "if soft { r.range(26.0, 36.0) } else { r.range(40.0, 50.0) }"),
            ),
            panel(
                cut("butte-profile", "v", "long", 12, -0.5, 11, stage=1, terms=1, px=0.03),
                "its signed distance in the (h, b) plane",
                "f = ± minᵢ ‖(h, b) − segᵢ‖\nnegative where b ≤ top and h ≤ out(b)",
                code(JOINTED, "let segment = |a: Vec2, c: Vec2| {", "if b <= top && h <= self.out_at(w, b) {"),
            ),
            panel(step(1, 1), "swept around the plan", "f(p) = profile(h(x, z), b(p))", code(JOINTED, "self.outline.field(w, xz(pw), p.dot(self.strata.normal), stage)")),
            panel(step(1, 2), "+ clefts", "h = max(rect_pillar, −minₛ rect_slot)", code(JOINTED, "cleft = cleft.max(-rect(s.turn.transpose() * (q - s.at), s.half, 0.1));")),
            panel(step(1, ALL), "+ domain warp", "p′ = p + 2a · fbm₂(νp)", WARPED),
            panel(step(2, ALL), "+ soft beds", "f += 0.4 soft^1.5, eased over 0.12 m", RECESS),
        ],
    ),
    dict(
        kind="butte",
        seed=15,
        view=["--zoom", "0.55"],
        panels=[
            panel(
                step(2, ALL),
                "two joint sets",
                "s_j(p) = p·n̂_j / λ_j + 0.35 N(0.22p) + h_j(i)",
                code(JOINTED, "let offset = JOINT_WANDER", "p.dot(self.joints[j].normal) / self.joints[j].spacing + offset", "let u = self.even(p, j) + self.stagger(layer, j);"),
            ),
            panel(
                step(2, ALL),
                "a block per bed and joint cell",
                "block = (i, ⌊s₀⌋, ⌊s₁⌋)",
                code(JOINTED, "unit(hash(layer as i32, set as i32, 7, self.nseed))", "let own = [s0.floor() as i32, s1.floor() as i32];"),
            ),
            panel(
                step(3, 1),
                "+ a face per block, in its own cell",
                "inset = 0.12 + (δ − 0.12) u",
                code(JOINTED, "let inset = CUT_LEAST", "let beyond = (p - face.at).dot(face.normal) + inset;", "const CUT_LEAST: f32 = 0.12;"),
            ),
            panel(
                step(3, 1),
                "the union over the neighbours",
                "removed = min_c max(outside_c, −[(p − t_c)·ĝ_c + inset_c])\nf ← max(f, −removed)",
                code(JOINTED, "removed = removed.min(outside.max((-beyond).min(chip)));", "d = d.max(-removed);"),
            ),
            panel(
                step(3, ALL),
                "+ cracks where joints meet the surface steeply",
                "open = min(gap − |a|, f_solid(p − n̂a) + 0.6 S(0.3, 1.2, y) γ)\nf ← max(f, open)",
                code(JOINTED, "let depth = CRACK_DEPTH * wall.deep"),
                CRACK,
            ),
            panel(
                FINISHED,
                "+ flutes and grain",
                "f += α ridged(1.1x, 0.12y, 1.1z) S(0.3, 1.5, y) υ\n     + 0.015 (0.6 + 0.8 soft) fbm(3p)",
                code(JOINTED, "let flute = ridged(Vec3::new(p.x * 1.1, p.y * 0.12, p.z * 1.1)", "d += self.flute_amp * flute * smoothstep(0.3, 1.5, p.y)", "d += GRAIN * (0.6 + 0.8 * soft)"),
            ),
        ],
    ),
    dict(
        kind="tor",
        seed=42,
        view=["--zoom", "0.75"],
        panels=[
            panel(
                step(1, ALL),
                "slabs of rounded blocks, joints shut",
                "f_i = 0.8 min(τ, 1) rbox(q_x, q_y/τ, q_z)\nτ = 1 − t · clamp(q_x, ±h_x)",
                code("src/kinds/tor.rs", "let thin = 1.0 - self.taper", "let q = Vec3::new(q.x, q.y / thin, q.z);", "let whole = rounded_box(q, half, self.radius);", "d * 0.8 * thin.min(1.0)"),
            ),
            None,
            panel(step(2, ALL), "+ joints open, 3 to 9 cm", "h_x ← h_x − shut", code("src/kinds/tor.rs", "let half = self.half + Vec3::X * if stage < Stage::Strata")),
            panel(
                step(3, 1),
                "+ short fractures",
                "gap = (0.03 + 0.35 max(0, 0.2 + f_block)) S(0, 0.5, −patch)\nf = max(f, −max(|q_a − c| − gap, patch)/1.5)",
                code("src/kinds/tor.rs", "let gap = (0.03 + 0.35 * (0.2 + whole).max(0.0)) * smoothstep(0.0, 0.5, -patch);", "d = d.max(-((q[f.axis] - f.at).abs() - gap).max(patch) / 1.5);"),
            ),
            panel(step(3, ALL), "+ chipped corners", "f = smax(f, n·q − c)", code("src/kinds/tor.rs", "d = smax(d, c.normal.dot(q) - c.offset, ARRIS);")),
            panel(
                step(4, ALL),
                "+ grain, colour and its swell",
                "f += grain + 0.06 S(0.35, 0.7, N(1.7p))",
                code("src/kinds/tor.rs", "d += GRAIN * grain(p, self.nseed);", "d += 0.06 * smoothstep(0.35, 0.7, perlin(p * 1.7"),
            ),
            panel(
                step(4, ALL),
                "air one node wide is filled",
                "an air node with rock on both sides along an axis takes their mean",
                code("src/mesh.rs", "let thin = |j: usize, axis: usize| !side(field[j - strides[axis]])", "Some((i, (field[i - strides[axis]] + field[i + strides[axis]]) * 0.5))"),
            ),
            panel(step(4, ALL, "--voxel", "0.12"), "meshed at a 12 cm cell", "joints open 3–9 cm", CELLS),
            panel(step(4, ALL, "--voxel", "0.06"), "at 6 cm", "joints open 3–9 cm", CELLS),
            panel(step(4, ALL, "--voxel", "0.03"), "at 3 cm", "joints open 3–9 cm", CELLS),
        ],
    ),
    dict(
        kind="cuesta",
        seed=9,
        view=["--az", "210"],
        panels=[
            panel(step(1, 0), "a box, its beds tipped", "f = rbox(Rᵀ(p_w − c))\ndip 0.35–0.6 rad plain, 0.2–0.32 broad, 0.85–1.05 tall", code(JOINTED, "let block = rounded_box(r.rot.transpose() * (pw - r.center), r.half, 0.0);", "r.range(2.0, 2.8)), r.range(0.35, 0.6)),", "r.range(3.0, 3.8)), r.range(0.2, 0.32)),", "r.range(1.3, 1.8)), r.range(0.85, 1.05)),")),
            panel(step(1, 1), "cut along the middle of a bed", "f = max(rbox, (b(p) − b*) / |∇b|_max)", code(JOINTED, "block.max((self.strata.coord(p) - r.dip_cut) / self.strata.coord_slope(p))")),
            None,
            panel(step(1, ALL), "+ domain warp", "p′ = p + 2a · fbm₂(νp)", WARPED),
            panel(step(2, ALL), "+ soft beds", "f += 0.35 soft^1.5", RECESS),
            panel(
                step(3, 1),
                "+ a face per block, on spread joints",
                "x_k = k + u (hash(k) − ½),  u = 0.4",
                code(JOINTED, "k as f32 + self.uneven * (unit(hash(layer as i32, k, j as i32, self.nseed ^ 0x5e7)) - 0.5)", "uneven: if kind == Kind::Cuesta { 0.4 } else { 0.0 },"),
            ),
            panel(step(3, 1), "chamfered edges", "chip = ½ (|e| − β − c),  c = 0.1 + 0.3u", code(JOINTED, "let chip = if self.broken && roll(0xc2) < 0.7", "0.5 * (from.abs() - beyond - (0.1 + 0.3 * roll(0xc3)))")),
            panel(step(3, ALL), "+ cracks and short fractures", "f ← max(f, open)", CRACK),
            panel(FINISHED, "+ grain and talus; no flutes", "α = 0", code(JOINTED, "d += GRAIN * (0.6 + 0.8 * soft)")),
        ],
    ),
    dict(
        kind="hoodoos",
        seed=77,
        panels=[
            panel(
                step(1, ALL),
                "a fin: a stadium in plan",
                "f = smax₀.₆(rect(a, (L, W), W), y − H(1 − 0.15e²))",
                code("src/kinds/hoodoos.rs", "fn slab(at: Vec2, half: Vec2, wear: f32, above: f32, k: f32) -> f32 {", "height * (1.0 - 0.15 * end * end)", "slab(at, Vec2::new(self.half_length, self.half_width * width), 0.0, y - profile(self.height, self.half_length, at.x), 0.6)"),
            ),
            panel(step(2, ALL), "+ drawn in at the soft beds", "W ← W (1 − ν soft(y)),  ν ~ U(0.38, 0.5)", code("src/kinds/hoodoos.rs", "let width = 1.0 - self.neck * soft;")),
            panel(
                step(3, 1),
                "spires: rounded rectangles, narrowing upward",
                "w(y) = 1 − 0.2t capped,  1 − 0.7t² before caps\nt = y / H_s",
                code("src/kinds/hoodoos.rs", "let (taper, cap, worn) = match top {", "let side = rect(rel, half, 0.8 * half.min_element());"),
            ),
            None,
            panel(
                step(3, 2),
                "+ necks at every soft bed",
                "w ← w (1 − ν soft(y)(1 − 0.5 cap)) (1 + (b − 1) cap)",
                code("src/kinds/hoodoos.rs", "let neck = self.neck * s.pinch * soft * (1.0 - 0.5 * cap)", "let mut width = taper * (1.0 - neck - fret).max(0.3) * (1.0 + (s.brim - 1.0) * cap);"),
            ),
            panel(
                step(3, 3),
                "+ rills",
                "ridged(1.1x, 0.05y, 1.1z)\nside += 0.6 w_min · rills · (1 − cap)",
                code("src/kinds/hoodoos.rs", "ridged(Vec3::new(p.x * 1.1, p.y * 0.05, p.z * 1.1)", "smax(side + 0.6 * half.min_element() * rills"),
            ),
            panel(
                step(3, 4),
                "+ the wall and its slots",
                "f = smax₀.₁₅(smin₀.₅(smin₀.₄(spires), wall), −opening)",
                code("src/kinds/hoodoos.rs", "let recessed = (1.0 - 1.4 * self.neck * soft)", "smax(smin(spires, fin.wall(w, at, p.y, recessed, rills), 0.5)"),
            ),
            panel(
                step(3, ALL),
                "+ caps",
                "cap = S(H_s − 1, H_s − 0.6, y),  top smax₀.₃₅\nworn: w = max(1 − 0.7t², 1 − 0.3t) max(0.3, 1 − (1 + 0.4o)ν soft − 0.15oπ)\no = S(0.25H_s, 0.45H_s, y)",
                code("src/kinds/hoodoos.rs", "smoothstep(s.height - 1.0, s.height - 0.6, y)", "let fret = if worn > 0.0", "let (top, k) = match top {"),
            ),
            panel(step(4, ALL), "finished, coloured", "f ← 0.35 f  (found by trial, for the mesher)", code("src/kinds/hoodoos.rs", "const SLOPE: f32 = 0.35;", "d * SLOPE")),
        ],
    ),
    dict(
        kind="karst",
        seed=89,
        panels=[
            panel(
                FINISHED,
                "a height field",
                "f = (y − h(x, z)) / (1 + s_max)",
                code("src/kinds/karst.rs", "let mut d = (p.y - h) * self.scale(stage);", "let steepest = |slope: &dyn Fn(&Peak) -> f32|"),
            ),
            None,
            panel(step(1, ALL), "low domes", "dome = 0.65 H S(r, 0, ‖(α, side)‖)", code("src/kinds/karst.rs", "dome = dome.max(p.height * 0.65 * smoothstep(DOME_REACH, 0.0,")),
            panel(
                step(2, ALL),
                "+ level grooves",
                "f += 0.02 max(1 − S(0, 0.08, u), S(0.96, 1, u)) S(0.1, 0.5, y)",
                code("src/kinds/karst.rs", "let band = (p.y * 1.3 + 0.2 * perlin(", "d += 0.02 * groove * smoothstep(0.1, 0.5, p.y);"),
            ),
            panel(
                step(3, 1),
                "+ blades, crests 20 cm wide",
                "h = H max(0, 1 − α² − β)\nβ = max(0, |across| − 0.1)/(R − 0.1)",
                code("src/kinds/karst.rs", "const CREST: f32 = 0.1;", "let fall = if self.rounded", "h = h.max(p.height * (1.0 - along * along - fall).max(0.0));"),
            ),
            panel(
                step(3, ALL),
                "+ clefts on seven joints in ten",
                "h ← min(h, 0.25h + 7 max(0, d − 0.04))",
                code("src/kinds/karst.rs", "const CLEFT: f32 = 7.0;", "if unit(hash(k as i32, j as i32, 0, self.nseed ^ 0x0be4)) < 0.7 {", "h = h.min(0.25 * h + (cleft - 0.04).max(0.0) * CLEFT);"),
            ),
            None,
            panel(step(4, 1), "+ flutes, and colour", "h ← h (0.72 + 0.28 ridged(3.4q)/max)", code("src/kinds/karst.rs", "let flute = ridged(Vec3::new(q.x, 0.0, q.y) * 3.4", "h *= 0.72 + 0.28 * flute / RIDGED_MAX;")),
        ],
    ),
    dict(
        kind="dome",
        seed=27,
        panels=[
            panel(step(1, ALL), "an ellipsoid", "k₀ = ‖q/r‖,  k₁ = ‖q/r²‖\nf = k₀(k₀ − 1)/k₁", code(SHAPE, "let (k0, k1) = ((q / radii).length()", "k0 * (k0 - 1.0) / k1")),
            panel(
                step(2, ALL),
                "+ sixteen sheets, stripped",
                "s = p − ∇̂m · m\ne(s) = c + (F − c) S(0.8, 0, u) + 4N(0.09s) + 2N(0.25s)",
                code("src/kinds/dome.rs", "let s = p - g.normalize_or_zero() * m;", "let e = self.stripping(s);", "let stripped = self.crown", "+ (self.flank - self.crown) * smoothstep(0.8, 0.0, up)", "+ 4.0 * perlin(s * 0.09, self.nseed ^ 40)", "+ 2.0 * perlin(s * 0.25, self.nseed ^ 41);"),
            ),
            panel(
                cut("dome-sheets", "v", "long", 1.5, 0.5, 3.5, 0, 7, stage=2, px=0.005),
                "the flank: sheets stripped in arcs",
                "β_k = e + stray_k − k − ½",
                code("src/kinds/dome.rs", "let beyond = e + self.stray(s, k) - k as f32 - 0.5;"),
            ),
            panel(
                cut("dome-sheets", "v", "long", 1.5, 0.5, 3.5, 0, 7, stage=2, px=0.005),
                "each edge bevelled back 27°, for the mesher",
                "shell_k = max(m + kt, (0.6β/|∇β| + 0.5 max(m + kt, −t)) / √1.25)",
                code("src/kinds/dome.rs", "const EDGE: f32 = 0.6;", "const BEVEL: f32 = 0.5;", "let past = (EDGE * beyond / slope.clamp(0.5, STEEPEST)).clamp(-HOLD, HOLD);", "let shell = face.max("),
            ),
            None,
            panel(
                step(3, 1),
                "+ the crown's sheet, broken into slabs",
                "slab_a = max(d − T_a, (0.04 − j + 0.2 clamp(d, 0, T_a)) / √1.04)",
                code("src/kinds/dome.rs", "let cell = voronoi3(", "let wall = (0.04 - inside + LEAN * under.clamp(0.0, t)) / lean;", "(under - t).max(wall).min(beyond)"),
            ),
            panel(step(3, 2), "+ slabs that slid", "f = min(f, rbox(Rᵀ(p − c), h, 0.06))", code("src/kinds/dome.rs", "d = d.min(rounded_box(l.rot.transpose() * (p - l.center), l.half, 0.06));")),
            panel(step(3, ALL), "+ long joints", "f += 0.22 S(0.9, 0, |n̂·p − c + 0.4N|)", code("src/kinds/dome.rs", "d += 0.22 * smoothstep(0.9, 0.0, across);")),
            panel(
                step(4, ALL),
                "+ pits, grain and colour",
                "f ← 0.4 (f + 0.16 pits + 0.012 grain)\n0.4: found by trial, for the mesher",
                code("src/kinds/dome.rs", "const SLOPE: f32 = 0.4;", "let pits = smoothstep(0.55, 0.9, p.y / top)", "d += 0.16 * pits + 0.012 * grain(p, self.nseed);", "(d * SLOPE, lag)"),
            ),
        ],
    ),
    dict(
        kind="columns",
        seed=6,
        voxel=0.2,
        view=["--zoom", "0.8"],
        panels=[
            panel(FINISHED, "finished", "f = min(soil, solid / warp)", code("src/kinds/columns.rs", "soil.min(d / self.divisor(stage))")),
            panel(
                cut("columns-plan", "h", 4, 4, -1.33, 0.06, stage=3, px=0.01),
                "plan at 4 m: a Voronoi diagram",
                "q′ = ((x, z) + ℓ y + bend) / ω",
                code("src/kinds/columns.rs", "let warped = (xz(p) + self.lean * p.y + bend) / self.width;", "let cell = voronoi(warped, JITTER, self.nseed);", "const JITTER: f32 = 0.42;"),
            ),
            panel(step(1, ALL), "the flow as one block", "f = max(−behind, y − T − ent)", code("src/kinds/columns.rs", "let face = (-at.behind).max(p.y - at.flow - self.ent);")),
            panel(
                step(2, ALL),
                "+ a column on every cell, to one top",
                "f_col = max(0.04 + ι + ν − ẽ, y − T − crown)\nẽ = smin_r(eω, e₂ω)",
                code("src/kinds/columns.rs", "const GAP: f32 = 0.04;", "smin(c.cell.edge * self.width, c.cell.edge2 * self.width, r)", "d = d.min((GAP + c.set - self.worn(p, &c))"),
            ),
            panel(
                step(3, 1),
                "+ tilted cross joints",
                "y′ = y + tilt · off,  ν = max(0, 0.09 − 0.6 d_joint)",
                code("src/kinds/columns.rs", "let y = p.y + self.tilt(cell.id).dot(off);", "let notch = NOTCH - NOTCH_SLOPE * inside.abs();", "const NOTCH: f32 = 0.09;", "const NOTCH_SLOPE: f32 = 0.6;"),
            ),
            panel(
                step(3, 2),
                "+ lost drums near the face",
                "top ← joint below (T − lost · λ)",
                code("src/kinds/columns.rs", "let lost = 1.0 + (self.most_lost * unit(h.rotate_left(9))).floor();", "Some(self.joint(id, self.joint_below(id, flow - lost * self.drum(id).0)))"),
            ),
            panel(step(3, ALL), "+ the entablature, thin and crooked", "max(mass, (0.75 · 0.04 + min(ν − 0.8 e ω, 0.8 e ω)) / stretch)", code("src/kinds/columns.rs", "mass.max((0.75 * GAP + (notch - e).min(e))", "const HACKLE: f32 = 0.8;")),
            panel(FINISHED, "÷ the warp's worst stretch", "1 + |ℓ| + bend · slope · √2", code("src/kinds/columns.rs", "let stretch = 1.0 + self.lean.length() + BEND")),
        ],
    ),
    dict(
        kind="butte",
        seed=15,
        camera=(4, ALL),
        panels=[
            panel(step(4, 2), "the bare rock, coloured", "f = min(rock, talus)", code("src/lib.rs", "rock.min(fallen)"), code("src/talus.rs", "smin(slab, self.pieces(w, p, stage).0, 0.04)")),
            None,
            panel(step(4, 3), "+ a cone at the angle of repose", "z = H w − m φ,  m = tan θ", code("src/talus.rs", "let cone = self.height * wander - self.slope * foot;")),
            panel(step(4, 4), "+ its height wanders and gathers into cones", "w = 1 + 0.3 N(0.18q) + c N(1.2q/h)", code("src/talus.rs", "let wander = 1.0", "const WANDER: f32 = 0.3;", "const WANDER_FREQ: f32 = 0.18;", "const CONES_PER_HEIGHT: f32 = 1.2;")),
            panel(step(4, 5), "+ a gentler toe", "z = smax_{0.25H}(z_cone, min(0.35 z_toe, z_toe + 0.4))", code("src/talus.rs", "smax(cone, (0.35 * toe).min(toe + TOE_DEPTH), 0.25 * self.height)", "const TOE_DEPTH: f32 = 0.4;")),
            panel(step(4, 6), "+ lumps", "f += 0.04 fbm₂", code("src/talus.rs", "let lumps = if stage.has(Stage::Weathering, LUMPY)")),
            panel(step(4, 7), "+ the biggest pieces", "one per cell, jittered ±0.35", code("src/talus.rs", "let at = Vec2::new(cell[0] as f32 + 0.5 + STRAY", "const STRAY: f32 = 0.35;")),
            panel(step(4, 9), "+ two more sizes, each half the last", "size_s = size₀ / 2^s", code("src/talus.rs", "for s in 1..self.sizes {")),
            panel(step(4, ALL), "+ the smallest, partly buried", "f = max(min(bound, min over 3 × 3 cells), floor)", code("src/talus.rs", "let bound = (size * (1.5 - STRAY - REACH)", "let mut best = (bound,", "(best.0.max(floor), best.1)")),
            panel(other("tor", 42, 4, ALL), "a tor in its swell", "9–16% of its height, 12–18°", code("src/talus.rs", "height: (0.09, 0.16),", "slope: (12.0, 18.0),"), code("src/kinds/arch.rs", "Some(Debris { lump: Lump::Block, ..SWELL })")),
        ],
    ),
    dict(
        panels=[
            panel(diagram("corner"), "exact samples near the surface only", "exact where |f| < L · √3 · 2h", REACH),
            None,
            panel(diagram("corner"), "each family's bound", bounds, code("src/lib.rs", "pub fn steepest(&self) -> Bound {", "self.field.talus.get().map_or(rock, |t| rock.max(t.steepest()))")),
            None,
            panel(
                diagram("corner"),
                "dual contouring: the QEF",
                "x = argmin Σᵢ (n̂ᵢ · (x − qᵢ))²",
                code("src/mesh.rs", "ata += glam::Mat3::from_cols(n * n.x, n * n.y, n * n.z);", "atb += n * n.dot(q - centroid);", "let apex = centroid + pulled(APEX_PULL).inverse() * atb;"),
            ),
            panel(
                diagram("corner"),
                "held to the mass point, inside the cell",
                "x = argmin Σᵢ (n̂ᵢ · (x − qᵢ))² + λ m |x − c̄|²,  m crossings",
                code("src/mesh.rs", "let pulled = |pull: f32| ata", "x[k] = ((atb[k] - rest) / a.col(k)[k]).clamp(", "const PULL: f32 = 0.06;"),
            ),
            panel(
                diagram("step"),
                "two corners, one vertex",
                "n̂₁ = n̂₂ = ŷ:  rank 1\nx = c̄, between the two\na step under a cell becomes a slope",
                code("src/mesh.rs", "const PULL: f32 = 0.06;", "(centroid + x, sharp)"),
            ),
            panel(
                passes("arch", 9, 0.12, ["--zoom", "0.36"]),
                "the arch's mesh: triangles, normals, shaded",
                "meshed at a 12 cm cell\nnormal as colour: (n̂ + 1) / 2",
                code("src/shader.wgsl", "if (drawn == 1.0) {", "let corner = i.tangent.xyz / max(fwidth(i.tangent.xyz)", "let edge = 1.0 - clamp(min(corner.x"),
            ),
        ]
    ),
    dict(
        kind="arch",
        seed=9,
        voxel=0.06,
        camera=(4, ALL),
        view=["--zoom", "0.25"],
        panels=[
            panel(step(3, ALL), "the mesh, uncoloured", "colour(p) per vertex, relief per pixel", code("src/lib.rs", "let mut s = self.body.surface(&self.words, self.unstretched(p));", "let (color, fresh, mut cover) = self.cover.apply(")),
            panel(
                step(4, ALL, "--layers", "none", "--detail", "0"),
                "+ bed colour",
                "graded over the outer 20% of a bed\nstain = S(0.1, 0.6, N(2.2x, 0.12y, 2.2z)) exp(−Δ/L)",
                code(SHAPE, "let grade = 0.2 * (below + above);", "let streak = smoothstep(0.1, 0.6, perlin(Vec3::new(p.x * 2.2", "let stain = streak * (-above / run).exp();"),
            ),
            panel(
                step(4, ALL, "--layers", "none", "--detail", "0"),
                "+ rind, and fresh breaks",
                "c = lerp(0.85 c · tint, 1.25 c, fresh)",
                code("src/cover.rs", "let fresh = fresh.max(spalls * steep * scarred);", "let mut color = (color * tint * 0.85)"),
            ),
            panel(
                step(4, ALL, "--layers", "streaks", "--detail", "0"),
                "+ streaks down the fall line",
                "q = (R ĥ_x, ĥ⊥ · p_xz, R ĥ_z)\nstripe = S(0.06 + 0.25δ, 0.2 + 0.25δ, N(2.6q) + 0.5N(7q) + 0.15N(0.4q))",
                code("src/cover.rs", "let along = facing.perp().dot(Vec2::new(p.x, p.z));", "let q = Vec3::new(facing.x * self.radius, along", "let stripe = smoothstep(0.06 + 0.25 * down, 0.2 + 0.25 * down,"),
            ),
            panel(
                step(4, ALL, "--layers", "streaks", "--detail", "1"),
                "+ per-pixel relief",
                "h = Σᵢ 0.008 · 0.6ⁱ γ κᵢ (v(9 · 2.17ⁱ p) − ½) + laminae − cracks",
                code("src/detail.wgsl", "for (var i = 0; i < 8; i++) {", "let line = min(abs(vnoise(q * 1.7 + 3.0) - 0.5)"),
            ),
            panel(
                step(4, ALL, "--layers", "streaks", "--detail", "1"),
                "frequency clamping; tetrahedral differences",
                "κ = 1 − S(0.2, 0.5, f · footprint)\nn′ = norm(n − 1.6 (g − n (g·n)))",
                code("src/detail.wgsl", "return 1.0 - smoothstep(0.2, 0.5, freq * footprint);", "out.normal = normalize(geo - 1.6 * (g - geo * dot(g, geo)));"),
            ),
            panel(
                step(4, ALL, "--layers", "streaks,veins", "--detail", "1"),
                "+ veins",
                "v = d / half-width;  drawn where |v| ≤ 1, by fwidth(v)",
                code("src/cover.rs", "best = (d.abs() - half, if d.abs() < VEIN_REACH"),
                code("src/detail.wgsl", "return max(0.0, min(v + 0.5 * w, 1.0) - max(v - 0.5 * w, -1.0)) / w;"),
            ),
            panel(
                other("tor", 42, 4, ALL, ["--zoom", "0.45"], ["--voxel", "0.06", "--layers", "streaks,veins,dust"]),
                "on a granite tor: + dust on ledges",
                "dust = D · lie · (0.8 + 0.5 fbm(1.1p)) − 0.42",
                code("src/cover.rs", "c.dust * lie * (0.8 + 0.5 * fbm(p * 1.1, 2, s ^ 41)) - 0.42"),
                code("src/detail.wgsl", "let dust = mix(smoothstep(0.0, 0.12, c.x + 0.3 * lace - 60.0 * h), lodged, keep(60.0, fp));"),
            ),
            panel(
                other("tor", 42, 4, ALL, ["--zoom", "0.45"], ["--voxel", "0.06", "--layers", "streaks,veins,dust,lichen"]),
                "+ lichen",
                "home = old · open · S(−0.45, 0.35, n_y) S(0, 0.8, y)(1 − 0.7 shelter)",
                code("src/cover.rs", "let home = old * open * smoothstep(-0.45, 0.35, n.y)"),
                code("src/detail.wgsl", "a = mix(a, lichen, 0.55 * above(c.y + lace));"),
            ),
            panel(
                other("tor", 42, 4, ALL, ["--zoom", "0.45"], ["--voxel", "0.06", "--layers", "streaks,veins,dust,lichen,moss"]),
                "+ moss",
                "damp = (1 − open)(1.2 + 0.8 low + 0.3 ledge)",
                code("src/cover.rs", "let damp = (1.0 - open)"),
                code("src/detail.wgsl", "a = mix(a, moss, felt * above(c.z + lace));"),
            ),
        ],
    ),
    dict(
        panels=[
            panel(diagram("push"), "the number in the hole", "f(p) > 0 in the opening", code("src/lib.rs", "let rock = body.carve(w, self.unstretched(p), stage)")),
            panel(diagram("ball"), "one sample rules out a ball", "|∇f| ≤ L  ⇒  no surface within |f(p)| / L of p", code("src/lib.rs", "pub fn steepest(&self) -> Bound {")),
            panel(diagram("skip"), "balls that cover a block: skipped", "skip where min |f(corner)| ≥ L · ½ · √3 · 4h", REACH),
            panel(diagram("subdivide"), "a ball falls short: every node sampled", "all 5³ nodes of the block exact", code("src/mesh.rs", "let exact = at_nodes(&surface_nodes);")),
            panel(diagram("count"), "the arch's samples, as the viewer counts them", lambda: counted(), code("src/mesh.rs", "pub fn samples_both_ways(")),
            panel(diagram("push"), "what a hole is worth", "no surface within |f(p)| / L of p:\nnothing built there", REACH),
        ]
    ),
]


@cache
def source(path):
    return Path(path).read_text().splitlines()


def balance(line):
    line = re.sub(r'"[^"]*"', "", line.split("//")[0])
    return sum(line.count(c) for c in "([{") - sum(line.count(c) for c in ")]}")


def excerpt(path, anchors):
    """The lines `anchors` name, each with the rest of its statement or block and set back by its first line's indent,
    comment lines dropped, as (number, text)."""
    text = source(path)
    indents = {}
    for a in anchors:
        hits = [i for i, line in enumerate(text) if a in line]
        if len(hits) != 1:
            raise ValueError(f"{path}: {a!r} is on {len(hits)} lines")
        i = j = hits[0]
        depth = balance(text[i])
        while depth > 0 or j + 1 < len(text) and text[j + 1].lstrip().startswith(("+ ", "- ", "* ", "/ ", ".", "?", "&&", "||")):
            j += 1
            if j == len(text):
                raise ValueError(f"{path}: the block {a!r} opens does not close")
            depth += balance(text[j])
        indent = len(text[i]) - len(text[i].lstrip())
        for r in range(i, j + 1):
            indents[r] = min(indents.get(r, indent), indent)
    return [(r + 1, text[r][indents[r] :]) for r in sorted(indents) if not text[r].lstrip().startswith("//")]


def kokoro(model, voices):
    from kokoro_onnx import Kokoro

    tts = Kokoro(model, voices)
    return lambda text: tts.create(text, voice=VOICE[1], lang="en-gb" if VOICE[1][0] == "b" else "en-us", speed=0.95)


def velvet(weights):
    from velvet_tts import VelvetVoice

    tts = VelvetVoice(load_mode="tts", bundle="small", device="cpu", cache_dir=weights)
    tts.tts.use_voice(VOICE[1])

    def say(sentence):
        result = tts.tts.generate([sentence])
        return result.waveforms[0].numpy(), result.sample_rate

    return say


def beat(n, k):
    """The pause before sentence k of shot n: longer when a new picture comes in with it than when the last one holds."""
    return HOLD if SHOTS[n - 1]["panels"][k] is None else TURN


def clauses(sentence):
    """A sentence in the pieces the narrator says on one breath: the engine runs a colon, semicolon or dash straight
    on, where a person stops."""
    return re.split(r"(?<=[:;]) | — ", sentence)


def voice(files, out):
    import numpy

    say = {"kokoro": kokoro, "velvet": velvet}[VOICE[0]](*files)
    starts = {}
    for n, line in enumerate(lines, 1):
        parts, at = [], []
        for k, sentence in enumerate(sentences(line)):
            pause = beat(n, k) if k else 0
            for j, clause in enumerate(clauses(spoken(sentence))):
                audio, rate = say(clause)
                loud = numpy.flatnonzero(numpy.abs(audio) > 0.01)
                assert loud.size, f"the narrator said nothing for {clause!r}"
                parts.append(numpy.zeros(round(rate * (pause if j == 0 else BREATH)), numpy.float32))
                if j == 0:
                    at.append(sum(map(len, parts)) / rate)
                parts.append(audio[max(0, loud[0] - rate // 50) : loud[-1] + rate // 20])
        starts[n] = at
        with wave.open(str(out / f"{n}.wav"), "wb") as clip:
            clip.setparams((1, 2, rate, 0, "NONE", ""))
            clip.writeframes(
                (numpy.concatenate(parts).clip(-1, 1) * 32767).astype("<i2").tobytes()
            )
    (out / "sentences.json").write_text(json.dumps(starts))


def tool(env, name):
    return os.environ.get(env) or f"{os.environ.get('CARGO_TARGET_DIR', 'target')}/release/{name}"


def size():
    return (W // 2, H // 2) if DRAFT else (W, H)


def shot_of(n):
    s = SHOTS[n - 1]
    return s.get("kind"), s.get("seed"), s.get("voxel", 0.1)


def render_path(out, n, kind, seed, stage, terms, extra=()):
    flags = "".join(f"-{e.replace(',', '+')}" for e in extra if not e.startswith("--"))
    return out / "renders" / f"{n:02}-{kind}-{seed}-{stage}-{terms}{flags}.png"


def pictures(n):
    return [p["picture"] for p in SHOTS[n - 1]["panels"] if p is not None]


def renders(out):
    (out / "renders").mkdir(exist_ok=True)
    w, h = size()
    viewer = tool("OUTCROP", "outcrop")
    eyes = {}

    def run(kind, seed, voxel, stage, terms, path, *extra):
        if path.exists():
            return
        extra = list(map(str, extra))
        if "--voxel" in extra:
            voxel = extra.pop(extra.index("--voxel") + 1)
            extra.remove("--voxel")
        args = [viewer, "render", "--kind", kind, "--seed", str(seed), "--voxel", str(voxel)]
        args += ["--stage", str(stage), "--terms", str(terms), "--w", str(w), "--h", str(h), "--ss", "2"]
        print(path.name, flush=True)
        subprocess.run(args + ["--out", str(path), *extra], check=True, stdout=subprocess.DEVNULL)

    def eye(kind, seed, voxel, camera, view):
        # Every step of a shot stands where the default camera, moved by `view`, stands for the rock at `camera`: its
        # beds worn back, or finished in the talus's shot.
        key = (kind, seed, voxel, *camera, *view)
        if key not in eyes:
            path = out / "renders" / f"camera-{'-'.join(map(str, key))}.png"
            args = [viewer, "render", "--kind", kind, "--seed", str(seed), "--voxel", str(voxel)]
            args += ["--stage", str(camera[0]), "--terms", str(camera[1]), *view]
            args += ["--w", str(w), "--h", str(h), "--ss", "2", "--out", str(path)]
            said = subprocess.run(args, check=True, capture_output=True, text=True).stdout
            eyes[key] = ["--eye", re.search(r"eye at (\S+)", said).group(1), *view]
        return eyes[key]

    wanted = SHOTS_TO_RENDER or range(1, len(SHOTS) + 1)
    if any(p[0] == "diagram" and p[1] in SECTIONED for n in wanted for p in pictures(n)):
        section(out, viewer)
    if any(p == diagram("seeds") for n in wanted for p in pictures(n)):
        for s in range(8):
            run("arch", s, 0.12, 4, ALL, out / "renders" / f"seed-{s}.png")
    for n in wanted:
        kind, seed, voxel = shot_of(n)
        camera, view = SHOTS[n - 1].get("camera", (2, ALL)), SHOTS[n - 1].get("view", [])
        for p in pictures(n):
            if p[0] == "other":
                _, k, s, stage, terms, look, extra = p
                path = render_path(out, 0, k, s, stage, terms, look + extra)
                run(k, s, 0.1, stage, terms, path, *eye(k, s, 0.1, (4, ALL), list(look)), *extra)
            elif p[0] == "passes":
                _, k, s, cell, look = p
                for drawn in PASSES:
                    run(k, s, cell, 4, ALL, pass_path(out, p, drawn), *eye(k, s, cell, (4, ALL), list(look)), "--pass", drawn)
            elif p[0] == "render":
                _, stage, terms, extra = p
                path = render_path(out, n, kind, seed, stage, terms, extra)
                run(kind, seed, voxel, stage, terms, path, *eye(kind, seed, voxel, camera, view), *extra)
            elif p[0] == "slice":
                slices(out, kind, seed, p)


PASSES = "wire", "normals", "shaded"


def pass_path(out, p, drawn):
    _, kind, seed, voxel, look = p
    return out / "renders" / f"pass-{kind}-{seed}-{voxel}{''.join(look)}-{drawn}.png"


def section(out, viewer):
    """The mesher's grid plane for the block test, the viewer's count of the formation's samples, and the slice under
    the plane's window."""
    sec = SECTION
    plane = out / "renders" / "plane.json"
    common = ["--cpu", "--kind", sec["kind"], "--seed", str(sec["seed"]), "--voxel", str(sec["cell"])]
    if not plane.exists():
        print(plane.name, flush=True)
        subprocess.run([viewer, "plane", *common, "--axis", "y", "--at", str(sec["height"]), "--out", str(plane)], check=True)
    said = out / "renders" / "samples.txt"
    if not said.exists():
        print(said.name, flush=True)
        said.write_text(subprocess.run([viewer, "samples", *common], check=True, capture_output=True, text=True).stdout)
    path = out / "renders" / "section.png"
    if not path.exists():
        p = json.loads(plane.read_text())
        a0, b1, wide = window(p)
        voxel, (x, y, z) = p["voxel"], p["origin"]
        half = wide * voxel / 2
        env = dict(os.environ, PX=str(voxel / SUB), LINE="1")
        args = ["h", y, half, x + a0 * voxel + half, z + b1 * voxel - half]
        print(path.name, flush=True)
        subprocess.run([tool("SLICE", "slice"), sec["kind"], str(sec["seed"]), "4", str(path), *map(str, args)], check=True, env=env)


def window(p):
    """The plane's view, 16:9 about its rock with a margin: its first column and top row of nodes, and its width in
    nodes."""
    na, nb = p["nodes"]
    rock = [(i % na, i // na) for i, v in enumerate(p["field"]) if v < 0]
    a0, a1 = min(q[0] for q in rock) - 12, max(q[0] for q in rock) + 12
    b0, b1 = min(q[1] for q in rock) - 12, max(q[1] for q in rock) + 12
    wide = max(a1 - a0, math.ceil((b1 - b0) * 16 / 9))
    return (a0 + a1 - wide) // 2, (b0 + b1 + round(wide * 9 / 16)) // 2, wide


def slices(out, kind, seed, p):
    _, name, plane, stage, px, at, terms, beds = p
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

    family = "DejaVu Sans Mono" if serif == "mono" else "DejaVu Serif" if serif else "DejaVu Sans"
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


def heading(d, title):
    label(d, 74, 172, title, 49, white, True)


def distance(d, u):
    heading(d, "Where is zero?")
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
    heading(d, "Either will do")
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
    heading(d, "A vote for air")
    d.rounded_rectangle((555, 145, 1185, 558), 65, stone, gold, 4)
    y = 690 - 230 * ease(u, 0.08, 0.6)
    d.ellipse((706, y - 174, 1034, y + 174), night, sky, 4)
    d.rectangle((540, 559, 1200, 720), night)
    if y < 530:
        label(d, 870, y, "+", 65, sky, False, "mm")


def corner(d, u):
    heading(d, "One vertex per cell")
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


def two_corners(d, u):
    heading(d, "Two corners, one vertex")
    x0, y0, c = 560, 100, 180
    hi, lo, riser = 320, 420, 830
    rock = [(x0, hi), (riser, hi), (riser, lo), (x0 + 3 * c, lo), (x0 + 3 * c, y0 + 3 * c), (x0, y0 + 3 * c)]
    d.polygon(rock, stone)
    for k in range(4):
        d.line((x0 + k * c, y0, x0 + k * c, y0 + 3 * c), slate, 2)
        d.line((x0, y0 + k * c, x0 + 3 * c, y0 + k * c), slate, 2)
    for i in range(4):
        for j in range(4):
            x, y = x0 + i * c, y0 + j * c
            dot(d, x, y, 9, gold if y > (hi if x < riser else lo) else sky)
    d.rectangle((x0 + c, y0 + c, x0 + 2 * c, y0 + 2 * c), outline=white, width=3)
    # Crossings on each cell's two upright edges, all facing up: each cell's vertex is their mean.
    crossings = [(x0 + i * c, hi if x0 + i * c < riser else lo) for i in range(4)]
    vertices = [((a[0] + b[0]) / 2, (a[1] + b[1]) / 2) for a, b in zip(crossings, crossings[1:])]
    g = ease(u, 0.15, 0.35)
    for x, y in crossings:
        if g:
            dot(d, x, y, 10, mint)
            d.line((x, y, x, y - 60 * g), mint, 5)
    t = ease(u, 0.35, 0.5)
    if t:
        for y in (hi, lo):
            d.line((x0 + c - 40, y, x0 + c - 40 + (c + 80) * t, y), mint, 2)
    r = ease(u, 0.5, 0.62)
    for x, y in ((riser, hi), (riser, lo)):
        if r:
            d.ellipse((x - 22 * r, y - 22 * r, x + 22 * r, y + 22 * r), outline=gold, width=4)
    v = ease(u, 0.62, 0.74)
    if v:
        dot(d, *vertices[1], 14 * v, white)
    m = ease(u, 0.76, 0.96)
    if m:
        path = [crossings[0], *vertices, crossings[-1]]
        upto = m * (len(path) - 1)
        shown = path[: int(upto) + 1]
        if int(upto) < len(path) - 1:
            a, b = path[int(upto)], path[int(upto) + 1]
            f = upto - int(upto)
            shown.append((a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f))
        d.line(shown, white, 6)
        for x, y in vertices:
            dot(d, x, y, 12, white)


@lru_cache(maxsize=1)
def section_field():
    """The block test's plane as the mesher sampled it, under its slice, and the nodes and blocks the diagram tests: the
    largest corner sample between the legs, the skipped block nearest it, and the block that holds the rock nearest it."""
    from PIL import Image

    p = json.loads((Path(OUT) / "renders" / "plane.json").read_text())
    im = Image.open(Path(OUT) / "renders" / "section.png").convert("RGB")
    a0, b1, wide = window(p)
    im = im.crop((0, 0, im.width, round(im.width * 9 / 16)))
    na = p["nodes"][0]
    f = lambda a, b: p["field"][b * na + a]
    block, per_row = p["block"], (na - 1) // p["block"]
    least = {(i % per_row, i // per_row): v for i, v in enumerate(p["least"])}
    rock = [(a, b) for a in range(a0, a0 + wide) for b in range(b1 - wide * 9 // 16, b1) if f(a, b) < 0]
    lo, hi = [min(q[k] for q in rock) for k in (0, 1)], [max(q[k] for q in rock) for k in (0, 1)]
    mid, r = [(lo[k] + hi[k]) / 2 for k in (0, 1)], min(hi[k] - lo[k] for k in (0, 1)) / 4
    around = [(a, b) for a in range(round(mid[0] - r), round(mid[0] + r)) for b in range(round(mid[1] - r), round(mid[1] + r))]
    corner = lambda q: q[0] % block == 0 and q[1] % block == 0
    peak = max((q for q in around if math.dist(q, mid) < r and corner(q)), key=lambda q: f(*q))
    skip = min((b for b, v in least.items() if v >= p["reach"]), key=lambda b: math.dist(((b[0] + 0.5) * block, (b[1] + 0.5) * block), peak))
    toward = min(rock, key=lambda q: math.dist(q, peak))
    edge = (toward[0] // block, toward[1] // block)
    assert least[edge] < p["reach"], "the mesher samples every block the surface crosses"
    return im, p, f, least, (a0, b1, wide), peak, skip, edge


def blocks(phase, u):
    """The mesher's block test drawn on the arch's grid plane level with its opening, in four phases that run on from
    one another: one sample's ball, a block its corners' balls cover and the rest the mesher skips, a block at the rock's
    edge and every node the mesher samples exactly, and the viewer's count. The view closes in on each block it tests."""
    from PIL import Image

    base, p, f, least, (a0, b1, wide), peak, skip, edge = section_field()
    block, bound, reach = p["block"], p["bound"], p["reach"]
    na, nb = p["nodes"]
    cell = PAGE / wide
    k = cell / p["voxel"]
    side = block * cell
    page = lambda a, b: ((a - a0) * cell, (b1 - b) * cell)
    middle = lambda b: page((b[0] + 0.5) * block, (b[1] + 0.5) * block)
    whole, close = (PAGE / 2, 360, 1), 3.2
    on = lambda at, e: tuple(x + (y - x) * e for x, y in zip(whole, (*at, close)))
    between = lambda v, w, e: tuple(x + (y - x) * e for x, y in zip(v, w))
    if phase == 0:
        view = on(page(*peak), ease(u, 0.2, 0.45))
    elif phase == 1:
        view = between(between(on(page(*peak), 1), on(middle(skip), 1), ease(u, 0, 0.15)), whole, ease(u, 0.55, 0.72))
    elif phase == 2:
        view = between(on(middle(edge), ease(u, 0, 0.15)), whole, ease(u, 0.62, 0.78))
    else:
        view = whole
    cx, cy, z = view
    at = lambda a, b: tuple((v - c) * z + o for v, c, o in zip(page(a, b), (cx, cy), (PAGE / 2, 360)))
    box = [v * base.width / PAGE for v in (cx - PAGE / 2 / z, cy - 360 / z, cx + PAGE / 2 / z, cy + 360 / z)]
    im = base.resize((W, H), Image.Resampling.BILINEAR, box).convert("RGBA")
    layer = Image.new("RGBA", im.size)
    d = Page(layer)
    corners = lambda b: [(b[0] * block + i, b[1] * block + j) for i in (0, block) for j in (0, block)]
    seen = lambda x, y, m=0: -m < x < PAGE + m and -m < y < 720 + m
    blocks_in_view = [b for b in least if seen(*at(b[0] * block, b[1] * block + block), side * z)]
    far = [b for b in blocks_in_view if least[b] >= reach]

    def ball(q, grow, colour=(116, 242, 211)):
        x, y = at(*q)
        r = abs(f(*q)) / bound * k * z * grow
        d.ellipse((x - r, y - r, x + r, y + r), fill=(*colour, 46), outline=(*colour, 255), width=2)
        dot(d, x, y, 6, gold if f(*q) < 0 else white)

    def grey(bs, amount):
        for b in bs:
            x, y = at(b[0] * block, b[1] * block + block)
            d.rectangle((x, y, x + side * z, y + side * z), fill=(16, 29, 43, round(150 * amount)))

    def sampled(nodes, amount):
        r = min(1.4 * z, 5) * amount
        for q in nodes:
            x, y = at(*q)
            if r and seen(x, y):
                d.ellipse((x - r, y - r, x + r, y + r), gold if f(*q) < 0 else sky)

    def exact_near(b, reach_out):
        return [q for q in exact_nodes() if math.dist(q, b) < reach_out]

    def outline(b, amount):
        if amount:
            x, y = at(b[0] * block, b[1] * block + block)
            d.rectangle((x, y, x + side * z, y + side * z), outline=(255, 244, 220, round(255 * amount)), width=4)

    def note(b, text, amount):
        if amount:
            x, y = at(b[0] * block + block, b[1] * block + block)
            d.text((x + 14, y - 30), text, (255, 244, 220, round(255 * amount)), 24, False, "lm", stroke=3, stroke_fill=night)

    grid = ease(u, 0.6, 1) if phase == 0 else 1
    if grid:
        for a in range(0, na, block):
            x = at(a, 0)[0]
            if seen(x, 0):
                d.line((x, 0, x, 720), (50, 70, 90, round(220 * grid)), 1)
        for c in range(0, nb, block):
            y = at(0, c)[1]
            if seen(0, y):
                d.line((0, y, PAGE, y), (50, 70, 90, round(220 * grid)), 1)
    if phase == 0:
        cut = f"the arch cut level {SECTION['height']} m up, on the mesher's grid: rock amber, air blue"
        d.text((40, 690), cut, (255, 244, 220, round(255 * (1 - ease(u, 0.3, 0.4)))), 24, False, "lm", stroke=3, stroke_fill=night)
        ball(peak, ease(u, 0.4, 0.65))
        x, y = at(*peak)
        for text, dy, show in ((f"f = {f(*peak):.2f} m", -34, u > 0.3), (f"no surface within f / L = {f(*peak) / bound:.2f} m", 34, u > 0.65)):
            if show:
                d.text((x + 24, y + dy), text, white if dy < 0 else mint, 24, False, "lm", stroke=3, stroke_fill=night)
    if phase == 1:
        if u < 0.15:
            ball(peak, 1 - ease(u, 0, 0.15))
        for q in corners(skip):
            ball(q, ease(u, 0.15, 0.38))
        outline(skip, ease(u, 0.05, 0.15))
        grey([skip], ease(u, 0.42, 0.54))
        note(skip, f"8 corners: least f / L {least[skip] / bound:.2f} ≥ {reach / bound:.2f} m", ease(u, 0.3, 0.4) * (1 - ease(u, 0.5, 0.6)))
        sweep = ease(u, 0.72, 0.97)
        grey([b for b in far if b != skip and math.dist(b, skip) < sweep * 60], 1)
    if phase >= 2:
        grey(far, 1)
    if phase == 2:
        for q in corners(edge):
            ball(q, ease(u, 0.15, 0.32), (255, 187, 114))
        outline(edge, ease(u, 0.05, 0.15))
        s = ease(u, 0.36, 0.48)
        x, y = at(edge[0] * block, edge[1] * block + block)
        for t in range(1, block):
            d.line((x + t * cell * z, y, x + t * cell * z, y + side * z * s), (255, 244, 220, 200), 2)
            d.line((x, y + t * cell * z, x + side * z * s, y + t * cell * z), (255, 244, 220, 200), 2)
        sampled(corners(edge) + [(edge[0] * block + i, edge[1] * block + j) for i in range(block + 1) for j in range(block + 1)], ease(u, 0.46, 0.58))
        note(edge, f"8 corners: least f / L {least[edge] / bound:.2f} < {reach / bound:.2f} m", ease(u, 0.25, 0.35) * (1 - ease(u, 0.55, 0.62)))
        sweep = ease(u, 0.78, 0.98)
        if sweep:
            sampled(exact_near((edge[0] * block, edge[1] * block), sweep * 240), 1)
    if phase == 3:
        sampled(exact_nodes(), 1)
    im = Image.alpha_composite(im, layer)
    if phase == 3:
        im = Image.blend(im, Image.new("RGBA", im.size, (16, 29, 43, 255)), 0.6 * ease(u, 0, 0.2))
        c = counts()
        d = Page(im)
        if c:
            _, skipping, every, same = c
            grow = ease(u, 0.15, 0.55)
            for y, n, colour, name in ((300, every, sky, "every node evaluated"), (420, skipping, gold, "skipping blocks")):
                shown = round(n * grow)
                d.rectangle((90, y, 90 + 820 * shown / every, y + 54), colour)
                label(d, 90, y - 28, name, 26, white)
                label(d, 104 + 820 * shown / every, y + 27, f"{shown:,}", 30, white)
            if u > 0.6:
                label(d, 90, 540, f"{every / skipping:.1f}× fewer field evaluations; {same}", 34, mint, True)
    return im.convert("RGB")


@lru_cache(maxsize=1)
def exact_nodes():
    """The plane's nodes the mesher evaluated exactly for a block of the layer the diagram shows."""
    _, p, _, least, *_ = section_field()
    na, block = p["nodes"][0], p["block"]
    owners = lambda c: {c // block, (c - 1) // block if c % block == 0 else c // block}
    sampled = lambda a, b: any(least.get((i, j), 0) < p["reach"] for i in owners(a) for j in owners(b))
    return [(i % na, i // na) for i, e in enumerate(p["exact"]) if e and sampled(i % na, i // na)]


def split(p, u):
    """The same view drawn three ways, each pass sliding in over the shaded rock to its own third."""
    from PIL import Image

    wire, normals, shaded = (image(str(pass_path(Path(OUT), p, drawn))) for drawn in PASSES)
    a = W * ease(u, 0.05, 0.35) / 3
    b = a + W * ease(u, 0.4, 0.7) / 3
    im = shaded.copy()
    im.paste(normals.crop((0, 0, round(b), H)), (0, 0))
    im.paste(wire.crop((0, 0, round(a), H)), (0, 0))
    d = Page(im)
    for x in (a, b):
        if 0 < x < W:
            d.line((x / S, 0, x / S, 720), white, 3)
    for x, name in ((a / S / 2, "triangles"), ((a + b) / S / 2, "normals"), ((b + W) / S / 2, "shaded")):
        if (name != "triangles" or a > W / 6) and (name != "normals" or b - a > W / 6):
            d.text((x, 680), name, white, 34, True, "mm", stroke=3, stroke_fill=night)
    return im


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


def badge(im, text):
    d = Page(im)
    width = d.textlength(text, 26)
    d.rectangle((54, 10, 98 + width, 70), night)
    label(d, 76, 40, text, 26, mint)


def seeds():
    from PIL import Image

    im = Image.new("RGB", (W, H), night)
    d = Page(im)
    for s in range(8):
        tile = image(f"{OUT}/renders/seed-{s}.png", round(316 * S), round(178 * S))
        x, y = 4 + (s % 4) * 318, 150 + (s // 4) * 250
        im.paste(tile, (round(x * S), round(y * S)))
        label(d, x + 8, y + 196, f"seed {s}", 22, white)
    return im


OUT = "cut"
# Shot numbers to render, or all of them when empty: a draft of a few shots.
SHOTS_TO_RENDER = sorted(int(n) for n in os.environ.get("SHOTS", "").split(",") if n)
assert all(1 <= n <= len(SHOTS) for n in SHOTS_TO_RENDER), f"SHOTS names shots 1 to {len(SHOTS)}"


# The picture fills the top left two thirds of the frame; its name and math stand to its right, its code under both.
SLOT = (W * 2 // 3, H * 2 // 3)
COLUMN, CODE_TOP = 873, 488
KEYWORDS = {"let", "mut", "fn", "if", "else", "for", "in", "return", "pub", "const", "match", "var", "as", "loop", "while"}
NUMBER = re.compile(r"\d[\d_]*(\.\d+)?(e-?\d+)?")
LEAST_CODE = 10


def picture(n, pic, u):
    """The panel's picture at the frame's size; `u` runs 0 to 1 over its time on screen."""
    kind, seed, _ = shot_of(n)
    if pic[0] == "diagram":
        name = pic[1]
        if name == "hole":
            im = push("arch", u)
            if u < 0.3:
                Page(im).text((64, 67), "How much is a hole worth?", white, 55, True, stroke=3, stroke_fill=night)
            return im
        if name == "push":
            return push("arch", u, 0.6)
        if name == "seeds":
            return seeds()
        if name in SECTIONED:
            return blocks(SECTIONED.index(name), u)
        from PIL import Image

        im = Image.new("RGB", (W, H), night)
        d = Page(im)
        {
            "distance": lambda: distance(d, u),
            "union": lambda: union(d, u, False),
            "blend": lambda: union(d, u, True),
            "difference": lambda: difference(d, u),
            "corner": lambda: corner(d, u),
            "step": lambda: two_corners(d, u),
        }[name]()
        return im
    if pic[0] == "passes":
        return split(pic, u)
    if pic[0] == "other":
        _, kind, seed, stage, terms, look, extra = pic
        return image(str(render_path(Path(OUT), 0, kind, seed, stage, terms, look + extra)))
    if pic[0] == "render":
        return image(str(render_path(Path(OUT), n, kind, seed, pic[1], pic[2], pic[3])))
    return image(f"{OUT}/renders/{pic[1]}.png")


SECTIONED = "ball", "skip", "subdivide", "count"


def moving(pic):
    return pic[0] == "diagram" and pic[1] != "seeds" or pic[0] == "passes"


def rendered(pic):
    """Whether a moving picture draws from what the cut renders, which `check` does not."""
    return pic[0] == "passes" or pic[0] == "diagram" and pic[1] in SECTIONED


def wrapped(d, text, width, size, serif=True):
    rows = []
    for given in text.split("\n"):
        row = ""
        for word in given.split(" "):
            if row and d.textlength(row + " " + word, size, serif) > width:
                rows.append(row)
                row = word
            else:
                row = (row + " " + word) if row else word
        rows.append(row)
    return rows


def code_rows(p):
    """The card's code as rows of (gutter, text, colour of a whole row or None to colour by token)."""
    sources = {}
    for path, anchors in p["code"]:
        sources[path] = sources.get(path, ()) + anchors
    rows = []
    for path, anchors in sources.items():
        lines = excerpt(path, anchors)
        rows.append(("", f"{path}  {lines[0][0]}–{lines[-1][0]}", mint))
        last = None
        for number, text in lines:
            if last is not None and number != last + 1:
                rows.append(("", "…", "#6d8aa3"))
            rows.append((str(number), text, None))
            last = number
    return rows


def code_size(rows):
    widest = max(len(text) for _, text, _ in rows) + 5
    advance = font(100, "mono").getlength("M") / 100
    return min(19, (PAGE - 48) / (widest * advance), (720 - CODE_TOP - 16) / (len(rows) * 1.25))


@cache
def blank():
    """A frame's ground without its picture or words."""
    from PIL import Image

    im = Image.new("RGB", (W, H), night)
    Page(im).rectangle((0, CODE_TOP, PAGE, 720), "#0a1521")
    return im


# Frames walk the panels in order, so a few at 3840 × 2160 are all worth keeping.
@lru_cache(maxsize=4)
def card(n, k):
    """The frame for panel `k` of shot `n` without its picture: the name, the math and the code."""
    from PIL import Image

    p = SHOTS[n - 1]["panels"][k]
    im = blank().copy()
    d = Page(im)
    y = 40
    for row in wrapped(d, p["label"], PAGE - COLUMN - 20, 25):
        label(d, COLUMN, y, row, 25, white, True)
        y += 34
    y += 16
    math = p["math"]() if callable(p["math"]) else p["math"]
    # A long caption, as a table of bounds can be, is set smaller rather than run past the picture.
    for size in (22, 19, 16, 14):
        rows = wrapped(d, math, PAGE - COLUMN - 20, size)
        if y + 1.4 * size * len(rows) < SLOT[1] / S:
            break
    for row in rows:
        label(d, COLUMN, y, row, size, gold, True)
        y += 1.4 * size
    assert y < SLOT[1] / S, f"shot {n} panel {k}: its name and math run {y} units down, past the picture"
    rows = code_rows(p)
    size = code_size(rows)
    assert size >= LEAST_CODE, f"shot {n} panel {k}: its code would be set at {size:.1f}"
    step = size * 1.25
    advance = d.textlength("M", size, "mono")
    y = CODE_TOP + 8 + step / 2
    for gutter, text, colour in rows:
        d.text((24 + 4 * advance, y), gutter, "#6d8aa3", size, "mono", "rm")
        x = 24 + 5 * advance
        if colour:
            d.text((x, y), text, colour, size, "mono", "lm")
        else:
            for m in re.finditer(r"[A-Za-z_]\w*|\d[\d_.]*(?:e-?\d+)?|\s+|.", text):
                word = m.group()
                tint = sky if word in KEYWORDS else gold if NUMBER.fullmatch(word) else white
                if not word.isspace():
                    d.text((x + m.start() * advance, y), word, tint, size, "mono", "lm")
        y += step
    return im


@lru_cache(maxsize=4)
def still(n, k):
    return compose(n, k, None)


def compose(n, k, u):
    from PIL import Image

    im = card(n, k).copy()
    pic = picture(n, SHOTS[n - 1]["panels"][k]["picture"], u)
    im.paste(pic.resize(SLOT, Image.Resampling.BILINEAR if u is not None else Image.Resampling.LANCZOS), (0, 0))
    return im


def panel_image(n, k, u):
    if moving(SHOTS[n - 1]["panels"][k]["picture"]):
        return compose(n, k, u)
    return still(n, k)


def timeline(n, starts):
    """When each panel begins to come on, as (start, its index): over the pause before its sentence. A held sentence adds
    none."""
    return [(LEAD + (starts[k] - TURN if k else 0), k) for k, p in enumerate(SHOTS[n - 1]["panels"]) if p is not None]


def progress(n, spans, i, t, length):
    """How far through its time on screen the picture of span `i` is at `t`, 0 to 1: a picture that consecutive panels
    share runs on across them."""
    pic = lambda j: SHOTS[n - 1]["panels"][spans[j][1]]["picture"]
    a, b = i, i + 1
    while a and pic(a - 1) == pic(i):
        a -= 1
    while b < len(spans) and pic(b) == pic(i):
        b += 1
    end = spans[b][0] if b < len(spans) else length
    return min(1, max(0, (t - spans[a][0]) / max(end - spans[a][0], 1e-3)))


def dissolve(old, new, e):
    """`old` going over to `new` at `e`, 0 to 1: the pictures cross, and words crossing words are read as neither, so the
    old fade out before the new fade in."""
    from PIL import Image

    im = Image.blend(old, blank(), 2 * e) if e < 0.5 else Image.blend(blank(), new, 2 * e - 1)
    im.paste(Image.blend(old.crop((0, 0, *SLOT)), new.crop((0, 0, *SLOT)), e), (0, 0))
    return im


def titled(im, n, a):
    """`im` under shot `n`'s title at opacity `a`."""
    from PIL import Image

    if n == 1 or a <= 0:
        return im
    on = im.copy()
    badge(on, titles[n - 1].upper())
    return Image.blend(im, on, a) if a < 1 else on


def frame(n, t, starts, length, title=True):
    """Shot `n` at `t` s: each new panel dissolves in over the last; the last shot's picture grows to fill the frame
    after its last word, its title fading."""
    from PIL import Image

    spans = timeline(n, starts)
    i = max(j for j, s in enumerate(spans) if s[0] <= t or j == 0)
    begin, k = spans[i]
    u = progress(n, spans, i, t, length)
    im = panel_image(n, k, u)
    if i and t - begin < TURN:
        old = panel_image(n, spans[i - 1][1], progress(n, spans, i - 1, t, length))
        im = dissolve(old, im, ease(t - begin, 0, TURN))
    g = ease(t, length - CODA, length - CODA + GROW) if n == len(SHOTS) else 0
    if g:
        size = round(SLOT[0] + (W - SLOT[0]) * g), round(SLOT[1] + (H - SLOT[1]) * g)
        im = Image.blend(im, blank(), min(1, 2 * g))
        im.paste(picture(n, SHOTS[n - 1]["panels"][k]["picture"], u).resize(size, Image.Resampling.BILINEAR), (0, 0))
    return titled(im, n, 1 - min(1, 2 * g)) if title else im


def check():
    """The storyboard against the script: a panel per sentence, every code anchor found once, and every card laid out
    within its frame, with the diagrams drawn."""
    assert len(SHOTS) == len(lines) == len(titles)
    for n, (shot, line) in enumerate(zip(SHOTS, lines), 1):
        assert len(shot["panels"]) == len(sentences(line)), f"shot {n}: {len(shot['panels'])} panels, {len(sentences(line))} sentences"
        assert shot["panels"][0] is not None
        drawn = {p["picture"][0] for p in shot["panels"] if p is not None}
        assert "kind" in shot or not drawn & {"render", "slice"}, f"shot {n} renders a rock but names none"
        for k, p in enumerate(shot["panels"]):
            if p is None:
                continue
            card(n, k)
            if moving(p["picture"]) and not rendered(p["picture"]):
                [compose(n, k, u) for u in (0, 0.5, 1)]


def durations(out):
    starts = json.loads((out / "sentences.json").read_text())
    rate = None
    length = {}
    for n in range(1, len(lines) + 1):
        with wave.open(str(out / f"{n}.wav"), "rb") as src:
            rate = src.getframerate()
            coda = CODA if n == len(SHOTS) else 0
            length[n] = math.ceil((src.getnframes() / rate + LEAD + TAIL + coda) * GRID) / GRID
    return {int(k): v for k, v in starts.items()}, length, rate


def shown(n, t, starts, length, shots):
    """Shot `n` at `t` s, dissolving across each cut into the next shot over the silence either side of it."""
    late, early = n + 1 in shots and t > length[n] - TAIL, n - 1 in shots and t < LEAD
    if not (late or early):
        return frame(n, t, starts[n], length[n])
    a, b = (n, n + 1) if late else (n - 1, n)
    e = ease(t - length[n] + TAIL if late else t + TAIL, 0, TAIL + LEAD)
    old = frame(a, length[a] if early else t, starts[a], length[a], False)
    im = dissolve(old, frame(b, 0 if late else t, starts[b], length[b], False), e)
    return titled(titled(im, a, 1 - 2 * e), b, 2 * e - 1)


def contact(out):
    """One frame per sentence, a little after it starts, beside the sentence: the draft's check, its code legible."""
    from PIL import Image

    starts, length, _ = durations(out)
    rows = []
    for n in SHOTS_TO_RENDER or range(1, len(lines) + 1):
        for k, sentence in enumerate(sentences(lines[n - 1])):
            at = LEAD + starts[n][k] + 0.3
            # A 1600 px row is 1280 page units, 1.25 px each: the frame takes the first 772.
            row = Image.new("RGB", (1600, 550), "#1c1c1c")
            row.paste(frame(n, at, starts[n], length[n]).resize((960, 540)), (5, 5))
            d = Page(row)
            label(d, 790, 24, f"{n:02}.{k + 1}", 16, mint)
            for j, text in enumerate(wrapped(d, sentence, 430, 16, False)):
                label(d, 830, 24 + 23 * j, text, 16)
            rows.append(row)
    for i in range(0, len(rows), 6):
        sheet = Image.new("RGB", (1600, 550 * len(rows[i : i + 6])), "#1c1c1c")
        for j, row in enumerate(rows[i : i + 6]):
            sheet.paste(row, (0, 550 * j))
        sheet.save(out / f"contact-{i // 6:02}.jpg", quality=85)


def made_from(out):
    """A key of what every shot is cut from: this file, the script, the bounds table, the stills and source it shows, the
    narration and the pictures, leaving out the renders that only find a camera."""
    key = hashlib.sha256()
    sources = [Path(__file__), Path("video/script.md"), BOUNDS, *sorted(Path("docs/stills").glob("*"))]
    sources += sorted(p for p in Path("src").rglob("*") if p.is_file())
    drawn = [out / "sentences.json", *sorted(out.glob("[0-9]*.wav")), *sorted((out / "renders").iterdir())]
    for path in sources + [p for p in drawn if not p.name.startswith("camera-")]:
        key.update(f"{path} {path.stat().st_size if path.exists() else -1}\n".encode())
        key.update(path.read_bytes() if path.exists() else b"")
    return key.hexdigest()


def cut_shot(job):
    """Shot `n` of the film, composed frame by frame into a file named for everything it is cut from, so a cut that
    stops resumes and a changed one is cut again."""
    from PIL import Image

    out, name, key, n, first, end, begin, starts, length, shots = job
    path = out / f"{name}-{n}-{hashlib.sha256(f'{key} {n} {first} {end} {DRAFT} {n - 1 in shots} {n + 1 in shots}'.encode()).hexdigest()[:12]}.mp4"
    if not path.exists():
        print(n, end - first, flush=True)
        w, h = size()
        enc = subprocess.Popen(
            ["ffmpeg", "-loglevel", "error", "-y"]
            + ["-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}", "-r", str(FPS), "-i", "-"]
            + ["-pix_fmt", "yuv420p", "-c:v", "libx264", "-threads", "4", "-crf", "23"]
            + ["-preset", "veryfast" if DRAFT else "slow", "-f", "mp4", f"{path}.part"],
            stdin=subprocess.PIPE,
        )
        for j in range(first, end):
            im = shown(n, j / FPS - begin, starts, length, shots)
            enc.stdin.write((im.resize((w, h), Image.Resampling.BILINEAR) if DRAFT else im).tobytes())
        enc.stdin.close()
        if enc.wait():
            raise RuntimeError(n)
        os.rename(f"{path}.part", path)
    return n, path.name


def film(out):
    """The film, or in a draft the drafted shots at half size, each dissolving into the next only where it follows on."""
    shots = SHOTS_TO_RENDER or list(range(1, len(lines) + 1))
    name = "draft" if DRAFT else "explainer-part1"
    starts, length, rate = durations(out)
    begin = {n: sum(length[m] for m in shots[: shots.index(n)]) for n in shots}
    with wave.open(str(out / f"{name}.wav"), "wb") as mix:
        mix.setparams((1, 2, rate, 0, "NONE", ""))
        for n in shots:
            with wave.open(str(out / f"{n}.wav"), "rb") as src:
                lead = bytes(2 * round(LEAD * rate))
                clip = src.readframes(src.getnframes())
                samples = round((begin[n] + length[n]) * rate) - mix.tell()
                mix.writeframes(lead + clip + bytes(2 * samples - len(clip) - len(lead)))
    key = made_from(out)
    jobs = [
        (out, name, key, n, round(begin[n] * FPS), round((begin[n] + length[n]) * FPS), begin[n], starts, length, shots)
        for n in sorted(shots, key=lambda n: -length[n])
    ]
    # PIL takes about 0.3 s over a 4K frame, so the shots are cut side by side, the longest first.
    with multiprocessing.get_context("fork").Pool(JOBS) as pool:
        files = dict(pool.imap_unordered(cut_shot, jobs))
    listing = out / f"{name}.txt"
    listing.write_text("".join(f"file {files[n]}\n" for n in shots))
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", "-f", "concat", "-i", str(listing), "-i", str(out / f"{name}.wav"), "-c:v", "copy"]
        + ["-af", "loudnorm=I=-17:TP=-2:LRA=9", "-ar", "48000", "-c:a", "aac", "-b:a", "112k"]
        + ["-movflags", "+faststart", str(out / f"{name}.mp4")],
        check=True,
    )


if __name__ == "__main__":
    *files, directory = sys.argv[1:]
    out = Path(directory)
    OUT = str(out)
    out.mkdir(exist_ok=True, parents=True)
    if not (out / "sentences.json").exists():
        voice(files, out)
    if os.environ.get("VOICE_ONLY"):
        sys.exit()
    assert DRAFT or not SHOTS_TO_RENDER, "SHOTS drafts a few shots; the film needs them all"
    renders(out)
    if DRAFT:
        contact(out)
    film(out)
