use crate::cover::{Coats, VARNISH};
use crate::noise::{perlin, ridged};
use crate::shape::{by_seed, grain, rect, smax, smin, smoothstep, xz, Rng, Strata};
use crate::talus::{Debris, TALUS};
use crate::{Body, Stage, Surface};
use glam::{Vec2, Vec3};

const PALETTES: [[[f32; 3]; 3]; 5] = [
    [[0.80, 0.45, 0.28], [0.90, 0.72, 0.58], [0.70, 0.34, 0.22]],
    [[0.80, 0.78, 0.74], [0.92, 0.90, 0.86], [0.62, 0.58, 0.54]],
    [[0.74, 0.60, 0.46], [0.88, 0.82, 0.72], [0.62, 0.44, 0.34]],
    [[0.80, 0.66, 0.40], [0.90, 0.82, 0.62], [0.66, 0.50, 0.30]],
    [[0.84, 0.56, 0.36], [0.92, 0.84, 0.72], [0.76, 0.42, 0.30]],
];

#[derive(Clone, Copy)]
enum Form {
    /// One fin, cut through into a row of spires.
    Row,
    /// Two fins side by side, the back one lower: the edge of an amphitheatre stepping back.
    Fins,
    /// What is left when a fin has worn down to its stoutest spire.
    Tower,
}

// Bed relief and taper make the field change faster with height than distance does; this brings it back under.
const SLOPE: f32 = 0.35;
// Points within this many metres of a parting ease from one bed's width to the next, as a fraction of the bed.
const BLEND: f32 = 0.5;
// How steeply the wall's top climbs from a slot's floor toward the spires either side, least and most.
const CLIMB: (f32, f32) = (0.8, 2.5);

struct Spire {
    along: f32,
    /// Half the stretch of the fin it was cut from.
    span: f32,
    height: f32,
    /// Half its width along the fin and across it, at its foot, standing free.
    half: Vec2,
    capped: bool,
    phase: f32,
    /// The highest the wall's top climbs on it before it stands free.
    shoulder: f32,
}

/// Where the fin is cut through between two spires: down to `floor`, below which the wall stays whole.
struct Slot {
    along: f32,
    floor: f32,
    /// How steeply the wall's top climbs from the floor toward the spires either side.
    climb: f32,
    /// How deep a gully the slot runs down the wall's faces, as a fraction of the wall's width.
    gully: f32,
}

struct Fin {
    origin: Vec2,
    dir: Vec2,
    half_length: f32,
    half_width: f32,
    height: f32,
    bend: f32,
    spires: Vec<Spire>,
    slots: Vec<Slot>,
}

fn profile(height: f32, half_length: f32, along: f32) -> f32 {
    let end = (along / half_length).clamp(-1.0, 1.0);
    height * (1.0 - 0.15 * end * end)
}

/// A slab standing on its long axis, rounded at its ends, its faces worn back by `wear`; `above` is how far the point is
/// over its top.
fn slab(at: Vec2, half: Vec2, wear: f32, above: f32, k: f32) -> f32 {
    smax(rect(at, half, half.y) + wear, above, k)
}

pub struct Hoodoos {
    nseed: u32,
    fins: Vec<Fin>,
    strata: Strata,
    /// How far a soft bed pulls a spire's sides in, as a fraction of its width.
    neck: f32,
    cap_color: Vec3,
}

impl Fin {
    fn new(r: &mut Rng, origin: Vec2, dir: Vec2, count: usize, half_width: f32, height: f32) -> Self {
        let widths: Vec<f32> = (0..count).map(|_| 2.0 * half_width * r.range(0.6, 1.5)).collect();
        let half_length = widths.iter().sum::<f32>() * 0.5;
        // The bow from end to end is the same share of the fin's length however long it is.
        let bend = if count > 2 { r.range(-0.25, 0.25) / half_length } else { 0.0 };
        let mut start = -half_length;
        let mut spires = widths
            .iter()
            .map(|&w| {
                let along = start + w * 0.5;
                start += w;
                // Caps are one hard bed, so they stand level; a spire that lost its cap wears down faster and to a point.
                let capped = count == 1 || r.f() >= 0.25;
                let height = profile(height, half_length, along) * if capped { r.range(0.8, 1.0) } else { r.range(0.6, 0.85) };
                let half = Vec2::new(w * 0.5 * r.range(0.8, 1.0), half_width * r.range(0.6, 0.95));
                Spire { along, span: w * 0.5, height, half, capped, phase: r.range(0.0, 40.0), shoulder: 0.0 }
            })
            .collect::<Vec<_>>();
        let slots: Vec<Slot> = spires
            .windows(2)
            .map(|pair| {
                let low = pair[0].height.min(pair[1].height);
                let along = (pair[0].along + pair[0].half.x + pair[1].along - pair[1].half.x) * 0.5;
                let end = along / half_length;
                // Most notches are shallow and the wall runs on over them; a few cut deep, more of them toward its ends.
                let depth = 0.05 + 0.55 * r.f().powf(1.5) + 0.25 * end.powi(4);
                let floor = (low * (1.0 - depth.min(0.7))).max(0.3 * height);
                Slot { along, floor, climb: r.range(CLIMB.0, CLIMB.1), gully: r.range(0.15, 0.35) }
            })
            .collect();
        for (i, s) in spires.iter_mut().enumerate() {
            let floors = [i.checked_sub(1), Some(i)].into_iter().flatten().filter_map(|j| slots.get(j)).map(|t: &Slot| t.floor);
            let floor = floors.fold(0.0, f32::max);
            s.shoulder = floor + (s.height - 1.0 - floor).max(0.0) * r.range(0.2, 1.0);
        }
        Fin { origin, dir, half_length, half_width, height, bend, spires, slots }
    }

    fn local(&self, p: Vec3) -> Vec2 {
        let q = xz(p) - self.origin;
        let along = q.dot(self.dir);
        Vec2::new(along, q.dot(self.dir.perp()) - self.bend * along * along)
    }

    /// The fin as it stood before it was cut.
    fn block(&self, at: Vec2, y: f32, width: f32) -> f32 {
        slab(at, Vec2::new(self.half_length, self.half_width * width), 0.0, y - profile(self.height, self.half_length, at.x), 0.6)
    }

    /// The fin below its slots, whole from end to end, its faces drawn in by the soft beds and by a gully under each
    /// slot. Its top dips to each slot's floor and climbs toward the spires either side, no higher than their shoulders.
    fn wall(&self, at: Vec2, y: f32, width: f32, rills: f32) -> f32 {
        let dips = self.slots.iter().map(|s| s.floor + s.climb * (at.x - s.along).abs()).reduce(|a, b| smin(a, b, 0.5));
        let shoulders = self.spires.iter().map(|s| s.shoulder + CLIMB.1 * ((at.x - s.along).abs() - s.span).max(0.0)).fold(f32::INFINITY, f32::min);
        let top = dips.map_or(shoulders, |d| d.min(shoulders));
        let gully = self.slots.iter().map(|s| s.gully * (-((at.x - s.along) / 0.7).powi(2)).exp()).fold(0.0, f32::max);
        let half_width = self.half_width * width * (1.0 - gully);
        let (first, last) = (self.spires[0].along, self.spires[self.spires.len() - 1].along);
        let at = Vec2::new(at.x - (first + last) * 0.5, at.y);
        // Rills cut less than a third of the way in, so the wall never opens through.
        let wear = 0.3 * half_width * rills;
        slab(at, Vec2::new(((last - first) * 0.5 - 0.5 * half_width).max(0.0), half_width), wear, (y - top) / (1.0 + CLIMB.1 * CLIMB.1).sqrt(), 0.5)
    }
}

impl Hoodoos {
    pub fn new(seed: u64, nseed: u32, r: &mut Rng) -> Self {
        // Broadside to a viewer standing to the north-east, give or take, so a row does not hide behind itself.
        let az = 125f32.to_radians() + r.range(-0.6, 0.6);
        let dir = Vec2::new(az.cos(), az.sin());
        let height = r.range(8.0, 11.0);
        let (fins, neck) = match by_seed(seed, &[Form::Row, Form::Fins, Form::Tower]) {
            Form::Row => {
                let (count, half_width) = (8 + r.below(6) as usize, r.range(0.7, 1.0));
                (vec![Fin::new(r, Vec2::ZERO, dir, count, half_width, height)], r.range(0.38, 0.5))
            }
            Form::Fins => {
                let (half_width, count) = (r.range(0.7, 0.95), 5 + r.below(4) as usize);
                let front = Fin::new(r, -dir.perp() * half_width * 1.15, dir, count, half_width, height);
                let back_dir = (dir + dir.perp() * r.range(-0.12, 0.12)).normalize();
                let (shift, count, low) = (r.range(-1.0, 1.0), 5 + r.below(4) as usize, r.range(0.75, 0.9));
                let back = Fin::new(r, dir.perp() * half_width * 1.15 + dir * shift, back_dir, count, half_width, height * low);
                (vec![front, back], r.range(0.38, 0.5))
            }
            Form::Tower => {
                let (half_width, tall) = (r.range(1.3, 1.6), r.range(1.0, 1.15));
                (vec![Fin::new(r, Vec2::ZERO, dir, 1, half_width, height * tall)], r.range(0.5, 0.6))
            }
        };
        let palette = by_seed(seed, &PALETTES);
        let tilt = r.range(0.0, 0.04);
        let strata = Strata::new(r, nseed, tilt, (0.4, 1.1), palette);
        Hoodoos { nseed, fins, strata, neck, cap_color: Vec3::from(palette[1]).lerp(Vec3::splat(0.82), 0.4) }
    }

    fn softness(&self, p: Vec3) -> f32 {
        self.strata.smooth_softness(self.strata.coord(p), BLEND)
    }

    /// How much of a spire's top bed is its cap: the harder stone that sheltered it.
    fn cap(s: &Spire, y: f32) -> f32 {
        if s.capped {
            smoothstep(s.height - 1.0, s.height - 0.6, y)
        } else {
            0.0
        }
    }

    fn spire(&self, s: &Spire, at: Vec2, p: Vec3, soft: f32, rills: f32) -> f32 {
        let t = (p.y / s.height).clamp(0.0, 1.0);
        let cap = Self::cap(s, p.y);
        let taper = if s.capped { 1.0 - 0.2 * t } else { 1.0 - 0.7 * t * t };
        let neck = self.neck * soft * (1.0 - 0.5 * cap);
        let mut width = taper * (1.0 - neck);
        let rel = Vec2::new(at.x - s.along, at.y);
        let around = rel.normalize_or_zero();
        width *= 1.0 + 0.12 * perlin(Vec3::new(around.x * 1.3 + s.phase, p.y * 0.3, around.y * 1.3), self.nseed ^ 13);
        let width = width.max(0.18);
        let half = s.half * width;
        // A rounded rectangle rather than an ellipse: its distance grows by no more than its half widths do with height.
        let side = rect(rel, half, 0.8 * half.min_element());
        let top = s.height + if s.capped { 0.3 * perlin(Vec3::new(p.x * 0.6, s.phase, p.z * 0.6), self.nseed ^ 29) } else { 0.0 };
        // The cap is too hard to take rills.
        smax(side + 0.4 * half.min_element() * rills * (1.0 - cap), p.y - top, if s.capped { 0.35 } else { 0.8 })
    }

    fn fin(&self, fin: &Fin, p: Vec3, stage: Stage) -> f32 {
        let at = fin.local(p);
        if stage == Stage::Mass {
            return fin.block(at, p.y, 1.0);
        }
        let soft = self.softness(p);
        let width = 1.0 - self.neck * soft;
        if stage == Stage::Strata {
            return fin.block(at, p.y, width);
        }
        // Rain runs down the soft beds in rills.
        let rills = ridged(Vec3::new(p.x * 1.4, p.y * 0.12, p.z * 1.4), 3, self.nseed ^ 99) * (0.4 + 0.6 * soft);
        let spires = fin.spires.iter().map(|s| self.spire(s, at, p, soft, rills)).reduce(|a, b| smin(a, b, 0.4)).expect("a fin has a spire");
        if fin.slots.is_empty() {
            return spires;
        }
        // The wall's broad faces stand in the weather longer than a spire's, so its soft beds have retreated further.
        let recessed = (1.0 - 1.4 * self.neck * soft).max(0.35);
        smin(spires, fin.wall(at, p.y, recessed, rills), 0.5)
    }
}

impl Body for Hoodoos {
    fn carve(&self, p: Vec3, stage: Stage) -> f32 {
        let mut d = self.fins.iter().map(|f| self.fin(f, p, stage)).reduce(|a, b| smin(a, b, 0.5)).expect("hoodoos have a fin");
        if stage >= Stage::Weathering {
            d += 0.06 * grain(p, self.nseed);
        }
        d * SLOPE
    }

    fn surface(&self, p: Vec3) -> Surface {
        let (layer, _, _) = self.strata.layer_at(self.strata.coord(p));
        let c = self.strata.banded(p, layer);
        let cap = self
            .fins
            .iter()
            .flat_map(|f| {
                let at = f.local(p);
                f.spires.iter().map(move |s| Self::cap(s, p.y) * smoothstep(1.1, 0.8, ((at - Vec2::new(s.along, 0.0)) / s.half).length()))
            })
            .fold(0.0, f32::max);
        let pale = c.lerp(self.cap_color, 0.45) * (0.92 + 0.12 * perlin(p * 1.1, self.nseed ^ 19));
        Surface { color: c.lerp(pale, cap), lamination: 0.7 - 0.4 * cap, grain: 0.75, cracks: 0.1 + 0.3 * cap, fresh: 0.0 }
    }

    fn coats(&self) -> Coats {
        Coats { dust: 0.9, spalls: 0.3, lichen: 0.2, moss: 0.0, streaks: 0.45, stain: VARNISH, veins: 0.0, vein_width: (0.008, 0.03) }
    }

    fn strata(&self) -> Option<&Strata> {
        Some(&self.strata)
    }

    fn extent(&self) -> (f32, f32) {
        let reach = self
            .fins
            .iter()
            .map(|f| {
                let along = f.half_length + f.half_width;
                f.origin.length() + Vec2::new(along, f.half_width + f.bend.abs() * along * along).length() + 1.0
            })
            .fold(0.0, f32::max);
        (reach, self.fins.iter().map(|f| f.height).fold(0.0, f32::max) + 0.5)
    }

    fn scale(&self, _: Stage) -> f32 {
        SLOPE
    }

    fn debris(&self) -> Option<Debris> {
        Some(Debris { height: (0.18, 0.28), ..TALUS })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Along the middle of every fin, from the ground to a little below its lowest slot, there is rock: the wall below
    /// the spires has no hole through it and no spire stands apart from its neighbours down to the ground.
    #[test]
    fn spires_stand_on_one_unbroken_wall() {
        for seed in 0..24 {
            let (mut r, nseed) = crate::stream(seed);
            let h = Hoodoos::new(seed, nseed, &mut r);
            for fin in h.fins.iter().filter(|f| f.spires.len() > 1) {
                let floor = fin.slots.iter().map(|s| s.floor).fold(f32::INFINITY, f32::min);
                let (first, last) = (fin.spires[0].along, fin.spires[fin.spires.len() - 1].along);
                assert!(floor >= 0.3 * fin.height, "seed {seed}: a slot reaches down to {floor} m");
                for i in 0..=200 {
                    let along = first + (last - first) * i as f32 / 200.0;
                    let q = fin.origin + fin.dir * along + fin.dir.perp() * fin.bend * along * along;
                    for j in 0..=20 {
                        let y = (floor - 0.5) * j as f32 / 20.0;
                        let d = h.carve(Vec3::new(q.x, y, q.y), Stage::Weathering);
                        assert!(d < 0.0, "seed {seed}: open at {along:.2} m along the fin, {y:.2} m up ({d})");
                    }
                }
            }
        }
    }
}
