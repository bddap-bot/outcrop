#[cfg(not(target_arch = "spirv"))]
use crate::cover::{Coats, VARNISH};
use crate::noise::{hash, perlin, ridged, unit};
#[cfg(not(target_arch = "spirv"))]
use crate::shape::{control, Control, Rng, PERLIN_MOST, PERLIN_SLOPE};
use crate::shape::{gradient, grain, rect, rounded_box, smoothstep, warp, xz, Strata};
#[cfg(not(target_arch = "spirv"))]
use crate::talus::{Debris, TALUS};
#[cfg(not(target_arch = "spirv"))]
use crate::words::Heap;
use crate::words::{words, List, Maybe, Words};
#[cfg(not(target_arch = "spirv"))]
use crate::{Batch, Body, Bound, Kind, Surface};
use crate::{Carve, Stage};
use glam::{Mat2, Mat3, Vec2, Vec3};
#[cfg(not(target_arch = "spirv"))]
use rayon::prelude::*;
#[cfg(target_arch = "spirv")]
#[allow(unused_imports)]
use spirv_std::num_traits::Float;

#[cfg(not(target_arch = "spirv"))]
const BEDDED: [[[f32; 3]; 3]; 5] = [
    [[0.58, 0.27, 0.14], [0.70, 0.42, 0.24], [0.48, 0.22, 0.12]],
    [[0.66, 0.52, 0.34], [0.78, 0.68, 0.50], [0.55, 0.42, 0.28]],
    [[0.52, 0.51, 0.48], [0.64, 0.62, 0.58], [0.42, 0.41, 0.40]],
    [[0.80, 0.70, 0.56], [0.66, 0.40, 0.26], [0.88, 0.84, 0.74]],
    [[0.62, 0.46, 0.46], [0.80, 0.70, 0.66], [0.46, 0.36, 0.40]],
];
#[cfg(not(target_arch = "spirv"))]
#[derive(Clone, Copy)]
enum Form {
    Plain,
    Broad,
    Tall,
}

const HELD: u32 = 0;
const FALLEN: u32 = 1;
const CUT: u32 = 2;

words! {
    /// A block's face: the block stands whole (`HELD`), falls whole (`FALLEN`), or is cut back to the plane through `at`
    /// square to `normal` (`CUT`).
    struct Face {
        state: u32,
        normal: Vec3,
        at: Vec3,
    }
}

/// The words a face takes where the GPU hands it back.
pub const FACE_WORDS: usize = Face::N;

impl Face {
    fn whole(state: u32) -> Self {
        Face { state, normal: Vec3::ZERO, at: Vec3::ZERO }
    }

    // As `Words::read` reads it back: the GPU has no `Words::write`, which grows a vector.
    #[cfg(any(target_arch = "spirv", test))]
    fn store(&self, out: &mut [u32], at: usize) {
        let words = [
            self.state,
            self.normal.x.to_bits(),
            self.normal.y.to_bits(),
            self.normal.z.to_bits(),
            self.at.x.to_bits(),
            self.at.y.to_bits(),
            self.at.z.to_bits(),
        ];
        let mut k = 0;
        while k < FACE_WORDS {
            out[at + k] = words[k];
            k += 1;
        }
    }
}

words! {
    /// The face of every block the field asks for from within the formation's bounds, by bed and by cell across either
    /// joint set, `n` of each counted from `lo`.
    struct Faces {
        lo: [i32; 3],
        n: [i32; 3],
        faces: List<Face>,
    }
}

impl Faces {
    // A block left out is asked for only from past the bounds, beside or above the rock, and holds none: it has fallen.
    fn get(&self, w: &[u32], ids: [i32; 3]) -> Face {
        let (a, b, c) = (ids[0] - self.lo[0], ids[1] - self.lo[1], ids[2] - self.lo[2]);
        if a < 0 || b < 0 || c < 0 || a >= self.n[0] || b >= self.n[1] || c >= self.n[2] {
            return Face::whole(FALLEN);
        }
        self.faces.get(w, ((a * self.n[1] + b) * self.n[2] + c) as usize)
    }
}

words! {
    struct JointSet {
        normal: Vec3,
        spacing: f32,
    }
}

words! {
    /// A cuesta's mass: a box whose top is cut along its beds, through the middle of the bed at `dip_cut`.
    struct Ridge {
        center: Vec3,
        half: Vec3,
        rot: Mat3,
        dip_cut: f32,
    }
}

// One wall a crack opens along in bed `layer`: where the point lies across it, in a coordinate growing along `run`, its
// half width, how far the crack may run past its ends, how deep it goes as a share of a joint's crack, and how far the
// point is from it, in metres past either end too.
struct Wall {
    layer: usize,
    at: f32,
    run: Vec3,
    gap: f32,
    bound: f32,
    deep: f32,
    near: f32,
}

words! {
    pub struct Jointed {
        nseed: u32,
        /// The mass the beds are cut from: a cuesta's ridge, or else a butte's outline.
        ridge: Maybe<Ridge>,
        outline: Outline,
        warp_amp: f32,
        warp_freq: f32,
        strata: Strata,
        recess: f32,
        joints: [JointSet; 2],
        facet_depth: f32,
        crack_gap: f32,
        crack_persistence: f32,
        flute_amp: f32,
        /// How far, in spacings, a joint may lie from its even place.
        uneven: f32,
        /// Whether blocks are broken further: their edges chipped and short fractures run into them.
        broken: bool,
        faces: Faces,
    }
}

const CRACK_DEPTH: f32 = 0.6;
// A crack narrower than two cells of the default 6 cm grid is caught at some nodes and missed at the next, which
// leaves teeth along its lips and slivers along its floor; so it is at least this far either side of its plane, all the
// way down.
const CRACK_HALF: f32 = 0.07;
// A crack's lips keep at least 60° of rock: it opens only where its plane meets the surface at least that steeply, and it
// shallows to nothing where it does not, so it never runs along beneath the surface. The surface's direction is the
// mass's gradient from samples this far along the tetrahedron's corners (√3 times it away).
const LIP_COS: f32 = 0.5;
const LIP_REACH: f32 = 1.0;
// The field is exact to this depth inside the rock and reads no deeper: what is further off (a bed's cut, a block's, a
// crack's wall) is not asked, and would step the field where it is left out. A crack's floor reads the rock below it,
// and this is past a crack's depth by much more than weathering lifts rock that deep, so a floor over held rock stays in
// the rock.
const DEEP: f32 = 1.2;
// A block with no rock this near the surface is not broken out: its cut would only reach the surface through the rock
// of its neighbours, leaving thin rock there.
const SKIN: f32 = 0.4;
// A block thinner than this along its face's normal or either joint's is a sliver left between a joint and the face, or a
// flag of a thin bed: cut back, it would leave a plate beside the cut block behind it or a skin on the bed below, so it
// falls whole.
const BLOCK_LEAST: f32 = 0.5;
const SEAM: f32 = 0.04;
// A cut under rock it leaves standing opens a gap as deep as itself, which the default grid holds only from two cells.
const CUT_LEAST: f32 = 0.12;
const GRAIN: f32 = 0.015;
// How far a joint wanders off its plane, in spacings, and how fast.
const JOINT_WANDER: f32 = 0.35;
const JOINT_WANDER_FREQ: f32 = 0.22;

#[cfg(not(target_arch = "spirv"))]
impl Jointed {
    pub fn new(kind: Kind, seed: u64, nseed: u32, r: &mut Rng, heap: &mut Heap) -> Self {
        let form = control(kind, seed, Control::Form).pick(&[Form::Plain, Form::Broad, Form::Tall]);
        let (mut ridge, mut draft, tilt, thickness, recess, facet_depth, spacing);
        match kind {
            Kind::Cuesta => {
                let (half, t) = match form {
                    Form::Plain => (Vec3::new(r.range(4.5, 5.5), r.range(2.6, 3.4), r.range(2.0, 2.8)), r.range(0.35, 0.6)),
                    Form::Broad => (Vec3::new(r.range(5.5, 6.5), r.range(2.0, 2.6), r.range(3.0, 3.8)), r.range(0.2, 0.32)),
                    Form::Tall => (Vec3::new(r.range(5.5, 6.8), r.range(2.8, 3.4), r.range(1.3, 1.8)), r.range(0.85, 1.05)),
                };
                let rot = Mat3::from_rotation_y(r.range(-0.3, 0.3));
                ridge = Some(Ridge { center: Vec3::new(0.0, half.y - 0.8, 0.0), half, rot, dip_cut: 0.0 });
                draft = None;
                tilt = t;
                (thickness, recess) = ((0.5, 1.2), 0.35);
                (facet_depth, spacing) = (0.3, (1.4, 2.8));
            }
            _ => {
                let (half, cliff, contact) = match form {
                    Form::Plain => (Vec2::new(r.range(2.2, 3.4), r.range(1.6, 2.6)), r.range(4.0, 5.5), r.range(3.6, 5.0)),
                    Form::Broad => (Vec2::new(r.range(4.5, 6.0), r.range(3.0, 4.0)), r.range(2.6, 3.6), r.range(2.8, 3.8)),
                    Form::Tall => (Vec2::new(r.range(1.4, 2.0), r.range(1.2, 1.7)), r.range(5.0, 7.0), r.range(3.6, 5.0)),
                };
                ridge = None;
                draft = Some(Draft::new(r, half, contact, cliff, matches!(form, Form::Broad)));
                tilt = r.range(0.0, 0.08);
                (thickness, recess) = ((0.3, 1.3), 0.4);
                (facet_depth, spacing) = (0.25, (1.4, 3.0));
            }
        }
        let mut strata = Strata::new(r, nseed, tilt, thickness, control(kind, seed, Control::Palette).pick(&BEDDED), heap);
        // A cuesta's dip slope runs along its beds, through the middle of one: cut across the beds, or near a parting, it
        // would leave a plate of the bed thinner than a cell.
        if let Some(Ridge { center, half, dip_cut, .. }) = &mut ridge {
            let (bottom, top) = strata.span(&heap.0, strata.layer_at(&heap.0, center.y + half.y * 0.6).0);
            *dip_cut = (bottom + top) * 0.5;
        }
        if let Some(d) = &mut draft {
            d.step_down(&mut strata, heap, r);
        }
        let outline = draft.unwrap_or_default().put(heap);
        // Joints open square to the bedding, as they do in rock that was bedded before it was tilted, and the two sets near
        // square to each other.
        let a0 = r.range(0.0, std::f32::consts::PI);
        let a1 = a0 + std::f32::consts::FRAC_PI_2 + r.range(-0.1, 0.1);
        let joints = [a0, a1].map(|a| {
            let across = Vec3::new(a.cos(), 0.0, a.sin());
            JointSet { normal: (across - strata.normal * across.dot(strata.normal)).normalize(), spacing: r.range(spacing.0, spacing.1) }
        });
        Jointed {
            nseed,
            ridge: Maybe::of(ridge),
            outline,
            warp_amp: r.range(0.25, 0.5),
            warp_freq: r.range(0.18, 0.3),
            strata,
            recess,
            joints,
            facet_depth,
            crack_gap: r.range(0.05, 0.09),
            crack_persistence: r.range(0.45, 0.8),
            // A cuesta's beds crop out across its faces, and flutes cut down across them notch every bed's lip, so its
            // arêtes read as torn.
            flute_amp: match kind {
                Kind::Butte => 0.22,
                _ => 0.0,
            },
            uneven: if kind == Kind::Cuesta { 0.4 } else { 0.0 },
            broken: kind == Kind::Cuesta,
            faces: Faces { lo: [0; 3], n: [0; 3], faces: heap.list(&[]) },
        }
    }

    // Works out the face of every block the field asks for, reading out to `ask` metres, from points between `lo` and
    // `hi`. One table serves every stage that cuts blocks: a face reads the rock through `stratified`, which tells apart
    // only the stages before the beds.
    fn tabulate(&mut self, heap: &mut Heap, lo: Vec3, hi: Vec3, ask: f32, batch: Batch) {
        let w = &heap.0;
        // A crack's floor is read across the crack from the point asked, at most its widest half past the hold at DEEP,
        // under which grain lowers the field by less than twice its amplitude.
        let margin = self.width(1.0) + DEEP + 2.0 * GRAIN;
        let (lo, hi) = (lo - Vec3::splat(margin), hi + Vec3::splat(margin));
        let along = |n: Vec3| {
            (0..8)
                .map(|i| Vec3::new([lo.x, hi.x][i & 1], [lo.y, hi.y][(i >> 1) & 1], [lo.z, hi.z][i >> 2]).dot(n))
                .fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)))
        };
        // `planes` reads slopes by finite differences, a few hundredths steeper than the slope at the most.
        const READ: f32 = 0.05;
        let (stray, steepest) = self.strata.wander();
        let (b0, b1) = along(self.strata.normal);
        let reach = ask * (steepest + READ);
        let beds = (self.strata.layer_at(w, b0 - stray - reach).0.saturating_sub(1), self.strata.layer_at(w, b1 + stray + reach).0);
        let cells = self.joints.map(|set| {
            let (e0, e1) = along(set.normal / set.spacing);
            let rate = 1.0 / set.spacing + JOINT_WANDER * JOINT_WANDER_FREQ * PERLIN_SLOPE + READ;
            let r = self.cells_within(ask + SEAM, rate) as i32;
            // A bed's stagger moves its joints by under a spacing, and spreading them moves a place by under one more.
            ((e0 - JOINT_WANDER * PERLIN_MOST).floor() as i32 - 1 - r, (e1 + JOINT_WANDER * PERLIN_MOST + 1.0).floor() as i32 + 1 + r)
        });
        let n = [beds.1 - beds.0 + 1, (cells[0].1 - cells[0].0 + 1) as usize, (cells[1].1 - cells[1].0 + 1) as usize];
        let lo = [beds.0 as i32, cells[0].0, cells[1].0];
        let ids = |i: usize| [lo[0] + (i / (n[1] * n[2])) as i32, lo[1] + (i / n[2] % n[1]) as i32, lo[2] + (i % n[2]) as i32];
        // A mantled bed's blocks are never asked for.
        let asked: Vec<usize> = (0..n[0] * n[1] * n[2]).filter(|&i| !self.mantled(w, ids(i)[0] as usize)).collect();
        let input: Vec<u32> = asked.iter().flat_map(|&i| ids(i).map(|id| id as u32)).collect();
        let mut words = Heap(w.to_vec());
        words.0[0] = words.put(&*self);
        let found: Vec<Face> = match batch("shader::jointed_faces", &words.0, &input, 3, FACE_WORDS) {
            Some(out) => (0..asked.len()).map(|k| Face::read(&out, k * FACE_WORDS)).collect(),
            None => asked.par_iter().map(|&i| self.face(w, ids(i), Stage::Structure)).collect(),
        };
        let mut faces = vec![Face::whole(FALLEN); n[0] * n[1] * n[2]];
        for (&i, face) in asked.iter().zip(found) {
            faces[i] = face;
        }
        self.faces = Faces { lo, n: n.map(|n| n as i32), faces: heap.list(&faces) };
    }

    // How near `p` the nearest crack of its bed `layer` runs, in widths of a wide crack, up to 1.
    fn crack(&self, w: &[u32], p: Vec3, layer: usize) -> f32 {
        let nearest = self.walls(w, p, DEEP, f32::MAX, |nearest, wall| if wall.layer == layer { nearest.min(wall.near) } else { nearest });
        (nearest / (self.crack_gap * 3.0)).min(1.0)
    }
}

impl Jointed {
    // A block's face is the plane square to its outward direction that touches the rock of its own cell, so its inset
    // is the deepest it cuts, whatever other rock shares the cell. The GPU works it out from this same source.
    fn face(&self, w: &[u32], ids: [i32; 3], stage: Stage) -> Face {
        let li = ids[0] as usize;
        let (bottom, top) = self.strata.span(w, li);
        let spacing = Vec3::new(1.0, self.joints[0].spacing, self.joints[1].spacing);
        let coords = |p: Vec3| Vec3::new(self.strata.coord(p), self.joint(p, li, 0), self.joint(p, li, 1)) * spacing;
        let centre = Vec3::new((bottom + top) * 0.5, ids[1] as f32 + 0.5, ids[2] as f32 + 0.5) * spacing;
        let m = Mat3::from_cols(self.strata.normal, self.joints[0].normal, self.joints[1].normal).transpose().inverse();
        // Folds and noise bend the cell away from the plain grid, slowly enough that a few steps find its centre.
        let mut c = Vec3::ZERO;
        for _ in 0..6 {
            c += m * (centre - coords(c));
        }
        let mine = |p: Vec3| {
            self.strata.layer_at(w, self.strata.coord(p)).0 == li
                && self.joint(p, li, 0).floor() as i32 == ids[1]
                && self.joint(p, li, 1).floor() as i32 == ids[2]
        };
        let g = gradient(|q| self.stratified(w, q, stage), c, 0.15).try_normalize().unwrap_or(Vec3::Y);
        let jitter =
            Vec3::new(unit(hash(ids[0], ids[1], ids[2], 1)), unit(hash(ids[0], ids[1], ids[2], 2)), unit(hash(ids[0], ids[1], ids[2], 3))) - 0.5;
        let g = (g + jitter * 0.15).normalize();
        let (j0, j1) = (self.joints[0].normal, self.joints[1].normal);
        // Folds tilt a bed, and the joints' noise shifts them, by up to about half a metre and a third of a spacing
        // across a cell, and spread joints widen it, so the search reaches that far past the cell around its centre. Of
        // the rock it finds: whether all of it is held, its extent along the face's normal and either joint's, and the
        // point of it furthest out along the normal.
        const N: [u32; 3] = [12, 9, 9];
        let span =
            Vec3::new(top - bottom + 1.0, self.joints[0].spacing, self.joints[1].spacing) * Vec3::new(1.0, 1.7 + self.uneven, 1.7 + self.uneven);
        let (mut found, mut held) = (false, true);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        let (mut inside, mut out) = (Vec3::ZERO, f32::MIN);
        let mut i = 0;
        while i < N[0] * N[1] * N[2] {
            let at = Vec3::new((i % N[0]) as f32, (i / N[0] % N[1]) as f32, (i / (N[0] * N[1])) as f32);
            i += 1;
            let p = c + m * ((at / (Vec3::new(N[0] as f32, N[1] as f32, N[2] as f32) - 1.0) - 0.5) * span);
            if !mine(p) {
                continue;
            }
            let v = self.stratified(w, p, stage);
            if v >= 0.0 {
                continue;
            }
            found = true;
            held &= v <= -SKIN;
            let along = Vec3::new(p.dot(g), p.dot(j0), p.dot(j1));
            (lo, hi) = (lo.min(along), hi.max(along));
            if (p - c).dot(g) >= out {
                (inside, out) = (p, (p - c).dot(g));
            }
        }
        if !found {
            return Face::whole(FALLEN);
        }
        if held {
            return Face::whole(HELD);
        }
        if (hi - lo).min_element() < BLOCK_LEAST {
            return Face::whole(FALLEN);
        }
        let at = {
            let (mut a, mut b) = (0.0, 0.0);
            while self.stratified(w, inside + g * b, stage) < 0.0 {
                a = b;
                b += 0.1;
            }
            for _ in 0..12 {
                let mid = (a + b) * 0.5;
                if self.stratified(w, inside + g * mid, stage) < 0.0 {
                    a = mid;
                } else {
                    b = mid;
                }
            }
            inside + g * b
        };
        Face { state: CUT, normal: g, at }
    }

    /// The face of block `ids` at the structure stage, into `out` from `at`.
    #[cfg(target_arch = "spirv")]
    pub fn store_face(&self, w: &[u32], ids: [i32; 3], out: &mut [u32], at: usize) {
        self.face(w, ids, Stage::Structure).store(out, at);
    }

    fn mass(&self, w: &[u32], p: Vec3, stage: Stage) -> f32 {
        let warped = if stage.has(Stage::Mass, 2) { warp(p, self.warp_freq, self.nseed) * self.warp_amp * 2.0 } else { Vec3::ZERO };
        let pw = p + warped;
        if self.ridge.some {
            let r = self.ridge.value;
            let block = rounded_box(r.rot.transpose() * (pw - r.center), r.half, 0.0);
            if stage.has(Stage::Mass, 0) {
                block.max((self.strata.coord(p) - r.dip_cut) / self.strata.coord_slope(p))
            } else {
                block
            }
        } else {
            self.outline.field(w, xz(pw), p.dot(self.strata.normal), stage)
        }
    }

    fn stratified(&self, w: &[u32], p: Vec3, stage: Stage) -> f32 {
        let m = self.mass(w, p, stage);
        if stage < Stage::Strata {
            return m;
        }
        // A soft bed weathers back under a hard one; the weathering rounds the step between them.
        let recess = self.strata.blended(w, self.strata.coord(p), |_| 0.12, |i| self.recess * self.strata.softness(w, i).powf(1.5));
        m + recess
    }

    // The gradients of the bed's and the two joints' coordinates at `p`, the same in every bed.
    fn planes(&self, p: Vec3) -> [Vec3; 3] {
        const H: f32 = 0.05;
        [
            gradient(|q| self.strata.coord(q), p, H) / (4.0 * H),
            gradient(|q| self.even(q, 0), p, H) / (4.0 * H),
            gradient(|q| self.even(q, 1), p, H) / (4.0 * H),
        ]
    }

    // The first and last beds whose cut, which runs on through the bed above, comes within `reach` metres of bed
    // coordinate `bed`.
    fn beds_near(&self, w: &[u32], bed: f32, slope: f32, reach: f32) -> (usize, usize) {
        let below = self.strata.layer_at(w, bed - reach * slope).0;
        (if below > 0 { below - 1 } else { 0 }, self.strata.layer_at(w, bed + reach * slope).0)
    }

    fn mantled(&self, w: &[u32], layer: usize) -> bool {
        !self.ridge.some && self.strata.softness(w, layer) > 0.5
    }

    fn stagger(&self, layer: usize, set: usize) -> f32 {
        unit(hash(layer as i32, set as i32, 7, self.nseed))
    }

    // Where `p` lies across joint set `j`, in spacings, before the set's joints are spread.
    fn even(&self, p: Vec3, j: usize) -> f32 {
        let offset = JOINT_WANDER * perlin(p * JOINT_WANDER_FREQ + Vec3::splat(j as f32 * 9.1), self.nseed ^ 77);
        p.dot(self.joints[j].normal) / self.joints[j].spacing + offset
    }

    fn joint(&self, p: Vec3, layer: usize, j: usize) -> f32 {
        self.place(p, layer, j).0
    }

    // Where `p` lies across joint set `j` in bed `layer`: the coordinate whose integers are the joints, and the one before
    // the joints were spread, which changes evenly through them, so distances are measured in it.
    fn place(&self, p: Vec3, layer: usize, j: usize) -> (f32, f32) {
        let u = self.even(p, j) + self.stagger(layer, j);
        (self.spread(u, layer, j), u)
    }

    // Cells to look across, either way, for a joint `metres` off, where the run changes by `rate` per metre.
    fn cells_within(&self, metres: f32, rate: f32) -> f32 {
        1.0 + metres * rate / (1.0 - self.uneven)
    }

    // Where the k-th joint of set `j` lies in bed `layer`, in `run`'s spacings before its stagger.
    fn joint_at(&self, k: i32, layer: usize, j: usize) -> f32 {
        k as f32 + self.uneven * (unit(hash(layer as i32, k, j as i32, self.nseed ^ 0x5e7)) - 0.5)
    }

    // Joints are not evenly spaced: the k-th of a set lies up to half of `uneven` spacings off its place, differently in
    // each bed. Returns the coordinate with the joints moved to the integers.
    fn spread(&self, u: f32, layer: usize, j: usize) -> f32 {
        let at = |k: i32| self.joint_at(k, layer, j);
        let k = u.floor() as i32;
        let n = if u < at(k) {
            k - 1
        } else if u >= at(k + 1) {
            k + 1
        } else {
            k
        };
        let (a, b) = (at(n), at(n + 1));
        n as f32 + (u - a) / (b - a)
    }

    fn width(&self, u: f32) -> f32 {
        CRACK_HALF + 0.3 * self.crack_gap * (0.5 + u)
    }

    // The rock before it cracks, asking for the cuts of blocks and beds out to `ask` metres off.
    fn solid(&self, w: &[u32], p: Vec3, stage: Stage, ask: f32) -> f32 {
        let mut d = self.stratified(w, p, stage);
        if stage.has(Stage::Structure, 0) {
            // A block's face is a plane cut into it. It cuts on through what is left of the bed above, as a fracture
            // does: stopped at the parting, it would leave that remnant standing as a plate over the cut. It is not
            // stopped at a depth either: a depth follows the surface, which the plane meets at a grazing angle, and the
            // wedge of air between them is thinner than a cell.
            // Each block is cut by its own plane, inside its own cell only: what is removed is the union, over this
            // block and the eight around it, of the cell beyond the plane, the cells overlapping by a little more than
            // the grain so two cut blocks leave no seam between them. A cut that jumped at a block's edge would leave
            // the step between two blocks to wherever the grid sampled it, a serrated wall.
            let planes = self.planes(p);
            let bed_slope = planes[0].length().max(1e-3);
            let joint_slope = [planes[1].length().max(1e-3), planes[2].length().max(1e-3)];
            // The planes' nominal directions, the same for every point of a block, so a block chips the same edge
            // wherever it is asked.
            let dirs = [self.strata.normal, self.joints[0].normal, self.joints[1].normal];
            let bed = self.strata.coord(p);
            // A bed's cut ends at the top of the bed above, and every bed whose cut comes near is asked, so the field does
            // not depend on which bed p is in.
            let (first, last) = self.beds_near(w, bed, bed_slope, ask);
            for l in first..=last {
                // A butte's soft beds lie under their own debris, with no blocks to show.
                if self.mantled(w, l) {
                    continue;
                }
                let ((s0, u0), (s1, u1)) = (self.place(p, l, 0), self.place(p, l, 1));
                let u = [u0, u1];
                let own = [s0.floor() as i32, s1.floor() as i32];
                let (bottom, top) = self.strata.span(w, l);
                let depth = self.facet_depth.min((top - bottom) / 3.0);
                let beds = (bottom - bed).max(bed - self.strata.span(w, l + 1).1) / bed_slope;
                let mut removed = f32::MAX;
                // A block k cells over lies at least k - 1 of the narrowest cells off.
                let (r0, r1) = (self.cells_within(ask + SEAM, joint_slope[0]) as i32, self.cells_within(ask + SEAM, joint_slope[1]) as i32);
                for a in -r0..=r0 {
                    for b in -r1..=r1 {
                        let cell = [own[0] + a, own[1] + b];
                        let sides = [
                            (self.joint_at(cell[0], l, 0), self.joint_at(cell[0] + 1, l, 0)),
                            (self.joint_at(cell[1], l, 1), self.joint_at(cell[1] + 1, l, 1)),
                        ];
                        let outside = beds
                            .max((sides[0].0 - u[0]).max(u[0] - sides[0].1) / joint_slope[0] - SEAM)
                            .max((sides[1].0 - u[1]).max(u[1] - sides[1].1) / joint_slope[1] - SEAM);
                        if outside > ask {
                            continue;
                        }
                        let ids = [l as i32, cell[0], cell[1]];
                        let face = self.faces.get(w, ids);
                        if face.state == HELD {
                            continue;
                        }
                        // What it held up of the bed above falls with it, as an undercut cliff retreats.
                        if face.state == FALLEN {
                            removed = removed.min(outside);
                            continue;
                        }
                        let h = hash(ids[0], ids[1], ids[2], self.nseed ^ 0xb10c);
                        let inset = CUT_LEAST + (depth - CUT_LEAST).max(0.0) * unit(h);
                        let beyond = (p - face.at).dot(face.normal) + inset;
                        // A block's edge where its face meets a joint or a parting is broken off along a chip square to
                        // neither, to a depth of 10 to 40 cm.
                        let roll = |salt: u32| unit(hash(ids[0], ids[1], ids[2], self.nseed ^ salt));
                        let edge = (roll(0xc1) * 3.0) as usize;
                        let chip = if self.broken && roll(0xc2) < 0.7 && dirs[edge].dot(face.normal).abs() < 0.6 {
                            let from = if edge == 0 {
                                (bed - bottom).min(top - bed) / bed_slope
                            } else {
                                (u[edge - 1] - sides[edge - 1].0).min(sides[edge - 1].1 - u[edge - 1]) / joint_slope[edge - 1]
                            };
                            0.5 * (from.abs() - beyond - (0.1 + 0.3 * roll(0xc3)))
                        } else {
                            f32::MAX
                        };
                        removed = removed.min(outside.max((-beyond).min(chip)));
                    }
                }
                d = d.max(-removed);
            }
            d = d.max(-DEEP);
        }
        if stage >= Stage::Weathering {
            // Eased across partings as the soft beds' recess is, so weathering steps nowhere a bed meets a bed.
            let soft = self.strata.blended(w, self.strata.coord(p), |_| 0.12, |i| self.strata.softness(w, i));
            if stage.has(Stage::Weathering, 0) {
                let upright = across(gradient(|q| self.mass(w, q, Stage::Mass), p, 0.5) / (4.0 * 0.5), Vec3::Y, 0.85, 0.35);
                let flute = ridged(Vec3::new(p.x * 1.1, p.y * 0.12, p.z * 1.1), 3, self.nseed ^ 99);
                d += self.flute_amp * flute * smoothstep(0.3, 1.5, p.y) * upright;
            }
            if !stage.has(Stage::Weathering, 1) {
                return d;
            }
            d += GRAIN * (0.6 + 0.8 * soft) * grain(p, self.nseed);
            d += 0.12 * soft * smoothstep(0.35, 0.7, perlin(p * 1.7, self.nseed ^ 1234));
        }
        d
    }

    // Folds `visit` over every wall a crack may open along near `p`, out to `ask` metres: the joints, and the short
    // fractures beside them. What is folded travels by value: the GPU cannot keep a closure's references to the caller.
    fn walls<S: Copy>(&self, w: &[u32], p: Vec3, ask: f32, mut state: S, visit: impl Fn(S, Wall) -> S) -> S {
        let bed = self.strata.coord(p);
        let planes = self.planes(p);
        let bed_slope = planes[0].length().max(1e-3);
        let (first, last) = self.beds_near(w, bed, bed_slope, ask);
        for l in first..=last {
            if self.mantled(w, l) {
                continue;
            }
            let (bottom, top) = self.strata.span(w, l);
            let inside = (bed - bottom).min(top - bed) / bed_slope;
            let places = [self.place(p, l, 0), self.place(p, l, 1)];
            for j in 0..2 {
                let (run, other) = if j == 0 { (planes[1], planes[2]) } else { (planes[2], planes[1]) };
                let ((s, u), (t, v)) = (places[j], places[1 - j]);
                let (rate, across) = (run.length().max(1e-3), other.length().max(1e-3));
                // A wall further off than a crack's widest half and `ask` opens nothing the hold at DEEP keeps.
                let reach = self.cells_within(self.width(1.0) + ask, rate);
                let first = (s - reach).ceil() as i32;
                let joints = ((s + reach).floor() as i32 - first + 1).max(0);
                // A block is split again by a short fracture beside its joints, which runs in from one of its edges
                // and from one of its partings and stops inside it.
                // The blocks either side across the other set are asked too, as a fracture's end reaches past the
                // block's edge.
                let rows = if self.broken { self.cells_within(ask, across) } else { 0.0 };
                let (first_k, first_m) = ((s - reach - 1.0).ceil() as i32, (t - rows).floor() as i32);
                let ms = ((t + rows).floor() as i32 - first_m + 1).max(0);
                let fractures = if self.broken { ((s + reach).floor() as i32 - first_k + 1).max(0) * ms } else { 0 };
                // One call to `visit` for both: the GPU build inlines it, and with it the whole field, at each call.
                for n in 0..joints + fractures {
                    let wall = if n < joints {
                        let k = first + n;
                        let h = hash(l as i32, k, j as i32, self.nseed ^ 0x0be4);
                        if unit(h) >= self.crack_persistence {
                            continue;
                        }
                        let at = u - self.joint_at(k, l, j);
                        Wall { layer: l, at, run, gap: self.width(unit(h >> 3)), bound: inside, deep: 1.0, near: at.abs() / rate }
                    } else {
                        let (k, m) = (first_k + (n - joints) / ms, first_m + (n - joints) % ms);
                        let roll = |salt: u32| unit(hash(l as i32, k, 2 * m + j as i32, self.nseed ^ salt));
                        if roll(0x5c0) >= 0.5 {
                            continue;
                        }
                        let (a, b) = (self.joint_at(k, l, j), self.joint_at(k + 1, l, j));
                        let plane = a + (b - a) * (0.35 + 0.3 * roll(0x5c1));
                        let (lo, hi) = (self.joint_at(m, l, 1 - j), self.joint_at(m + 1, l, 1 - j));
                        let reach_across = (hi - lo) * (0.3 + 0.4 * roll(0x5c2));
                        let edge = if roll(0x5c3) < 0.5 { (v - lo).min(lo + reach_across - v) } else { (hi - v).min(v - hi + reach_across) };
                        let reach_up = (top - bottom) * (0.35 + 0.4 * roll(0x5c4));
                        let parting =
                            if roll(0x5c5) < 0.5 { (top - bed).min(bed - top + reach_up) } else { (bed - bottom).min(bottom + reach_up - bed) };
                        let bound = (edge / across).min(parting / bed_slope);
                        let at = u - plane;
                        let (gap, deep, near) = (self.width(0.0), 0.7 * smoothstep(0.0, 0.8, bound), at.abs() / rate + (-bound).max(0.0));
                        Wall { layer: l, at, run, gap, bound, deep, near }
                    };
                    state = visit(state, wall);
                }
            }
        }
        state
    }

    // A crack opens along a joint, at least two cells wide all the way down, its floor square to its walls:
    // a floor that followed the surface would meet a crack running near parallel to it in a sliver. It opens only where
    // its plane meets the surface steeply enough for both lips to stay blunt, and shallows to nothing where it does not:
    // run along the surface, beneath it, it would leave a skin of rock over the gap. A crack along a joint ends at the
    // partings of its bed.
    fn cut(&self, w: &[u32], p: Vec3, stage: Stage, ask: f32) -> f32 {
        let d = self.solid(w, p, stage, ask);
        if !stage.has(Stage::Structure, 1) {
            return d;
        }
        // A crack shallows toward the ground, so it cuts no block off from it.
        let ground = smoothstep(0.3, 1.2, p.y);
        // How far the cracks open, and the surface's direction once a crack needs it.
        let (open, _, _) = self.walls(w, p, ask, (f32::MIN, Vec3::ZERO, false), move |(open, surface, read), wall| {
            // Signed metres from the wall, along its normal.
            let normal = wall.run.normalize_or_zero();
            let at = wall.at / wall.run.length().max(1e-3);
            if (wall.gap - at.abs()).min(wall.bound) <= d.max(open) {
                return (open, surface, read);
            }
            let surface = if read { surface } else { gradient(|q| self.mass(w, q, Stage::Mass), p, LIP_REACH) / (4.0 * LIP_REACH) };
            let depth = CRACK_DEPTH * wall.deep * ground * across(surface, normal, LIP_COS, LIP_COS);
            let floor = self.solid(w, p - normal * at, stage, ask) + depth;
            (open.max((wall.gap - at.abs()).min(floor).min(wall.bound)), surface, true)
        });
        d.max(open).max(-DEEP)
    }
}

words! {
    // A butte's pillar of cap rock: a rounded rectangle in plan, turned, standing to its own top.
    struct Pillar {
        at: Vec2,
        half: Vec2,
        turn: Mat2,
        round: f32,
        top: f32,
    }
}

words! {
    // A cleft cut down through the cap along a joint, leaving buttresses between.
    struct Slot {
        at: Vec2,
        half: Vec2,
        turn: Mat2,
    }
}

// Below this bed the steps run straight down, under the ground.
#[cfg(not(target_arch = "spirv"))]
const FLOOR: f32 = -2.0;

words! {
    /// A butte in profile: pillars of hard rock standing on beds that step out from the cliff's foot (the contact) down to
    /// the ground, each soft bed at its slope, each hard one as a short cliff, with a bench on a hard bed where the soft bed
    /// above it has retreated from its lip. The profile is a curve in the plane of the distance out from a pillar's plan
    /// and the bed coordinate, so its field is the distance to that curve.
    struct Outline {
        pillars: List<Pillar>,
        slots: List<Slot>,
        /// (out, bed) from the contact down, out never shrinking and bed never rising.
        steps: List<Vec2>,
    }
}

// An outline as it is drawn, before it is laid out in words; a cuesta's is empty.
#[cfg(not(target_arch = "spirv"))]
#[derive(Default)]
struct Draft {
    pillars: Vec<Pillar>,
    slots: Vec<Slot>,
    steps: Vec<Vec2>,
}

#[cfg(not(target_arch = "spirv"))]
impl Draft {
    fn new(r: &mut Rng, half: Vec2, contact: f32, cliff: f32, broad: bool) -> Self {
        let turn = Mat2::from_angle(r.angle());
        let top = contact + cliff;
        let mut pillars = vec![Pillar { at: Vec2::ZERO, half, turn, round: r.range(0.3, 0.7), top }];
        // A side of the cap, its outward direction in plan, and a point `t` (-1 to 1) along it.
        let side = |r: &mut Rng| {
            let k = r.below(4);
            let (out, along) = if k < 2 { (Vec2::X, Vec2::Y) } else { (Vec2::Y, Vec2::X) };
            let sign = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
            let (depth, width) = if k < 2 { (half.x, half.y) } else { (half.y, half.x) };
            let t = r.range(-0.8, 0.8);
            (turn * (out * sign), turn * (out * sign * depth + along * t * width))
        };
        let slots = (0..if broad { 6 + r.below(5) } else { 3 + r.below(4) })
            .map(|_| {
                let (out, at) = side(r);
                let half = Vec2::new(r.range(0.5, 1.8), r.range(0.16, 0.4));
                Slot { at, half, turn: Mat2::from_cols(out, out.perp()) }
            })
            .collect();
        if r.f() < if broad { 0.3 } else { 0.55 } {
            let (out, edge) = side(r);
            let spire = Vec2::new(r.range(0.45, 0.8), r.range(0.45, 0.8));
            let at = edge + out * (r.range(0.5, 1.1) + spire.x);
            pillars.push(Pillar { at, half: spire, turn: Mat2::from_cols(out, out.perp()), round: 0.3, top: top - cliff * r.range(0.1, 0.35) });
        }
        Draft { pillars, slots, steps: vec![Vec2::new(0.0, contact)] }
    }

    // The cliff's foot is the parting at or above where it was drawn: rock above it is cap.
    fn step_down(&mut self, strata: &mut Strata, heap: &mut Heap, r: &mut Rng) {
        let contact = strata.span(&heap.0, strata.layer_at(&heap.0, self.steps[0].y).0).1;
        for p in &mut self.pillars {
            p.top += contact - self.steps[0].y;
        }
        strata.harden_above(heap, contact - 1e-3);
        let w = &heap.0;
        self.steps[0].y = contact;
        let mut at = self.steps[0];
        let mut i = strata.layer_at(w, at.y - 1e-3).0;
        let mut soft_above = false;
        while at.y > FLOOR {
            let bottom = strata.span(w, i).0.max(FLOOR);
            let soft = strata.softness(w, i) > 0.5;
            if soft_above && !soft {
                let bench = r.range(0.4, 1.5);
                at += Vec2::new(bench, -(bench * r.range(0.1, 0.25)).min((at.y - bottom) * 0.5));
                self.steps.push(at);
            }
            // A hard bed stands as a short cliff at its lip, and below that lies under its own debris, steeper than a
            // soft bed's.
            if !soft {
                let lip = (at.y - bottom).min(r.range(0.25, 0.6));
                at += Vec2::new(lip / r.range(70.0f32, 82.0).to_radians().tan(), -lip);
                self.steps.push(at);
            }
            let slope: f32 = if soft { r.range(26.0, 36.0) } else { r.range(40.0, 50.0) };
            at += Vec2::new((at.y - bottom) / slope.to_radians().tan(), bottom - at.y);
            self.steps.push(at);
            soft_above = soft;
            i = i.saturating_sub(1);
        }
    }

    fn put(&self, heap: &mut Heap) -> Outline {
        Outline { pillars: heap.list(&self.pillars), slots: heap.list(&self.slots), steps: heap.list(&self.steps) }
    }
}

impl Outline {
    #[cfg(not(target_arch = "spirv"))]
    fn extent(&self, w: &[u32]) -> (f32, f32) {
        let out = self.steps.get(w, self.steps.len() - 1).x;
        let reach = self.pillars.iter(w).map(|p| p.at.length() + p.half.length() + out).fold(0.0, f32::max);
        (reach, self.pillars.iter(w).map(|p| p.top).fold(0.0, f32::max))
    }

    // How far out the beds reach at bed `b`.
    fn out_at(&self, w: &[u32], b: f32) -> f32 {
        for i in 0..self.steps.len() - 1 {
            let (s, t) = (self.steps.get(w, i), self.steps.get(w, i + 1));
            if b >= s.y {
                return s.x;
            }
            if b > t.y {
                return s.x + (t.x - s.x) * (s.y - b) / (s.y - t.y);
            }
        }
        self.steps.get(w, self.steps.len() - 1).x
    }

    // Signed distance in the profile's plane from (`h` out from a pillar's plan, bed `b`) to a pillar topped at `top`.
    fn profile(&self, w: &[u32], h: f32, b: f32, top: f32) -> f32 {
        let q = Vec2::new(h, b);
        let segment = |a: Vec2, c: Vec2| {
            let ab = c - a;
            let t = ((q - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            q.distance(a + ab * t)
        };
        let corner = Vec2::new(0.0, top);
        let mut d = if h <= 0.0 { (b - top).abs() } else { q.distance(corner) };
        d = d.min(segment(corner, self.steps.get(w, 0)));
        for i in 0..self.steps.len() - 1 {
            d = d.min(segment(self.steps.get(w, i), self.steps.get(w, i + 1)));
        }
        let last = self.steps.get(w, self.steps.len() - 1);
        d = d.min(if b <= last.y { (h - last.x).abs() } else { q.distance(last) });
        if b <= top && h <= self.out_at(w, b) {
            -d
        } else {
            d
        }
    }

    fn field(&self, w: &[u32], q: Vec2, b: f32, stage: Stage) -> f32 {
        let mut cleft = f32::MIN;
        let slots = if stage.has(Stage::Mass, 1) { self.slots.len() } else { 0 };
        for i in 0..slots {
            let s = self.slots.get(w, i);
            cleft = cleft.max(-rect(s.turn.transpose() * (q - s.at), s.half, 0.1));
        }
        let mut d = f32::MAX;
        for i in 0..self.pillars.len() {
            let p = self.pillars.get(w, i);
            let h = rect(p.turn.transpose() * (q - p.at), p.half, p.round).max(cleft);
            d = d.min(if stage.has(Stage::Mass, 0) { self.profile(w, h, b, p.top) } else { h.max(b - p.top) });
        }
        d
    }
}

// 0 where `g` is within acos(`cos`) of `axis` either way, rising to 1 where its component along `axis` is `width` below
// `cos` × |g|. A short gradient (in a hollow, or between blocks, where the surface has no one direction) gates to
// nothing: normalised, it would swing round within a centimetre and take whatever it gates with it.
fn across(g: Vec3, axis: Vec3, cos: f32, width: f32) -> f32 {
    smoothstep(0.0, -width, g.dot(axis).abs() - cos * g.length())
}

impl Carve for Jointed {
    fn carve(&self, w: &[u32], p: Vec3, stage: Stage) -> f32 {
        self.cut(w, p, stage, DEEP)
    }
}

#[cfg(not(target_arch = "spirv"))]
impl Body for Jointed {
    fn steepest(&self) -> Bound {
        // Measured: a soft bed's recess deepens along the beds' normal where the mass already slopes that way, and the
        // cracks and weathering add their own slopes to it, together far less steep than their sum.
        Bound::Measured(5.25)
    }

    fn surface(&self, w: &[u32], p: Vec3) -> Surface {
        let layer = self.strata.layer_at(w, self.strata.coord(p)).0;
        let soft = self.strata.softness(w, layer);
        let c = self.strata.banded(w, p) * (0.65 + 0.35 * self.crack(w, p, layer));
        Surface { color: c, lamination: 0.35 + 0.5 * soft, grain: 0.5 + 0.4 * soft, cracks: 0.6 - 0.3 * soft, fresh: 0.0 }
    }

    fn coats(&self) -> Coats {
        let butte = !self.ridge.some;
        Coats {
            // A butte's skirt is all gentle slope, and dust as thick as on a cuesta's ledges frosts it white. On a
            // cuesta's broken faces dense streaks hang like a curtain over the joints.
            dust: if butte { 0.35 } else { 1.0 },
            spalls: 0.7,
            lichen: 0.45,
            moss: 0.25,
            streaks: if butte { 0.9 } else { 0.35 },
            stain: VARNISH,
            veins: 0.35,
            vein_width: (0.006, 0.02),
        }
    }

    fn strata(&self) -> Option<&Strata> {
        Some(&self.strata)
    }

    fn extent(&self, w: &[u32]) -> (f32, f32) {
        // The warp moves the surface by under a metre.
        match self.ridge.get() {
            Some(r) => ((r.center * Vec3::new(1.0, 0.0, 1.0)).length() + r.half.length() + 1.0, r.center.y + r.half.length()),
            None => {
                let (reach, top) = self.outline.extent(w);
                (reach + 1.0, top + 1.0)
            }
        }
    }

    fn debris(&self, _: &[u32]) -> Option<Debris> {
        let block = Some((self.joints[0].spacing + self.joints[1].spacing) * 0.5);
        let n = self.joints[0].normal;
        let joint = Some(Vec2::new(n.x, n.z).perp());
        Some(if self.ridge.some {
            Debris { block, joint, ..TALUS }
        } else {
            // A butte's soft beds are its slope; what falls from the cliff banks over their foot.
            Debris { height: (0.22, 0.32), scatter: 0.7, block, joint, ..TALUS }
        })
    }

    fn prepare(&mut self, heap: &mut Heap, lo: Vec3, hi: Vec3, batch: Batch) {
        self.tabulate(heap, lo, hi, DEEP, batch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_comes_back_from_its_words_as_it_went_in() {
        let face = Face { state: CUT, normal: Vec3::new(0.6, -0.8, 0.0), at: Vec3::new(1.5, -2.25, 7.0) };
        let mut out = [0; FACE_WORDS];
        face.store(&mut out, 0);
        let back = Face::read(&out, 0);
        assert!(back.state == face.state && back.normal == face.normal && back.at == face.at);
    }

    // The GPU's sines and roots round differently from the CPU's; a block on the edge of a threshold would stand, fall or
    // be cut differently, a change of a whole block, so every face of several seeds is compared.
    #[cfg(feature = "gpu")]
    #[test]
    fn the_gpu_finds_the_same_faces_as_the_cpu() {
        let gpu = crate::Gpu::new().expect("this test needs a GPU");
        let on_gpu = |entry: &'static str, words: &[u32], input: &[u32], stride: usize, per: usize| Some(gpu.batch(entry, words, input, stride, per));
        let mut failures = Vec::new();
        for kind in [Kind::Butte, Kind::Cuesta] {
            for seed in 0..6u64 {
                let [cpu, gpu]: [Vec<Face>; 2] = [&|_: &'static str, _: &[u32], _: &[u32], _: usize, _: usize| None, &on_gpu as Batch].map(|batch| {
                    let (mut r, nseed) = crate::stream(seed);
                    let mut heap = Heap(vec![0; 2]);
                    let mut rock = Jointed::new(kind, seed, nseed, &mut r, &mut heap);
                    let (reach, top) = rock.extent(&heap.0);
                    rock.tabulate(&mut heap, Vec3::new(-reach, -0.5, -reach), Vec3::new(reach, top, reach), DEEP, batch);
                    let n = rock.faces.n;
                    (0..(n[0] * n[1] * n[2]) as usize).map(|i| rock.faces.faces.get(&heap.0, i)).collect()
                });
                let cut = cpu.iter().filter(|f| f.state == CUT).count();
                let differ = cpu.iter().zip(&gpu).filter(|(a, b)| a.state != b.state).count();
                let moved = cpu
                    .iter()
                    .zip(&gpu)
                    .filter(|(a, _)| a.state == CUT)
                    .map(|(a, b)| (a.at - b.at).length().max((a.normal - b.normal).length()))
                    .fold(0.0, f32::max);
                println!("{kind:?} seed {seed}: {} faces, {cut} cut, {differ} differ in state, cut faces moved by up to {moved:.1e}", cpu.len());
                let finite = gpu.iter().all(|f| f.at.is_finite() && f.normal.is_finite());
                if differ > 0 || moved > 1e-3 || !finite || cut == 0 {
                    failures.push(format!("{kind:?} seed {seed}: {cut} cut, {differ} states differ, moved {moved:.1e}, finite {finite}"));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    // The field asks for beds, blocks and crack walls only out to the depth it is held at. Asking out to four metres
    // instead gives the same field, to the bit, at the structure and finished stages, at points through the rock and just
    // outside it, where the field is at most 0.5: a part left out that could still matter would step the field there.
    #[test]
    fn jointed_fields_ignore_what_lies_past_their_hold() {
        const DRAWS: u64 = 12_000;
        const LEAST: usize = 5_000;
        const FAR: f32 = 4.0;
        let mut failures = Vec::new();
        for kind in [Kind::Butte, Kind::Cuesta] {
            for stage in [Stage::Structure, Stage::Weathering] {
                let (mut kept, mut differ) = (0, Vec::new());
                for seed in 0..5u64 {
                    let (mut r, nseed) = crate::stream(seed);
                    let mut heap = Heap::default();
                    let mut rock = Jointed::new(kind, seed, nseed, &mut r, &mut heap);
                    let (reach, top) = rock.extent(&heap.0);
                    rock.tabulate(&mut heap, Vec3::new(-reach, -0.5, -reach), Vec3::new(reach, top, reach), FAR, &|_, _, _, _, _| None);
                    let w = &heap.0;
                    let found: Vec<(Vec3, f32, f32)> = (0..DRAWS)
                        .into_par_iter()
                        .filter_map(|i| {
                            let mut r = Rng((seed << 48) ^ i);
                            let p = Vec3::new(r.range(-reach, reach), r.range(-0.5, top), r.range(-reach, reach));
                            let v = rock.carve(w, p, stage);
                            (v <= 0.5).then(|| (p, v, rock.cut(w, p, stage, FAR)))
                        })
                        .collect();
                    kept += found.iter().filter(|f| f.1 > -DEEP).count();
                    differ.extend(found.into_iter().filter(|f| f.1 != f.2).map(|f| (seed, f)));
                }
                println!("{kind:?} {stage:?}: {} points differ; {kept} lie above the hold", differ.len());
                if kept < LEAST || !differ.is_empty() {
                    failures.push(format!("{kind:?} {stage:?}: {kept} points, differing {:?}", &differ[..differ.len().min(5)]));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }
}
