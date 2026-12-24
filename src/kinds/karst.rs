#[cfg(not(target_arch = "spirv"))]
use crate::cover::{Coats, WATER};
use crate::noise::{hash, perlin, ridged, unit};
#[cfg(not(target_arch = "spirv"))]
use crate::shape::{control, Control, Rng};
use crate::shape::{grain, sink, smoothstep, xz};
#[cfg(not(target_arch = "spirv"))]
use crate::talus::Debris;
#[cfg(not(target_arch = "spirv"))]
use crate::words::Heap;
use crate::words::{words, List};
#[cfg(not(target_arch = "spirv"))]
use crate::Kind;
#[cfg(not(target_arch = "spirv"))]
use crate::{Body, Bound, Surface};
use crate::{Carve, Stage};
use glam::{Vec2, Vec3};
#[cfg(target_arch = "spirv")]
#[allow(unused_imports)]
use spirv_std::num_traits::Float;

const RIDGED_MAX: f32 = 0.75;
#[cfg(not(target_arch = "spirv"))]
const PALETTES: [[f32; 3]; 5] = [[0.58, 0.59, 0.58], [0.72, 0.65, 0.48], [0.38, 0.39, 0.41], [0.66, 0.50, 0.38], [0.44, 0.51, 0.62]];

#[cfg(not(target_arch = "spirv"))]
#[derive(Clone, Copy)]
enum Form {
    Forest,
    Ridge,
    Towers,
}
const DOME_REACH: f32 = 2.2;
const CLEFT: f32 = 7.0;
// Metres either side of a straight-flanked blade's line that stand at its full height, so its top is no knife edge; its
// flanks fall more steeply to keep its footprint. Rounded towers are blunt already.
const CREST: f32 = 0.1;

words! {
    struct Peak {
        center: Vec2,
        height: f32,
        radius: f32,
    }
}

words! {
    struct Joint {
        normal: Vec2,
        spacing: f32,
    }
}

words! {
    pub struct Karst {
        nseed: u32,
        peaks: List<Peak>,
        grain: Vec2,
        joints: [Joint; 2],
        stretch: f32,
        rounded: bool,
        /// Before the blades are cut, and after.
        scale: [f32; 2],
        pale: Vec3,
    }
}

#[cfg(not(target_arch = "spirv"))]
impl Karst {
    pub fn new(seed: u64, nseed: u32, r: &mut Rng, heap: &mut Heap) -> Self {
        let az = r.angle();
        let grain = Vec2::new(az.cos(), az.sin());
        let mut peaks = Vec::new();
        let (stretch, rounded) = match control(Kind::Karst, seed, Control::Form).pick(&[Form::Forest, Form::Ridge, Form::Towers]) {
            Form::Forest => {
                let spread = r.range(3.4, 4.0);
                for _ in 0..20 + r.below(16) {
                    let a = r.angle();
                    let t = r.f().sqrt();
                    let center = Vec2::new(a.cos(), a.sin()) * t * spread;
                    peaks.push(Peak { center, height: r.range(3.0, 9.5) * (1.0 - 0.6 * t * t), radius: r.range(0.55, 1.05) });
                }
                (r.range(1.4, 2.6), false)
            }
            Form::Ridge => {
                let along = grain.perp().rotate(Vec2::from_angle(r.range(-0.5, 0.5)));
                let length = r.range(6.5, 8.0);
                for _ in 0..20 + r.below(10) {
                    let t = r.range(-1.0, 1.0);
                    let center = along * t * length + along.perp() * r.range(-1.0, 1.0) * (1.0 - 0.5 * t.abs());
                    peaks.push(Peak { center, height: r.range(3.0, 5.5) * (1.0 - 0.45 * t * t), radius: r.range(0.6, 1.1) });
                }
                (r.range(1.2, 2.0), false)
            }
            Form::Towers => {
                for _ in 0..4 + r.below(4) {
                    let a = r.angle();
                    let center = Vec2::new(a.cos(), a.sin()) * r.range(0.0, 4.0);
                    let height = r.range(5.0, 9.0);
                    peaks.push(Peak { center, height, radius: height * r.range(0.22, 0.3) });
                }
                (r.range(1.0, 1.3), true)
            }
        };
        let scale = steepness(&peaks, rounded, stretch);
        let cross = grain.perp().rotate(Vec2::from_angle(r.range(-0.3, 0.3)));
        Karst {
            nseed,
            peaks: heap.list(&peaks),
            grain,
            joints: [Joint { normal: grain, spacing: r.range(1.4, 2.4) }, Joint { normal: cross, spacing: r.range(2.0, 3.6) }],
            stretch,
            rounded,
            scale: [scale.0, scale.1],
            pale: Vec3::from(control(Kind::Karst, seed, Control::Palette).pick(&PALETTES)) * r.range(0.9, 1.1),
        }
    }
}

impl Karst {
    fn height(&self, w: &[u32], q: Vec2, stage: Stage) -> (f32, f32) {
        let mut h = 0.0f32;
        let mut dome = 0.0f32;
        for i in 0..self.peaks.len() {
            let p = self.peaks.get(w, i);
            let rel = q - p.center;
            let (along, across) = (rel.dot(self.grain) / (p.radius * self.stretch), rel.dot(self.grain.perp()).abs());
            let side = across / p.radius;
            let fall = if self.rounded { side * side } else { (across - CREST).max(0.0) / (p.radius - CREST) };
            h = h.max(p.height * (1.0 - along * along - fall).max(0.0));
            dome = dome.max(p.height * 0.65 * smoothstep(DOME_REACH, 0.0, Vec2::new(along, side).length()));
        }
        if stage < Stage::Structure {
            return (sink(dome), 1.0);
        }
        h = h.max(dome * 0.3) * (0.7 + 0.6 * ridged(Vec3::new(q.x, 0.0, q.y) * 0.45, 2, self.nseed ^ 7));
        let mut cleft = f32::MAX;
        for j in 0..2 {
            let Joint { normal, spacing } = self.joints[j];
            let s = q.dot(normal) / spacing + 0.3 * perlin(Vec3::new(q.x, j as f32 * 7.0, q.y) * 0.25, self.nseed ^ 77);
            let k = s.round();
            if unit(hash(k as i32, j as i32, 0, self.nseed ^ 0x0be4)) < 0.7 {
                cleft = cleft.min((s - k).abs() * spacing);
            }
        }
        if stage.has(Stage::Structure, 1) {
            h = h.min(0.25 * h + (cleft - 0.04).max(0.0) * CLEFT);
        }
        if stage.has(Stage::Weathering, 0) {
            let flute = ridged(Vec3::new(q.x, 0.0, q.y) * 3.4, 2, self.nseed ^ 99);
            h *= 0.72 + 0.28 * flute / RIDGED_MAX;
        }
        (sink(h), cleft)
    }

    fn scale(&self, stage: Stage) -> f32 {
        if stage < Stage::Structure {
            self.scale[0]
        } else {
            self.scale[1]
        }
    }
}

/// One over one more than the height map's steepest slope, from its peaks, the noise that scales them and its clefts, so
/// the field grows no faster than distance but at the flutes, which are left out: their walls are steeper.
#[cfg(not(target_arch = "spirv"))]
fn steepness(peaks: &[Peak], rounded: bool, stretch: f32) -> (f32, f32) {
    let steepest = |slope: &dyn Fn(&Peak) -> f32| 1.0 / (1.0 + peaks.iter().map(slope).fold(0.0, f32::max));
    let dome = |p: &Peak| p.height * 0.65 * 1.5 * 1.5 / (DOME_REACH * p.radius);
    let fall = |p: &Peak| Vec2::new(if rounded { 2.0 / p.radius } else { 1.0 / (p.radius - CREST) }, 2.0 / (stretch * p.radius)).length();
    let blade = |p: &Peak| p.height * (fall(p) * (0.7 + 0.6 * RIDGED_MAX) + 0.6) + CLEFT;
    (steepest(&dome), steepest(&blade))
}

impl Carve for Karst {
    fn carve(&self, w: &[u32], p: Vec3, stage: Stage) -> f32 {
        let (h, _) = self.height(w, xz(p), stage);
        let mut d = (p.y - h) * self.scale(stage);
        if stage >= Stage::Strata {
            // A groove that crosses flat rock at the ground would cut its edge into teeth.
            let band = (p.y * 1.3 + 0.2 * perlin(p * 0.4, self.nseed ^ 3)) % 1.0;
            let band = if band < 0.0 { band + 1.0 } else { band };
            // The groove's floor rises out of the band above it, so the field does not step where the band wraps.
            let groove = (1.0 - smoothstep(0.0, 0.08, band)).max(smoothstep(0.96, 1.0, band));
            d += 0.02 * groove * smoothstep(0.1, 0.5, p.y);
        }
        if stage.has(Stage::Weathering, 1) {
            d += 0.012 * grain(p, self.nseed);
        }
        d
    }
}

#[cfg(not(target_arch = "spirv"))]
impl Body for Karst {
    fn steepest(&self) -> Bound {
        // Measured: the grooves' slope adds to the height map's where they cross its steepest flanks.
        Bound::Measured(1.65)
    }

    fn surface(&self, w: &[u32], p: Vec3) -> Surface {
        let (h, cleft) = self.height(w, xz(p), Stage::Weathering);
        let mut c = self.pale * (0.8 + 0.25 * perlin(p * 0.6, self.nseed ^ 17));
        c *= 0.6 + 0.4 * smoothstep(0.0, 0.5, cleft);
        c *= 0.8 + 0.2 * smoothstep(-2.5, 0.0, p.y - h);
        Surface { color: c, lamination: 0.0, grain: 0.5, cracks: 0.15, fresh: 0.0 }
    }

    fn coats(&self) -> Coats {
        Coats { dust: 0.3, spalls: 0.5, lichen: 0.9, moss: 0.3, streaks: 1.4, stain: WATER, veins: 1.0, vein_width: (0.005, 0.025) }
    }

    fn extent(&self, w: &[u32]) -> (f32, f32) {
        let reach = self.peaks.iter(w).map(|p| p.center.length() + DOME_REACH * p.radius * self.stretch).fold(0.0, f32::max);
        (reach, self.peaks.iter(w).map(|p| p.height).fold(0.0, f32::max) * (0.7 + 0.6 * RIDGED_MAX))
    }

    fn scale(&self, stage: Stage) -> f32 {
        Karst::scale(self, stage)
    }

    fn debris(&self, _: &[u32]) -> Option<Debris> {
        None
    }
}
