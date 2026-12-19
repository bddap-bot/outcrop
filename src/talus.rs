use crate::noise::{fbm, hash, perlin, unit};
#[cfg(not(target_arch = "spirv"))]
use crate::shape::{ground_at, Rng, DUSTED, GROUND};
use crate::shape::{hex_prism, rounded_box, smax, smin, smoothstep, PERLIN_SLOPE};
#[cfg(not(target_arch = "spirv"))]
use crate::words::Heap;
use crate::words::{words, List, Maybe, Words};
use crate::Stage;
use glam::{Mat3, Vec2, Vec3};
#[cfg(target_arch = "spirv")]
#[allow(unused_imports)]
use spirv_std::num_traits::Float;

// The talus's terms of the weathering stage, after the rock's own two: the slope as a plain cone out from the foot, its
// height wandering and gathering into cones, the toe easing out in lobes, its lumps, then the pieces, a size at a time.
pub const SLOPE: u32 = 2;
const CONES: u32 = 3;
const EASED: u32 = 4;
const LUMPY: u32 = 5;
const PIECES: u32 = 6;

/// The shape a kind's rock breaks into when it falls.
#[derive(Clone, Copy)]
pub enum Lump {
    /// Angular blocks, bounded by joints and partings.
    Block,
    /// Rounded slabs, as granite breaks along its sheets.
    Boulder,
    /// Drums of cooling column this wide, snapped at their cross joints.
    Prism(f32),
}

impl Words for Lump {
    const N: usize = 2;
    fn read(w: &[u32], at: usize) -> Self {
        match w[at] {
            0 => Lump::Block,
            1 => Lump::Boulder,
            _ => Lump::Prism(f32::read(w, at + 1)),
        }
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        let (tag, width) = match self {
            Lump::Block => (0, 0.0),
            Lump::Boulder => (1, 0.0),
            Lump::Prism(width) => (2, *width),
        };
        out.push(tag);
        width.write(out);
    }
}

#[cfg(not(target_arch = "spirv"))]
/// What a kind sheds: how high its talus banks against it, as a fraction of its height, how steeply in degrees, in what
/// pieces, in how many sizes of them, each half the one before, how much of the fine stuff between them is the
/// plain's soil rather than the rock's own grit, how far up the slope, as a share of its run, that fine stuff grades
/// into the plain's sand, how far past the slope its pieces scatter, how much it gathers into cones, and how far its
/// toe runs out in lobes.
#[derive(Clone, Copy)]
pub struct Debris {
    pub height: (f32, f32),
    pub slope: (f32, f32),
    pub lump: Lump,
    pub sizes: usize,
    pub soil: f32,
    pub toe: f32,
    pub scatter: f32,
    /// How far the slope's height rises and falls along the foot, as a share of it, in cones of rubble about a
    /// formation's height apart.
    pub cones: f32,
    /// How far its toe runs out over the plain in lobes, or pulls back into coves, as a share of `LOBE` slope heights.
    pub lobes: f32,
    /// How far past the cone's foot its gentler toe and its pieces run out everywhere, in the cone's own runs.
    pub apron: f32,
    /// The spacing of the joints the rock breaks along, in metres, which sets how big its pieces are; without one they
    /// scale with the formation's height.
    pub block: Option<f32>,
    /// How much of what falls lies on one side, a side drawn from the seed, from 0 (all round) to 1 (none on the far
    /// side).
    pub side: f32,
    /// The level run of the rock's main set of joints: what falls breaks along them, so its blocks lie squared to it.
    pub joint: Option<Vec2>,
}

#[cfg(not(target_arch = "spirv"))]
/// A cliff's talus: as steep as loose rock lies, banked two fifths to a half of the way up the cliff.
pub const TALUS: Debris = Debris {
    height: (0.38, 0.5),
    slope: (32.0, 38.0),
    lump: Lump::Block,
    sizes: 4,
    soil: 0.15,
    toe: TOE,
    scatter: 1.0,
    cones: 0.35,
    lobes: 0.0,
    apron: 1.0,
    block: None,
    side: 0.35,
    joint: None,
};
#[cfg(not(target_arch = "spirv"))]
/// Rock that stands in its own bedrock rises from a low swell of weathered ground; what broke off it has lain long
/// enough to be strewn well past the swell.
pub const SWELL: Debris = Debris {
    height: (0.09, 0.16),
    slope: (12.0, 18.0),
    lump: Lump::Boulder,
    sizes: 3,
    soil: 0.55,
    toe: TOE,
    scatter: 1.6,
    cones: 0.3,
    lobes: 0.0,
    apron: 0.0,
    block: None,
    side: 0.4,
    joint: None,
};

// The footprint grid's cell, and the heights its mask is taken at, as fractions of the talus's height.
const CELL: f32 = 0.25;
const LEVELS: [f32; 4] = [0.0, 0.33, 0.66, 1.0];
// How far a piece's centre may stray from the middle of its cell, and the most its half extent reaches from its centre,
// as fractions of the cell: a piece two cells over lies at least `1.5 - STRAY - REACH` cells off, less its noise.
const STRAY: f32 = 0.35;
const REACH: f32 = 0.5;
const PIECE_NOISE: f32 = 0.03;
// A drum's edges are rounded by this, which can carry it past its half extents.
const PIECE_ROUND: f32 = 0.02;
// No piece lies further past the foot than this many of its size's runs (`Talus::run`).
const FURTHEST: f32 = 1.4;
const PIECE_NOISE_FREQ: f32 = 4.0;
// The noise steepens a piece's field past distance; it is scaled back by this.
const PIECE_STEEPEST: f32 = 1.0 + PIECE_NOISE * PIECE_NOISE_FREQ * PERLIN_SLOPE;
// The coarsest pieces' cell, as a fraction of the formation's height, and its least and greatest; each finer size
// halves it. Where the rock's joint spacing is known, the cell is this many spacings, so the biggest pieces are whole
// joint blocks.
const COARSEST: (f32, f32, f32) = (0.3, 1.4, 3.0);
const BLOCK_CELL: f32 = 2.6;
// The grid the rock's upper surface is found on, inside the footprint, for pieces lodged on its ledges and slopes.
const SHELF_CELL: f32 = 0.5;
// Pieces lodge on rock no steeper than this (the tangent of the angle), below rock that rises at least this share of
// the formation's height within this share of it.
const SHELF_STEEPEST: f32 = 0.75;
const SHELF_RISE: f32 = 0.15;
const SHELF_NEAR: f32 = 0.45;
// Rockfall comes down chutes where the cliff is broken: runs of pieces down the slope, this many times longer than
// they are wide, about this many to a formation's height around the circle through its furthest rock.
const CHUTE_RUN: f32 = 6.0;
const CHUTE_ALONG: f32 = 2.5;
// Drums lie this many column widths apart at the coarsest size, so they pile against one another.
const PRISM_CELL: f32 = 4.4;
const LUMPS: f32 = 0.04;
const LUMP_FREQ: f32 = 2.0;
const WANDER: f32 = 0.3;
// Where the toe's gentle fall has risen this far above the cone's own line, below the plain, it turns down with the cone.
const TOE_DEPTH: f32 = 0.4;
const WANDER_FREQ: f32 = 0.18;
// Cones stand about this many to each of the formation's heights along its foot.
const CONES_PER_HEIGHT: f32 = 1.2;
const TOE: f32 = 0.35;
const SPILL_FREQ: f32 = 0.35;
// The toe's lobes reach this many times the slope's height out, or back, about this often.
const LOBE: f32 = 4.5;
const LOBE_FREQ: f32 = 0.035;
// An apron runs out in fans and pulls back between them, by up to this share of its reach, about this often.
const FANS: f32 = 0.6;
const FAN_FREQ: f32 = 0.15;

// The height of the rock's upper surface over each node inside the footprint, and whether a piece can lodge there.
#[cfg(not(target_arch = "spirv"))]
struct Shelf {
    origin: Vec2,
    n: usize,
    top: Vec<f32>,
    lodge: Vec<bool>,
}

#[cfg(not(target_arch = "spirv"))]
impl Shelf {
    fn new(reach: f32, tallest: f32, rock: &impl Fn(Vec3) -> f32) -> Self {
        let n = (2.0 * reach / SHELF_CELL).ceil() as usize + 1;
        let origin = Vec2::splat(-reach);
        let node = |i: usize, j: usize| origin + Vec2::new(i as f32, j as f32) * SHELF_CELL;
        let top: Vec<f32> = (0..n * n)
            .map(|idx| {
                let q = node(idx % n, idx / n);
                let mut y = tallest + 0.5;
                while y > 0.2 {
                    let d = rock(Vec3::new(q.x, y, q.y));
                    if d < 0.0 {
                        let (mut lo, mut hi) = (y, y + 0.3);
                        for _ in 0..5 {
                            let mid = 0.5 * (lo + hi);
                            if rock(Vec3::new(q.x, mid, q.y)) < 0.0 {
                                lo = mid;
                            } else {
                                hi = mid;
                            }
                        }
                        return lo;
                    }
                    y -= d.clamp(0.05, 0.3);
                }
                0.0
            })
            .collect();
        let near = (SHELF_NEAR * tallest / SHELF_CELL).ceil() as isize;
        let rise = SHELF_RISE * tallest;
        let at = |i: isize, j: isize| if i < 0 || j < 0 || i >= n as isize || j >= n as isize { 0.0 } else { top[j as usize * n + i as usize] };
        let lodge: Vec<bool> = (0..n * n)
            .map(|idx| {
                let (i, j) = ((idx % n) as isize, (idx / n) as isize);
                let h = top[idx];
                let steep = ((at(i + 1, j) - at(i - 1, j)).powi(2) + (at(i, j + 1) - at(i, j - 1)).powi(2)).sqrt() / (2.0 * SHELF_CELL);
                h > 0.0
                    && steep < SHELF_STEEPEST
                    && (-near..=near).any(|a| (-near..=near).any(|b| (a * a + b * b) <= near * near && at(i + a, j + b) > h + rise))
            })
            .collect();
        Shelf { origin, n, top, lodge }
    }

    /// The rock's top under `q` and its slope's normal, where a piece can lodge there.
    fn at(&self, q: Vec2) -> Option<(f32, Vec3)> {
        let g = (q - self.origin) / SHELF_CELL;
        let (i, j) = (g.x.floor(), g.y.floor());
        if i < 0.0 || j < 0.0 || i >= (self.n - 1) as f32 || j >= (self.n - 1) as f32 {
            return None;
        }
        let (i, j, fx, fy) = (i as usize, j as usize, g.x - i, g.y - j);
        let idx = |a: usize, b: usize| (j + b) * self.n + i + a;
        let nearest = idx((fx > 0.5) as usize, (fy > 0.5) as usize);
        if !self.lodge[nearest] || [idx(0, 0), idx(1, 0), idx(0, 1), idx(1, 1)].iter().any(|&k| self.top[k] <= 0.0) {
            return None;
        }
        let v = |a, b| self.top[idx(a, b)];
        let lo = v(0, 0) + (v(1, 0) - v(0, 0)) * fx;
        let hi = v(0, 1) + (v(1, 1) - v(0, 1)) * fx;
        let dx = (v(1, 0) - v(0, 0)) * (1.0 - fy) + (v(1, 1) - v(0, 1)) * fy;
        let dz = (v(0, 1) - v(0, 0)) * (1.0 - fx) + (v(1, 1) - v(1, 0)) * fx;
        Some((lo + (hi - lo) * fy, Vec3::new(-dx, SHELF_CELL, -dz).normalize()))
    }
}

words! {
    struct Footprint {
        origin: Vec2,
        n: usize,
        /// Metres from each node to the nearest node under rock.
        dist: List<f32>,
    }
}

impl Footprint {
    fn at(&self, w: &[u32], q: Vec2) -> f32 {
        let g = (q - self.origin) / CELL;
        let last = (self.n - 1) as f32;
        let c = g.clamp(Vec2::ZERO, Vec2::splat(last - 1e-3));
        let outside = (g - c).length() * CELL;
        let (i, j) = (c.x as usize, c.y as usize);
        let (fx, fy) = (c.x - i as f32, c.y - j as f32);
        let v = |a: usize, b: usize| self.dist.get(w, b * self.n + a);
        let lo = v(i, j) + (v(i + 1, j) - v(i, j)) * fx;
        let hi = v(i, j + 1) + (v(i + 1, j + 1) - v(i, j + 1)) * fx;
        lo + (hi - lo) * fy + outside
    }
}

#[cfg(not(target_arch = "spirv"))]
#[derive(Clone, Copy)]
pub enum Fallen {
    Piece(Vec3),
    Fines(Vec3),
}

words! {
    struct Piece {
        center: Vec3,
        half: Vec3,
        rot: Mat3,
        color: Vec3,
    }
}

// How dark a piece weathers in the open, as a share of its rock's colour, give or take.
#[cfg(not(target_arch = "spirv"))]
const RIND: (f32, f32) = (0.72, 0.12);

// The most sizes of piece a talus has.
const SIZES: usize = 4;

words! {
    /// The slope of fallen rock banked against a formation's foot: a cone at the angle of repose, its height a fraction of
    /// the formation's that wanders around the foot, of fine debris studded with half-buried pieces in the cliff's own
    /// colours, the biggest against the cliff and smaller further out.
    pub struct Talus {
        footprint: Footprint,
        nseed: u32,
        reach: f32,
        tallest: f32,
        /// Which way most of what falls lies, and how much more of it.
        side_way: Vec2,
        side: f32,
        lump: Lump,
        sizes: usize,
        toe: f32,
        cones: f32,
        lobes: f32,
        apron: f32,
        height: f32,
        slope: f32,
        /// How far out the pieces lie, past the foot.
        spread: f32,
        coarsest: f32,
        /// The most the slab's field grows per metre before it is scaled down to grow no faster than distance.
        unscaled: f32,
        fines: Vec3,
        /// Every piece of each size, laid out once: the field asks for each many thousands of times.
        laid: [Laid; SIZES],
    }
}

words! {
    // The pieces of one size on the cells from `lo`, `n` to a side.
    struct Laid {
        lo: i32,
        n: usize,
        cells: List<Maybe<Piece>>,
        /// The highest any piece reaches.
        top: f32,
    }
}

impl Laid {
    // No piece lies past the slope's outer edge, so a cell off the table holds none.
    fn get(&self, w: &[u32], cell: [i32; 2]) -> Maybe<Piece> {
        let (a, b) = (cell[0] - self.lo, cell[1] - self.lo);
        let on = a >= 0 && b >= 0 && (a as usize) < self.n && (b as usize) < self.n;
        let mut slot = self.cells.get(w, if on { b as usize * self.n + a as usize } else { 0 });
        slot.some &= on;
        slot
    }
}

impl Talus {
    /// `rock` is the formation's mass, negative inside; `top` the highest it may reach and `reach` the furthest from
    /// its axis; `color` the rock's colour at a point on it.
    #[cfg(not(target_arch = "spirv"))]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        debris: Debris,
        r: &mut Rng,
        nseed: u32,
        reach: f32,
        top: f32,
        rock: impl Fn(Vec3) -> f32,
        color: impl Fn(Vec3) -> Vec3,
        heap: &mut Heap,
    ) -> Self {
        let mut tallest = 0.0f32;
        let coarse = 0.6;
        let steps = (reach / coarse).ceil() as i32;
        for i in -steps..=steps {
            for k in -steps..=steps {
                let mut y = top;
                while y > tallest {
                    if rock(Vec3::new(i as f32 * coarse, y, k as f32 * coarse)) < 0.0 {
                        tallest = y;
                    }
                    y -= 0.25;
                }
            }
        }
        let height = tallest * r.range(debris.height.0, debris.height.1);
        let slope = r.range(debris.slope.0, debris.slope.1).to_radians().tan();
        let coarsest = match (debris.lump, debris.block) {
            (Lump::Prism(width), _) => width * PRISM_CELL,
            (_, Some(block)) => block * BLOCK_CELL,
            _ => (tallest * COARSEST.0).clamp(COARSEST.1, COARSEST.2),
        };
        let spread = (height / slope).max(tallest * 0.6) * debris.scatter;
        let outer = reach
            + spread * (1.3 + debris.apron)
            + height * ((debris.cones + debris.apron * (1.0 + FANS)) / slope + debris.lobes * LOBE)
            + coarsest
            + 1.0;
        let n = (2.0 * outer / CELL).ceil() as usize + 1;
        let origin = Vec2::splat(-outer);
        let node = |i: usize, j: usize| origin + Vec2::new(i as f32, j as f32) * CELL;
        let inside: Vec<bool> = (0..n * n)
            .map(|idx| {
                let q = node(idx % n, idx / n);
                q.length() <= reach && LEVELS.iter().any(|l| rock(Vec3::new(q.x, 0.2 + l * (height - 0.2).max(0.0), q.y)) < 0.0)
            })
            .collect();
        let dist: Vec<f32> = distance_transform(&inside, n).into_iter().map(|d| d.sqrt() * CELL).collect();
        let footprint = Footprint { origin, n, dist: heap.list(&dist) };

        let edge: Vec<Vec2> = (0..n * n)
            .filter(|&idx| {
                let (i, j) = (idx % n, idx / n);
                inside[idx]
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(a, b): &(isize, isize)| {
                        let (x, y) = (i as isize + a, j as isize + b);
                        x >= 0 && y >= 0 && (x as usize) < n && (y as usize) < n && !inside[y as usize * n + x as usize]
                    })
            })
            .map(|idx| node(idx % n, idx / n))
            .collect();
        let mut colors = Vec::new();
        for _ in 0..48 {
            if edge.is_empty() {
                break;
            }
            // The rock a piece fell from may stand back from the foot, above slopes of its own: it is the first rock in
            // from the foot at a height.
            let q = edge[r.below(edge.len() as u32) as usize];
            let y = r.range(0.3, tallest.max(0.4));
            let inward = -q.normalize_or_zero() * CELL;
            if let Some(p) = (0..(q.length() / CELL) as usize).map(|k| q + inward * k as f32).map(|q| Vec3::new(q.x, y, q.y)).find(|&p| rock(p) < 0.3)
            {
                colors.push(color(p));
            }
        }
        assert!(!colors.is_empty(), "no rock at the foot to take the debris's colours from");
        let mean = colors.iter().sum::<Vec3>() / colors.len() as f32;
        let fines = mean.lerp(GROUND, debris.soil) * 0.9;
        // The footprint's distance is exact at its nodes and interpolated between them, which can steepen it to √2.
        let wander = height
            * (WANDER * WANDER_FREQ
                + (debris.cones * CONES_PER_HEIGHT / tallest + debris.lobes * slope * LOBE * LOBE_FREQ + debris.apron * FANS * FAN_FREQ))
            * PERLIN_SLOPE;
        let steepest = (1.0 + (slope * core::f32::consts::SQRT_2 + wander).powi(2)).sqrt() + LUMPS * LUMP_FREQ * PERLIN_SLOPE;
        let shelf = (!matches!(debris.lump, Lump::Prism(_))).then(|| Shelf::new(reach, tallest, &rock));
        let side_way = Vec2::from_angle(r.angle());
        let empty = Laid { lo: 0, n: 0, cells: heap.list(&[]), top: f32::MIN };
        let mut t = Talus {
            footprint,
            nseed,
            reach,
            tallest,
            side_way,
            side: debris.side,
            lump: debris.lump,
            sizes: debris.sizes,
            toe: debris.toe,
            cones: debris.cones,
            lobes: debris.lobes,
            apron: debris.apron,
            height,
            slope,
            spread,
            coarsest,
            unscaled: steepest,
            fines,
            laid: [empty; SIZES],
        };
        assert!(t.sizes <= SIZES, "a talus has at most {SIZES} sizes of piece");
        for s in 0..t.sizes {
            let size = t.coarsest / (1 << s) as f32;
            let lo = (-outer / size).floor() as i32 - 1;
            let n = (2 * -lo + 1) as usize;
            let cells: Vec<Option<Piece>> = (0..n * n)
                .map(|i| t.piece(&heap.0, shelf.as_ref(), &colors, debris.joint, s, size, [lo + (i % n) as i32, lo + (i / n) as i32]))
                .collect();
            let top = cells.iter().flatten().map(|p| p.center.y + p.half.length() + PIECE_ROUND).fold(f32::MIN, f32::max);
            t.laid[s] = Laid { lo, n, cells: heap.list(&cells.into_iter().map(Maybe::of).collect::<Vec<_>>()), top };
        }
        t
    }

    /// How far from the axis the slope and its pieces reach.
    #[cfg(not(target_arch = "spirv"))]
    pub fn outer(&self) -> f32 {
        -self.footprint.origin.x
    }

    /// About how high up the slope its toe starts to ease out over the plain, where it has an apron.
    #[cfg(not(target_arch = "spirv"))]
    pub fn apron_top(&self) -> f32 {
        0.5 * self.apron * self.height
    }

    /// What may roll out onto the plain: how the rock breaks, and the biggest pieces' colours.
    #[cfg(not(target_arch = "spirv"))]
    pub fn strays(&self, w: &[u32]) -> (Lump, Vec<Vec3>) {
        (self.lump, self.laid[0].cells.iter(w).filter_map(|c| c.get().map(|p| p.color)).collect())
    }

    /// A piece's colour once it has lain at `p` out in the open: the cliff's dark rind, not the rock under it.
    #[cfg(not(target_arch = "spirv"))]
    pub fn weathered(&self, color: Vec3, p: Vec3) -> Vec3 {
        color * (RIND.0 + RIND.1 * perlin(p * 2.0, self.nseed ^ 9))
    }

    /// How far out from the axis, going `way`, the slope gives out under the plain.
    #[cfg(not(target_arch = "spirv"))]
    pub fn runout(&self, w: &[u32], way: Vec2) -> f32 {
        let mut d = 0.0;
        while d < self.outer() && self.surface(w, way * d, Stage::Weathering) > 0.0 {
            d += CELL;
        }
        d
    }

    /// How high the plain's dust reaches up what lies on it: as high as on rock, less where the slope's grit stays its
    /// own colour further down.
    #[cfg(not(target_arch = "spirv"))]
    pub fn dusted(&self) -> f32 {
        DUSTED * self.toe / TOE
    }

    /// The slope and each piece are divided by the sum of their terms' slopes, and the smooth union of them averages
    /// their gradients.
    #[cfg(not(target_arch = "spirv"))]
    pub fn steepest(&self) -> crate::Bound {
        crate::Bound::Proven(1.0)
    }

    /// The least the field grows per metre away from it.
    #[cfg(not(target_arch = "spirv"))]
    pub fn scale(&self) -> f32 {
        1.0 / self.unscaled
    }

    // Low on the slope the steep cone eases out into a gentler toe, as fans of fine debris do. Under the plain
    // the toe turns down as steeply as the cone, so the slope ends within the bounds.
    fn surface(&self, w: &[u32], q: Vec2, stage: Stage) -> f32 {
        let (wander, foot, out) = self.footing(w, q, stage);
        let cone = self.height * wander - self.slope * foot;
        if !stage.has(Stage::Weathering, EASED) {
            return cone;
        }
        let toe = self.height * wander - self.slope * out;
        smax(cone, (0.35 * toe).min(toe + TOE_DEPTH), 0.25 * self.height)
    }

    /// At `q`: the slope's height as a share of its mean, how far out from the rock's foot it lies, and how far out
    /// past where the toe's lobes would put the foot.
    fn footing(&self, w: &[u32], q: Vec2, stage: Stage) -> (f32, f32, f32) {
        if !stage.has(Stage::Weathering, CONES) {
            let foot = self.footprint.at(w, q);
            return (1.0, foot, foot);
        }
        let wander = 1.0
            + WANDER * perlin(Vec3::new(q.x, 0.0, q.y) * WANDER_FREQ, self.nseed ^ 0x7a1)
            + self.cones * perlin(Vec3::new(q.x, 0.5, q.y) * CONES_PER_HEIGHT / self.tallest, self.nseed ^ 0x7a9);
        let foot = self.footprint.at(w, q);
        (wander, foot, foot - self.lobe(q))
    }

    /// How far the toe pushes out past the cone, or pulls back into a cove.
    fn lobe(&self, q: Vec2) -> f32 {
        let fans = 1.0 + FANS * perlin(Vec3::new(q.x, 2.5, q.y) * FAN_FREQ, self.nseed ^ 0x7b5);
        self.height * (self.apron * fans / self.slope + self.lobes * LOBE * perlin(Vec3::new(q.x, 1.5, q.y) * LOBE_FREQ, self.nseed ^ 0x7b3))
    }

    // The toe runs on under the plain; past where the pieces end it is walled off, under the plain and inside the bounds.
    fn slab(&self, w: &[u32], p: Vec3, stage: Stage) -> f32 {
        let q = Vec2::new(p.x, p.z);
        let wall = (self.footprint.at(w, q) - self.edge()) / core::f32::consts::SQRT_2;
        let lumps = if stage.has(Stage::Weathering, LUMPY) { LUMPS * fbm(p * LUMP_FREQ, 2, self.nseed ^ 0x7a3) } else { 0.0 };
        ((p.y - self.surface(w, q, stage) + lumps) / self.unscaled).max(wall)
    }

    // How far past the foot the slope may reach: past the last pieces, where the cone, even where it gathers highest, has
    // sunk under the plain.
    fn edge(&self) -> f32 {
        self.spread * 1.3 + self.height * ((self.cones + self.apron * (1.0 + FANS)) / self.slope + self.lobes * LOBE) + self.coarsest + 0.5
    }

    // The piece of size `s` in cell `cell`, if one lies there: more of them near the foot for the big sizes, and the
    // small ones further out.
    #[cfg(not(target_arch = "spirv"))]
    #[allow(clippy::too_many_arguments)]
    fn piece(&self, w: &[u32], shelf: Option<&Shelf>, colors: &[Vec3], joint: Option<Vec2>, s: usize, size: f32, cell: [i32; 2]) -> Option<Piece> {
        let h = |k: u32| unit(hash(cell[0], cell[1], (s as i32) * 16 + k as i32, self.nseed ^ 0x7a15));
        let at = Vec2::new(cell[0] as f32 + 0.5 + STRAY * (2.0 * h(0) - 1.0), cell[1] as f32 + 0.5 + STRAY * (2.0 * h(1) - 1.0)) * size;
        let foot = self.footprint.at(w, at);
        // Within the foot a piece lies on the rock's own ledges and slopes, under rock it fell from; it is not dropped
        // among standing rock, where it would wedge.
        let lodged = if foot < size * 0.2 { Some(shelf?.at(at)?) } else { None };
        let t = if lodged.is_some() { 0.0 } else { (foot - self.lobe(at)) / self.run(size) };
        let density = self.drift(at, foot)
            * match (self.lump, s) {
                // Long drums roll on past the slope's toe, the biggest furthest, and lie strewn over the plain.
                (Lump::Prism(_), 0) => 0.8 * smoothstep(1.35, 0.3, t),
                (Lump::Prism(_), 1) => 0.85 * smoothstep(1.35, 0.3, t),
                (_, 0) => 1.2 * smoothstep(1.0, 0.0, t),
                (_, 1) => 1.1 * smoothstep(1.15, 0.2, t),
                _ => smoothstep(FURTHEST, 0.4, t),
            };
        if h(2) >= density {
            return None;
        }
        let across = size * (0.11 + 0.17 * h(3));
        let half = match self.lump {
            Lump::Block => Vec3::new(across * (0.6 + 0.5 * h(4)), across * (0.35 + 0.5 * h(5)), across * (0.6 + 0.5 * h(6))),
            // Granite sheds slabs along its sheeting joints.
            Lump::Boulder => Vec3::new(across * (0.7 + 0.4 * h(4)), across * (0.3 + 0.3 * h(5)), across * (0.7 + 0.4 * h(6))),
            Lump::Prism(width) => {
                // The prism's corner, rounding and noise stay within `REACH` of its centre.
                let room = REACH * size - PIECE_ROUND - PIECE_NOISE;
                let corner = 2.0 / 3f32.sqrt();
                let radius = (width * 0.5 * (0.8 + 0.4 * h(4)) * (0.6 + 0.4 * size / self.coarsest)).min(0.6 * room / corner);
                let length = (radius * (1.0 + 2.5 * h(5))).min((room * room - (radius * corner).powi(2)).sqrt());
                Vec3::new(radius, length, radius)
            }
        };
        // A block is bounded by the joints it broke along, so it lies squared to them, give or take how it fell.
        let yaw = match (self.lump, joint) {
            (Lump::Block, Some(j)) => (-j.y).atan2(j.x) + 0.5 * (h(7) - 0.5),
            _ => h(7) * core::f32::consts::TAU,
        };
        let on_end = h(12) < 0.25;
        let lie = match self.lump {
            // A drum comes to rest on its side, or stood on end or propped where it fell among others.
            Lump::Prism(_) => {
                let tip = if on_end { 0.4 * h(8) } else { core::f32::consts::FRAC_PI_2 + 0.7 * (h(8) - 0.5) };
                Mat3::from_euler(glam::EulerRot::YXZ, yaw, tip, 0.0)
            }
            _ => Mat3::from_euler(glam::EulerRot::YXZ, yaw, 0.5 * (h(8) - 0.5), 0.5 * (h(9) - 0.5)),
        };
        // A piece settles into the slope it came to rest on.
        let ground = |q: Vec2| self.surface(w, q, Stage::Weathering).max(0.0);
        let (g, normal) = lodged.filter(|&(h, _)| h > ground(at)).unwrap_or_else(|| {
            let g = ground(at);
            (g, Vec3::new(g - ground(at + Vec2::X * 0.25), 0.25, g - ground(at + Vec2::Y * 0.25)).normalize())
        });
        let rot = Mat3::from_quat(glam::Quat::from_rotation_arc(Vec3::Y, normal)) * lie;
        // Slabs lie flat and show their tops; blocks and columns sink into the loose stuff they fell into.
        let (upright, sink) = match self.lump {
            Lump::Block => (half.y, 0.1 + 0.6 * h(10)),
            Lump::Boulder => (half.y, 0.15 + 0.55 * h(10)),
            Lump::Prism(_) => (if on_end { half.y } else { half.x }, 0.3 * h(10)),
        };
        let center = Vec3::new(at.x, g - upright * sink, at.y);
        let color = colors[(h(11) * colors.len() as f32) as usize % colors.len()];
        Some(Piece { center, half, rot, color })
    }

    // How far out the pieces of a size thin over: a size's pieces lie over at least a cell and a half of their own,
    // however narrow the slope.
    fn run(&self, size: f32) -> f32 {
        // Past an apron's toe they roll on over the open sand, so they thin out over a longer run.
        (self.spread * (1.0 + 0.6 * self.apron)).max(1.5 * size)
    }

    /// How thickly pieces lie at `q`, `foot` metres out from the rock: in runs down the slope under the chutes that feed
    /// them, with drifts between, more on one side.
    pub fn drift(&self, q: Vec2, foot: f32) -> f32 {
        let along = q.normalize_or_zero() * self.reach * CHUTE_ALONG / self.tallest;
        let chute = perlin(Vec3::new(along.x, foot * CHUTE_ALONG / (CHUTE_RUN * self.tallest), along.y), self.nseed ^ 0x7a5);
        let patch = perlin(Vec3::new(q.x, 3.5, q.y) * 0.45, self.nseed ^ 0x7a7);
        let (way, side) = (self.side_way, self.side);
        let facing = 0.5 + 0.5 * q.normalize_or_zero().dot(way);
        let run = smoothstep(-0.25, 0.3, chute + 0.25 * patch);
        (0.2 + 1.3 * run) * (1.0 - side + side * facing)
    }

    fn distance(&self, piece: &Piece, p: Vec3, salt: u32) -> f32 {
        let local = piece.rot.transpose() * (p - piece.center);
        let shape = match self.lump {
            Lump::Block => rounded_box(local, piece.half, piece.half.min_element() * 0.12),
            Lump::Boulder => rounded_box(local, piece.half, piece.half.min_element() * 0.85),
            Lump::Prism(_) => hex_prism(local, piece.half.x, piece.half.y) - PIECE_ROUND,
        };
        (shape + PIECE_NOISE * perlin(p * PIECE_NOISE_FREQ, self.nseed.wrapping_add(salt))) / PIECE_STEEPEST
    }

    // The nearest piece of size `s` and how far it is, exact within `bound` of it. A piece outside the nine cells around
    // `p` lies at least `bound` off, so the field does not step where those cells change.
    fn nearest(&self, w: &[u32], s: usize, p: Vec3) -> (f32, Maybe<Piece>) {
        let size = self.coarsest / (1 << s) as f32;
        let bound = (size * (1.5 - STRAY - REACH) - PIECE_NOISE) / PIECE_STEEPEST;
        // No piece rises above the highest of its size, nor lies further out than where the sizes thin to nothing.
        let above = p.y - self.laid[s].top - PIECE_NOISE;
        let beyond = (self.footprint.at(w, Vec2::new(p.x, p.z))
            - self.run(size) * FURTHEST
            - self.height * (self.apron * (1.0 + FANS) / self.slope + self.lobes * LOBE)
            - size)
            / 1.5;
        let floor = above.max(beyond) / PIECE_STEEPEST;
        let own = [(p.x / size).floor() as i32, (p.z / size).floor() as i32];
        let mut best = (bound, self.laid[s].get(w, [own[0], own[1]]));
        best.1.some = false;
        if floor >= bound {
            return (floor, best.1);
        }
        for a in -1..=1 {
            for b in -1..=1 {
                let cell = [own[0] + a, own[1] + b];
                let piece = self.laid[s].get(w, cell);
                if piece.some {
                    let d = self.distance(&piece.value, p, hash(cell[0], cell[1], s as i32, 0x9e7) & 0xff);
                    if d < best.0 {
                        best = (d, piece);
                    }
                }
            }
        }
        (best.0.max(floor), best.1)
    }

    // The pieces of the sizes built by `stage`, biggest first; at least the biggest.
    fn pieces(&self, w: &[u32], p: Vec3, stage: Stage) -> (f32, Maybe<Piece>) {
        let mut best = self.nearest(w, 0, p);
        for s in 1..self.sizes {
            if !stage.has(Stage::Weathering, PIECES + s as u32) {
                break;
            }
            let b = self.nearest(w, s, p);
            if b.0 < best.0 {
                best = b;
            }
        }
        best
    }

    /// The talus's own field, to be taken with the rock's by `min`.
    pub fn field(&self, w: &[u32], p: Vec3, stage: Stage) -> f32 {
        let slab = self.slab(w, p, stage);
        if !stage.has(Stage::Weathering, PIECES) {
            return slab;
        }
        smin(slab, self.pieces(w, p, stage).0, 0.04)
    }

    /// What lies at `p` where the talus built by `stage`, not the rock (whose field is `d`), is nearest.
    #[cfg(not(target_arch = "spirv"))]
    pub fn at(&self, w: &[u32], d: f32, p: Vec3, stage: Stage) -> Option<Fallen> {
        let slab = self.slab(w, p, stage);
        let built = stage.has(Stage::Weathering, PIECES).then(|| self.pieces(w, p, stage));
        if let Some(color) = built.and_then(|(piece_d, piece)| piece.get().filter(|_| piece_d < d && piece_d < slab).map(|piece| piece.color)) {
            return Some(Fallen::Piece(self.weathered(color, p)));
        }
        // Fines wash down and out onto the plain, and grade into its sand over the lowest part of the slope, measured
        // against the slope's own height there, so the grit gives out higher on the cones and lower between them rather
        // than at one height. Spills of it run out over the sand, longest where the slope gathers into cones.
        let q = Vec2::new(p.x, p.z);
        let below = 1.0 - self.surface(w, q, stage) / (self.height * self.footing(w, q, stage).0).max(1e-3);
        let spills = (0.8 + 2.0 * self.cones) * self.toe * fbm(p * SPILL_FREQ, 2, self.nseed ^ 0x7b1);
        let fines = self.fines.lerp(ground_at(p), smoothstep(1.0 - self.toe, 1.0 + 0.5 * self.toe * (1.0 - self.apron), below - spills));
        (slab < d).then(|| Fallen::Fines(fines * (0.9 + 0.1 * perlin(p * 3.0, self.nseed ^ 13))))
    }
}

#[cfg(not(target_arch = "spirv"))]
// Squared distances, in cells, from every node of an n × n grid to the nearest node set in `inside` (Felzenszwalb and
// Huttenlocher's two passes of lower envelopes of parabolas).
fn distance_transform(inside: &[bool], n: usize) -> Vec<f32> {
    const FAR: f64 = 1e12;
    let mut g: Vec<f64> = inside.iter().map(|&i| if i { 0.0 } else { FAR }).collect();
    let mut line = vec![0.0; n];
    let mut out = vec![0.0; n];
    for pass in 0..2 {
        for a in 0..n {
            let idx = |b: usize| if pass == 0 { b * n + a } else { a * n + b };
            for (b, l) in line.iter_mut().enumerate() {
                *l = g[idx(b)];
            }
            envelope(&line, &mut out);
            for (b, o) in out.iter().enumerate() {
                g[idx(b)] = *o;
            }
        }
    }
    g.into_iter().map(|v| v as f32).collect()
}

#[cfg(not(target_arch = "spirv"))]
fn envelope(f: &[f64], d: &mut [f64]) {
    let n = f.len();
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f64; n + 1];
    let mut k = 0;
    z[0] = f64::MIN;
    z[1] = f64::MAX;
    let cross = |q: usize, p: usize| ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2.0 * (q as f64 - p as f64));
    for q in 1..n {
        let mut s = cross(q, v[k]);
        while s <= z[k] {
            k -= 1;
            s = cross(q, v[k]);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::MAX;
    }
    k = 0;
    for (q, out) in d.iter_mut().enumerate() {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let dq = q as f64 - v[k] as f64;
        *out = dq * dq + f[v[k]];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_transform_measures_to_the_nearest_set_node() {
        let n = 9;
        let mut inside = vec![false; n * n];
        inside[4 * n + 4] = true;
        inside[n + 7] = true;
        let d = distance_transform(&inside, n);
        for j in 0..n {
            for i in 0..n {
                let want =
                    [(4, 4), (7, 1)].iter().map(|&(a, b)| (i as f32 - a as f32).powi(2) + (j as f32 - b as f32).powi(2)).fold(f32::MAX, f32::min);
                assert_eq!(d[j * n + i], want, "node {i},{j}");
            }
        }
    }
}
