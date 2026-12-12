use crate::cover::{Coats, VARNISH, WATER};
use crate::noise::{hash, perlin, unit, voronoi, Cell};
use crate::shape::{apron, by_seed, grain, sink, smoothstep, xz, Lump, Rng, Scatter, Scree, Strata};
use crate::{Body, Stage, Surface};
use glam::{Vec2, Vec3};

const PALETTES: [[f32; 3]; 5] = [[0.20, 0.20, 0.21], [0.38, 0.35, 0.26], [0.46, 0.26, 0.17], [0.52, 0.53, 0.54], [0.27, 0.33, 0.42]];
const GAP: f32 = 0.045;
const JITTER: f32 = 0.2;
const HULL_SWELL: f32 = 1.15;

#[derive(Clone, Copy)]
enum Form {
    Mound,
    Escarpment,
    Tower,
}

struct Hill {
    center: Vec2,
    radius: f32,
    height: f32,
}

pub struct Columns {
    nseed: u32,
    hills: Vec<Hill>,
    shoulder: f32,
    width: f32,
    lean: Vec2,
    step: f32,
    base: Vec3,
    /// How damp its climate is, 0 to 1.
    wet: f32,
}

struct Column {
    cell: Cell,
    top: f32,
    neighbour_top: f32,
    inset: f32,
}

impl Columns {
    pub fn new(seed: u64, nseed: u32, r: &mut Rng) -> Self {
        let mut hills = Vec::new();
        let shoulder = match by_seed(seed, &[Form::Mound, Form::Escarpment, Form::Tower]) {
            Form::Mound => {
                hills.push(Hill { center: Vec2::ZERO, radius: r.range(3.0, 4.5), height: r.range(4.5, 8.0) });
                for _ in 0..2 + r.below(3) {
                    let a = r.angle();
                    let reach = r.range(2.0, 4.5);
                    hills.push(Hill { center: Vec2::new(a.cos(), a.sin()) * reach, radius: r.range(1.8, 3.4), height: r.range(1.2, 5.0) });
                }
                0.45
            }
            Form::Escarpment => {
                let a = r.angle();
                let along = Vec2::new(a.cos(), a.sin());
                let count = 4 + r.below(3);
                let height = r.range(4.0, 6.5);
                for i in 0..count {
                    let t = i as f32 - (count - 1) as f32 * 0.5;
                    let center = along * t * r.range(1.6, 2.2) + along.perp() * r.range(-0.6, 0.6);
                    hills.push(Hill { center, radius: r.range(2.0, 2.8), height: height * r.range(0.8, 1.1) * (1.0 - 0.06 * t.abs()) });
                }
                0.75
            }
            Form::Tower => {
                hills.push(Hill { center: Vec2::ZERO, radius: r.range(2.8, 3.6), height: r.range(7.5, 10.0) });
                let a = r.angle();
                hills.push(Hill { center: Vec2::new(a.cos(), a.sin()) * r.range(2.5, 3.5), radius: r.range(1.6, 2.4), height: r.range(1.0, 2.5) });
                0.82
            }
        };
        let lean_az = r.angle();
        Columns {
            nseed,
            hills,
            shoulder,
            width: r.range(0.5, 0.95),
            lean: Vec2::new(lean_az.cos(), lean_az.sin()) * r.range(0.0, 0.16),
            step: r.range(0.5, 1.3),
            base: Vec3::from(by_seed(seed, &PALETTES)),
            wet: r.f(),
        }
    }

    fn hull(&self, q: Vec2) -> f32 {
        let mut h = 0.0f32;
        for hill in &self.hills {
            let t = (q - hill.center).length() / hill.radius;
            h = h.max(hill.height * smoothstep(1.0, self.shoulder, t));
        }
        h * (HULL_SWELL - 0.3 + 0.3 * perlin(Vec3::new(q.x, 0.0, q.y) * 0.3, self.nseed ^ 3).clamp(-1.0, 1.0))
    }

    fn top_of(&self, id: [i32; 2], site: Vec2, stage: Stage) -> f32 {
        let hull = self.hull(site * self.width);
        if hull < 0.3 {
            return -1.0;
        }
        if stage < Stage::Structure {
            return hull;
        }
        hull + (unit(hash(id[0], id[1], 5, self.nseed)) - 0.5) * 2.0 * self.step
    }

    fn column(&self, p: Vec3, stage: Stage) -> Column {
        let bend = Vec2::new(perlin(p * 0.13, self.nseed ^ 41), perlin(p * 0.13, self.nseed ^ 43)) * 0.5;
        let cell = voronoi((xz(p) + self.lean * p.y + bend) / self.width, JITTER, self.nseed);
        let top = self.top_of(cell.id, cell.site, stage);
        let neighbour_top = self.top_of(cell.neighbour, cell.neighbour_site, stage);
        let mut inset = 0.0;
        if stage >= Stage::Structure {
            let h = hash(cell.id[0], cell.id[1], 9, self.nseed);
            let spacing = 0.5 + 1.2 * unit(h);
            let segment = ((p.y + unit(h >> 7) * spacing) / spacing).floor() as i32;
            inset = 0.03 * unit(hash(cell.id[0], cell.id[1], segment, self.nseed ^ 0x5e9));
        }
        Column { cell, top, neighbour_top, inset }
    }

    fn solid(&self, p: Vec3, stage: Stage) -> (f32, Column) {
        let c = self.column(p, stage);
        let e = c.cell.edge * self.width;
        // The top rises or sinks from its rim in flat facets that meet in ridges or valleys, a pyramid on the cell, so
        // the rim is the only crease around it. A cell's centre is about half a cell from its nearest edge.
        let crown = 0.07 * (unit(hash(c.cell.id[0], c.cell.id[1], 2, self.nseed)) - 0.4) * c.cell.edge / 0.5;
        if c.top < 0.0 {
            return (e + GAP, c);
        }
        let shaft = (GAP + c.inset - e).max(p.y - c.top - crown);
        let fill = p.y - (c.top.min(c.neighbour_top).max(0.0) - 0.14);
        (shaft.min(fill), c)
    }
}

impl Body for Columns {
    fn carve(&self, p: Vec3, stage: Stage) -> f32 {
        if stage < Stage::Strata {
            return (p.y - sink(self.hull(xz(p)))) * self.scale(stage);
        }
        let (mut d, c) = self.solid(p, stage);
        // Where neither this cell nor the one across its nearest edge holds a column there is no rock to bank talus
        // against, and an apron there would spread a slab under the whole plain.
        if stage >= Stage::Weathering && (c.top >= 0.0 || c.neighbour_top >= 0.0) {
            d += 0.01 * grain(p, self.nseed);
            d = apron(d, p, 0.5);
        }
        d
    }

    fn surface(&self, p: Vec3) -> Surface {
        let c = self.column(p, Stage::Weathering);
        let id = c.cell.id;
        let mut color = self.base * (0.8 + 0.4 * unit(hash(id[0], id[1], 11, self.nseed)));
        color *= 0.9 + 0.2 * perlin(p * 0.9, self.nseed ^ 17);
        color *= 0.55 + 0.45 * smoothstep(GAP, GAP * 3.0, c.cell.edge * self.width);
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

    fn strata(&self) -> Option<&Strata> {
        None
    }

    fn extent(&self) -> (f32, f32) {
        let reach = self.hills.iter().map(|h| h.center.length() + h.radius).fold(0.0, f32::max) + 1.2;
        (reach, self.hills.iter().map(|h| h.height).fold(0.0, f32::max) * HULL_SWELL + self.step + 0.2)
    }

    // Before the columns exist the rock is the hull as a height map, whose steepest flank is the smoothstep's 1.5 over
    // the width of the shoulder.
    fn scale(&self, stage: Stage) -> f32 {
        if stage < Stage::Strata {
            let steepest = self.hills.iter().map(|h| 1.5 * h.height * HULL_SWELL / (h.radius * (1.0 - self.shoulder))).fold(0.0, f32::max);
            1.0 / (1.0 + steepest)
        } else {
            1.0
        }
    }

    fn scree(&self, r: &mut Rng, reach: f32) -> Scree {
        let count = 14 + r.below(14);
        Scree::scatter(
            r,
            self.nseed,
            Scatter {
                lump: Lump::Prism,
                count,
                size: (self.width * 0.38, self.width * 0.5),
                spread: 2.2,
                reach,
                inside: &|p| p.y < self.hull(xz(p)),
                color: &|r| self.base * r.range(0.8, 1.2),
            },
        )
    }
}
