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

struct Spire {
    along: f32,
    height: f32,
    /// Half its width along the fin and across it, at its foot, standing free.
    half: Vec2,
    capped: bool,
    phase: f32,
    /// How far down the slots either side of it reach, the one toward the fin's start first: below them it is joined to
    /// its neighbours. The fin's ends have none.
    floors: [f32; 2],
}

struct Fin {
    origin: Vec2,
    dir: Vec2,
    half_length: f32,
    half_width: f32,
    height: f32,
    bend: f32,
    spacing: f32,
    spires: Vec<Spire>,
}

fn profile(height: f32, half_length: f32, along: f32) -> f32 {
    let end = (along / half_length).clamp(-1.0, 1.0);
    height * (1.0 - 0.15 * end * end)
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
        let spacing = 2.0 * half_width * r.range(0.85, 1.1);
        let half_length = spacing * count as f32 * 0.5;
        let bend = if count > 2 { r.range(-0.05, 0.05) } else { 0.0 };
        let mut spires = (0..count)
            .map(|i| {
                let along = -half_length + spacing * (i as f32 + 0.5 + r.range(-0.1, 0.1));
                // Caps are one hard bed, so they stand level; a spire that lost its cap wears down faster and to a point.
                let capped = count == 1 || r.f() >= 0.25;
                let height = profile(height, half_length, along) * if capped { r.range(0.97, 1.0) } else { r.range(0.75, 0.9) };
                let half = Vec2::new(spacing * 0.5 * r.range(1.05, 1.2), half_width * r.range(0.75, 0.9));
                Spire { along, height, half, capped, phase: r.range(0.0, 40.0), floors: [-height; 2] }
            })
            .collect::<Vec<_>>();
        for i in 1..count {
            let floor = spires[i - 1].height.min(spires[i].height) * r.range(0.42, 0.7);
            spires[i - 1].floors[1] = floor;
            spires[i].floors[0] = floor;
        }
        Fin { origin, dir, half_length, half_width, height, bend, spacing, spires }
    }

    fn local(&self, p: Vec3) -> Vec2 {
        let q = xz(p) - self.origin;
        let along = q.dot(self.dir);
        Vec2::new(along, q.dot(self.dir.perp()) - self.bend * along * along)
    }

    /// The fin as it stood before it was cut.
    fn wall(&self, at: Vec2, y: f32, width: f32) -> f32 {
        let half_width = self.half_width * width;
        smax(rect(at, Vec2::new(self.half_length, half_width), half_width), y - profile(self.height, self.half_length, at.x), 0.6)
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
                let (count, half_width) = (5 + r.below(5) as usize, r.range(0.7, 1.0));
                (vec![Fin::new(r, Vec2::ZERO, dir, count, half_width, height)], r.range(0.38, 0.5))
            }
            Form::Fins => {
                let (half_width, count) = (r.range(0.7, 0.95), 4 + r.below(3) as usize);
                let front = Fin::new(r, -dir.perp() * half_width * 1.15, dir, count, half_width, height);
                let back_dir = (dir + dir.perp() * r.range(-0.12, 0.12)).normalize();
                let (shift, count, low) = (r.range(-1.0, 1.0), 4 + r.below(3) as usize, r.range(0.75, 0.9));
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

    fn spire(&self, fin: &Fin, s: &Spire, at: Vec2, p: Vec3, soft: f32, flute: f32) -> f32 {
        let t = (p.y / s.height).clamp(0.0, 1.0);
        let cap = Self::cap(s, p.y);
        let taper = if s.capped { 1.0 - 0.2 * t } else { 1.0 - 0.7 * t * t };
        let neck = self.neck * soft * (1.0 - 0.5 * cap);
        let mut width = taper * (1.0 - neck);
        let rel = Vec2::new(at.x - s.along, at.y);
        let around = rel.normalize_or_zero();
        width *= 1.0 + 0.12 * perlin(Vec3::new(around.x * 1.3 + s.phase, p.y * 0.3, around.y * 1.3), self.nseed ^ 13);
        let joined = |floor: f32| smoothstep(floor + 1.2, floor - 0.8, p.y);
        let joined = joined(s.floors[0]) + (joined(s.floors[1]) - joined(s.floors[0])) * smoothstep(-0.3, 0.3, rel.x);
        let width = width.max(0.18);
        // Joined, a spire reaches past the slot's middle into its neighbour, still bulging and necking with the beds.
        let half = Vec2::new(s.half.x * width + joined * fin.spacing * (0.25 + 0.3 * width), s.half.y * width);
        // A rounded rectangle rather than an ellipse: its distance grows by no more than its half widths do with height.
        let side = rect(rel, half, 0.8 * half.min_element());
        let top = s.height + if s.capped { 0.3 * perlin(Vec3::new(p.x * 0.6, s.phase, p.z * 0.6), self.nseed ^ 29) } else { 0.0 };
        // Rain runs down the soft beds in rills; the cap is too hard to take them.
        smax(side + 0.4 * half.min_element() * flute * (0.4 + 0.6 * soft) * (1.0 - cap), p.y - top, if s.capped { 0.35 } else { 0.8 })
    }

    fn fin(&self, fin: &Fin, p: Vec3, stage: Stage) -> f32 {
        let at = fin.local(p);
        if stage == Stage::Mass {
            return fin.wall(at, p.y, 1.0);
        }
        let soft = self.softness(p);
        let wall = fin.wall(at, p.y, 1.0 - self.neck * soft);
        if stage == Stage::Strata {
            return wall;
        }
        let flute = ridged(Vec3::new(p.x * 1.4, p.y * 0.12, p.z * 1.4), 3, self.nseed ^ 99);
        fin.spires.iter().map(|s| self.spire(fin, s, at, p, soft, flute)).reduce(|a, b| smin(a, b, 0.4)).expect("a fin has a spire")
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
                let along = f.half_length + f.spacing;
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
