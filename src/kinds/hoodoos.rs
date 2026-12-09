use crate::noise::{fbm, perlin, ridged};
use crate::shape::{apron, by_seed, dust, ellipsoid, ground_tint, smax, smin, smoothstep, xz, Lump, Rng, Scatter, Scree, Strata};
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
    Row,
    Cluster,
    Giant,
}
// A radius that changes with height makes the field steeper than distance; this brings it back under.
const SLOPE: f32 = 0.5;
const WANDER: f32 = 0.7;
// A neck thinner than this fraction of the spire's base pinches off and leaves its cap in the air.
const MIN_NECK: f32 = 0.22;

struct Spire {
    base: Vec2,
    height: f32,
    radius: f32,
    cap: Option<Cap>,
    phase: f32,
}

struct Cap {
    radius: f32,
    thickness: f32,
    shift: Vec2,
}

pub struct Hoodoos {
    nseed: u32,
    spires: Vec<Spire>,
    ridge: Vec2,
    ridge_half: Vec3,
    strata: Strata,
    cap_color: Vec3,
}

impl Hoodoos {
    pub fn new(seed: u64, nseed: u32, r: &mut Rng) -> Self {
        let az = r.angle();
        let ridge = Vec2::new(az.cos(), az.sin());
        let spire = |r: &mut Rng, base: Vec2, height: f32, radius: (f32, f32)| {
            let radius = r.range(radius.0, radius.1);
            // A spire whose cap fell long ago has weathered to a point.
            let cap = (r.f() >= 0.25).then(|| {
                let shift = r.angle();
                Cap {
                    radius: radius * r.range(0.4, 0.75),
                    thickness: r.range(0.3, 0.8),
                    shift: Vec2::new(shift.cos(), shift.sin()) * radius * r.range(0.0, 0.25),
                }
            });
            Spire { base, height, radius, cap, phase: r.range(0.0, 40.0) }
        };
        let mut spires = Vec::new();
        let ridge_half = match by_seed(seed, &[Form::Row, Form::Cluster, Form::Giant]) {
            Form::Row => {
                let count = 4 + r.below(5);
                let length = 1.05 * count as f32;
                for i in 0..count {
                    let along = (i as f32 + 0.5) / count as f32 * 2.0 - 1.0;
                    let base = ridge * (along * length + r.range(-0.5, 0.5)) + ridge.perp() * r.range(-1.1, 1.1);
                    let height = r.range(5.0, 11.0) * (1.0 - 0.3 * along.abs());
                    spires.push(spire(r, base, height, (0.75, 1.25)));
                }
                Vec3::new(length + 1.5, r.range(1.2, 2.6), r.range(1.6, 2.4))
            }
            Form::Cluster => {
                for _ in 0..6 + r.below(5) {
                    let a = r.angle();
                    let t = r.f().sqrt();
                    let base = Vec2::new(a.cos(), a.sin()) * t * 3.2;
                    let height = r.range(3.5, 9.0) * (1.0 - 0.35 * t);
                    spires.push(spire(r, base, height, (0.6, 1.0)));
                }
                let across = r.range(3.2, 4.2);
                Vec3::new(across, r.range(1.5, 3.0), across * r.range(0.8, 1.0))
            }
            Form::Giant => {
                let height = r.range(8.5, 11.0);
                spires.push(spire(r, Vec2::ZERO, height, (2.1, 2.6)));
                for _ in 0..1 + r.below(3) {
                    let a = r.angle();
                    let base = Vec2::new(a.cos(), a.sin()) * r.range(2.4, 3.6);
                    let height = r.range(2.5, 5.0);
                    spires.push(spire(r, base, height, (0.6, 0.9)));
                }
                Vec3::new(r.range(3.0, 3.8), r.range(1.0, 1.8), r.range(2.4, 3.0))
            }
        };
        let palette = by_seed(seed, &PALETTES);
        let tilt = r.range(0.0, 0.12);
        let strata = Strata::new(r, nseed, tilt, (0.3, 1.1), palette);
        Hoodoos { nseed, spires, ridge, ridge_half, strata, cap_color: Vec3::from(palette[2]).lerp(Vec3::splat(0.5), 0.6) * r.range(0.8, 1.05) }
    }

    fn capped(&self, s: &Spire, p: Vec3) -> f32 {
        s.cap.as_ref().map_or(0.0, |c| smoothstep(s.height - c.thickness - 0.3, s.height - c.thickness, p.y))
    }

    fn cap_axis(&self, s: &Spire, c: &Cap, stage: Stage) -> Vec2 {
        self.axis(s, s.height, stage) + c.shift
    }

    fn axis(&self, s: &Spire, y: f32, stage: Stage) -> Vec2 {
        if stage < Stage::Structure {
            return s.base;
        }
        let wander = Vec2::new(perlin(Vec3::new(s.phase, y * 0.3, 0.0), self.nseed), perlin(Vec3::new(0.0, y * 0.3, s.phase), self.nseed));
        s.base + wander * WANDER * (y / s.height).clamp(0.0, 1.0)
    }

    fn spire(&self, s: &Spire, p: Vec3, soft: f32, flute: f32, stage: Stage) -> f32 {
        let t = (p.y / s.height).clamp(0.0, 1.0);
        let taper = if s.cap.is_some() { 0.5 } else { 0.8 };
        let mut radius = s.radius * (1.0 - taper * smoothstep(0.0, 1.0, t));
        if stage >= Stage::Strata {
            radius *= 1.0 - 0.45 * soft;
        }
        radius = (radius * (1.0 - 0.45 * flute * (0.35 + 0.65 * soft))).max(MIN_NECK * s.radius);
        let rel = xz(p) - self.axis(s, p.y, stage);
        if stage >= Stage::Structure {
            let around = rel.normalize_or_zero();
            radius *= 1.0 + 0.18 * perlin(Vec3::new(around.x * 1.4 + s.phase, p.y * 0.35, around.y * 1.4), self.nseed ^ 13);
        }
        let mut d = smax(rel.length() - radius, p.y - s.height, 0.25);
        if let Some(c) = s.cap.as_ref().filter(|_| stage >= Stage::Strata) {
            let across = (xz(p) - self.cap_axis(s, c, stage)).length() - c.radius;
            let up = (p.y - (s.height - c.thickness * 0.5)).abs() - c.thickness * 0.5;
            d = smin(d, smax(across, up, 0.12), 0.15);
        }
        d * SLOPE
    }

    fn mass(&self, p: Vec3, stage: Stage) -> f32 {
        let soft = self.strata.smooth_softness(self.strata.coord(p), 0.4);
        let q = xz(p);
        let local = Vec3::new(q.dot(self.ridge), p.y, q.dot(self.ridge.perp())) / self.ridge_half;
        let mut d = ellipsoid(local * self.ridge_half, self.ridge_half) * SLOPE;
        let mut flute = 0.0;
        if stage >= Stage::Strata {
            d += 0.25 * soft;
        }
        if stage >= Stage::Structure {
            d += 0.35 * ridged(Vec3::new(p.x * 0.9, p.y * 0.2, p.z * 0.9), 3, self.nseed ^ 97) * SLOPE;
            flute = ridged(Vec3::new(p.x * 1.7, p.y * 0.14, p.z * 1.7), 3, self.nseed ^ 99);
        }
        for s in &self.spires {
            d = smin(d, self.spire(s, p, soft, flute, stage), 0.7);
        }
        d
    }
}

impl Body for Hoodoos {
    fn carve(&self, p: Vec3, stage: Stage) -> f32 {
        let mut d = self.mass(p, stage);
        if stage >= Stage::Weathering {
            d += 0.035 * fbm(p * 3.0, 4, self.nseed ^ 5);
            d = apron(d, p, 1.5);
        }
        d
    }

    fn surface(&self, p: Vec3, n: Vec3) -> Surface {
        let (layer, _, _) = self.strata.layer_at(self.strata.coord(p));
        let mut c = self.strata.banded(p, layer);
        let mut cap = 0.0f32;
        for s in &self.spires {
            let Some(c) = &s.cap else { continue };
            let around = (xz(p) - self.cap_axis(s, c, Stage::Weathering)).length();
            let on_this_spire = smoothstep(c.radius + 0.5, c.radius + 0.2, around) * smoothstep(s.height + 0.5, s.height + 0.2, p.y);
            cap = cap.max(on_this_spire * self.capped(s, p));
        }
        c = c.lerp(self.cap_color * (0.9 + 0.2 * perlin(p * 1.1, self.nseed ^ 19)), cap);
        let rill = perlin(Vec3::new(p.x * 3.0, p.y * 0.2, p.z * 3.0), self.nseed ^ 31);
        c *= 1.0 - 0.15 * smoothstep(0.1, 0.6, rill);
        c = dust(c, self.strata.base_color() * 0.5 + Vec3::splat(0.4), p, n, 0.5);
        Surface { color: ground_tint(c, p), lamination: 0.7 - 0.5 * cap, grain: 0.75, cracks: 0.1 + 0.3 * cap }
    }

    fn strata(&self) -> Option<&Strata> {
        Some(&self.strata)
    }

    fn extent(&self) -> (f32, f32) {
        let reach = self.spires.iter().map(|s| s.base.length() + s.radius + WANDER).fold(self.ridge_half.x, f32::max);
        (reach + 3.0, self.spires.iter().map(|s| s.height).fold(0.0, f32::max) + 0.3)
    }

    fn scale(&self, _: Stage) -> f32 {
        SLOPE
    }

    fn scree(&self, r: &mut Rng, reach: f32) -> Scree {
        let count = 10 + r.below(14);
        Scree::scatter(
            r,
            self.nseed,
            Scatter {
                lump: Lump::Block,
                count,
                size: (0.1, 0.32),
                spread: 2.5,
                reach,
                inside: &|p| self.mass(p, Stage::Mass) < 0.0,
                color: &|r| self.strata.random_color(r),
            },
        )
    }
}
