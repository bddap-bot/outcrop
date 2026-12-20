#[cfg(not(target_arch = "spirv"))]
use crate::cover::{Coats, WATER};
use crate::noise::perlin;
#[cfg(not(target_arch = "spirv"))]
use crate::shape::{control, Control, Rng};
use crate::shape::{grain, rect, rounded_box, smax, smoothstep, warp};
#[cfg(not(target_arch = "spirv"))]
use crate::talus::{Debris, SWELL};
#[cfg(not(target_arch = "spirv"))]
use crate::words::Heap;
use crate::words::{words, List};
#[cfg(not(target_arch = "spirv"))]
use crate::Kind;
#[cfg(not(target_arch = "spirv"))]
use crate::{Body, Bound, Surface};
use crate::{Carve, Stage};
use glam::{Mat3, Vec2, Vec3};
#[cfg(target_arch = "spirv")]
#[allow(unused_imports)]
use spirv_std::num_traits::Float;

#[cfg(not(target_arch = "spirv"))]
const GRANITE: [[[f32; 3]; 3]; 5] = [
    [[0.45, 0.45, 0.44], [0.51, 0.50, 0.49], [0.39, 0.39, 0.39]],
    [[0.56, 0.44, 0.40], [0.62, 0.50, 0.46], [0.48, 0.38, 0.35]],
    [[0.56, 0.57, 0.58], [0.62, 0.62, 0.62], [0.50, 0.50, 0.52]],
    [[0.53, 0.49, 0.40], [0.59, 0.55, 0.46], [0.46, 0.42, 0.35]],
    [[0.34, 0.34, 0.35], [0.41, 0.41, 0.42], [0.29, 0.30, 0.31]],
];

#[cfg(not(target_arch = "spirv"))]
#[derive(Clone, Copy)]
enum Form {
    Pair,
    Tall,
    Broad,
}

// How far a slab rests on the one below it, so the thinning and tipping of either leaves them touching.
#[cfg(not(target_arch = "spirv"))]
const BEARING: f32 = 0.2;
#[cfg(not(target_arch = "spirv"))]
const NARROWEST: f32 = 0.45;
const GRAIN: f32 = 0.015;
// Weathering rounds a broken corner's arris over this many metres.
const ARRIS: f32 = 0.06;
// Where two blocks meet, weathering along their joint has opened a groove this wide at the surface, closing this deep.
const JOINT: f32 = 0.05;
const JOINT_DEPTH: f32 = 0.08;

words! {
    struct Chip {
        normal: Vec3,
        offset: f32,
    }
}

words! {
    /// A short fracture: a plane square to local axis `axis` at `at`, running in from the block's edge at `corner` (the
    /// signs of the other two axes) as far as `reach` along each, and stopping there.
    struct Fracture {
        axis: usize,
        at: f32,
        corner: Vec2,
        reach: Vec2,
    }
}

words! {
    struct Block {
        center: Vec3,
        half: Vec3,
        rot: Mat3,
        radius: f32,
        /// How much thinner the block grows per metre toward its +x end: no sheet parts evenly.
        taper: f32,
        /// How far along local x the block reaches into the joint beside it before the joint opens.
        shut: f32,
        chips: List<Chip>,
        fractures: List<Fracture>,
    }
}

impl Block {
    fn field(&self, w: &[u32], pw: Vec3, stage: Stage) -> f32 {
        let q = self.rot.transpose() * (pw - self.center);
        let half = self.half + Vec3::X * if stage < Stage::Strata { self.shut } else { 0.0 };
        let thin = 1.0 - self.taper * q.x.clamp(-half.x, half.x);
        let q = Vec3::new(q.x, q.y / thin, q.z);
        let whole = rounded_box(q, half, self.radius);
        let mut d = whole;
        if stage.has(Stage::Structure, 0) {
            for i in 0..self.fractures.len() {
                let f = self.fractures.get(w, i);
                let (j, k) = ((f.axis + 1) % 3, (f.axis + 2) % 3);
                let (q, half) = (q.to_array(), half.to_array());
                let patch = rect(Vec2::new(q[j] - f.corner.x * half[j], q[k] - f.corner.y * half[k]), f.reach, 0.5 * f.reach.min_element());
                let gap = (0.03 + 0.35 * (0.2 + whole).max(0.0)) * smoothstep(0.0, 0.5, -patch);
                d = d.max(-((q[f.axis] - f.at).abs() - gap).max(patch) / 1.5);
            }
        }
        if stage.has(Stage::Structure, 1) {
            for i in 0..self.chips.len() {
                let c = self.chips.get(w, i);
                d = smax(d, c.normal.dot(q) - c.offset, ARRIS);
            }
        }
        // Dividing y by the thinning steepens the block's field by up to its inverse, and by the taper times the height
        // off its middle; this scale brings it back under the growth of distance within the reach the mesher trusts.
        d * 0.8 * thin.min(1.0)
    }
}

words! {
    /// Granite parted by sheeting joints, near level, into slabs of uneven thickness, and by upright joints into blocks;
    /// weathering along the joints rounded each block on its own before the tor was bared.
    pub struct Tor {
        nseed: u32,
        blocks: List<Block>,
        warp_amp: f32,
        warp_freq: f32,
        color: Vec3,
    }
}

#[cfg(not(target_arch = "spirv"))]
impl Tor {
    pub fn new(seed: u64, nseed: u32, r: &mut Rng, heap: &mut Heap) -> Self {
        let mut blocks = Vec::new();
        let mut stack = |r: &mut Rng, blocks: &mut Vec<Block>, at: Vec2, count: u32, width: (f32, f32)| {
            let (mut at, mut y, mut w) = (at, -0.35f32, r.range(width.0, width.1));
            let turn = r.angle();
            for _ in 0..count {
                let hh = if r.f() < 0.4 { r.range(0.3, 0.5) } else { r.range(0.55, 1.0) };
                let half = Vec3::new(w, hh, r.range(0.9, 1.6).min(w * 1.2));
                let yaw = turn + r.range(-0.2, 0.2);
                blocks.extend(slab(r, heap, Vec3::new(at.x, y + hh, at.y), half, yaw));
                y += 2.0 * hh - BEARING;
                w = (w * r.range(0.75, 1.05)).max(1.0);
                at += Vec2::new(r.range(-0.2, 0.2), r.range(-0.15, 0.15)) * w;
            }
        };
        match control(Kind::Tor, seed, Control::Form).pick(&[Form::Pair, Form::Broad, Form::Tall]) {
            Form::Pair => {
                let gap = r.range(0.15, 0.6);
                let (a, b) = (r.range(1.5, 2.4), r.range(1.2, 2.0));
                let (left, right) = (Vec2::new(-a - gap * 0.5, r.range(-0.4, 0.4)), Vec2::new(b + gap * 0.5, r.range(-0.4, 0.4)));
                let (n, m) = (4 + r.below(3), 3 + r.below(3));
                stack(r, &mut blocks, left, n, (a * 0.9, a));
                stack(r, &mut blocks, right, m, (b * 0.9, b));
            }
            Form::Tall => {
                let n = 5 + r.below(3);
                stack(r, &mut blocks, Vec2::ZERO, n, (1.4, 2.1));
            }
            Form::Broad => {
                for i in 0..5 + r.below(3) {
                    let a = r.angle();
                    let at = if i == 0 { Vec2::ZERO } else { Vec2::new(a.cos(), a.sin()) * r.range(2.0, 4.0) };
                    let count = if i == 0 { 3 } else { 1 + r.below(2) };
                    stack(r, &mut blocks, at, count, (1.2, 2.0));
                }
            }
        }
        let palette = control(Kind::Tor, seed, Control::Palette).pick(&GRANITE).map(Vec3::from);
        Tor {
            nseed,
            blocks: heap.list(&blocks),
            warp_amp: r.range(0.1, 0.2),
            warp_freq: r.range(0.18, 0.3),
            color: palette[0].lerp((palette[0] + palette[1] + palette[2]) / 3.0, 0.55),
        }
    }
}

// One sheet of a tor: a slab, split upright into two or three blocks at uneven places or left whole, each block tipped a
// little off the slab, its corners broken and short fractures run into it from its edges.
#[cfg(not(target_arch = "spirv"))]
fn slab(r: &mut Rng, heap: &mut Heap, center: Vec3, half: Vec3, turn: f32) -> Vec<Block> {
    let turn = Mat3::from_rotation_y(turn);
    let parts = match r.f() {
        x if x < 0.4 => 1,
        x if x < 0.85 => 2,
        _ => 3,
    };
    let mut cuts = vec![-half.x];
    for i in 1..parts {
        cuts.push(-half.x + 2.0 * half.x * (i as f32 + r.range(-0.3, 0.3)) / parts as f32);
    }
    cuts.push(half.x);
    if cuts.windows(2).any(|w| w[1] - w[0] < 2.0 * NARROWEST) {
        cuts = vec![-half.x, half.x];
    }
    let split = cuts.len() > 2;
    cuts.windows(2)
        .map(|w| {
            let shut = if split { r.range(0.03, 0.09) } else { 0.0 };
            let part = Vec3::new((w[1] - w[0]) * 0.5 - shut, half.y + r.range(-0.04, 0.04), half.z * r.range(0.85, 1.0));
            let tip = Mat3::from_rotation_x(r.range(-0.03, 0.03))
                * Mat3::from_rotation_z(r.range(-0.03, 0.03))
                * Mat3::from_rotation_y(r.range(-0.06, 0.06));
            let radius = (part.min_element() * r.range(0.25, 0.5)).clamp(0.15, 0.9 * part.min_element());
            let chips: Vec<Chip> = (0..1 + r.below(5))
                .map(|_| {
                    let sign = Vec3::new(r.pick(&[-1.0, 1.0]), r.pick(&[-1.0, 1.0]), r.pick(&[-1.0, 1.0]));
                    let mut n = Vec3::new(r.range(0.4, 1.0), r.range(0.4, 1.0), r.range(0.4, 1.0));
                    if r.f() < 0.4 {
                        n[r.below(3) as usize] = 0.0;
                    }
                    let normal = (n * sign).normalize();
                    let corner = normal.dot(sign * (part - Vec3::splat(radius))) + radius;
                    Chip { normal, offset: corner - r.range(0.15, 0.6).min(0.6 * part.min_element()) }
                })
                .collect();
            let fractures: Vec<Fracture> = (0..if r.f() < 0.65 { 1 + r.below(2) } else { 0 })
                .map(|_| {
                    let axis = if part.y > 0.45 && r.f() < 0.3 { 1 } else { r.pick(&[0, 2]) };
                    let (j, k) = ((axis + 1) % 3, (axis + 2) % 3);
                    Fracture {
                        axis,
                        at: r.range(-0.6, 0.6) * part[axis],
                        corner: Vec2::new(r.pick(&[-1.0, 1.0]), r.pick(&[-1.0, 1.0])),
                        reach: Vec2::new(r.range(0.6, 1.4) * part[j], r.range(0.8, 1.8) * part[k]),
                    }
                })
                .collect();
            Block {
                center: center + turn * Vec3::new((w[0] + w[1]) * 0.5, 0.0, 0.0),
                half: part,
                rot: turn * tip,
                radius,
                taper: r.range(-0.08, 0.08),
                shut,
                chips: heap.list(&chips),
                fractures: heap.list(&fractures),
            }
        })
        .collect()
}

impl Carve for Tor {
    fn carve(&self, w: &[u32], p: Vec3, stage: Stage) -> f32 {
        let pw = p + warp(p, self.warp_freq, self.nseed) * self.warp_amp;
        let (mut d, mut next) = (f32::MAX, f32::MAX);
        for i in 0..self.blocks.len() {
            let b = self.blocks.get(w, i).field(w, pw, stage);
            next = next.min(b.max(d));
            d = d.min(b);
        }
        if stage.has(Stage::Structure, 1) {
            d = d.max((0.5 * (JOINT - (next - d))).min(d + JOINT_DEPTH));
        }
        // No block weathered flat: its faces swell and sink by a few centimetres over a metre or two.
        d += 0.09 * perlin(p * 0.7, self.nseed ^ 4321);
        if stage >= Stage::Weathering {
            d += GRAIN * grain(p, self.nseed);
            d += 0.06 * smoothstep(0.35, 0.7, perlin(p * 1.7, self.nseed ^ 1234));
        }
        d
    }
}

#[cfg(not(target_arch = "spirv"))]
impl Body for Tor {
    fn steepest(&self) -> Bound {
        // Measured: the weathered swell rises across a block's face.
        Bound::Measured(1.7)
    }

    fn surface(&self, _: &[u32], p: Vec3) -> Surface {
        let color = self.color * (0.9 + 0.2 * perlin(p * 0.7, self.nseed ^ 17));
        Surface { color, lamination: 0.0, grain: 0.7, cracks: 0.1, fresh: 0.0 }
    }

    fn coats(&self) -> Coats {
        // Veins laid block by block read as straps tied round each one.
        Coats { dust: 0.45, spalls: 1.0, lichen: 1.4, moss: 0.9, streaks: 1.2, stain: WATER, veins: 0.3, vein_width: (0.01, 0.045) }
    }

    fn extent(&self, w: &[u32]) -> (f32, f32) {
        let reach = self.blocks.iter(w).map(|b| (b.center * Vec3::new(1.0, 0.0, 1.0)).length() + b.half.length()).fold(0.0, f32::max);
        // The warp moves the surface by under a metre.
        (reach + 1.0, self.blocks.iter(w).map(|b| b.center.y + b.half.length()).fold(0.0, f32::max) + 1.0)
    }

    fn debris(&self, w: &[u32]) -> Option<Debris> {
        let mut widths: Vec<f32> = self.blocks.iter(w).map(|b| b.half.x.min(b.half.z) * 2.0).collect();
        widths.sort_by(f32::total_cmp);
        Some(Debris { block: widths.get(widths.len() / 2).copied(), ..SWELL })
    }
}
