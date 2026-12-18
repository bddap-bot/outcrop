#![cfg_attr(target_arch = "spirv", no_std)]
// The GPU build compiles only what the field needs out of a crate written for the CPU.
#![cfg_attr(target_arch = "spirv", allow(dead_code, unused_imports))]

#[cfg(not(target_arch = "spirv"))]
mod cover;
#[cfg(feature = "gpu")]
mod gpu;
mod kinds;
#[cfg(not(target_arch = "spirv"))]
mod lod;
#[cfg(not(target_arch = "spirv"))]
mod mesh;
mod noise;
#[cfg(not(target_arch = "spirv"))]
mod setting;
#[cfg(target_arch = "spirv")]
pub mod shader;
#[cfg(feature = "gpu")]
mod shader;
mod shape;
mod talus;
#[cfg(test)]
mod thin;
mod words;

#[cfg(not(target_arch = "spirv"))]
use cover::{Coats, Cover, Exposure};
#[cfg(not(target_arch = "spirv"))]
pub use cover::{Layer, Layers, NO_VEIN};
use glam::{Vec2, Vec3};
#[cfg(feature = "gpu")]
pub use gpu::{Gpu, Points};
#[cfg(not(target_arch = "spirv"))]
pub use lod::{levels, write_glb, Level, Maps};
#[cfg(not(target_arch = "spirv"))]
pub use mesh::{generate, write_obj, Mesh, Sampled, Sampler, Timings, Vertex};
#[cfg(not(target_arch = "spirv"))]
pub use setting::{setting, EXTENT};
use shape::bury;
#[cfg(not(target_arch = "spirv"))]
use shape::{Rng, Strata};
#[cfg(target_arch = "spirv")]
#[allow(unused_imports)]
use spirv_std::num_traits::Float;
use talus::Talus;
#[cfg(not(target_arch = "spirv"))]
use talus::{Debris, Fallen};
use words::{words, Maybe, Words};

/// WGSL for what lies below the mesh cell. `detail(position, normal, vertex_detail, bed_normal, footprint)` takes a
/// fragment's world position, geometric normal and interpolated `Vertex::detail`, `Formation::bed_normal`, and the
/// width of a pixel there in metres; it returns the perturbed normal and an albedo factor. `coat(position, albedo,
/// vertex_cover, footprint)` takes the rock's linear albedo and the interpolated `Vertex::cover`, and returns the albedo
/// under the layers drawn per pixel and how far to smooth the normal back towards the geometric one; it reads screen
/// derivatives, so call it in uniform control flow. It declares no bindings.
pub const DETAIL_WGSL: &str = include_str!("detail.wgsl");

/// The azimuth, in degrees, the default camera stands at, and a kind with one face turns it toward.
pub const FRONT: f32 = 35.0;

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
    Dome,
}

impl Kind {
    pub const ALL: [Kind; 8] = [Kind::Butte, Kind::Cuesta, Kind::Tor, Kind::Columns, Kind::Arch, Kind::Hoodoos, Kind::Karst, Kind::Dome];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Butte => "butte",
            Kind::Cuesta => "cuesta",
            Kind::Tor => "tor",
            Kind::Columns => "columns",
            Kind::Arch => "arch",
            Kind::Hoodoos => "hoodoos",
            Kind::Karst => "karst",
            Kind::Dome => "dome",
        }
    }

    pub fn named(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }
}

/// How far a formation is built: every term of the stages before its number, and the first `terms` of that stage's, in
/// the order its `carve` adds them. Stages compare by number alone, so a partial stage is that stage. One word, the
/// number in its low byte and the terms above it, as the GPU reads it.
#[derive(Clone, Copy)]
pub struct Stage(u32);

const EVERY_TERM: u32 = 0xff_ffff;

#[allow(non_upper_case_globals)]
impl Stage {
    pub const Mass: Stage = Stage(1 | EVERY_TERM << 8);
    pub const Strata: Stage = Stage(2 | EVERY_TERM << 8);
    pub const Structure: Stage = Stage(3 | EVERY_TERM << 8);
    pub const Weathering: Stage = Stage(4 | EVERY_TERM << 8);
    pub const ALL: [Stage; 4] = [Stage::Mass, Stage::Strata, Stage::Structure, Stage::Weathering];

    pub fn numbered(n: u32) -> Option<Stage> {
        Stage::ALL.into_iter().find(|s| s.number() == n)
    }

    pub fn number(self) -> u32 {
        self.0 & 0xff
    }

    fn terms(self) -> u32 {
        self.0 >> 8
    }

    /// This stage with only its first `terms` terms.
    pub fn up_to(self, terms: u32) -> Stage {
        Stage(self.number() | terms.min(EVERY_TERM) << 8)
    }

    /// Whether term `k` (from 0) of `stage` is built.
    pub fn has(self, stage: Stage, k: u32) -> bool {
        self.number() > stage.number() || (self.number() == stage.number() && k < self.terms())
    }
}

#[cfg(not(target_arch = "spirv"))]
impl core::fmt::Debug for Stage {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.write_str(["Mass", "Strata", "Structure", "Weathering"][self.number() as usize - 1])?;
        if self.terms() < EVERY_TERM {
            write!(f, " to term {}", self.terms())?;
        }
        Ok(())
    }
}

impl PartialEq for Stage {
    fn eq(&self, other: &Self) -> bool {
        self.number() == other.number()
    }
}

impl Eq for Stage {}

#[cfg(not(target_arch = "spirv"))]
impl core::hash::Hash for Stage {
    fn hash<H: core::hash::Hasher>(&self, h: &mut H) {
        self.number().hash(h);
    }
}

// Compared as numbers: the GPU has no `Ordering`, a byte.
impl PartialOrd for Stage {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
    fn lt(&self, other: &Self) -> bool {
        self.number() < other.number()
    }
    fn le(&self, other: &Self) -> bool {
        self.number() <= other.number()
    }
    fn gt(&self, other: &Self) -> bool {
        self.number() > other.number()
    }
    fn ge(&self, other: &Self) -> bool {
        self.number() >= other.number()
    }
}

impl Ord for Stage {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.number().cmp(&other.number())
    }
}

impl Words for Stage {
    const N: usize = 1;
    fn read(w: &[u32], at: usize) -> Self {
        Stage(w[at])
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.0);
    }
}

#[cfg(not(target_arch = "spirv"))]
struct Surface {
    color: Vec3,
    lamination: f32,
    grain: f32,
    cracks: f32,
    /// 0 on rock long exposed, 1 on a face broken or bared lately, which has had no time to stain or grow anything.
    fresh: f32,
}

/// A kind's distance field: the one definition both the CPU and the GPU evaluate. `w` holds the formation's words, which
/// its lists point into.
trait Carve {
    fn carve(&self, w: &[u32], p: Vec3, stage: Stage) -> f32;
}

#[cfg(not(target_arch = "spirv"))]
trait Body: Carve + Put + Send + Sync {
    /// Only asked of the finished rock: colour is the last thing weathering does.
    fn surface(&self, w: &[u32], p: Vec3) -> Surface;
    fn coats(&self) -> Coats;
    fn strata(&self) -> Option<&Strata> {
        None
    }
    /// How far the rock reaches from the vertical axis, and how high.
    fn extent(&self, w: &[u32]) -> (f32, f32);
    /// What it sheds at its foot; nothing for rock that stands in its own bedrock with no cliff to fall from.
    fn debris(&self, w: &[u32]) -> Option<Debris>;
    /// The most the field changes per metre, at every stage.
    fn steepest(&self) -> Bound;
    /// The least the field grows per metre away from the rock. Under 1 for kinds that scale a steep field down: there
    /// it is the growth above level rock, while steep walls still grow at about 1.
    fn scale(&self, _: Stage) -> f32 {
        1.0
    }
    /// The least the finished field reaches past `extent`'s reach, for a field that stops growing out there.
    fn floor(&self) -> f32 {
        f32::INFINITY
    }
    /// The top of the country rock the formation is cut from, at `q` in plan, for a kind that is the edge of something
    /// larger: 0 where it lies under the floor. Nothing for a kind that stands on the floor.
    fn country_top(&self, _: Vec2) -> Option<f32> {
        None
    }
    /// Whether a picture of the formation frames the rock over `q`: all of it, but for a kind that runs on out of the
    /// picture.
    fn shown(&self, _: Vec2) -> bool {
        true
    }
    /// Works out once, for every point between `lo` and `hi` (as the body sees them, unstretched), what the field would
    /// otherwise work out sample by sample, into `heap`.
    fn prepare(&mut self, _: &mut words::Heap, _: Vec3, _: Vec3, _: Batch) {}
}

/// The most a field changes per metre: proven from its construction, or measured, the most a dense sampling of it found
/// with room to spare. What skips space by a field's value reads it from here.
#[cfg(not(target_arch = "spirv"))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bound {
    Proven(f32),
    Measured(f32),
}

#[cfg(not(target_arch = "spirv"))]
impl Bound {
    pub fn per_metre(self) -> f32 {
        match self {
            Bound::Proven(b) | Bound::Measured(b) => b,
        }
    }

    pub fn proven(self) -> bool {
        matches!(self, Bound::Proven(_))
    }

    /// The bound of the lesser or the greater of two fields.
    fn max(self, other: Bound) -> Bound {
        let b = self.per_metre().max(other.per_metre());
        if self.proven() && other.proven() {
            Bound::Proven(b)
        } else {
            Bound::Measured(b)
        }
    }
}

/// Runs a shader entry over many items at once on the GPU, if there is one: the entry, the words it reads, its input,
/// words in per item, and words out per item.
#[cfg(not(target_arch = "spirv"))]
type Batch<'a> = &'a dyn Fn(&'static str, &[u32], &[u32], usize, usize) -> Option<Vec<u32>>;

/// Lays a value out in a heap, returning where it starts: how a body reaches the GPU.
#[cfg(not(target_arch = "spirv"))]
trait Put {
    fn put(&self, heap: &mut words::Heap) -> u32;
}

#[cfg(not(target_arch = "spirv"))]
impl<T: Words> Put for T {
    fn put(&self, heap: &mut words::Heap) -> u32 {
        heap.put(self)
    }
}

words! {
    /// What a formation's field adds to its body's: the stretch of its height, its talus, and burial in the ground.
    struct Field {
        /// How much taller than its kind's own proportions the rock stands. Only the height scales, so what is vertical
        /// (joints, columns, cliff faces) stays vertical.
        proportion: f32,
        /// Past this distance from the vertical axis there is no rock.
        clear: f32,
        /// The least the body's field grows per metre at each stage, as stretched.
        rock_scale: [f32; 4],
        /// The least the finished body's field reaches past its reach, as stretched.
        floor: f32,
        talus: Maybe<Talus>,
    }
}

impl Field {
    fn unstretched(&self, p: Vec3) -> Vec3 {
        Vec3::new(p.x, p.y / self.proportion, p.z)
    }

    fn rock_scale(&self, stage: Stage) -> f32 {
        self.rock_scale[stage.number() as usize - 1]
    }

    /// Negative inside the rock, positive outside, growing by between `scale` and 1 per metre away from it; with `alone`,
    /// the body's field by itself, without its talus or the ground. The body is asked at one call: the GPU build inlines
    /// every call, so each further call would be the body's code over again.
    fn eval<B: Carve + ?Sized>(&self, body: &B, w: &[u32], p: Vec3, stage: Stage, alone: bool) -> f32 {
        let talus = !alone && self.talus.some && stage.has(Stage::Weathering, talus::SLOPE);
        let fallen = if talus { self.talus.value.field(w, p, stage) } else { 0.0 };
        // Out on the talus the rock's field is at least its least growth times the distance to where rock can be, and where
        // that is already above the talus's the rock is not asked.
        let covered = talus && {
            let out = Vec2::new(p.x, p.z).length() - self.clear;
            out > 0.0 && fallen < (self.rock_scale(stage) * out).min(self.floor)
        };
        let d = if covered {
            fallen
        } else {
            // Squashing makes the body's field change faster with height than distance does, so it is scaled back.
            let rock = body.carve(w, self.unstretched(p), stage) * self.proportion.min(1.0);
            if talus {
                rock.min(fallen)
            } else {
                rock
            }
        };
        if alone {
            d
        } else {
            bury(d, p)
        }
    }
}

#[cfg(not(target_arch = "spirv"))]
pub struct Formation {
    pub seed: u64,
    pub kind: Kind,
    body: Box<dyn Body>,
    field: Field,
    /// The words the body's and the talus's lists lie in; the first two hold where the body and `field` start.
    words: Vec<u32>,
    bounds: (Vec3, Vec3),
    cover: Cover,
}

#[cfg(not(target_arch = "spirv"))]
fn stream(seed: u64) -> (Rng, u32) {
    let mut r = Rng(seed.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ 0x5eed);
    let nseed = r.next() as u32;
    (r, nseed)
}

// Seeds of a kind step through this one entry at a time, so neighbouring entries are far apart.
#[cfg(not(target_arch = "spirv"))]
const PROPORTIONS: [f32; 7] = [1.0, 1.3, 0.8, 1.22, 0.72, 1.12, 0.86];
// How fresh a fallen block's faces are: it has lain long enough to weather as dark as the cliff it came from.
#[cfg(not(target_arch = "spirv"))]
const FALLEN: f32 = 0.05;
// The fine debris between fallen pieces is turned over by every fall and every storm.
#[cfg(not(target_arch = "spirv"))]
const FINES: f32 = 0.1;
// Room below the ground and above the rock.
#[cfg(not(target_arch = "spirv"))]
const PAD: f32 = 0.6;
// The talus widens the bounds by whole steps of this, which the default cell and the tests' cell divide, so the rock is
// sampled at the same points however far its talus reaches: rock the grid only just holds is kept or lost by where the
// nodes fall.
#[cfg(not(target_arch = "spirv"))]
const LATTICE: f32 = 0.3;

#[cfg(not(target_arch = "spirv"))]
impl Formation {
    /// Seeds take each kind in turn: seed `n` is seed `n / Kind::ALL.len()` of its kind.
    pub fn new(seed: u64) -> Self {
        let (kind, seed) = Self::seeded(seed);
        Self::of_kind(kind, seed)
    }

    pub fn of_kind(kind: Kind, seed: u64) -> Self {
        Self::built(kind, seed, &|_, _, _, _, _| None)
    }

    /// Seed `seed`'s kind and its seed within the kind.
    pub fn seeded(seed: u64) -> (Kind, u64) {
        let kinds = Kind::ALL.len() as u64;
        (Kind::ALL[(seed % kinds) as usize], seed / kinds)
    }

    /// The formation of `kind`, with the setup a kind has to run run on the GPU `gpu` returns, which only such a kind asks
    /// for.
    #[cfg(feature = "gpu")]
    pub fn of_kind_on<'g>(kind: Kind, seed: u64, gpu: &dyn Fn() -> Option<&'g Gpu>) -> Self {
        Self::built(kind, seed, &|entry, words, input, stride, per| gpu().map(|g| g.batch(entry, words, input, stride, per)))
    }

    fn built(kind: Kind, seed: u64, batch: Batch) -> Self {
        let (mut r, nseed) = stream(seed);
        let mut heap = words::Heap(vec![0; 2]);
        let mut body: Box<dyn Body> = match kind {
            Kind::Butte | Kind::Cuesta => Box::new(kinds::jointed::Jointed::new(kind, seed, nseed, &mut r, &mut heap)),
            Kind::Tor => Box::new(kinds::tor::Tor::new(seed, nseed, &mut r, &mut heap)),
            Kind::Columns => Box::new(kinds::columns::Columns::new(seed, nseed, &mut r)),
            Kind::Arch => Box::new(kinds::arch::Arch::new(seed, nseed, &mut r, &mut heap)),
            Kind::Hoodoos => Box::new(kinds::hoodoos::Hoodoos::new(seed, nseed, &mut r, &mut heap)),
            Kind::Karst => Box::new(kinds::karst::Karst::new(seed, nseed, &mut r, &mut heap)),
            Kind::Dome => Box::new(kinds::dome::Dome::new(seed, nseed, &mut r, &mut heap)),
        };
        let proportion = shape::by_seed(seed, &PROPORTIONS);
        let (reach, top) = body.extent(&heap.0);
        let unstretched = |p: Vec3| Vec3::new(p.x, p.y / proportion, p.z);
        let talus = body.debris(&heap.0).map(|debris| {
            let words = heap.0.clone();
            let rock = |p: Vec3| body.carve(&words, unstretched(p), Stage::Mass);
            let color = |p: Vec3| body.surface(&words, unstretched(p)).color;
            Talus::new(debris, &mut r, nseed, reach, top * proportion, rock, color, &mut heap)
        });
        let beyond = talus.as_ref().map_or(0.0, |t| (t.outer() - reach).max(0.0));
        let side = reach + PAD + (beyond / LATTICE).ceil() * LATTICE;
        let bounds = (Vec3::new(-side, -PAD, -side), Vec3::new(side, top * proportion + PAD, side));
        body.prepare(&mut heap, unstretched(bounds.0), unstretched(bounds.1), batch);
        let cover = Cover::new(body.coats(), seed, bounds.0, Vec3::new(side, top * proportion, side));
        let field = Field {
            proportion,
            clear: reach + PAD,
            rock_scale: Stage::ALL.map(|s| body.scale(s) * proportion.min(1.0 / proportion)),
            floor: body.floor() * proportion.min(1.0),
            talus: Maybe::of(talus),
        };
        heap.0[0] = body.put(&mut heap);
        heap.0[1] = heap.put(&field);
        Formation { seed, kind, body, field, words: heap.0, bounds, cover }
    }

    /// The same rock carrying only `layers` (all of them unless set).
    pub fn with_layers(mut self, layers: Layers) -> Self {
        self.cover.layers = layers;
        self
    }

    /// The formation as words: where its body and its field start, then its lists. `Gpu` evaluates the field from them.
    pub fn words(&self) -> &[u32] {
        &self.words
    }

    fn unstretched(&self, p: Vec3) -> Vec3 {
        self.field.unstretched(p)
    }

    fn carve(&self, p: Vec3, stage: Stage) -> f32 {
        self.field.eval(&*self.body, &self.words, p, stage, true)
    }

    /// Negative inside the rock, positive outside, growing by between `scale` and 1 per metre away from it.
    pub fn eval(&self, p: Vec3, stage: Stage) -> f32 {
        self.field.eval(&*self.body, &self.words, p, stage, false)
    }

    pub fn scale(&self, stage: Stage) -> f32 {
        let rock = self.field.rock_scale(stage);
        self.field.talus.get().filter(|_| stage.has(Stage::Weathering, talus::SLOPE)).map_or(rock, |t| rock.min(t.scale()))
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.bounds
    }

    /// The most `eval` changes per metre, at every stage: the greatest of the body's, the talus's and the ground plane's
    /// bounds, since the field is the least or greatest of them. Stretching the body's height divides its vertical slope,
    /// and where it squashes the height the field is scaled back by the same factor, so the stretch keeps the body's bound.
    pub fn steepest(&self) -> Bound {
        let ground = Bound::Proven(1.0);
        let rock = self.body.steepest().max(ground);
        self.field.talus.get().map_or(rock, |t| rock.max(t.steepest()))
    }

    /// The top of the country rock the formation is cut from, at `x`, `z`, for a kind that is the edge of something
    /// larger.
    pub fn country_top(&self, x: f32, z: f32) -> Option<f32> {
        self.body.country_top(Vec2::new(x, z)).map(|h| h * self.field.proportion)
    }

    /// Whether a picture of the formation frames the rock at `p`.
    pub fn shown(&self, p: Vec3) -> bool {
        self.body.shown(Vec2::new(p.x, p.z))
    }

    /// The highest the rock can reach.
    pub fn top(&self) -> f32 {
        self.bounds.1.y - PAD
    }

    fn bed_gradient(&self) -> Vec3 {
        self.body.strata().map_or(Vec3::Y, |s| self.unstretched(s.normal))
    }

    fn bedded(&self) -> bool {
        self.body.strata().is_some()
    }

    /// How soft the bed at `p` is, 0 to 1, in a bedded kind.
    pub fn softness(&self, p: Vec3) -> Option<f32> {
        self.body.strata().map(|s| s.smooth_softness(&self.words, s.coord(self.unstretched(p)), 0.12))
    }

    pub fn bed_normal(&self) -> Vec3 {
        self.bed_gradient().normalize()
    }

    /// Metres across the beds, along `bed_normal`.
    fn bed(&self, p: Vec3) -> f32 {
        self.body.strata().map_or(p.y, |s| s.coord(self.unstretched(p)) / self.bed_gradient().length())
    }

    /// The colour of the rock `u` of the way up its axis, 0 to 1.
    fn rock_color_at(&self, u: f32) -> Vec3 {
        self.body.surface(&self.words, self.unstretched(Vec3::new(0.0, u * self.top(), 0.0))).color
    }

    /// The surface at `p` once weathered, with as much talus as `stage` builds, where the body's own field (`carve` at
    /// the last stage) is `rock`.
    fn surface(&self, p: Vec3, n: Vec3, e: &Exposure, rock: f32, stage: Stage) -> (Surface, [f32; 4]) {
        let mut s = self.body.surface(&self.words, self.unstretched(p));
        let talus = self.field.talus.get().filter(|_| stage.has(Stage::Weathering, talus::SLOPE));
        let fallen = talus.and_then(|t| t.at(&self.words, rock, p, stage));
        match fallen {
            Some(Fallen::Piece(c)) => (s.color, s.fresh) = (c, FALLEN),
            Some(Fallen::Fines(c)) => (s.color, s.fresh, s.lamination, s.grain, s.cracks) = (c, FINES, 0.0, 1.0, 0.0),
            None => {}
        }
        let (color, fresh, mut cover) = self.cover.apply(s.color, s.fresh, matches!(fallen, Some(Fallen::Piece(_))), p, n, e);
        let mut dusted = shape::DUSTED;
        match fallen {
            Some(Fallen::Piece(_)) => {
                cover[3] = NO_VEIN;
                dusted = talus.map_or(dusted, |t| t.dusted());
            }
            // Loose debris is the dust, and is turned over too often to grow lichen or moss.
            Some(Fallen::Fines(_)) => {
                cover = [-1.0, -1.0, -1.0, NO_VEIN];
                dusted = talus.map_or(dusted, |t| t.dusted());
            }
            None => {}
        }
        // A rind is pitted and rough where a fresh break is clean; loose debris is neither.
        if fallen.is_none() {
            s.grain *= 1.0 + 0.8 * (1.0 - fresh);
        }
        s.color = shape::ground_tint(color, p, dusted);
        (s, cover)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbouring_seeds_of_a_kind_never_share_a_proportion() {
        for first in 0..PROPORTIONS.len() as u64 {
            let seeds: Vec<f32> = (first..first + 5).map(|seed| shape::by_seed(seed, &PROPORTIONS)).collect();
            for (i, a) in seeds.iter().enumerate() {
                for b in &seeds[i + 1..] {
                    assert!(a.max(*b) / a.min(*b) > 1.05, "seeds from {first}: proportions {a} and {b}");
                }
            }
            for pair in seeds.windows(2) {
                assert!(pair[0].max(pair[1]) / pair[0].min(pair[1]) > 1.12, "seeds from {first} side by side: {pair:?}");
            }
        }
    }
}
