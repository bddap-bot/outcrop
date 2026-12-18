#[cfg(not(target_arch = "spirv"))]
use crate::cover::{Coats, VARNISH};
use crate::noise::{perlin, worley};
#[cfg(not(target_arch = "spirv"))]
use crate::shape::{control, Control, Rng};
use crate::shape::{grain, rounded_box, smax, smin, smoothstep, warp, Strata};
#[cfg(not(target_arch = "spirv"))]
use crate::talus::{Debris, Lump, SWELL};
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
const PALETTES: [[[f32; 3]; 3]; 5] = [
    [[0.68, 0.30, 0.16], [0.80, 0.46, 0.27], [0.86, 0.66, 0.48]],
    [[0.86, 0.80, 0.68], [0.93, 0.89, 0.80], [0.74, 0.62, 0.48]],
    [[0.78, 0.60, 0.42], [0.88, 0.76, 0.58], [0.66, 0.40, 0.26]],
    [[0.72, 0.50, 0.48], [0.84, 0.70, 0.64], [0.58, 0.38, 0.40]],
    [[0.50, 0.30, 0.27], [0.64, 0.46, 0.40], [0.40, 0.24, 0.22]],
];

#[cfg(not(target_arch = "spirv"))]
#[derive(Clone, Copy)]
enum Form {
    Span,
    Tall,
    Bridge,
}
const WARP: f32 = 0.9;
// An arch seen end-on reads as a wall, so it faces the viewer's default camera (azimuth 35°) to show its opening; a
// scene turns it where it places it.
#[cfg(not(target_arch = "spirv"))]
const FACING: f32 = 0.96;
// Thinner than this and the cavities and scoops, which each take up to a third of a metre, can cut the span through.
#[cfg(not(target_arch = "spirv"))]
const MIN_SPAN: f32 = 1.3;
#[cfg(not(target_arch = "spirv"))]
const MIN_WALL: f32 = 0.7;

words! {
    struct Lobe {
        center: Vec3,
        half: Vec3,
        rot: Mat3,
    }
}

words! {
    struct Opening {
        center: Vec3,
        radii: Vec2,
    }
}

words! {
    pub struct Arch {
        nseed: u32,
        rot: Mat3,
        half: Vec3,
        lobes: List<Lobe>,
        openings: List<Opening>,
        strata: Strata,
        cavities: f32,
    }
}

#[cfg(not(target_arch = "spirv"))]
impl Arch {
    pub fn new(seed: u64, nseed: u32, r: &mut Rng, heap: &mut Heap) -> Self {
        let form = control(Kind::Arch, seed, Control::Form).pick(&[Form::Span, Form::Tall, Form::Bridge]);
        let half = match form {
            Form::Span => Vec3::new(r.range(4.6, 6.6), r.range(2.8, 4.2), r.range(0.9, 1.5)),
            Form::Tall => Vec3::new(r.range(3.4, 4.2), r.range(4.4, 5.4), r.range(1.0, 1.4)),
            Form::Bridge => Vec3::new(r.range(7.0, 8.5), r.range(2.3, 2.8), r.range(1.4, 2.0)),
        };
        let height = half.y * 2.0 - 0.6;
        let mut lobes = vec![Lobe { center: Vec3::new(0.0, half.y - 0.6, 0.0), half, rot: Mat3::IDENTITY }];
        for side in [-1.0, 1.0] {
            if r.f() < 0.7 {
                let h = Vec3::new(r.range(1.2, 2.2), r.range(1.0, half.y * 0.8), r.range(1.2, 2.0));
                let center = Vec3::new(side * (half.x - r.range(0.2, 1.2)), h.y - 0.5, r.range(-0.5, 0.5));
                lobes.push(Lobe { center, half: h, rot: Mat3::from_rotation_y(r.range(-0.6, 0.6)) });
            }
        }
        let center = Vec3::new(r.range(-0.9, 0.9), r.range(0.0, 0.5), 0.0);
        let (width, span) = match form {
            Form::Tall => (r.range(0.4, 0.5), r.range(MIN_SPAN + 1.0, MIN_SPAN + 1.6)),
            _ => (r.range(0.42, 0.6), r.range(MIN_SPAN, MIN_SPAN + 0.8)),
        };
        let main = Opening { center, radii: Vec2::new(half.x * width, height - center.y - span) };
        let mut openings = Vec::new();
        let side = if r.f() < 0.5 { -1.0 } else { 1.0 };
        let leg = (side * main.center.x + main.radii.x, half.x - 0.5);
        let window = ((leg.1 - leg.0) * 0.5 - MIN_WALL).min(0.8);
        if r.f() < 0.35 && window > 0.45 {
            let center = Vec3::new(side * (leg.0 + leg.1) * 0.5, height * r.range(0.4, 0.55), 0.0);
            openings.push(Opening { center, radii: Vec2::new(window, window * r.range(1.0, 1.4)) });
        }
        openings.push(main);
        let palette = control(Kind::Arch, seed, Control::Palette).pick(&PALETTES);
        let tilt = r.range(0.0, 0.14);
        let strata = Strata::new(r, nseed, tilt, (0.25, 0.9), palette, heap);
        Arch {
            nseed,
            rot: Mat3::from_rotation_y(FACING + r.range(-0.3, 0.3)),
            half,
            lobes: heap.list(&lobes),
            openings: heap.list(&openings),
            strata,
            cavities: r.range(0.5, 1.0),
        }
    }
}

impl Arch {
    fn mass(&self, w: &[u32], p: Vec3, stage: Stage) -> f32 {
        let warped = if stage.has(Stage::Mass, 1) { warp(p, 0.22, self.nseed) * WARP } else { Vec3::ZERO };
        let pw = self.rot.transpose() * p + warped;
        let mut d = f32::MAX;
        let lobes = if stage.has(Stage::Mass, 0) { self.lobes.len() } else { 1 };
        for i in 0..lobes {
            let l = self.lobes.get(w, i);
            let local = l.rot.transpose() * (pw - l.center);
            let taper = 1.0 + 0.35 * smoothstep(-l.half.y, l.half.y, local.y);
            d = smin(d, rounded_box(local * Vec3::new(1.0, 1.0, taper), l.half, l.half.min_element() * 0.85) / taper, 1.1);
        }
        let openings = if stage.has(Stage::Mass, 2) { self.openings.len() } else { 0 };
        for i in 0..openings {
            let o = self.openings.get(w, i);
            let rel = pw - o.center;
            let k = Vec2::new(rel.x / o.radii.x, rel.y / o.radii.y).length();
            d = smax(d, (1.0 - k) * o.radii.min_element(), 0.45);
        }
        d
    }
}

impl Carve for Arch {
    fn carve(&self, w: &[u32], p: Vec3, stage: Stage) -> f32 {
        let mut d = self.mass(w, p, stage);
        if stage < Stage::Strata {
            return d;
        }
        let soft = self.strata.smooth_softness(w, self.strata.coord(p), 0.45);
        d += 0.2 * soft.powf(1.5);
        if stage.has(Stage::Structure, 0) {
            let patch = smoothstep(-0.05, 0.3, perlin(p * 0.35, self.nseed ^ 61));
            let cells = worley(p * Vec3::new(1.5, 2.3, 1.5), self.nseed ^ 67);
            d += 0.3 * self.cavities * soft * patch * smoothstep(0.55, 0.15, cells);
        }
        if stage.has(Stage::Structure, 1) {
            let scoop = worley(p * 0.42, self.nseed ^ 71);
            d += 0.28 * smoothstep(0.5, 0.1, scoop) * smoothstep(0.1, 0.4, perlin(p * 0.2, self.nseed ^ 73));
        }
        if stage >= Stage::Weathering {
            d += 0.02 * grain(p, self.nseed);
        }
        d
    }
}

#[cfg(not(target_arch = "spirv"))]
impl Body for Arch {
    fn steepest(&self) -> Bound {
        // Measured: on the flat top and underside the beds' recesses and the cavities in the soft beds deepen along the
        // same normal as the mass, together far less steep than their sum.
        Bound::Measured(4.2)
    }

    fn surface(&self, w: &[u32], p: Vec3) -> Surface {
        Surface { color: self.strata.banded(w, p), lamination: 0.9, grain: 0.35, cracks: 0.12, fresh: 0.0 }
    }

    fn coats(&self) -> Coats {
        Coats { dust: 1.0, spalls: 0.6, lichen: 0.35, moss: 0.15, streaks: 1.0, stain: VARNISH, veins: 0.0, vein_width: (0.006, 0.02) }
    }

    fn strata(&self) -> Option<&Strata> {
        Some(&self.strata)
    }

    fn extent(&self, _: &[u32]) -> (f32, f32) {
        (self.half.x + 2.7 + WARP + 1.5, self.half.y * 2.0 + WARP)
    }

    fn debris(&self, _: &[u32]) -> Option<Debris> {
        Some(Debris { lump: Lump::Block, ..SWELL })
    }
}
