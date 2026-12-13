use crate::cover::{Coats, VARNISH, WATER};
use crate::noise::{hash, perlin, unit, voronoi, Cell};
use crate::shape::{by_seed, grain, rect, smin, xz, Rng, PERLIN_SLOPE};
use crate::talus::{Debris, Lump, TALUS};
use crate::{Body, Stage, Surface};
use glam::{Vec2, Vec3};

const PALETTES: [[f32; 3]; 5] = [[0.20, 0.20, 0.21], [0.36, 0.36, 0.35], [0.31, 0.27, 0.24], [0.42, 0.43, 0.44], [0.25, 0.28, 0.32]];
const GAP: f32 = 0.04;
// Sites this far off a hexagonal lattice give irregular polygons rather than a honeycomb.
const JITTER: f32 = 0.3;
const CRACK: f32 = 0.04;
const DRUM_JITTER: f32 = 0.3;
const WOBBLE: f32 = 0.7;
const WOBBLE_FREQ: f32 = 0.35;
const UNDULATION: f32 = 0.15;
const UNDULATION_FREQ: f32 = 0.2;
const BEND: f32 = 0.4;
const BEND_FREQ: f32 = 0.11;
// Inland, where no drum has fallen, the tops still differ by up to this, so the flow's top is a pavement of polygons.
const PAVEMENT: f32 = 0.12;
// How far below the lower of two neighbouring tops the crack between them closes.
const CRACK_FLOOR: f32 = 0.14;
const DRUM_INSET: f32 = 0.04;

/// The flow's outline as the cliff cuts it: a block with a cliff all round, a long scarp, or a lone stack.
#[derive(Clone, Copy)]
enum Form {
    Block,
    Scarp,
    Stack,
}

/// A rounded rectangle, one piece of the outline.
struct Lobe {
    center: Vec2,
    half: Vec2,
    turn: f32,
}

pub struct Columns {
    nseed: u32,
    lobes: Vec<Lobe>,
    /// The flow's top at the axis.
    top: f32,
    tilt: Vec2,
    width: f32,
    lean: Vec2,
    /// The least and greatest spacing of a column's cross joints.
    spacing: (f32, f32),
    /// The most drums a column at the cliff's edge has lost.
    most_lost: f32,
    /// Metres in from the cliff's edge over which columns have lost drums.
    step_band: f32,
    base: Vec3,
    /// How damp its climate is, 0 to 1.
    wet: f32,
}

struct Column {
    cell: Cell,
    top: Option<f32>,
    neighbour_top: Option<f32>,
    /// How far this drum's side is set back from its neighbours'.
    inset: f32,
    /// Metres from the nearest cross joint.
    joint: f32,
}

impl Columns {
    pub fn new(seed: u64, nseed: u32, r: &mut Rng) -> Self {
        let mut lobes = Vec::new();
        let top = match by_seed(seed, &[Form::Block, Form::Scarp, Form::Stack]) {
            Form::Block => {
                lobes.push(Lobe { center: Vec2::ZERO, half: Vec2::new(r.range(3.5, 5.0), r.range(2.5, 3.5)), turn: r.angle() });
                for _ in 0..1 + r.below(2) {
                    let a = r.angle();
                    lobes.push(Lobe {
                        center: Vec2::new(a.cos(), a.sin()) * r.range(2.5, 4.0),
                        half: Vec2::new(r.range(2.0, 3.0), r.range(1.5, 2.2)),
                        turn: r.angle(),
                    });
                }
                r.range(5.5, 8.0)
            }
            Form::Scarp => {
                lobes.push(Lobe { center: Vec2::ZERO, half: Vec2::new(r.range(6.0, 7.5), r.range(2.2, 3.0)), turn: r.angle() });
                r.range(5.0, 7.0)
            }
            Form::Stack => {
                lobes.push(Lobe { center: Vec2::ZERO, half: Vec2::new(r.range(2.6, 3.4), r.range(2.2, 2.8)), turn: r.angle() });
                r.range(7.5, 9.5)
            }
        };
        let (lean_az, tilt_az) = (r.angle(), r.angle());
        let width = r.range(0.4, 0.6);
        let low = width * r.range(0.8, 1.3);
        Columns {
            nseed,
            lobes,
            top,
            tilt: Vec2::new(tilt_az.cos(), tilt_az.sin()) * r.range(0.0, 0.02),
            width,
            lean: Vec2::new(lean_az.cos(), lean_az.sin()) * r.range(0.03, 0.08),
            spacing: (low, low * r.range(1.3, 1.6)),
            most_lost: r.range(1.0, 2.5),
            step_band: width * r.range(0.8, 1.4),
            base: Vec3::from(by_seed(seed, &PALETTES)),
            wet: r.f(),
        }
    }

    /// Negative inside the flow's outline, in metres; growing no faster than `1 + WOBBLE * WOBBLE_FREQ * PERLIN_SLOPE`.
    fn plan(&self, q: Vec2) -> f32 {
        let d = self.lobes.iter().fold(f32::MAX, |d, l| {
            let local = Vec2::from_angle(-l.turn).rotate(q - l.center);
            smin(d, rect(local, l.half, l.half.min_element() * 0.6), 1.5)
        });
        d + WOBBLE * perlin(Vec3::new(q.x, 0.0, q.y) * WOBBLE_FREQ, self.nseed ^ 3)
    }

    /// The flow's top, which every column would reach if none had broken.
    fn flow_top(&self, q: Vec2) -> f32 {
        self.top + self.tilt.dot(q) + UNDULATION * perlin(Vec3::new(q.x, 0.0, q.y) * UNDULATION_FREQ, self.nseed ^ 5)
    }

    fn drum(&self, id: [i32; 2]) -> (f32, f32) {
        let h = hash(id[0], id[1], 9, self.nseed);
        let spacing = self.spacing.0 + (self.spacing.1 - self.spacing.0) * unit(h);
        (spacing, unit(h >> 7) * spacing)
    }

    /// The height of a column's `k`th cross joint: they fall at uneven spacing, each up to `DRUM_JITTER` of a drum off
    /// its even place.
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

    /// Where the column on cell `id` ends, or nothing where its site lies outside the flow.
    fn top_of(&self, id: [i32; 2], site: Vec2, stage: Stage) -> Option<f32> {
        let q = site * self.width;
        let inside = -self.plan(q);
        if inside < 0.0 {
            return None;
        }
        let flow = self.flow_top(q);
        if stage < Stage::Structure {
            return Some(flow);
        }
        // Columns near the cliff's edge have lost drums off their tops, more the nearer they stand, so the top steps
        // down toward the face.
        let h = hash(id[0], id[1], 5, self.nseed);
        let near = (1.0 - inside / self.step_band).max(0.0);
        let lost = (self.most_lost * near * (0.4 + 1.2 * unit(h))).floor();
        if lost < 1.0 {
            return Some(flow - PAVEMENT * unit(h >> 17));
        }
        let below = flow - lost * self.drum(id).0;
        Some(self.joint(id, self.joint_below(id, below)))
    }

    fn column(&self, p: Vec3, stage: Stage) -> Column {
        let bend = Vec2::new(perlin(p * BEND_FREQ, self.nseed ^ 41), perlin(p * BEND_FREQ, self.nseed ^ 43)) * BEND;
        let cell = voronoi((xz(p) + self.lean * p.y + bend) / self.width, JITTER, self.nseed);
        let top = self.top_of(cell.id, cell.site, stage);
        let neighbour_top = self.top_of(cell.neighbour, cell.neighbour_site, stage);
        let (mut inset, mut joint) = (0.0, f32::MAX);
        if stage >= Stage::Structure {
            let k = self.joint_below(cell.id, p.y);
            joint = (p.y - self.joint(cell.id, k)).min(self.joint(cell.id, k + 1) - p.y);
            inset = DRUM_INSET * unit(hash(cell.id[0], cell.id[1], k, self.nseed ^ 0x5e9));
        }
        Column { cell, top, neighbour_top, inset, joint }
    }

    fn solid(&self, p: Vec3, stage: Stage) -> f32 {
        let c = self.column(p, stage);
        let e = c.cell.edge * self.width;
        let Some(top) = c.top else { return e + GAP };
        // The top rises or sinks from its rim in flat facets that meet in ridges or valleys, a pyramid on the cell, so
        // the rim is the only crease around it. A cell's centre is about half a cell from its nearest edge.
        let crown = 0.06 * (unit(hash(c.cell.id[0], c.cell.id[1], 2, self.nseed)) - 0.4) * c.cell.edge / 0.5;
        let shaft = (GAP + c.inset - e).max(p.y - top - crown);
        // Beside an empty cell the crack stays open to the ground.
        let fill = p.y - (c.neighbour_top.map_or(0.0, |n| top.min(n).max(0.0)) - CRACK_FLOOR);
        // Another cell's column, whichever is tallest, stands at least past this cell's nearest edge and below the
        // flow's highest top, so the field stays a lower bound on distance beside a taller neighbour.
        let others = (e + GAP).max(p.y - self.top_max());
        shaft.min(fill).min(others)
    }

    /// The furthest the flow's outline reaches from the axis.
    fn outline(&self) -> f32 {
        self.lobes.iter().map(|l| l.center.length() + l.half.length()).fold(0.0, f32::max) + WOBBLE
    }

    fn top_max(&self) -> f32 {
        self.top + self.tilt.length() * self.outline() + UNDULATION
    }
}

impl Body for Columns {
    fn carve(&self, p: Vec3, stage: Stage) -> f32 {
        if stage < Stage::Strata {
            return self.plan(xz(p)).max(p.y - self.flow_top(xz(p))) * self.scale(stage);
        }
        let d = self.solid(p, stage);
        if stage >= Stage::Weathering {
            return d + 0.01 * grain(p, self.nseed);
        }
        d
    }

    fn surface(&self, p: Vec3) -> Surface {
        let c = self.column(p, Stage::Weathering);
        let id = c.cell.id;
        let mut color = self.base * (0.9 + 0.2 * unit(hash(id[0], id[1], 11, self.nseed)));
        color *= 0.9 + 0.2 * perlin(p * 0.9, self.nseed ^ 17);
        color *= 0.55 + 0.45 * (c.cell.edge * self.width / (GAP * 3.0)).clamp(0.0, 1.0);
        color *= 0.45 + 0.55 * (c.joint / CRACK).min(1.0);
        Surface { color, lamination: 0.0, grain: 0.55, cracks: 0.35, fresh: 0.0 }
    }

    fn coats(&self) -> Coats {
        Coats {
            dust: 0.9 - 0.5 * self.wet,
            spalls: 0.6,
            lichen: 1.0,
            moss: 0.2 + 0.8 * self.wet,
            streaks: 0.6,
            stain: VARNISH.lerp(WATER, self.wet),
            veins: 0.25,
            vein_width: (0.005, 0.015),
        }
    }

    fn extent(&self) -> (f32, f32) {
        (self.outline() + self.width * 1.5 + BEND + self.lean.length() * self.top_max() + 1.2, self.top_max() + 0.2)
    }

    fn scale(&self, stage: Stage) -> f32 {
        if stage < Stage::Strata {
            let flank = 1.0 + WOBBLE * WOBBLE_FREQ * PERLIN_SLOPE;
            let top = (1.0 + (self.tilt.length() + UNDULATION * UNDULATION_FREQ * PERLIN_SLOPE).powi(2)).sqrt();
            1.0 / flank.max(top)
        } else {
            1.0
        }
    }

    // Past the last column the field is the distance to the edge of an empty cell, plus its grain.
    fn floor(&self) -> f32 {
        GAP - 0.01
    }

    fn debris(&self) -> Option<Debris> {
        Some(Debris { lump: Lump::Prism, height: (0.15, 0.28), ..TALUS })
    }
}
