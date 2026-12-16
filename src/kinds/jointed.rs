use crate::cover::{Coats, VARNISH};
use crate::noise::{hash, perlin, ridged, unit};
use crate::shape::{by_seed, gradient, grain, rect, rounded_box, smoothstep, warp, xz, Rng, Strata};
use crate::talus::{Debris, TALUS};
use crate::{Body, Kind, Stage, Surface};
use glam::{Mat2, Mat3, Vec2, Vec3};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

const BEDDED: [[[f32; 3]; 3]; 5] = [
    [[0.58, 0.27, 0.14], [0.70, 0.42, 0.24], [0.48, 0.22, 0.12]],
    [[0.66, 0.52, 0.34], [0.78, 0.68, 0.50], [0.55, 0.42, 0.28]],
    [[0.52, 0.51, 0.48], [0.64, 0.62, 0.58], [0.42, 0.41, 0.40]],
    [[0.80, 0.70, 0.56], [0.66, 0.40, 0.26], [0.88, 0.84, 0.74]],
    [[0.62, 0.46, 0.46], [0.80, 0.70, 0.66], [0.46, 0.36, 0.40]],
];
#[derive(Clone, Copy)]
enum Form {
    Plain,
    Broad,
    Tall,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy)]
enum Face {
    Held,
    Fallen,
    Cut { normal: Vec3, at: Vec3 },
}

type Faces = HashMap<[i32; 3], Face>;

struct JointSet {
    normal: Vec3,
    spacing: f32,
}

struct Cut {
    d: f32,
    layer: usize,
    crack: f32,
}

pub struct Jointed {
    id: u64,
    faces: Mutex<HashMap<(u32, [i32; 3]), Face>>,
    nseed: u32,
    plan: Plan,
    warp_amp: f32,
    warp_freq: f32,
    strata: Strata,
    recess: f32,
    joints: [JointSet; 2],
    facet_depth: f32,
    crack_gap: f32,
    crack_persistence: f32,
    flute_amp: f32,
    coats: Coats,
    /// How far, in spacings, a joint may lie from its even place.
    uneven: f32,
    /// Whether blocks are broken further: their edges chipped and short fractures run into them.
    broken: bool,
}

/// The mass the beds are cut from.
enum Plan {
    /// A cuesta: a box whose top is cut along its beds, through the middle of the bed at `dip_cut`.
    Ridge {
        center: Vec3,
        half: Vec3,
        rot: Mat3,
        dip_cut: f32,
    },
    Butte(Outline),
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

impl Jointed {
    pub fn new(kind: Kind, seed: u64, nseed: u32, r: &mut Rng) -> Self {
        let form = by_seed(seed, &[Form::Plain, Form::Broad, Form::Tall]);
        let (mut plan, tilt, thickness, recess, facet_depth, spacing);
        match kind {
            Kind::Cuesta => {
                let (half, t) = match form {
                    Form::Plain => (Vec3::new(r.range(4.5, 5.5), r.range(2.6, 3.4), r.range(2.0, 2.8)), r.range(0.35, 0.6)),
                    Form::Broad => (Vec3::new(r.range(5.5, 6.5), r.range(2.0, 2.6), r.range(3.0, 3.8)), r.range(0.2, 0.32)),
                    Form::Tall => (Vec3::new(r.range(5.5, 6.8), r.range(2.8, 3.4), r.range(1.3, 1.8)), r.range(0.85, 1.05)),
                };
                let rot = Mat3::from_rotation_y(r.range(-0.3, 0.3));
                plan = Plan::Ridge { center: Vec3::new(0.0, half.y - 0.8, 0.0), half, rot, dip_cut: 0.0 };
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
                plan = Plan::Butte(Outline::new(r, half, contact, cliff, matches!(form, Form::Broad)));
                tilt = r.range(0.0, 0.08);
                (thickness, recess) = ((0.3, 1.3), 0.4);
                (facet_depth, spacing) = (0.25, (1.4, 3.0));
            }
        }
        let mut strata = Strata::new(r, nseed, tilt, thickness, by_seed(seed, &BEDDED));
        match &mut plan {
            // A cuesta's dip slope runs along its beds, through the middle of one: cut across the beds, or near a
            // parting, it would leave a plate of the bed thinner than a cell.
            Plan::Ridge { center, half, dip_cut, .. } => {
                let (bottom, top) = strata.span(strata.layer_at(center.y + half.y * 0.6).0);
                *dip_cut = (bottom + top) * 0.5;
            }
            Plan::Butte(o) => o.step_down(&mut strata, r),
        }
        // Joints open square to the bedding, as they do in rock that was bedded before it was tilted, and the two sets near
        // square to each other.
        let a0 = r.range(0.0, std::f32::consts::PI);
        let a1 = a0 + std::f32::consts::FRAC_PI_2 + r.range(-0.1, 0.1);
        let joints = [a0, a1].map(|a| {
            let across = Vec3::new(a.cos(), 0.0, a.sin());
            JointSet { normal: (across - strata.normal * across.dot(strata.normal)).normalize(), spacing: r.range(spacing.0, spacing.1) }
        });
        Jointed {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            faces: Mutex::default(),
            nseed,
            plan,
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
            // A butte's skirt is all gentle slope, and dust as thick as on a cuesta's ledges frosts it white. On a
            // cuesta's broken faces dense streaks hang like a curtain over the joints.
            coats: Coats {
                dust: if kind == Kind::Butte { 0.35 } else { 1.0 },
                spalls: 0.7,
                lichen: 0.45,
                moss: 0.25,
                streaks: if kind == Kind::Cuesta { 0.35 } else { 0.9 },
                stain: VARNISH,
                veins: 0.35,
                vein_width: (0.006, 0.02),
            },
            uneven: if kind == Kind::Cuesta { 0.4 } else { 0.0 },
            broken: kind == Kind::Cuesta,
        }
    }

    fn mass(&self, p: Vec3) -> f32 {
        let pw = p + warp(p, self.warp_freq, self.nseed) * self.warp_amp * 2.0;
        match &self.plan {
            Plan::Butte(o) => o.field(xz(pw), p.dot(self.strata.normal)),
            Plan::Ridge { center, half, rot, dip_cut } => {
                rounded_box(rot.transpose() * (pw - *center), *half, 0.0).max((self.strata.coord(p) - dip_cut) / self.strata.coord_slope(p))
            }
        }
    }

    fn stratified(&self, p: Vec3, stage: Stage) -> f32 {
        let m = self.mass(p);
        if stage < Stage::Strata {
            return m;
        }
        // A soft bed weathers back under a hard one; the weathering rounds the step between them.
        let recess = self.strata.blended(self.strata.coord(p), |_| 0.12, |i| self.recess * self.strata.softness(i).powf(1.5));
        m + recess
    }

    // The gradients of the bed's and the two joints' coordinates at `p`, the same in every bed.
    fn planes(&self, p: Vec3) -> [Vec3; 3] {
        const H: f32 = 0.05;
        let g = |f: &dyn Fn(Vec3) -> f32| gradient(f, p, H) / (4.0 * H);
        [g(&|q| self.strata.coord(q)), g(&|q| self.even(q, 0)), g(&|q| self.even(q, 1))]
    }

    // The beds whose cut, which runs on through the bed above, comes within `reach` metres of bed coordinate `bed`.
    fn beds_near(&self, bed: f32, slope: f32, reach: f32) -> std::ops::RangeInclusive<usize> {
        let at = |b: f32| self.strata.layer_at(b).0;
        at(bed - reach * slope).saturating_sub(1)..=at(bed + reach * slope)
    }

    fn mantled(&self, layer: usize) -> bool {
        matches!(self.plan, Plan::Butte(_)) && self.strata.softness(layer) > 0.5
    }

    fn stagger(&self, layer: usize, set: usize) -> f32 {
        unit(hash(layer as i32, set as i32, 7, self.nseed))
    }

    // Where `p` lies across joint set `j`, in spacings, before the set's joints are spread.
    fn even(&self, p: Vec3, j: usize) -> f32 {
        let offset = 0.35 * perlin(p * 0.22 + Vec3::splat(j as f32 * 9.1), self.nseed ^ 77);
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

    // A block's face depends only on the block, and a block is sampled thousands of times, so each thread remembers
    // it, and the formation remembers it for every thread behind a lock that only a thread's first sample of a block
    // takes. The id tells a thread when the formation changed.
    fn block_face(&self, ids: [i32; 3], stage: Stage) -> Face {
        thread_local! {
            static CACHE: RefCell<((u64, u32), Faces)> = RefCell::new(((u64::MAX, 0), HashMap::new()));
        }
        CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            let key = (self.id, stage as u32);
            if cache.0 != key {
                *cache = (key, HashMap::new());
            }
            if let Some(v) = cache.1.get(&ids) {
                return *v;
            }
            let shared = self.faces.lock().unwrap().get(&(stage as u32, ids)).copied();
            let v = shared.unwrap_or_else(|| {
                let v = self.face(ids, stage);
                self.faces.lock().unwrap().insert((stage as u32, ids), v);
                v
            });
            cache.1.insert(ids, v);
            v
        })
    }

    // A block's face is the plane square to its outward direction that touches the rock of its own cell, so its inset
    // is the deepest it cuts, whatever other rock shares the cell.
    fn face(&self, ids: [i32; 3], stage: Stage) -> Face {
        let li = ids[0] as usize;
        let (bottom, top) = self.strata.span(li);
        let spacing = Vec3::new(1.0, self.joints[0].spacing, self.joints[1].spacing);
        let coords = |p: Vec3| Vec3::new(self.strata.coord(p), self.joint(p, li, 0), self.joint(p, li, 1)) * spacing;
        let centre = Vec3::new((bottom + top) * 0.5, ids[1] as f32 + 0.5, ids[2] as f32 + 0.5) * spacing;
        let m = Mat3::from_cols(self.strata.normal, self.joints[0].normal, self.joints[1].normal).transpose().inverse();
        // Folds and noise bend the cell away from the plain grid, slowly enough that a few steps find its centre.
        let mut c = Vec3::ZERO;
        for _ in 0..6 {
            c += m * (centre - coords(c));
        }
        let mine = |p: Vec3| self.strata.layer_at(self.strata.coord(p)).0 == li && (0..2).all(|j| self.joint(p, li, j).floor() as i32 == ids[j + 1]);
        // Folds tilt a bed, and the joints' noise shifts them, by up to about half a metre and a third of a spacing
        // across a cell, and spread joints widen it, so the search reaches that far past the cell around its centre.
        const N: [usize; 3] = [12, 9, 9];
        let span =
            Vec3::new(top - bottom + 1.0, self.joints[0].spacing, self.joints[1].spacing) * Vec3::new(1.0, 1.7 + self.uneven, 1.7 + self.uneven);
        let rock: Vec<(Vec3, f32)> = (0..N[0] * N[1] * N[2])
            .filter_map(|i| {
                let at = [i % N[0], i / N[0] % N[1], i / (N[0] * N[1])];
                let p = c + m * (Vec3::from_array(std::array::from_fn(|k| at[k] as f32 / (N[k] - 1) as f32 - 0.5)) * span);
                let v = self.stratified(p, stage);
                (v < 0.0 && mine(p)).then_some((p, v))
            })
            .collect();
        if rock.is_empty() {
            return Face::Fallen;
        }
        if rock.iter().all(|r| r.1 <= -SKIN) {
            return Face::Held;
        }
        let g = gradient(|q| self.stratified(q, stage), c, 0.15).try_normalize().unwrap_or(Vec3::Y);
        let jitter =
            Vec3::new(unit(hash(ids[0], ids[1], ids[2], 1)), unit(hash(ids[0], ids[1], ids[2], 2)), unit(hash(ids[0], ids[1], ids[2], 3))) - 0.5;
        let g = (g + jitter * 0.15).normalize();
        let extent = |dir: Vec3| {
            let along = rock.iter().map(|r| r.0.dot(dir));
            along.clone().fold(f32::MIN, f32::max) - along.fold(f32::MAX, f32::min)
        };
        if [g, self.joints[0].normal, self.joints[1].normal].into_iter().any(|dir| extent(dir) < BLOCK_LEAST) {
            return Face::Fallen;
        }
        let inside = rock.iter().map(|r| r.0).max_by(|a, b| (*a - c).dot(g).total_cmp(&(*b - c).dot(g))).expect("the block has rock");
        let at = {
            let (mut a, mut b) = (0.0, 0.0);
            while self.stratified(inside + g * b, stage) < 0.0 {
                a = b;
                b += 0.1;
            }
            for _ in 0..12 {
                let mid = (a + b) * 0.5;
                if self.stratified(inside + g * mid, stage) < 0.0 {
                    a = mid;
                } else {
                    b = mid;
                }
            }
            inside + g * b
        };
        Face::Cut { normal: g, at }
    }

    // The rock before it cracks, and its bed, asking for the cuts of blocks and beds out to `ask` metres off.
    fn solid(&self, p: Vec3, stage: Stage, ask: f32) -> (f32, usize) {
        let mut d = self.stratified(p, stage);
        let layer = self.strata.layer_at(self.strata.coord(p)).0;
        if stage >= Stage::Structure {
            // A block's face is a plane cut into it. It cuts on through what is left of the bed above, as a fracture
            // does: stopped at the parting, it would leave that remnant standing as a plate over the cut. It is not
            // stopped at a depth either: a depth follows the surface, which the plane meets at a grazing angle, and the
            // wedge of air between them is thinner than a cell.
            // Each block is cut by its own plane, inside its own cell only: what is removed is the union, over this
            // block and the eight around it, of the cell beyond the plane, the cells overlapping by a little more than
            // the grain so two cut blocks leave no seam between them. A cut that jumped at a block's edge would leave
            // the step between two blocks to wherever the grid sampled it, a serrated wall.
            let [bed_slope, j0, j1] = self.planes(p);
            let bed_slope = bed_slope.length().max(1e-3);
            let joint_slope = [j0, j1].map(|g| g.length().max(1e-3));
            // The planes' nominal directions, the same for every point of a block, so a block chips the same edge
            // wherever it is asked.
            let dirs = [self.strata.normal, self.joints[0].normal, self.joints[1].normal];
            let bed = self.strata.coord(p);
            let mut face = |l: usize| {
                let [(s0, u0), (s1, u1)] = [0, 1].map(|j| self.place(p, l, j));
                let u = [u0, u1];
                let own = [s0, s1].map(|s| s.floor() as i32);
                let (bottom, top) = self.strata.span(l);
                let depth = self.facet_depth.min((top - bottom) / 3.0);
                let beds = (bottom - bed).max(bed - self.strata.span(l + 1).1) / bed_slope;
                let mut removed = f32::MAX;
                // A block k cells over lies at least k - 1 of the narrowest cells off.
                let [r0, r1] = joint_slope.map(|slope| self.cells_within(ask + SEAM, slope) as i32);
                for cell in (-r0..=r0).flat_map(|a| (-r1..=r1).map(move |b| [a, b])) {
                    let cell = [own[0] + cell[0], own[1] + cell[1]];
                    let sides = [0, 1].map(|j| (self.joint_at(cell[j], l, j), self.joint_at(cell[j] + 1, l, j)));
                    let outside = [0, 1].map(|j| (sides[j].0 - u[j]).max(u[j] - sides[j].1) / joint_slope[j] - SEAM).into_iter().fold(beds, f32::max);
                    if outside > ask {
                        continue;
                    }
                    let ids = [l as i32, cell[0], cell[1]];
                    let h = hash(ids[0], ids[1], ids[2], self.nseed ^ 0xb10c);
                    let (normal, at) = match self.block_face(ids, stage) {
                        Face::Held => continue,
                        // What it held up of the bed above falls with it, as an undercut cliff retreats.
                        Face::Fallen => {
                            removed = removed.min(outside);
                            continue;
                        }
                        Face::Cut { normal, at } => (normal, at),
                    };
                    let inset = CUT_LEAST + (depth - CUT_LEAST).max(0.0) * unit(h);
                    let beyond = (p - at).dot(normal) + inset;
                    // A block's edge where its face meets a joint or a parting is broken off along a chip square to
                    // neither, to a depth of 10 to 40 cm.
                    let roll = |salt: u32| unit(hash(ids[0], ids[1], ids[2], self.nseed ^ salt));
                    let edge = (roll(0xc1) * 3.0) as usize;
                    let chip = if self.broken && roll(0xc2) < 0.7 && dirs[edge].dot(normal).abs() < 0.6 {
                        let from = match edge {
                            0 => (bed - bottom).min(top - bed) / bed_slope,
                            j => (u[j - 1] - sides[j - 1].0).min(sides[j - 1].1 - u[j - 1]) / joint_slope[j - 1],
                        };
                        0.5 * (from.abs() - beyond - (0.1 + 0.3 * roll(0xc3)))
                    } else {
                        f32::MAX
                    };
                    removed = removed.min(outside.max((-beyond).min(chip)));
                }
                d = d.max(-removed);
            };
            // A bed's cut ends at the top of the bed above, and every bed whose cut comes near is asked, so the field does
            // not depend on which bed p is in.
            // A butte's soft beds lie under their own debris, with no blocks to show.
            for l in self.beds_near(bed, bed_slope, ask).filter(|&l| !self.mantled(l)) {
                face(l);
            }
            d = d.max(-DEEP);
        }
        if stage >= Stage::Weathering {
            // Eased across partings as the soft beds' recess is, so weathering steps nowhere a bed meets a bed.
            let soft = self.strata.blended(self.strata.coord(p), |_| 0.12, |i| self.strata.softness(i));
            let upright = across(gradient(|q| self.mass(q), p, 0.5) / (4.0 * 0.5), Vec3::Y, 0.85, 0.35);
            let flute = ridged(Vec3::new(p.x * 1.1, p.y * 0.12, p.z * 1.1), 3, self.nseed ^ 99);
            d += self.flute_amp * flute * smoothstep(0.3, 1.5, p.y) * upright;
            d += GRAIN * (0.6 + 0.8 * soft) * grain(p, self.nseed);
            d += 0.12 * soft * smoothstep(0.35, 0.7, perlin(p * 1.7, self.nseed ^ 1234));
        }
        (d, layer)
    }

    // A crack opens along a joint, at least two cells wide all the way down, its floor square to its walls:
    // a floor that followed the surface would meet a crack running near parallel to it in a sliver. It opens only where
    // its plane meets the surface steeply enough for both lips to stay blunt, and shallows to nothing where it does not:
    // run along the surface, beneath it, it would leave a skin of rock over the gap. A crack along a joint ends at the
    // partings of its bed.
    fn cut(&self, p: Vec3, stage: Stage, ask: f32) -> Cut {
        let (mut d, layer) = self.solid(p, stage, ask);
        if stage < Stage::Structure {
            return Cut { d, layer, crack: 1.0 };
        }
        let mut surface: Option<Vec3> = None;
        let width = |u: f32| CRACK_HALF + 0.3 * self.crack_gap * (0.5 + u);
        // A crack shallows toward the ground, so it cuts no block off from it.
        let ground = smoothstep(0.3, 1.2, p.y);
        let bed = self.strata.coord(p);
        let mut open = f32::MIN;
        let mut nearest = f32::MAX;
        // Signed metres from the wall, along the plane's normal `slope`, its width, how far the crack may run past its
        // ends, and how deep it goes, as a share of a joint's crack.
        let mut wall = |at: f32, slope: Vec3, gap: f32, bound: f32, deep: f32| {
            let normal = slope.normalize_or_zero();
            let at = at / slope.length().max(1e-3);
            if (gap - at.abs()).min(bound) <= d.max(open) {
                return;
            }
            let surface = *surface.get_or_insert_with(|| gradient(|q| self.mass(q), p, LIP_REACH) / (4.0 * LIP_REACH));
            let depth = CRACK_DEPTH * deep * ground * across(surface, normal, LIP_COS, LIP_COS);
            let floor = self.solid(p - normal * at, stage, ask).0 + depth;
            open = open.max((gap - at.abs()).min(floor).min(bound));
        };
        let [bed_slope, j0, j1] = self.planes(p);
        let bed_slope = bed_slope.length().max(1e-3);
        for l in self.beds_near(bed, bed_slope, ask).filter(|&l| !self.mantled(l)) {
            let (bottom, top) = self.strata.span(l);
            let inside = (bed - bottom).min(top - bed) / bed_slope;
            let places = [0, 1].map(|j| self.place(p, l, j));
            for (j, run) in [(0, j0), (1, j1)] {
                let ((s, u), (t, v)) = (places[j], places[1 - j]);
                let (rate, across) = (run.length().max(1e-3), [j0, j1][1 - j].length().max(1e-3));
                // A wall further off than a crack's widest half and `ask` opens nothing the hold at DEEP keeps.
                let reach = self.cells_within(width(1.0) + ask, rate);
                for k in (s - reach).ceil() as i32..=(s + reach).floor() as i32 {
                    let h = hash(l as i32, k, j as i32, self.nseed ^ 0x0be4);
                    if unit(h) < self.crack_persistence {
                        let at = u - self.joint_at(k, l, j);
                        wall(at, run, width(unit(h >> 3)), inside, 1.0);
                        if l == layer {
                            nearest = nearest.min(at.abs() / rate);
                        }
                    }
                }
                // A block is split again by a short fracture beside its joints, which runs in from one of its edges
                // and from one of its partings and stops inside it.
                // The blocks either side across the other set are asked too, as a fracture's end reaches past the
                // block's edge.
                let cells = (s - reach - 1.0).ceil() as i32..=(s + reach).floor() as i32;
                let rows = (t - self.cells_within(ask, across)).floor() as i32..=(t + self.cells_within(ask, across)).floor() as i32;
                let blocks = cells.flat_map(|k| rows.clone().map(move |m| (k, m)));
                for (k, m) in blocks.filter(|_| self.broken) {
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
                    let parting = if roll(0x5c5) < 0.5 { (top - bed).min(bed - top + reach_up) } else { (bed - bottom).min(bottom + reach_up - bed) };
                    let bound = (edge / across).min(parting / bed_slope);
                    wall(u - plane, run, width(0.0), bound, 0.7 * smoothstep(0.0, 0.8, bound));
                    if l == layer {
                        nearest = nearest.min((u - plane).abs() / rate + (-bound).max(0.0));
                    }
                }
            }
        }
        d = d.max(open).max(-DEEP);
        Cut { d, layer, crack: (nearest / (self.crack_gap * 3.0)).min(1.0) }
    }
}

// A butte's pillar of cap rock: a rounded rectangle in plan, turned, standing to its own top.
struct Pillar {
    at: Vec2,
    half: Vec2,
    turn: Mat2,
    round: f32,
    top: f32,
}

// A cleft cut down through the cap along a joint, leaving buttresses between.
struct Slot {
    at: Vec2,
    half: Vec2,
    turn: Mat2,
}

// Below this bed the steps run straight down, under the ground.
const FLOOR: f32 = -2.0;

/// A butte in profile: pillars of hard rock standing on beds that step out from the cliff's foot (the contact) down to
/// the ground, each soft bed at its slope, each hard one as a short cliff, with a bench on a hard bed where the soft bed
/// above it has retreated from its lip. The profile is a curve in the plane of the distance out from a pillar's plan
/// and the bed coordinate, so its field is the distance to that curve.
struct Outline {
    pillars: Vec<Pillar>,
    slots: Vec<Slot>,
    /// (out, bed) from the contact down, out never shrinking and bed never rising.
    steps: Vec<Vec2>,
}

impl Outline {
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
        Outline { pillars, slots, steps: vec![Vec2::new(0.0, contact)] }
    }

    // The cliff's foot is the parting at or above where it was drawn: rock above it is cap.
    fn step_down(&mut self, strata: &mut Strata, r: &mut Rng) {
        let contact = strata.span(strata.layer_at(self.steps[0].y).0).1;
        for p in &mut self.pillars {
            p.top += contact - self.steps[0].y;
        }
        strata.harden_above(contact - 1e-3);
        self.steps[0].y = contact;
        let mut at = self.steps[0];
        let mut i = strata.layer_at(at.y - 1e-3).0;
        let mut soft_above = false;
        while at.y > FLOOR {
            let bottom = strata.span(i).0.max(FLOOR);
            let soft = strata.softness(i) > 0.5;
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

    fn extent(&self) -> (f32, f32) {
        let out = self.steps.last().unwrap().x;
        let reach = self.pillars.iter().map(|p| p.at.length() + p.half.length() + out).fold(0.0, f32::max);
        (reach, self.pillars.iter().map(|p| p.top).fold(0.0, f32::max))
    }

    // How far out the beds reach at bed `b`.
    fn out_at(&self, b: f32) -> f32 {
        for w in self.steps.windows(2) {
            if b >= w[0].y {
                return w[0].x;
            }
            if b > w[1].y {
                return w[0].x + (w[1].x - w[0].x) * (w[0].y - b) / (w[0].y - w[1].y);
            }
        }
        self.steps.last().unwrap().x
    }

    // Signed distance in the profile's plane from (`h` out from a pillar's plan, bed `b`) to a pillar topped at `top`.
    fn profile(&self, h: f32, b: f32, top: f32) -> f32 {
        let q = Vec2::new(h, b);
        let segment = |a: Vec2, c: Vec2| {
            let ab = c - a;
            let t = ((q - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            q.distance(a + ab * t)
        };
        let corner = Vec2::new(0.0, top);
        let mut d = if h <= 0.0 { (b - top).abs() } else { q.distance(corner) };
        d = d.min(segment(corner, self.steps[0]));
        for w in self.steps.windows(2) {
            d = d.min(segment(w[0], w[1]));
        }
        let last = *self.steps.last().unwrap();
        d = d.min(if b <= last.y { (h - last.x).abs() } else { q.distance(last) });
        if b <= top && h <= self.out_at(b) {
            -d
        } else {
            d
        }
    }

    fn field(&self, q: Vec2, b: f32) -> f32 {
        let cleft = self.slots.iter().map(|s| -rect(s.turn.transpose() * (q - s.at), s.half, 0.1)).fold(f32::MIN, f32::max);
        self.pillars
            .iter()
            .map(|p| {
                let h = rect(p.turn.transpose() * (q - p.at), p.half, p.round).max(cleft);
                self.profile(h, b, p.top)
            })
            .fold(f32::MAX, f32::min)
    }
}

// 0 where `g` is within acos(`cos`) of `axis` either way, rising to 1 where its component along `axis` is `width` below
// `cos` × |g|. A short gradient (in a hollow, or between blocks, where the surface has no one direction) gates to
// nothing: normalised, it would swing round within a centimetre and take whatever it gates with it.
fn across(g: Vec3, axis: Vec3, cos: f32, width: f32) -> f32 {
    smoothstep(0.0, -width, g.dot(axis).abs() - cos * g.length())
}

impl Body for Jointed {
    fn carve(&self, p: Vec3, stage: Stage) -> f32 {
        self.cut(p, stage, DEEP).d
    }

    fn surface(&self, p: Vec3) -> Surface {
        let cut = self.cut(p, Stage::Weathering, DEEP);
        let soft = self.strata.softness(cut.layer);
        let c = self.strata.banded(p) * (0.65 + 0.35 * cut.crack);
        Surface { color: c, lamination: 0.35 + 0.5 * soft, grain: 0.5 + 0.4 * soft, cracks: 0.6 - 0.3 * soft, fresh: 0.0 }
    }

    fn coats(&self) -> Coats {
        self.coats
    }

    fn strata(&self) -> Option<&Strata> {
        Some(&self.strata)
    }

    fn extent(&self) -> (f32, f32) {
        // The warp moves the surface by under a metre.
        match &self.plan {
            Plan::Butte(o) => {
                let (reach, top) = o.extent();
                (reach + 1.0, top + 1.0)
            }
            Plan::Ridge { center, half, .. } => ((*center * Vec3::new(1.0, 0.0, 1.0)).length() + half.length() + 1.0, center.y + half.length()),
        }
    }

    fn debris(&self) -> Option<Debris> {
        let block = Some((self.joints[0].spacing + self.joints[1].spacing) * 0.5);
        Some(match self.plan {
            // A butte's soft beds are its slope; what falls from the cliff banks over their foot.
            Plan::Butte(_) => Debris { height: (0.22, 0.32), scatter: 0.7, block, ..TALUS },
            Plan::Ridge { .. } => Debris { block, ..TALUS },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rayon::prelude::*;

    // The field asks for beds, blocks and crack walls only out to the depth it is held at. Asking out to four metres
    // instead gives the same field, to the bit, at the structure and finished stages, at points through the rock and just
    // outside it, where the field is at most 0.5: a part left out that could still matter would step the field there.
    #[test]
    fn jointed_fields_ignore_what_lies_past_their_hold() {
        const DRAWS: u64 = 12_000;
        const LEAST: usize = 5_000;
        let mut failures = Vec::new();
        for kind in [Kind::Butte, Kind::Cuesta] {
            for stage in [Stage::Structure, Stage::Weathering] {
                let (mut kept, mut differ) = (0, Vec::new());
                for seed in 0..5u64 {
                    let (mut r, nseed) = crate::stream(seed);
                    let rock = Jointed::new(kind, seed, nseed, &mut r);
                    let (reach, top) = rock.extent();
                    let found: Vec<(Vec3, f32, f32)> = (0..DRAWS)
                        .into_par_iter()
                        .filter_map(|i| {
                            let mut r = Rng((seed << 48) ^ i);
                            let p = Vec3::new(r.range(-reach, reach), r.range(-0.5, top), r.range(-reach, reach));
                            let v = rock.carve(p, stage);
                            (v <= 0.5).then(|| (p, v, rock.cut(p, stage, 4.0).d))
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
