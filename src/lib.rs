mod kinds;
mod mesh;
mod noise;
mod shape;

use glam::Vec3;
pub use mesh::{generate, write_obj, Mesh, Timings, Vertex};
use shape::{bury, Rng, Scree, Strata};

/// WGSL for the relief below the mesh cell. `detail(position, normal, vertex_detail, bed_normal, footprint)` takes a
/// fragment's world position, geometric normal and interpolated `Vertex::detail`, `Formation::bed_normal`, and the
/// width of a pixel there in metres; it returns the perturbed normal and an albedo factor. It declares no bindings.
pub const DETAIL_WGSL: &str = include_str!("detail.wgsl");

pub const GROUND_COLOR: [f32; 3] = [shape::GROUND.x, shape::GROUND.y, shape::GROUND.z];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Butte,
    Cuesta,
    Tor,
    Columns,
    Arch,
    Hoodoos,
    Karst,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Butte, Kind::Cuesta, Kind::Tor, Kind::Columns, Kind::Arch, Kind::Hoodoos, Kind::Karst];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Butte => "butte",
            Kind::Cuesta => "cuesta",
            Kind::Tor => "tor",
            Kind::Columns => "columns",
            Kind::Arch => "arch",
            Kind::Hoodoos => "hoodoos",
            Kind::Karst => "karst",
        }
    }

    pub fn named(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Mass = 1,
    Strata = 2,
    Structure = 3,
    Weathering = 4,
}

impl Stage {
    pub const ALL: [Stage; 4] = [Stage::Mass, Stage::Strata, Stage::Structure, Stage::Weathering];

    pub fn numbered(n: u32) -> Option<Stage> {
        Stage::ALL.into_iter().find(|s| *s as u32 == n)
    }
}

struct Surface {
    color: Vec3,
    lamination: f32,
    grain: f32,
    cracks: f32,
}

trait Body: Send + Sync {
    fn carve(&self, p: Vec3, stage: Stage) -> f32;
    /// Only asked of the finished rock: colour is the last thing weathering does.
    fn surface(&self, p: Vec3, n: Vec3) -> Surface;
    fn strata(&self) -> Option<&Strata>;
    /// How far the rock reaches from the vertical axis, and how high.
    fn extent(&self) -> (f32, f32);
    fn scree(&self, r: &mut Rng, reach: f32) -> Scree;
    /// The least the field grows per metre away from the rock. Under 1 for kinds that scale a steep field down: there
    /// it is the growth above level rock, while steep walls still grow at about 1.
    fn scale(&self, _: Stage) -> f32 {
        1.0
    }
}

pub struct Formation {
    pub seed: u64,
    pub kind: Kind,
    body: Box<dyn Body>,
    scree: Scree,
    bounds: (Vec3, Vec3),
}

impl Formation {
    pub fn new(seed: u64) -> Self {
        Self::of_kind(Kind::ALL[(seed % Kind::ALL.len() as u64) as usize], seed)
    }

    pub fn of_kind(kind: Kind, seed: u64) -> Self {
        let mut r = Rng(seed.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ 0x5eed);
        let nseed = r.next() as u32;
        let body: Box<dyn Body> = match kind {
            Kind::Butte | Kind::Cuesta | Kind::Tor => Box::new(kinds::jointed::Jointed::new(kind, nseed, &mut r)),
            Kind::Columns => Box::new(kinds::columns::Columns::new(nseed, &mut r)),
            Kind::Arch => Box::new(kinds::arch::Arch::new(nseed, &mut r)),
            Kind::Hoodoos => Box::new(kinds::hoodoos::Hoodoos::new(nseed, &mut r)),
            Kind::Karst => Box::new(kinds::karst::Karst::new(nseed, &mut r)),
        };
        let (reach, top) = body.extent();
        let scree = body.scree(&mut r, reach);
        let reach = reach.max(scree.reach()) + 0.6;
        Formation { seed, kind, body, scree, bounds: (Vec3::new(-reach, -0.6, -reach), Vec3::new(reach, top + 0.6, reach)) }
    }

    /// Negative inside the rock, positive outside, growing by between `scale` and 1 per metre away from it.
    pub fn eval(&self, p: Vec3, stage: Stage) -> f32 {
        let d = self.body.carve(p, stage);
        bury(if stage >= Stage::Weathering { self.scree.add(d, p) } else { d }, p)
    }

    pub fn scale(&self, stage: Stage) -> f32 {
        self.body.scale(stage)
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.bounds
    }

    pub fn bed_normal(&self) -> Vec3 {
        self.body.strata().map_or(Vec3::Y, |s| s.normal)
    }

    fn bed(&self, p: Vec3) -> f32 {
        self.body.strata().map_or(p.y, |s| s.coord(p))
    }

    fn surface(&self, p: Vec3, n: Vec3) -> Surface {
        let mut s = self.body.surface(p, n);
        if let Some(c) = self.scree.color_at(self.body.carve(p, Stage::Weathering), p) {
            s.color = c;
        }
        s
    }
}
