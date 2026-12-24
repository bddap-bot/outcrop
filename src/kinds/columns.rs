#[cfg(not(target_arch = "spirv"))]
use crate::cover::{Coats, WATER};
use crate::noise::{fbm, hash, perlin, site, unit, voronoi, Cell};
#[cfg(not(target_arch = "spirv"))]
use crate::shape::{control, Control, Rng};
use crate::shape::{grain, sink, smin, smoothstep, xz, PERLIN_MOST, PERLIN_SLOPE};
#[cfg(not(target_arch = "spirv"))]
use crate::talus::{Debris, Lump};
use crate::words::words;
#[cfg(not(target_arch = "spirv"))]
use crate::Kind;
#[cfg(not(target_arch = "spirv"))]
use crate::{Body, Bound, Surface, FRONT};
use crate::{Carve, Stage};
use glam::{Vec2, Vec3};
#[cfg(target_arch = "spirv")]
#[allow(unused_imports)]
use spirv_std::num_traits::Float;

#[cfg(not(target_arch = "spirv"))]
const PALETTES: [[f32; 3]; 5] = [[0.20, 0.20, 0.21], [0.36, 0.36, 0.35], [0.31, 0.29, 0.27], [0.42, 0.43, 0.44], [0.27, 0.29, 0.32]];
// How far the face bows: out toward the viewer as a spur, straight, or back into a bay; per metre along it, squared.
#[cfg(not(target_arch = "spirv"))]
const BOWS: [f32; 3] = [0.018, 0.0, -0.012];
const GAP: f32 = 0.04;
// Sites this far off a hexagonal lattice give irregular polygons rather than a honeycomb, and columns of uneven width.
const JITTER: f32 = 0.42;
#[cfg(not(target_arch = "spirv"))]
const CRACK: f32 = 0.06;
const DRUM_JITTER: f32 = 0.45;
// The most a cross joint tilts off level, so that no joint lines up with its neighbour's.
const JOINT_TILT: f32 = 0.14;
const UNDULATION: f32 = 0.15;
const UNDULATION_FREQ: f32 = 0.2;
const BEND: f32 = 0.4;
const BEND_FREQ: f32 = 0.11;
// The face is the plane the valley cut, broken back column by column and wandering by up to this.
const RAGGED: f32 = 0.45;
const RAGGED_FREQ: f32 = 0.22;
// Toward its ends and behind its full depth a flow thins and dips under the ground at this slope, under the land that
// buries it there.
const SHOULDER: f32 = 2.0;
// Over this run before the flow's full length ends, the face turns back into the hill, more the further it goes.
const CURL_RUN: f32 = 4.0;
const CURL: f32 = 0.06;
// Past this far into the curl it turns no tighter.
const CURL_KNEE: f32 = 6.0;
// The face runs on along its valley side past the stretch a picture frames by this many metres either way, out of the
// picture, before the valley side's own slope buries it.
#[cfg(not(target_arch = "spirv"))]
const RUN_ON: (f32, f32) = (18.0, 24.0);
const BROW: f32 = 4.0;
const BROW_WANDER: f32 = 1.6;
const BROW_FREQ: f32 = 0.18;
// Inland, where no drum has fallen, the tops still differ by up to this, so the flow's top is a pavement of polygons.
const PAVEMENT: f32 = 0.12;
// How far below the lower of two neighbouring tops, and below any tilt of their rims, the crack between them closes.
const CRACK_FLOOR: f32 = 0.14;
const DRUM_INSET: f32 = 0.12;
// The smooth minimum's reach at a column's edges, as shares of its width; an edge is set back a quarter of it.
const WORN: (f32, f32) = (0.08, 0.45);
const WORN_FREQ: f32 = 1.7;
// How deep a cross joint's notch is at the joint, and how fast it closes away from it.
const NOTCH: f32 = 0.09;
const NOTCH_SLOPE: f32 = 0.6;
// The spread from the most a top sinks to the most it rises, from its rim toward its centre.
const CROWN: f32 = 0.06;
// The furthest a point of a cell lies from its site, in cells.
const CELL_REACH: f32 = 1.2;
// The soil over the flow, and how steeply it rises from the bare columns at the lip.
const SOIL: f32 = 0.45;
const SOIL_RISE: f32 = 0.8;
const SOIL_ROOT: f32 = 0.8;
const SOIL_LUMPS: f32 = 0.25;
const SOIL_LUMP_FREQ: f32 = 0.5;
// The valley side the face is cut in, which runs on past the face's ends: a band of rimrock at this gradient over a
// slope of its debris, which leaves the rimrock at the angle of repose and flattens toward its toe. The slope is a
// share of the flow's height drawn from this range, give or take up to twice this much along it, and the rimrock's edge
// is ragged by up to this many metres.
#[cfg(not(target_arch = "spirv"))]
const VALLEY_CLIFF: f32 = 3.5;
#[cfg(not(target_arch = "spirv"))]
const VALLEY_SLOPE: f32 = 0.72;
#[cfg(not(target_arch = "spirv"))]
const VALLEY_TALUS: (f32, f32) = (0.4, 0.8);
#[cfg(not(target_arch = "spirv"))]
const VALLEY_TALUS_WANDER: f32 = 0.12;
// Along the rim, cones of rubble stand up to half this share of the flow's height above the slope, about this often.
#[cfg(not(target_arch = "spirv"))]
const CONES: f32 = 0.16;
#[cfg(not(target_arch = "spirv"))]
const CONE_FREQ: f32 = 0.12;
#[cfg(not(target_arch = "spirv"))]
const RIM_RAGGED: f32 = 0.7;
// Past the stretch a picture frames the rim rises and falls by up to about twice this share of the colonnade's height,
// over this run, starting over the next run, so the skyline is no ruled line.
const RIM_SWELL: f32 = 0.15;
const RIM_SWELL_RUN: f32 = 25.0;
const SWELL_IN: f32 = 10.0;
// The rubble lies in lumps this high, about this often.
#[cfg(not(target_arch = "spirv"))]
const SLOPE_LUMPS: f32 = 0.35;
#[cfg(not(target_arch = "spirv"))]
const SLOPE_LUMP_FREQ: f32 = 0.6;
#[cfg(not(target_arch = "spirv"))]
const RIM_FREQ: f32 = 0.3;
// Along the face the valley side takes over from this many formation heights in from the face's full length to this
// many past it.
#[cfg(not(target_arch = "spirv"))]
const BURIED_IN: f32 = 0.15;
#[cfg(not(target_arch = "spirv"))]
const BURIED_OUT: f32 = 0.35;
// Beside the face's ends the rubble stands this share of the flow's height, fading to the slope's own share over this
// run, and its profile straightens from a parabola by this much.
#[cfg(not(target_arch = "spirv"))]
const FAN: f32 = 0.9;
#[cfg(not(target_arch = "spirv"))]
const FAN_RUN: f32 = 12.0;
#[cfg(not(target_arch = "spirv"))]
const FAN_BEND: f32 = 0.8;
// Out past the face the valley side wanders back and forth by up to this many formation heights, over this run.
#[cfg(not(target_arch = "spirv"))]
const VALLEY_WANDER: f32 = 0.8;
#[cfg(not(target_arch = "spirv"))]
const VALLEY_RUN: f32 = 60.0;
// Over the colonnade lies the flow's entablature, rock that cooled faster and broke into thin, crooked columns that fan
// and curve. The flow is as thick as `FLOW`, the entablature a share of it drawn from `ENTABLATURE`; its top undulates
// by up to this much about this often, and its face, set back past every column that may have lost drums, wanders by
// up to this.
#[cfg(not(target_arch = "spirv"))]
const FLOW: (f32, f32) = (6.5, 13.5);
#[cfg(not(target_arch = "spirv"))]
const ENTABLATURE: (f32, f32) = (0.1, 0.5);
// Three octaves, each its height and how often: one would roll along the skyline as a regular wave.
const ENT_OCTAVES: [(f32, f32); 3] = [(0.2, 0.15), (0.13, 0.43), (0.07, 1.1)];
const ENT_UNDULATION: f32 = ENT_OCTAVES[0].0 + ENT_OCTAVES[1].0 + ENT_OCTAVES[2].0;
const ENT_UNDULATION_SLOPE: f32 =
    (ENT_OCTAVES[0].0 * ENT_OCTAVES[0].1 + ENT_OCTAVES[1].0 * ENT_OCTAVES[1].1 + ENT_OCTAVES[2].0 * ENT_OCTAVES[2].1) * PERLIN_SLOPE;
const ENT_RAGGED: f32 = 0.6;
const ENT_RAGGED_FREQ: f32 = 0.4;
// Its thin columns are this share of a colonnade column's width and bend this far, about this often; its cross
// fractures fall this many of its columns' widths apart.
const HACKLE: f32 = 0.8;
const HACKLE_BEND: f32 = 0.25;
const HACKLE_FREQ: f32 = 0.35;
const HACKLE_JOINTS: (f32, f32) = (1.5, 3.5);
// At the entablature's edge the soil stands this far over its top, and this far proud of its face.
const SOIL_EDGE: f32 = 0.1;
const SOIL_PROUD: f32 = 0.1;
// At the edge the soil reaches this share of its full depth into the rock.
const SOIL_EDGE_ROOT: f32 = 0.3;
#[cfg(not(target_arch = "spirv"))]
const SOIL_COLOR: Vec3 = Vec3::new(0.30, 0.26, 0.19);
const GRAIN: f32 = 0.01;
const ROUGH: f32 = 0.02;
const ROUGH_FREQ: f32 = 1.6;
// Two octaves of noise slope up to half again one's.
const ROUGH_SLOPE: f32 = ROUGH * ROUGH_FREQ * PERLIN_SLOPE * 1.5;

struct Plan {
    behind: f32,
    flow: f32,
    roof: f32,
}

words! {
    /// One lava flow that cooled into columns, seen where a valley has cut it: a face along its front, the flow running on
    /// under its soil behind it and dipping under the ground at its margins.
    pub struct Columns {
        nseed: u32,
        /// The face's outward normal and its run, in plan.
        out: Vec2,
        along: Vec2,
        bow: f32,
        /// Half the stretch of face a picture frames, half the face's whole run along its valley side, and how far back the
        /// flow runs at full thickness.
        shown: f32,
        half_len: f32,
        depth: f32,
        /// The flow's top at the middle of the face.
        top: f32,
        /// How fast the top falls along the face, so it steps down toward one end.
        fall: f32,
        width: f32,
        lean: Vec2,
        /// The least and greatest mean spacing of a column's cross joints.
        spacing: Vec2,
        /// The most drums a column at the face has lost, rounded up.
        most_lost: f32,
        /// Metres in from the face over which columns have lost drums.
        step_band: f32,
        base: Vec3,
        /// How damp its climate is, 0 to 1.
        wet: f32,
        /// How far the face stands in front of the axis.
        shift: f32,
        /// The share of the flow's height its valley side's rubble slope stands.
        valley_talus: f32,
        /// How thick the entablature over the colonnade is.
        ent: f32,
    }
}

struct Column {
    cell: Cell,
    warped: Vec2,
    top: Option<f32>,
    /// The top where this point stands under it, on the column's tilted joints.
    tilted: Option<f32>,
    set: f32,
    /// Metres from the nearest cross joint, along the column's tilted height.
    joint: f32,
}

impl Columns {
    #[cfg(not(target_arch = "spirv"))]
    pub fn new(seed: u64, nseed: u32, r: &mut Rng) -> Self {
        // The face turns some way toward the default sun, so the light rakes across its columns rather than leaving
        // it in even shade.
        let facing = FRONT.to_radians() + r.range(0.1, 0.55);
        let out = Vec2::new(facing.cos(), facing.sin());
        let width = r.range(0.4, 1.3);
        let low = width * r.range(0.9, 1.4);
        let flow = r.range(FLOW.0, FLOW.1);
        let ent = flow * r.range(ENTABLATURE.0, ENTABLATURE.1);
        let top = flow - ent;
        let shown = r.range(8.0, 16.0);
        let mut c = Columns {
            nseed,
            out,
            along: out.perp(),
            bow: control(Kind::Columns, seed, Control::Bow).pick(&BOWS),
            shown,
            half_len: shown + r.range(RUN_ON.0, RUN_ON.1),
            depth: r.range(2.0, 4.0),
            top,
            fall: r.range(0.03, 0.09) * if r.f() < 0.5 { -1.0 } else { 1.0 },
            width,
            // Columns grow square to the surfaces the flow cooled from, which are seldom level: they lean along the face
            // and back into it, since columns leaning out over the valley would have fallen. A column's axis tilts
            // against `lean`, which shifts the plan by height.
            lean: (out.perp() * if r.f() < 0.5 { -1.0 } else { 1.0 } + out * r.range(0.0, 0.4)).normalize() * r.range(0.03, 0.3),
            spacing: Vec2::new(low, low * r.range(1.6, 2.2)),
            most_lost: r.range(1.5, 3.0),
            step_band: width * r.range(1.2, 1.8),
            base: Vec3::from(control(Kind::Columns, seed, Control::Palette).pick(&PALETTES)),
            wet: r.f(),
            shift: 0.0,
            valley_talus: r.range(VALLEY_TALUS.0, VALLEY_TALUS.1),
            ent,
        };
        // The plan is centred on the axis, so the bounds hold no more empty ground in front than behind.
        // The flow runs back at full thickness to near where the soil starts, so the land behind the face rises
        // against rock.
        c.depth = c.depth.max(c.soil_edge() - 1.0);
        let (along, back) = c.reach();
        c.shift = 0.5 * (back + c.front(along));
        c
    }

    /// Metres along the face, and back from the straight line it would run on.
    fn frame(&self, q: Vec2) -> (f32, f32) {
        (q.dot(self.along), self.shift - q.dot(self.out))
    }

    /// Metres behind the face, negative in front of it.
    fn behind(&self, q: Vec2) -> f32 {
        let (u, v) = self.frame(q);
        let curl = (u.abs() - self.half_len + CURL_RUN).max(0.0);
        v - self.bow * 2.0 * self.shown * settle(u.abs(), self.shown)
            - CURL * 2.0 * CURL_KNEE * ease(curl, CURL_KNEE)
            - RAGGED * perlin(Vec3::new(u * RAGGED_FREQ, 0.0, 0.5), self.nseed ^ 3)
    }

    /// How far `q` lies behind the face, and the flow's and the entablature's tops over it: what every part of the
    /// field at `q` asks.
    fn plan(&self, q: Vec2) -> Plan {
        let behind = self.behind(q);
        let flow = self.flow_top(q, behind);
        Plan { behind, flow, roof: self.roof(q, flow) }
    }

    /// The flow's top, which every column would reach if none had broken, at `q`, `behind` the face.
    fn flow_top(&self, q: Vec2, behind: f32) -> f32 {
        let u = self.frame(q).0;
        // Behind the face, which bends back along its run, the flow runs back at full thickness for its depth.
        let margin = Vec2::new((u.abs() - self.half_len).max(0.0), (behind - self.depth).max(0.0)).length();
        // The flow's top rolls over into its margins on a rounded brow, which wanders.
        let margin = (margin + BROW_WANDER * perlin(Vec3::new(q.x, 1.5, q.y) * BROW_FREQ, self.nseed ^ 11)).max(0.0);
        self.top + self.fall * u.clamp(-self.shown, self.shown) + self.swell(u) - SHOULDER * ease(margin, BROW)
            + UNDULATION * perlin(Vec3::new(q.x, 0.0, q.y) * UNDULATION_FREQ, self.nseed ^ 5)
    }

    /// How far the rim rises and falls along the run past the stretch a picture frames.
    fn swell(&self, u: f32) -> f32 {
        let away = smoothstep(self.shown, self.shown + SWELL_IN, u.abs());
        RIM_SWELL * self.top * 2.0 * perlin(Vec3::new(u / RIM_SWELL_RUN, 8.5, 0.5), self.nseed ^ 47) * away
    }

    #[cfg(not(target_arch = "spirv"))]
    /// How far the flow reaches along the face either way, and back from it.
    fn reach(&self) -> (f32, f32) {
        let fall = (self.roof_max() + SOIL + SOIL_LUMPS) / SHOULDER + 0.5 * BROW + BROW_WANDER;
        let along = self.half_len + fall;
        let bent = self.bow.max(0.0) * 2.0 * self.shown * settle(along, self.shown) + CURL * 2.0 * CURL_KNEE * ease(CURL_RUN + fall, CURL_KNEE);
        (along, self.depth + fall + bent + RAGGED)
    }

    fn drum(&self, id: [i32; 2]) -> (f32, f32) {
        let h = hash(id[0], id[1], 9, self.nseed);
        let spacing = self.spacing.x + (self.spacing.y - self.spacing.x) * unit(h);
        (spacing, unit(h.rotate_left(7)) * spacing)
    }

    /// The height of a column's `k`th cross joint at its axis: they fall at uneven spacing, each up to `DRUM_JITTER` of a
    /// drum off its even place.
    fn joint(&self, id: [i32; 2], k: i32) -> f32 {
        let (spacing, offset) = self.drum(id);
        (k as f32 + DRUM_JITTER * (unit(hash(id[0], id[1], k, self.nseed ^ 0x10e7)) - 0.5) * 2.0) * spacing - offset
    }

    /// The index of a column's highest cross joint at or below `y`. Each joint strays under half a drum from its even
    /// place, so it is the even index's or its neighbour's.
    fn joint_below(&self, id: [i32; 2], y: f32) -> i32 {
        let (spacing, offset) = self.drum(id);
        let k = ((y + offset) / spacing).round() as i32;
        if self.joint(id, k) <= y {
            k
        } else {
            k - 1
        }
    }

    /// How a column's cross joints tilt, in metres of height per metre across.
    fn tilt(&self, id: [i32; 2]) -> Vec2 {
        let h = hash(id[0], id[1], 13, self.nseed);
        Vec2::from_angle(unit(h) * core::f32::consts::TAU) * JOINT_TILT * unit(h.rotate_left(11))
    }

    /// Where the column on cell `id` ends, at its axis, or nothing where its site lies outside the flow.
    fn top_of(&self, id: [i32; 2], site: Vec2, stage: Stage) -> Option<f32> {
        let q = site * self.width;
        let behind = self.behind(q);
        let flow = self.flow_top(q, behind);
        if behind < 0.0 || flow < 0.0 {
            return None;
        }
        if !stage.has(Stage::Structure, 1) {
            return Some(flow);
        }
        // A few columns at the face have lost drums off their tops, in runs where the face is most broken, so the
        // skyline is the flow's one top with gaps in it.
        let h = hash(id[0], id[1], 5, self.nseed);
        let near = (1.0 - behind / self.step_band).max(0.0);
        let broken = 0.3 + 0.4 * perlin(Vec3::new(self.frame(q).0 * 0.3, 0.0, 1.5), self.nseed ^ 7);
        if unit(h) >= near * broken {
            return Some(flow - PAVEMENT * unit(h.rotate_left(17)));
        }
        let lost = 1.0 + (self.most_lost * unit(h.rotate_left(9))).floor();
        Some(self.joint(id, self.joint_below(id, flow - lost * self.drum(id).0)))
    }

    fn column(&self, p: Vec3, stage: Stage) -> Column {
        let bend = Vec2::new(perlin(p * BEND_FREQ, self.nseed ^ 41), perlin(p * BEND_FREQ, self.nseed ^ 43)) * BEND;
        let warped = (xz(p) + self.lean * p.y + bend) / self.width;
        let cell = voronoi(warped, JITTER, self.nseed);
        let top = self.top_of(cell.id, cell.site, stage);
        let mut tilted = top;
        let (mut set, mut joint) = (0.0f32, f32::MAX);
        if stage.has(Stage::Structure, 0) {
            // Heights along the column are measured on its tilted joints, so its top is tilted with them.
            let off = (warped - cell.site) * self.width;
            let y = p.y + self.tilt(cell.id).dot(off);
            let k = self.joint_below(cell.id, y);
            joint = (y - self.joint(cell.id, k)).min(self.joint(cell.id, k + 1) - y);
            // A cross joint is a shallow notch round the column, its lips chipped back. Each drum's notched set-back
            // runs on past its joints at the notch's slope, so a drum set back further than the one beside it meets it
            // in a bevel, not a step. Two drums span over 1.1 of the least spacing, so the two either side cover every bevel
            // that reaches this one.
            for m in k - 2..k + 3 {
                let inside = (y - self.joint(cell.id, m)).min(self.joint(cell.id, m + 1) - y);
                let notch = NOTCH - NOTCH_SLOPE * inside.abs();
                let inset = DRUM_INSET * unit(hash(cell.id[0], cell.id[1], m, self.nseed ^ 0x5e9));
                set = set.max(inset + if inside < 0.0 { notch } else { notch.max(0.0) });
            }
            tilted = top.map(|t| t + p.y - y);
        }
        Column { cell, warped, top, tilted, set, joint }
    }

    /// The colonnade and the entablature over it, in the colonnade's units: divided by `warp`, a distance.
    fn solid(&self, p: Vec3, stage: Stage, at: &Plan) -> f32 {
        self.colonnade(p, stage, at).min(self.entablature(p, stage, at) * self.warp())
    }

    /// The top of the entablature over the flow's top `flow`.
    fn roof(&self, q: Vec2, flow: f32) -> f32 {
        let octave = |i: usize| {
            let (height, freq) = ENT_OCTAVES[i];
            height * perlin(Vec3::new(q.x, 9.5 + 3.0 * i as f32, q.y) * freq, self.nseed ^ (0x590 + i as u32))
        };
        flow + self.ent + octave(0) + octave(1) + octave(2)
    }

    /// The entablature: a lower bound on the distance to it. It stands over the colonnade behind every column that may
    /// have lost drums, its face wandering, and is broken into thin columns that bend, and across them.
    fn entablature(&self, p: Vec3, stage: Stage, at: &Plan) -> f32 {
        let flow = at.flow;
        let front = self.ent_front(p, at.behind);
        let rises = 1.0 + self.flow_steepest();
        let top = (p.y - at.roof) / (rises + ENT_UNDULATION_SLOPE);
        // Only where the flow stands above the ground. It reaches down behind the colonnade's tops to the ground, so
        // no slot opens under it where a column ends low.
        let ground = -flow / self.flow_steepest();
        let mass = front.max(top).max(ground);
        if !stage.has(Stage::Structure, 2) {
            return mass;
        }
        let (cell, joint) = self.hackle(p);
        let notch = (0.6 * NOTCH - NOTCH_SLOPE * joint).max(0.0);
        let stretch = 1.0 + HACKLE_BEND * HACKLE_FREQ * PERLIN_SLOPE * core::f32::consts::SQRT_2;
        // The neighbouring thin column, notched at heights of its own, stands at least past the shared edge.
        let e = cell.edge * self.width * HACKLE;
        mass.max((0.75 * GAP + (notch - e).min(e)) / (stretch + NOTCH_SLOPE))
    }

    /// A lower bound on the distance from `p` forward to the entablature's face, negative behind it. The face wanders
    /// behind a line set back past every column that may have lost drums.
    fn ent_front(&self, p: Vec3, behind: f32) -> f32 {
        (self.ent_set(xz(p), p.y) - behind) / self.ent_front_steepest()
    }

    /// Metres behind the face that the entablature's face stands at height `y`.
    fn ent_set(&self, q: Vec2, y: f32) -> f32 {
        self.soil_edge() + ENT_RAGGED * (1.0 + perlin(Vec3::new(self.frame(q).0, y, 0.5) * ENT_RAGGED_FREQ, self.nseed ^ 53))
    }

    /// The most the entablature face's `behind` changes per metre: the face's own bends and its wander.
    fn ent_front_steepest(&self) -> f32 {
        self.face_steepest() + ENT_RAGGED * ENT_RAGGED_FREQ * PERLIN_SLOPE * core::f32::consts::SQRT_2
    }

    /// The entablature's thin column at `p`, and how far `p` lies from its nearest cross fracture.
    fn hackle(&self, p: Vec3) -> (Cell, f32) {
        let bend = Vec2::new(perlin(p * HACKLE_FREQ, self.nseed ^ 67), perlin(p * HACKLE_FREQ, self.nseed ^ 71)) * HACKLE_BEND;
        let cell = voronoi((xz(p) + bend) / (self.width * HACKLE), JITTER, self.nseed ^ 61);
        let h = hash(cell.id[0], cell.id[1], 23, self.nseed);
        let spacing = self.width * HACKLE * (HACKLE_JOINTS.0 + (HACKLE_JOINTS.1 - HACKLE_JOINTS.0) * unit(h));
        let along = (p.y / spacing + unit(h.rotate_left(13))).fract();
        (cell, spacing * (0.5 - (along - 0.5).abs()))
    }

    // Weathering rounds a column's edges, some columns' more than others' and unevenly up each. A smooth minimum of the
    // distances to the two nearest edges keeps the field a distance bound at the cells' 120° corners.
    fn worn(&self, p: Vec3, c: &Column) -> f32 {
        let h = hash(c.cell.id[0], c.cell.id[1], 37, self.nseed);
        let r = self.width * (WORN.0 + (WORN.1 - WORN.0) * unit(h)) * (0.75 + 0.5 * perlin(p * WORN_FREQ, self.nseed ^ 79)).max(0.2);
        smin(c.cell.edge * self.width, c.cell.edge2 * self.width, r)
    }

    // Only this cell's column is built; across its edge the field agrees with the neighbour's because there both
    // columns stand back past the bound `d` starts from, which is the same from either side, and each crack's fill is too.
    fn colonnade(&self, p: Vec3, stage: Stage, at: &Plan) -> f32 {
        let c = self.column(p, stage);
        let e = c.cell.edge * self.width;
        // Another cell's column, whichever is tallest, stands at least past this cell's nearest edge, below the flow's
        // highest top, and as far as any column is.
        let mut d = (e + GAP).max(p.y - self.top_max()).max(self.clearance(p, at));
        if let Some(tilted) = c.tilted {
            // The top rises or sinks from its rim in flat facets that meet in ridges or valleys, a pyramid on the cell,
            // so the rim is the only crease around it. A cell's centre is about half a cell from its nearest edge.
            let crown = CROWN * (unit(hash(c.cell.id[0], c.cell.id[1], 2, self.nseed)) - 0.4) * c.cell.edge / 0.5;
            d = d.min((GAP + c.set - self.worn(p, &c)).max(p.y - tilted - crown));
        }
        self.cracks(p, stage, &c, d)
    }

    /// `d` with the closed parts of the cracks round this cell added. The crack between two columns closes below the
    /// lower of their tops, untilted, and below any tilted rim; beside an empty cell it stays open. Each crack's fill
    /// reaches as far either side of its edge as a crack can be open, and stops short of every other edge by how much
    /// further than the nearest site the next nearest lies, which reads the same from either cell.
    fn cracks(&self, p: Vec3, stage: Stage, c: &Column, mut d: f32) -> f32 {
        let Some(top) = c.top else { return d };
        let floor = CRACK_FLOOR + JOINT_TILT * self.width * CELL_REACH;
        // An open crack's side is set back by the gap, the set and the rounding, whose reach is under 1.5 of its mean.
        let open = GAP + DRUM_INSET + NOTCH + 0.25 * WORN.1 * 1.5 * self.width;
        let (a, id) = (c.cell.site, c.cell.id);
        let near = a.distance(c.warped);
        let (mut first, mut second, mut nearest) = (f32::MAX, f32::MAX, id);
        for k in 0..25 {
            let (i, j) = (id[0] + k % 5 - 2, id[1] + k / 5 - 2);
            if i != id[0] || j != id[1] {
                let further = site(i, j, JITTER, self.nseed).distance(c.warped) - near;
                if further < first {
                    (second, first, nearest) = (first, further, [i, j]);
                } else if further < second {
                    second = further;
                }
            }
        }
        for k in 0..25 {
            let (i, j) = (id[0] + k % 5 - 2, id[1] + k / 5 - 2);
            if i != id[0] || j != id[1] {
                let b = site(i, j, JITTER, self.nseed);
                let across = ((a + b) * 0.5 - c.warped).dot((b - a).normalize()) * self.width;
                let other = if i == nearest[0] && j == nearest[1] { second } else { first };
                let beside = (across - open).max(GAP - 0.5 * other * self.width);
                if beside < d {
                    if let Some(n) = self.top_of([i, j], b, stage) {
                        d = d.min((p.y - (top.min(n).max(0.0) - floor)).max(beside));
                    }
                }
            }
        }
        d
    }

    /// A lower bound on the distance from `p` to the flow's columns, from how far it lies in front of the face or past
    /// the flow's ends: every column's site has the face behind it and the flow's top above the ground, and its cell
    /// reaches past its site by the cell's radius and the warp.
    fn clearance(&self, p: Vec3, at: &Plan) -> f32 {
        let reach = self.width * CELL_REACH + BEND * core::f32::consts::SQRT_2 + self.lean.length() * p.y.abs().min(self.top_max());
        let front = -at.behind / self.face_steepest();
        let ends = -at.flow / self.flow_steepest();
        front.max(ends) - reach
    }

    /// The soil on the flow's top, which stops short of the face and thins to nothing where the flow dips under the ground.
    fn soil(&self, p: Vec3, at: &Plan) -> f32 {
        let q = xz(p);
        let (flow, behind) = (at.roof, at.behind);
        // It crowns the entablature's face as a band of topsoil a little proud of it, thin at the edge however far the
        // face wanders, and thickening back from it.
        let set = self.ent_set(q, flow);
        let lip = flow + SOIL_EDGE + SOIL_RISE * (behind - set);
        let lumps = SOIL_LUMPS * perlin(Vec3::new(q.x, 3.5, q.y) * SOIL_LUMP_FREQ, self.nseed ^ 29);
        let surface = sink(flow + SOIL + lumps).min(lip);
        // It lies on the entablature's top and is not asked below it: a thin turf at the edge, deeper back from it.
        let floor = flow - SOIL_ROOT * (SOIL_EDGE_ROOT + (1.0 - SOIL_EDGE_ROOT) * smoothstep(set, set + 2.0, behind)) - p.y;
        ((p.y - surface).max(floor) / self.soil_steepest()).max(self.ent_front(p, behind) - SOIL_PROUD / self.ent_front_steepest())
    }

    /// The most `behind` changes per metre across, through the face's bow and wander.
    fn face_steepest(&self) -> f32 {
        1.0 + 2.0 * (self.bow.abs() * self.shown + CURL * CURL_KNEE) + RAGGED * RAGGED_FREQ * PERLIN_SLOPE
    }

    /// The most the flow's top rises per metre across.
    fn flow_steepest(&self) -> f32 {
        SHOULDER * (self.face_steepest() + BROW_WANDER * BROW_FREQ * PERLIN_SLOPE)
            + self.fall.abs()
            + RIM_SWELL * self.top * 2.0 * (PERLIN_SLOPE / RIM_SWELL_RUN + 1.5 / SWELL_IN)
            + UNDULATION * UNDULATION_FREQ * PERLIN_SLOPE
    }

    fn soil_steepest(&self) -> f32 {
        let roof = self.flow_steepest() + ENT_UNDULATION_SLOPE;
        let rise = roof
            + SOIL_LUMPS * SOIL_LUMP_FREQ * PERLIN_SLOPE
            + SOIL_RISE * (self.face_steepest() + ENT_RAGGED * ENT_RAGGED_FREQ * PERLIN_SLOPE * core::f32::consts::SQRT_2 * (1.0 + roof));
        (1.0 + rise * rise).sqrt()
    }

    #[cfg(not(target_arch = "spirv"))]
    /// How far back from the straight line the face's most forward point lies, out to `along` either way and with half a
    /// metre to spare: negative, in front of it.
    fn front(&self, along: f32) -> f32 {
        self.bow.min(0.0) * 2.0 * self.shown * settle(along, self.shown) - RAGGED - 0.5
    }

    #[cfg(not(target_arch = "spirv"))]
    /// The highest the entablature can reach.
    fn roof_max(&self) -> f32 {
        self.top + self.fall.abs() * self.shown + 2.0 * RIM_SWELL * self.top + UNDULATION + self.ent + ENT_UNDULATION
    }

    /// The highest a column's rim can reach.
    fn top_max(&self) -> f32 {
        self.top
            + self.fall.abs() * self.shown
            + (2.0 * RIM_SWELL * self.top + UNDULATION) * PERLIN_MOST
            + JOINT_TILT * self.width * CELL_REACH
            + CROWN
    }

    /// The most the columns' field grows per metre: the warp's stretch, which the voronoi edge does not know of, and the
    /// slopes of the tilted joints, their notches, the wandering rounding of the edges and the crowned tops.
    fn warp(&self) -> f32 {
        let stretch = 1.0 + self.lean.length() + BEND * BEND_FREQ * PERLIN_SLOPE * core::f32::consts::SQRT_2;
        // A smooth minimum moves by up to a quarter of what its reach does.
        let rounding = 0.25 * self.width * WORN.1 * 0.5 * WORN_FREQ * PERLIN_SLOPE;
        // The side and the top of a column meet in a max, so its field grows as fast as the steeper of the two.
        let side = stretch + rounding + NOTCH_SLOPE * (1.0 + JOINT_TILT * stretch);
        side.max(stretch * (1.0 + JOINT_TILT) + CROWN * 2.0 / self.width)
    }

    /// What the columns' field is divided by: `warp`, and at weathering the slopes of its grain and roughness, each two
    /// octaves of noise.
    fn divisor(&self, stage: Stage) -> f32 {
        if stage < Stage::Weathering {
            return self.warp();
        }
        self.warp() + (GRAIN * 3.0 * PERLIN_SLOPE * 1.5 + ROUGH_SLOPE)
    }

    fn scale(&self, stage: Stage) -> f32 {
        let columns = if stage < Stage::Strata {
            1.0 / self.face_steepest().max(1.0 + self.flow_steepest())
        } else {
            let rough = 1.0 + ROUGH_SLOPE;
            1.0 / (self.divisor(stage) * rough)
        };
        columns.min(1.0 / self.soil_steepest())
    }

    /// Metres behind the face where the soil starts: past every cell whose column may have lost drums, which reaches
    /// past its site by its own radius and the warp.
    fn soil_edge(&self) -> f32 {
        self.step_band + self.width * CELL_REACH + BEND * core::f32::consts::SQRT_2 + self.lean.length() * self.top_max()
    }
}

impl Carve for Columns {
    fn carve(&self, _: &[u32], p: Vec3, stage: Stage) -> f32 {
        let at = self.plan(xz(p));
        let soil = self.soil(p, &at);
        if stage < Stage::Strata {
            let face = (-at.behind).max(p.y - at.flow - self.ent);
            return soil.min(face * self.scale(stage));
        }
        let mut d = self.solid(p, stage, &at);
        if stage >= Stage::Weathering {
            d += GRAIN * grain(p, self.nseed) + ROUGH * fbm(p * ROUGH_FREQ, 2, self.nseed ^ 0x2f);
        }
        soil.min(d / self.divisor(stage))
    }
}

#[cfg(not(target_arch = "spirv"))]
impl Body for Columns {
    fn steepest(&self) -> Bound {
        // The field is divided by the sum of its terms' slopes (`divisor`), and across a cell's edge both cells' fields agree.
        Bound::Proven(1.0)
    }

    fn surface(&self, _: &[u32], p: Vec3) -> Surface {
        let c = self.column(p, Stage::Weathering);
        let at = self.plan(xz(p));
        if self.soil(p, &at) < self.solid(p, Stage::Weathering, &at) / self.divisor(Stage::Weathering) {
            let color = SOIL_COLOR.lerp(self.base, 0.3) * (0.8 + 0.25 * perlin(p * 0.7, self.nseed ^ 19));
            return Surface { color, lamination: 0.0, grain: 1.0, cracks: 0.0, fresh: 0.1 };
        }
        // The entablature cooled faster and is a little darker, its thin columns and their fractures finer.
        if self.entablature(p, Stage::Weathering, &at) * self.warp() < self.colonnade(p, Stage::Weathering, &at) {
            let (cell, joint) = self.hackle(p);
            let mut color = self.base * 0.85 * (0.85 + 0.3 * unit(hash(cell.id[0], cell.id[1], 29, self.nseed)));
            color *= 0.9 + 0.2 * perlin(p * 0.9, self.nseed ^ 17);
            color *= 0.6 + 0.4 * (cell.edge * self.width * HACKLE / (GAP * 2.0)).clamp(0.0, 1.0);
            color *= 0.5 + 0.5 * smoothstep(0.0, CRACK * 0.6, joint);
            return Surface { color, lamination: 0.0, grain: 0.7, cracks: 0.7, fresh: 0.0 };
        }
        let id = c.cell.id;
        let mut color = self.base * (0.88 + 0.24 * unit(hash(id[0], id[1], 11, self.nseed)));
        color *= 0.9 + 0.2 * perlin(p * 0.9, self.nseed ^ 17);
        color *= 0.85 + 0.15 * (c.cell.edge * self.width / (GAP * 3.0)).clamp(0.0, 1.0);
        color *= 0.7 + 0.3 * smoothstep(0.0, CRACK, c.joint);
        Surface { color, lamination: 0.0, grain: 0.6, cracks: 0.5, fresh: 0.0 }
    }

    fn coats(&self) -> Coats {
        Coats {
            dust: 0.3 - 0.2 * self.wet,
            spalls: 0.6,
            lichen: 1.0,
            moss: 0.2 + 0.8 * self.wet,
            streaks: 0.6,
            stain: WATER,
            veins: 0.15,
            vein_width: (0.005, 0.015),
        }
    }

    fn extent(&self, _: &[u32]) -> (f32, f32) {
        let (along, back) = self.reach();
        let corner = |v: f32| (self.along * along + self.out * (self.shift - v)).length();
        let front = self.front(along);
        let reach = corner(back).max(corner(front)) + self.width * 1.5 + BEND * core::f32::consts::SQRT_2 + self.lean.length() * self.top_max();
        (reach, self.roof_max() + SOIL + SOIL_LUMPS + 0.2)
    }

    fn scale(&self, stage: Stage) -> f32 {
        Columns::scale(self, stage)
    }

    // Past the flow the soil's field and the columns' rough grain can both come near zero, so no floor is promised.
    fn floor(&self) -> f32 {
        0.0
    }

    fn shown(&self, q: Vec2) -> bool {
        self.frame(q).0.abs() < self.shown
    }

    fn country_top(&self, q: Vec2) -> Option<f32> {
        let (u, v) = self.frame(q);
        let colonnade = self.top + self.fall * u.clamp(-self.shown, self.shown) + self.swell(u);
        let plateau = colonnade + self.ent;
        // Behind the face the land stays under every column's rim, its brow's wander and its tilted, crowned rims
        // included; past its ends it rises under the entablature's top and the soil.
        let (lid, roof) = (colonnade - 0.8, plateau - 1.4);
        // The land stands up to the lid behind every column that may have lost a drum, where the columns or the soil cover it.
        let ends = smoothstep(self.half_len - BURIED_IN * self.top, self.half_len + BURIED_OUT * self.top, u.abs());
        // `soil_edge` counts distances in plan, and `behind` grows by up to `face_steepest` per metre, so the ramp starts
        // a metre on.
        let covered = smoothstep(self.soil_edge() + 1.0, self.soil_edge() + 3.0, self.behind(q));
        let along = |k: u32| perlin(Vec3::new(u / VALLEY_RUN, 4.5, 0.5 + k as f32), self.nseed ^ 31);
        let wander = VALLEY_WANDER * self.top * along(0) * smoothstep(self.half_len, self.half_len + 20.0, u.abs());
        let rag = RIM_RAGGED * perlin(Vec3::new(u * RIM_FREQ, 5.5, v * RIM_FREQ), self.nseed ^ 37);
        // Rubble pours from chutes in the rim and stands in cones below them.
        let cones = 1.0 - (perlin(Vec3::new(u * CONE_FREQ, 6.5, 0.5), self.nseed ^ 41) * 2.0).abs();
        // Beside the face's ends the rubble is banked nearly to the rim, a fan that buries them, and falls straight at
        // repose; further along the rim stands bare over a slope that runs out to its toe.
        let fan = 1.0 - smoothstep(self.half_len + BURIED_OUT * self.top, self.half_len + BURIED_OUT * self.top + FAN_RUN, u.abs());
        let share = self.valley_talus + VALLEY_TALUS_WANDER * along(1) * 2.0 + CONES * (cones - 0.5);
        let talus = plateau * (share + (FAN - share) * fan);
        let bend = 2.0 - FAN_BEND * fan;
        // The valley side bends with the face but does not curl: the face's ends turn back into it and are buried.
        let w = v - self.bow * 2.0 * self.shown * settle(u.abs(), self.shown) - wander - rag;
        let cliff = plateau + VALLEY_CLIFF * w;
        // Out from the rimrock's foot the slope falls on a curve, as steep as repose at the top and level at its toe.
        let toe = bend * talus / VALLEY_SLOPE;
        let out = ((-w - (plateau - talus) / VALLEY_CLIFF) / toe).clamp(0.0, 1.0);
        let lumps = SLOPE_LUMPS * perlin(Vec3::new(q.x, 7.5, q.y) * SLOPE_LUMP_FREQ, self.nseed ^ 43) * 4.0 * out * (1.0 - out);
        let side = cliff.max(talus * (1.0 - out).powf(bend) + lumps).clamp(0.0, plateau);
        Some((ends * side).min(roof).max((covered * side).min(lid)))
    }

    fn debris(&self, _: &[u32]) -> Option<Debris> {
        Some(Debris {
            lump: Lump::Prism(self.width),
            height: (0.3, 0.42),
            sizes: 4,
            slope: (36.0, 40.0),
            soil: 0.0,
            toe: 0.1,
            scatter: 1.3,
            cones: 0.6,
            lobes: 0.6,
            apron: 0.0,
            block: None,
            side: 0.0,
            joint: None,
        })
    }
}

/// About `x²/2k` near 0, levelling off toward `2k` far out, never rising by more than 0.65 per metre: a bend that
/// straightens.
fn settle(x: f32, k: f32) -> f32 {
    2.0 * k * x * x / (x * x + 4.0 * k * k)
}

/// `x²/2k` up to `k`, then rising by 1 per metre: a parabola that runs on as its tangent.
fn ease(x: f32, k: f32) -> f32 {
    if x < k {
        x * x / (2.0 * k)
    } else {
        x - 0.5 * k
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Looking straight down on the columns alone, without their soil, at points 0.2 m apart behind the band where drums
    // are lost: the first rock each sight line meets. The columns of one flow end at its one top, so three in four of
    // those points lie within 0.4 m of it above the column's own axis, the pavement, the tilted joints and the crown
    // between them; the rest are mostly in the cracks between columns. Columns that each end at
    // a height of their own scatter by half their spread.
    #[test]
    fn columns_share_one_top() {
        for seed in 0..4 {
            let (mut r, nseed) = crate::stream(seed);
            let c = Columns::new(seed, nseed, &mut r);
            let mut off = Vec::new();
            let (n, m) = ((c.half_len / 0.2) as i32, ((c.depth + 6.0) / 0.2) as i32);
            for i in -n..=n {
                for k in 0..=m {
                    let q = c.along * (i as f32 * 0.2) + c.out * (c.shift - k as f32 * 0.2);
                    let flow = c.plan(q).flow;
                    if c.behind(q) < c.soil_edge() || flow < 0.5 * c.top {
                        continue;
                    }
                    let mut y = c.top_max() + 0.5;
                    while y > 0.0 {
                        let d = c.colonnade(Vec3::new(q.x, y, q.y), Stage::Weathering, &c.plan(q)) / c.warp();
                        if d < 0.005 {
                            let site = c.column(Vec3::new(q.x, y, q.y), Stage::Weathering).cell.site * c.width;
                            off.push((y - c.plan(site).flow).abs());
                            break;
                        }
                        y -= d.max(0.005);
                    }
                }
            }
            off.sort_by(f32::total_cmp);
            let p75 = off[off.len() * 3 / 4];
            assert!(off.len() > 500 && p75 < 0.4, "seed {seed}: of {} tops, a quarter lie over {p75} m off the flow's top", off.len());
        }
    }

    // The face is the bare middle of a valley side that buries it at both ends and runs on past them: before the face's
    // middle the ground is the floor, and on the face's line past its ends the valley side stands most of the way up.
    #[test]
    fn a_valley_side_buries_the_face_at_its_ends() {
        for seed in 0..6 {
            let (mut r, nseed) = crate::stream(seed);
            let c = Columns::new(seed, nseed, &mut r);
            for i in -40..=40 {
                let u = i as f32 / 40.0 * (c.half_len - BURIED_IN * c.top);
                for k in 1..60 {
                    let q = c.along * u + c.out * (c.shift + k as f32 * 0.5);
                    if c.behind(q) < 0.0 {
                        let h = c.country_top(q).unwrap();
                        assert!(h < 1e-3, "seed {seed}: ground {h} m high at {u} along, {} m before the face", k as f32 * 0.5);
                    }
                }
            }
            // Behind the face's middle, wherever the flow stands above the land, the land lies inside the rock: the
            // colonnade, or the entablature's mass behind it, whose thin columns' cracks are a few centimetres wide.
            // Behind its full depth the flow dips under the land, which buries it.
            // The point `back` metres behind the face, which bends along its run, at `u` along.
            let at = |u: f32, back: f32| c.along * u + c.out * (c.shift - back + c.behind(c.along * u + c.out * c.shift));
            let mut inside = 0;
            for i in -20..=20 {
                let u = i as f32 / 20.0 * (c.half_len - BURIED_IN * c.top - BROW_WANDER);
                for k in 0..((c.soil_edge() + 4.0) / 0.25) as i32 {
                    let q = at(u, k as f32 * 0.25);
                    let h = c.country_top(q).unwrap();
                    let rim = c.plan(q).flow - PAVEMENT;
                    assert!(k as f32 * 0.25 > c.depth || h < rim, "seed {seed}: land at {h} m over rims at {rim} m, {u} along");
                    if c.behind(q) >= 0.0 && h > 0.1 && rim > h {
                        let p = Vec3::new(q.x, h, q.y);
                        let at = c.plan(q);
                        let d = c.colonnade(p, Stage::Weathering, &at).min(c.entablature(p, Stage::Strata, &at) * c.warp()) / c.warp();
                        let d = d.min(c.soil(p, &at));
                        assert!(d < 0.0, "seed {seed}: land at {h} m stands {d} m out of the rock, {u} along");
                        inside += 1;
                    }
                }
            }
            assert!(inside > 100, "seed {seed}: the land rises behind the face at only {inside} points");
            for side in [-1.0, 1.0] {
                for k in 0..4 {
                    let u = side * (c.half_len + BURIED_OUT * c.top + k as f32 * 1.5);
                    let q = at(u, 0.0);
                    let h = c.country_top(q).unwrap();
                    assert!(h > 0.6 * c.top, "seed {seed}: the valley side stands {h} m at {u} along");
                    let out = 3.0 * (c.top + c.ent);
                    let toe = c.country_top(q + c.out * out).unwrap();
                    assert!(toe < 1e-3, "seed {seed}: the valley side still stands {toe} m {out} m out");
                }
            }
        }
    }

    // A picture frames only the middle of the face. Past it on both sides the same face stands at full height over bare
    // ground, so the cliff runs on out of the picture rather than ending in it between mounds.
    #[test]
    fn the_face_runs_on_past_the_picture() {
        for seed in 0..6 {
            let (mut r, nseed) = crate::stream(seed);
            let c = Columns::new(seed, nseed, &mut r);
            let at = |u: f32, back: f32| c.along * u + c.out * (c.shift - back + c.behind(c.along * u + c.out * c.shift));
            for side in [-1.0, 1.0] {
                for k in 1..=10 {
                    let u = side * (c.shown + k as f32 / 10.0 * (RUN_ON.0 - 2.0));
                    assert!(!c.shown(at(u, 1.0)), "seed {seed}: {u} along is in the picture");
                    let ground = c.country_top(at(u, -1.0)).unwrap();
                    assert!(ground < 1e-3, "seed {seed}: ground {ground} m high before the face {u} along");
                    let q = at(u, 1.0);
                    let rim = c.plan(q).flow;
                    assert!(rim > 0.6 * c.top, "seed {seed}: the rim stands {rim} m {u} along");
                    let face = Vec3::new(q.x, 0.6 * rim, q.y);
                    assert!(c.carve(&[], face, Stage::Mass) < 0.0, "seed {seed}: no rock at {face}");
                }
            }
        }
    }

    // The land is one surface: it climbs no faster than its rim, its lumps and its ramp up under the rock allow, with no
    // step anywhere for a wall to show in.
    #[test]
    fn the_valley_side_has_no_steps() {
        for seed in 0..6 {
            let (mut r, nseed) = crate::stream(seed);
            let c = Columns::new(seed, nseed, &mut r);
            let step = 0.05;
            let reach = 2.0 * c.half_len;
            for line in 0..40 {
                let v = -20.0 + line as f32;
                let mut last = None;
                for i in 0..(2.0 * reach / step) as i32 {
                    let h = c.country_top(c.along * (-reach + i as f32 * step) + c.out * (c.shift - v)).unwrap();
                    if let Some(l) = last {
                        assert!(f32::abs(h - l) < 1.0, "seed {seed}: the land steps {} m at {v} m back", h - l);
                    }
                    last = Some(h);
                }
                let u = -reach + line as f32 * reach / 20.0;
                let mut last = None;
                for i in 0..(40.0 / step) as i32 {
                    let h = c.country_top(c.along * u + c.out * (c.shift + 20.0 - i as f32 * step)).unwrap();
                    if let Some(l) = last {
                        assert!(f32::abs(h - l) < 1.0, "seed {seed}: the land steps {} m at {u} m along", h - l);
                    }
                    last = Some(h);
                }
            }
        }
    }

    // Past the flow the columns' field is the clearance, which must never claim more room than there is: at points
    // outside the rock it is no more than the distance to the nearest point found inside it.
    #[test]
    fn the_clearance_never_overstates_the_room() {
        for seed in 0..3 {
            let (mut r, nseed) = crate::stream(seed);
            let c = Columns::new(seed, nseed, &mut r);
            let (reach, top) = c.extent(&[]);
            let cell = 0.35;
            let n = (reach / cell) as i32;
            let mut inside = Vec::new();
            for i in -n..=n {
                for k in -n..=n {
                    for j in 0..(top / cell) as i32 {
                        let p = Vec3::new(i as f32 * cell, j as f32 * cell, k as f32 * cell);
                        if c.solid(p, Stage::Weathering, &c.plan(xz(p))) < 0.0 {
                            inside.push(p);
                        }
                    }
                }
            }
            assert!(inside.len() > 1000, "seed {seed}: only {} points inside", inside.len());
            let mut probe = Rng(seed + 7);
            let mut checked = 0;
            for _ in 0..3000 {
                let p = Vec3::new(probe.range(-reach, reach), probe.range(0.0, top), probe.range(-reach, reach));
                let room = c.clearance(p, &c.plan(xz(p)));
                if room <= 0.0 {
                    continue;
                }
                checked += 1;
                let nearest = inside.iter().map(|q| q.distance(p)).fold(f32::MAX, f32::min);
                assert!(room <= nearest, "seed {seed}: {room} m of clearance at {p}, {nearest} m from rock");
            }
            assert!(checked > 300, "seed {seed}: only {checked} points with clearance");
        }
    }
}
