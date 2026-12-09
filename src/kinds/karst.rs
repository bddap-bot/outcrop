use crate::noise::{fbm, hash, perlin, ridged, unit};
use crate::shape::{ground_tint, sink, smoothstep, xz, Rng, Scree, Strata};
use crate::{Body, Stage, Surface};
use glam::{Vec2, Vec3};

const RIDGED_MAX: f32 = 0.75;
const DOME_REACH: f32 = 2.2;

struct Peak {
    center: Vec2,
    height: f32,
    radius: f32,
}

pub struct Karst {
    nseed: u32,
    peaks: Vec<Peak>,
    grain: Vec2,
    joints: [(Vec2, f32); 2],
    stretch: f32,
    pale: Vec3,
}

impl Karst {
    pub fn new(nseed: u32, r: &mut Rng) -> Self {
        let az = r.angle();
        let grain = Vec2::new(az.cos(), az.sin());
        let mut peaks = Vec::new();
        let spread = r.range(3.0, 4.5);
        for _ in 0..20 + r.below(16) {
            let a = r.angle();
            let t = r.f().sqrt();
            let center = Vec2::new(a.cos(), a.sin()) * t * spread;
            peaks.push(Peak { center, height: r.range(3.0, 9.5) * (1.0 - 0.6 * t * t), radius: r.range(0.55, 1.05) });
        }
        let cross = grain.perp().rotate(Vec2::from_angle(r.range(-0.3, 0.3)));
        Karst {
            nseed,
            peaks,
            grain,
            joints: [(grain, r.range(1.4, 2.4)), (cross, r.range(2.0, 3.6))],
            stretch: r.range(1.4, 2.6),
            pale: Vec3::new(0.56, 0.57, 0.56) * r.range(0.8, 1.1),
        }
    }

    fn height(&self, q: Vec2, stage: Stage) -> (f32, f32) {
        let mut h = 0.0f32;
        let mut dome = 0.0f32;
        for p in &self.peaks {
            let rel = q - p.center;
            let (along, side) = (rel.dot(self.grain) / (p.radius * self.stretch), rel.dot(self.grain.perp()).abs() / p.radius);
            h = h.max(p.height * (1.0 - along * along - side).max(0.0));
            dome = dome.max(p.height * 0.75 * smoothstep(DOME_REACH, 0.0, Vec2::new(along, side).length()));
        }
        if stage < Stage::Structure {
            return (sink(dome), 1.0);
        }
        h = h.max(dome * 0.3) * (0.7 + 0.6 * ridged(Vec3::new(q.x, 0.0, q.y) * 0.45, 2, self.nseed ^ 7));
        let mut cleft = f32::MAX;
        for (j, (normal, spacing)) in self.joints.iter().enumerate() {
            let s = q.dot(*normal) / spacing + 0.3 * perlin(Vec3::new(q.x, j as f32 * 7.0, q.y) * 0.25, self.nseed ^ 77);
            let k = s.round();
            if unit(hash(k as i32, j as i32, 0, self.nseed ^ 0x0be4)) < 0.7 {
                cleft = cleft.min((s - k).abs() * spacing);
            }
        }
        h = h.min(0.25 * h + (cleft - 0.04).max(0.0) * 7.0);
        if stage >= Stage::Weathering {
            let flute = ridged(Vec3::new(q.x, 0.0, q.y) * 3.4, 2, self.nseed ^ 99);
            h *= 0.72 + 0.28 * flute / RIDGED_MAX;
        }
        (sink(h), cleft)
    }
}

impl Body for Karst {
    fn carve(&self, p: Vec3, stage: Stage) -> f32 {
        let (h, _) = self.height(xz(p), stage);
        let mut d = (p.y - h) * self.scale(stage);
        if stage >= Stage::Strata {
            d += 0.02 * (1.0 - smoothstep(0.0, 0.08, (p.y * 1.3 + 0.2 * perlin(p * 0.4, self.nseed ^ 3)).rem_euclid(1.0)));
        }
        if stage >= Stage::Weathering {
            d += 0.012 * fbm(p * 3.0, 3, self.nseed ^ 5);
        }
        d
    }

    fn surface(&self, p: Vec3, n: Vec3) -> Surface {
        let (h, cleft) = self.height(xz(p), Stage::Weathering);
        let mut c = self.pale * (0.8 + 0.25 * perlin(p * 0.6, self.nseed ^ 17));
        let streak = perlin(Vec3::new(p.x * 3.2, p.y * 0.15, p.z * 3.2), self.nseed ^ 31);
        c *= 1.0 - 0.55 * smoothstep(-0.1, 0.5, streak);
        c *= 0.6 + 0.4 * smoothstep(0.0, 0.5, cleft);
        c *= 0.8 + 0.2 * smoothstep(-2.5, 0.0, p.y - h);
        c = c.lerp(Vec3::new(0.42, 0.44, 0.30), 0.35 * smoothstep(0.5, 0.95, n.y) * smoothstep(0.0, 0.4, perlin(p * 0.9, self.nseed ^ 29)));
        Surface { color: ground_tint(c, p), lamination: 0.0, grain: 0.5, cracks: 0.15 }
    }

    fn strata(&self) -> Option<&Strata> {
        None
    }

    fn extent(&self) -> (f32, f32) {
        let reach = self.peaks.iter().map(|p| p.center.length() + DOME_REACH * p.radius * self.stretch).fold(0.0, f32::max);
        (reach, self.peaks.iter().map(|p| p.height).fold(0.0, f32::max) * (0.7 + 0.6 * RIDGED_MAX))
    }

    // Blade walls climb about eight metres per metre; the field must not.
    fn scale(&self, stage: Stage) -> f32 {
        if stage < Stage::Structure {
            0.3
        } else {
            0.12
        }
    }

    fn scree(&self, _: &mut Rng, _: f32) -> Scree {
        Scree::none()
    }
}
