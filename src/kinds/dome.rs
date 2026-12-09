use crate::noise::{perlin, worley};
use crate::shape::{apron, by_seed, dust, ellipsoid, grain, ground_tint, smax, smoothstep, warp, Lump, Rng, Scatter, Scree, Strata, TETRAHEDRON};
use crate::{Body, Stage, Surface};
use glam::{Mat3, Vec3};

const PALETTES: [[f32; 3]; 5] = [[0.66, 0.65, 0.62], [0.76, 0.58, 0.52], [0.80, 0.72, 0.50], [0.42, 0.42, 0.44], [0.60, 0.44, 0.32]];
const SHELLS: usize = 3;
const WARP: f32 = 0.7;
// Grooves and pits make the field steeper than distance; this brings it back under.
const SLOPE: f32 = 0.4;

#[derive(Clone, Copy)]
enum Form {
    Whaleback,
    HalfDome,
    Sugarloaf,
}

pub struct Dome {
    nseed: u32,
    rot: Mat3,
    center: Vec3,
    radii: Vec3,
    cut: Option<f32>,
    sheet: f32,
    joints: Vec<(Vec3, f32)>,
    base: Vec3,
    stain: Vec3,
}

impl Dome {
    pub fn new(seed: u64, nseed: u32, r: &mut Rng) -> Self {
        let form = by_seed(seed, &[Form::Whaleback, Form::HalfDome, Form::Sugarloaf]);
        let radii = match form {
            Form::Whaleback => Vec3::new(r.range(7.0, 9.0), r.range(4.0, 5.0), r.range(4.0, 5.2)),
            Form::HalfDome => Vec3::new(r.range(5.0, 6.5), r.range(6.5, 8.0), r.range(5.0, 6.5)),
            Form::Sugarloaf => Vec3::new(r.range(3.2, 4.0), r.range(8.0, 9.5), r.range(3.0, 3.8)),
        };
        let center = Vec3::new(0.0, -radii.y * r.range(0.1, 0.2), 0.0);
        // A half dome is what is left when a sheet as tall as the dome falls from one side: a sheer face, curved like the rest.
        let cut = matches!(form, Form::HalfDome).then(|| radii.x * r.range(0.05, 0.3));
        let mut joints = Vec::new();
        for _ in 0..1 + r.below(3) {
            let a = r.angle();
            joints.push((Vec3::new(a.cos(), 0.0, a.sin()), r.range(-0.6, 0.6) * radii.x.min(radii.z)));
        }
        let base = Vec3::from(by_seed(seed, &PALETTES)) * r.range(0.92, 1.06);
        Dome {
            nseed,
            rot: Mat3::from_rotation_y(r.angle()),
            center,
            radii,
            cut,
            sheet: r.range(0.35, 0.6),
            joints,
            base,
            stain: Vec3::new(0.62, 0.42, 0.26).lerp(Vec3::new(0.36, 0.33, 0.30), r.f()),
        }
    }

    fn local(&self, p: Vec3) -> Vec3 {
        self.rot.transpose() * p + warp(p, 0.12, self.nseed) * WARP - self.center
    }

    fn mass(&self, p: Vec3) -> f32 {
        let q = self.local(p);
        let mut d = ellipsoid(q, self.radii);
        if let Some(off) = self.cut {
            // The rim where the sheer face meets the curved back is worn round at the dome's own scale.
            d = smax(d, q.x - off, 0.6);
        }
        d
    }

    /// Sheets parallel to the surface, the outer ones broken away in patches: a ledge wherever one ends.
    fn sheeted(&self, p: Vec3) -> (f32, usize) {
        let m = self.mass(p);
        let mut d = m + self.sheet * SHELLS as f32;
        let mut outer = SHELLS;
        // Where a sheet broke away is decided on the surface and carried inward along its normal, so each
        // broken edge is a wall square to its sheet. Decided in space, the wall met the sheet at any angle, often a
        // grazing one, leaving an edge thinner than a cell that meshed as a row of teeth.
        let g = TETRAHEDRON.iter().fold(Vec3::ZERO, |acc, o| acc + *o * self.mass(p + *o * 0.05));
        let on_surface = p - g.normalize_or_zero() * m;
        for k in (0..SHELLS).rev() {
            let gone = -0.15 - 0.15 * k as f32 - perlin(on_surface * 0.16, self.nseed ^ (40 + k as u32));
            let shell = (m + self.sheet * k as f32).max(gone * 2.0);
            if shell < d {
                outer = k;
            }
            d = d.min(shell);
        }
        (d, outer)
    }

    fn field(&self, p: Vec3, stage: Stage) -> (f32, usize) {
        let (mut d, mut outer) = (self.mass(p), 0);
        if stage >= Stage::Strata {
            (d, outer) = self.sheeted(p);
        }
        if stage >= Stage::Structure {
            for (i, (n, off)) in self.joints.iter().enumerate() {
                let across = (p.dot(*n) - off + 0.4 * perlin(p * 0.2, self.nseed ^ (60 + i as u32))).abs();
                d += 0.22 * smoothstep(0.9, 0.0, across);
            }
        }
        if stage >= Stage::Weathering {
            let top = self.center.y + self.radii.y;
            let pits = smoothstep(0.55, 0.9, p.y / top) * smoothstep(0.45, 0.05, worley(p * 0.7, self.nseed ^ 71));
            d += 0.16 * pits + 0.012 * grain(p, self.nseed);
            d = apron(d, p, 1.0);
        }
        (d * SLOPE, outer)
    }
}

impl Body for Dome {
    fn carve(&self, p: Vec3, stage: Stage) -> f32 {
        self.field(p, stage).0
    }

    fn surface(&self, p: Vec3, n: Vec3) -> Surface {
        let (_, outer) = self.field(p, Stage::Weathering);
        let mut c = self.base * (0.88 + 0.2 * perlin(p * 0.5, self.nseed ^ 17));
        // The outermost sheet has weathered longest; a surface freshly bared by a fallen sheet is pale.
        c = c.lerp(self.stain, 0.35 * (1.0 - outer as f32 / SHELLS as f32));
        let streak = perlin(Vec3::new(p.x * 2.4, p.y * 0.12, p.z * 2.4), self.nseed ^ 31);
        c *= 1.0 - 0.5 * smoothstep(0.05, 0.5, streak) * smoothstep(0.75, 0.2, n.y) * smoothstep(0.3, 2.0, p.y);
        let lichen = smoothstep(0.1, 0.5, perlin(p * 0.9, self.nseed ^ 29)) * smoothstep(0.5, 0.9, n.y);
        c = c.lerp(Vec3::new(0.50, 0.52, 0.40), 0.4 * lichen);
        c = dust(c, self.base * 0.6 + Vec3::splat(0.3), p, n, 0.35);
        Surface { color: ground_tint(c, p), lamination: 0.0, grain: 0.45, cracks: 0.3 }
    }

    fn strata(&self) -> Option<&Strata> {
        None
    }

    fn extent(&self) -> (f32, f32) {
        (self.radii.x.max(self.radii.z) + WARP + 2.2, self.center.y + self.radii.y + WARP + 0.3)
    }

    fn scale(&self, _: Stage) -> f32 {
        SLOPE * self.radii.min_element() / self.radii.max_element()
    }

    fn scree(&self, r: &mut Rng, reach: f32) -> Scree {
        let count = 8 + r.below(10);
        Scree::scatter(
            r,
            self.nseed,
            Scatter {
                lump: Lump::Block,
                count,
                size: (0.2, 0.7),
                spread: 2.0,
                reach,
                inside: &|p| self.mass(p) < 0.0,
                color: &|r| self.base * r.range(0.8, 1.1),
            },
        )
    }
}
