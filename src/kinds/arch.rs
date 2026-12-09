use crate::noise::{fbm, perlin, worley};
use crate::shape::{apron, by_seed, dust, ground_tint, rounded_box, smax, smin, smoothstep, warp, Lump, Rng, Scatter, Scree, Strata};
use crate::{Body, Stage, Surface};
use glam::{Mat3, Vec2, Vec3};

const PALETTES: [[[f32; 3]; 3]; 5] = [
    [[0.68, 0.30, 0.16], [0.80, 0.46, 0.27], [0.86, 0.66, 0.48]],
    [[0.86, 0.80, 0.68], [0.93, 0.89, 0.80], [0.74, 0.62, 0.48]],
    [[0.78, 0.60, 0.42], [0.88, 0.76, 0.58], [0.66, 0.40, 0.26]],
    [[0.72, 0.50, 0.48], [0.84, 0.70, 0.64], [0.58, 0.38, 0.40]],
    [[0.50, 0.30, 0.27], [0.64, 0.46, 0.40], [0.40, 0.24, 0.22]],
];

#[derive(Clone, Copy)]
enum Form {
    Span,
    Tall,
    Bridge,
}
const WARP: f32 = 0.9;
// An arch seen end-on reads as a wall, so it faces the viewer's default camera (azimuth 35°) to show its opening; a
// scene turns it where it places it.
const FACING: f32 = 0.96;
// Thinner than this and the cavities and scoops, which each take up to a third of a metre, can cut the span through.
const MIN_SPAN: f32 = 1.3;
const MIN_WALL: f32 = 0.7;

struct Lobe {
    center: Vec3,
    half: Vec3,
    rot: Mat3,
}

struct Opening {
    center: Vec3,
    radii: Vec2,
}

pub struct Arch {
    nseed: u32,
    rot: Mat3,
    half: Vec3,
    lobes: Vec<Lobe>,
    openings: Vec<Opening>,
    strata: Strata,
    cavities: f32,
}

impl Arch {
    pub fn new(seed: u64, nseed: u32, r: &mut Rng) -> Self {
        let form = by_seed(seed, &[Form::Span, Form::Tall, Form::Bridge]);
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
        let palette = by_seed(seed, &PALETTES);
        let tilt = r.range(0.0, 0.14);
        let strata = Strata::new(r, nseed, tilt, (0.25, 0.9), palette);
        Arch { nseed, rot: Mat3::from_rotation_y(FACING + r.range(-0.3, 0.3)), half, lobes, openings, strata, cavities: r.range(0.5, 1.0) }
    }

    fn mass(&self, p: Vec3) -> f32 {
        let pw = self.rot.transpose() * p + warp(p, 0.22, self.nseed) * WARP;
        let mut d = f32::MAX;
        for l in &self.lobes {
            let local = l.rot.transpose() * (pw - l.center);
            let taper = 1.0 + 0.35 * smoothstep(-l.half.y, l.half.y, local.y);
            d = smin(d, rounded_box(local * Vec3::new(1.0, 1.0, taper), l.half, l.half.min_element() * 0.85) / taper, 1.1);
        }
        for o in &self.openings {
            let rel = pw - o.center;
            let k = Vec2::new(rel.x / o.radii.x, rel.y / o.radii.y).length();
            d = smax(d, (1.0 - k) * o.radii.min_element(), 0.45);
        }
        d
    }
}

impl Body for Arch {
    fn carve(&self, p: Vec3, stage: Stage) -> f32 {
        let mut d = self.mass(p);
        if stage < Stage::Strata {
            return d;
        }
        let soft = self.strata.smooth_softness(self.strata.coord(p), 0.45);
        d += 0.2 * soft.powf(1.5);
        if stage >= Stage::Structure {
            let patch = smoothstep(-0.05, 0.3, perlin(p * 0.35, self.nseed ^ 61));
            let cells = worley(p * Vec3::new(1.5, 2.3, 1.5), self.nseed ^ 67);
            d += 0.3 * self.cavities * soft * patch * smoothstep(0.55, 0.15, cells);
            let scoop = worley(p * 0.42, self.nseed ^ 71);
            d += 0.28 * smoothstep(0.5, 0.1, scoop) * smoothstep(0.1, 0.4, perlin(p * 0.2, self.nseed ^ 73));
        }
        if stage >= Stage::Weathering {
            d += 0.02 * fbm(p * 3.0, 4, self.nseed ^ 5);
            d = apron(d, p, 1.1);
        }
        d
    }

    fn surface(&self, p: Vec3, n: Vec3) -> Surface {
        let (layer, _, _) = self.strata.layer_at(self.strata.coord(p));
        let mut c = self.strata.banded(p, layer);
        let streak = perlin(Vec3::new(p.x * 2.2, p.y * 0.18, p.z * 2.2), self.nseed ^ 31);
        c *= 1.0 - 0.45 * smoothstep(0.1, 0.55, streak) * smoothstep(0.35, -0.2, n.y) * smoothstep(0.3, 2.0, p.y);
        c = dust(c, self.strata.base_color() * 0.4 + Vec3::splat(0.42), p, n, 0.6);
        Surface { color: ground_tint(c, p), lamination: 0.9, grain: 0.35, cracks: 0.12 }
    }

    fn strata(&self) -> Option<&Strata> {
        Some(&self.strata)
    }

    fn extent(&self) -> (f32, f32) {
        (self.half.x + 2.7 + WARP + 1.5, self.half.y * 2.0 + WARP)
    }

    fn scree(&self, r: &mut Rng, reach: f32) -> Scree {
        let count = 6 + r.below(8);
        Scree::scatter(
            r,
            self.nseed,
            Scatter {
                lump: Lump::Block,
                count,
                size: (0.12, 0.4),
                spread: 1.5,
                reach,
                inside: &|p| self.mass(p) < 0.0,
                color: &|r| self.strata.random_color(r),
            },
        )
    }
}
