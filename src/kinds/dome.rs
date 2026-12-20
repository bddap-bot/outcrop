#[cfg(not(target_arch = "spirv"))]
use crate::cover::{Coats, WATER};
use crate::noise::{hash, perlin, unit, voronoi3, worley};
#[cfg(not(target_arch = "spirv"))]
use crate::shape::{control, Control, Rng};
use crate::shape::{ellipsoid, gradient, grain, rounded_box, smin, smoothstep, warp};
#[cfg(not(target_arch = "spirv"))]
use crate::talus::{Debris, SWELL};
#[cfg(not(target_arch = "spirv"))]
use crate::words::Heap;
use crate::words::{words, List};
#[cfg(not(target_arch = "spirv"))]
use crate::Kind;
#[cfg(not(target_arch = "spirv"))]
use crate::{Body, Bound, Surface};
use crate::{Carve, Stage};
#[cfg(not(target_arch = "spirv"))]
use glam::Vec2;
use glam::{Mat3, Vec3};
#[cfg(target_arch = "spirv")]
#[allow(unused_imports)]
use spirv_std::num_traits::Float;

#[cfg(not(target_arch = "spirv"))]
const PALETTES: [[f32; 3]; 5] = [[0.66, 0.65, 0.62], [0.76, 0.58, 0.52], [0.80, 0.72, 0.50], [0.42, 0.42, 0.44], [0.60, 0.44, 0.32]];
// More than the flanks are ever stripped (`FLANK`'s top, 6 of noise and `STRAY`), so the deepest sheet is never bared.
const SHEETS: usize = 16;
#[cfg(not(target_arch = "spirv"))]
const FLANK: (f32, f32) = (3.5, 6.0);
const WARP: f32 = 0.7;
// Grooves and pits make the field steeper than distance; this brings it back under.
const SLOPE: f32 = 0.4;
// The most a sheet's edge strays, in sheets, from where the stripping alone would end it.
const STRAY: f32 = 2.0;
// How fast the field grows across a broken edge, per metre along the surface. Under 1: deep under a curved flank a metre
// along the surface is less than a metre through the rock.
const EDGE: f32 = 0.6;
// How far a broken edge's field reaches either way, in metres. Past it the edge, extrapolated from the stripping, would
// change faster than distance. Wider than every value the rock's shape uses: a slab's top over the sheets (`THICKEST`
// times the thickest slab sheet, 0.53 m, over the bevel's lean) and the joints, pits and grain added on top (0.4 m).
const HOLD: f32 = 0.8;
// The steepest the stripping is taken to change, in sheets per metre, so a sheet's edge lies at least
// `EDGE / STEEPEST` metres off per sheet of stripping beyond it.
const STEEPEST: f32 = 4.0;
#[cfg(not(target_arch = "spirv"))]
// How deep sheets come off, as a share of the dome's tightest radius of curvature: deeper, the surface's normals cross
// and a point inside no longer has one nearest point on it.
const DEEPEST: f32 = 0.7;
// A broken edge leans back by the arctangent of this from square to its sheet, for at most one sheet's depth: a square
// edge leaves a crease at its foot that meshes as a row of teeth. Its lip closes at 63°, wider than the mesher's 55° break.
const BEVEL: f32 = 0.5;
// The spacing of the cross joints that break the crown's sheet into slabs, in metres.
const JOINTS: f32 = 1.7;
// How far a joint between slabs widens per metre up the slab: weathering opens it from the top.
const LEAN: f32 = 0.2;
// The thinnest and thickest slab, as shares of the crown sheet's thickness.
const THINNEST: f32 = 0.6;
const THICKEST: f32 = 1.4;
// How far the smooth union of a dome's lobes reaches, in metres: the saddle between two.
const SADDLE: f32 = 1.6;

#[cfg(not(target_arch = "spirv"))]
#[derive(Clone, Copy)]
enum Form {
    Whaleback,
    Bornhardt,
    Knob,
    Sugarloaf,
}

words! {
    /// A slab broken off the crown, lying on the face below.
    struct Loose {
        center: Vec3,
        rot: Mat3,
        half: Vec3,
    }
}

words! {
    /// A lesser dome grown into the main one's flank, centred `at` from it in its frame.
    struct Lobe {
        at: Vec3,
        radii: Vec3,
    }
}

words! {
    struct Joint {
        normal: Vec3,
        offset: f32,
    }
}

words! {
    pub struct Dome {
        nseed: u32,
        rot: Mat3,
        center: Vec3,
        radii: Vec3,
        lobe_count: u32,
        lobes: [Lobe; 2],
        thickness: f32,
        crown: f32,
        flank: f32,
        deepest: f32,
        joints: List<Joint>,
        base: Vec3,
        stain: Vec3,
        slab_thickness: f32,
        /// The height, as a share of the dome's, around which the crown's slab sheet gives out.
        slab_line: f32,
        loose: List<Loose>,
    }
}

#[cfg(not(target_arch = "spirv"))]
impl Dome {
    pub fn new(seed: u64, nseed: u32, r: &mut Rng, heap: &mut Heap) -> Self {
        let mut shape = control(Kind::Dome, seed, Control::Form);
        let form = shape.pick(&[Form::Whaleback, Form::Bornhardt, Form::Knob, Form::Sugarloaf]);
        // How far below the ground its centre lies, as a share of its height: deep, a low cap meeting the sand at a
        // shallow angle; shallow, flanks that stand steep from the ground.
        let (radii, sunk) = match form {
            Form::Whaleback => (Vec3::new(r.range(9.5, 10.5), r.range(3.9, 4.6), r.range(5.0, 6.0)), r.range(0.25, 0.45)),
            Form::Bornhardt => (Vec3::new(r.range(6.6, 7.6), r.range(4.2, 5.0), r.range(6.0, 7.0)), r.range(0.1, 0.25)),
            Form::Knob => (Vec3::new(r.range(5.2, 5.8), r.range(4.8, 5.4), r.range(5.0, 5.6)), r.range(0.12, 0.22)),
            Form::Sugarloaf => (Vec3::new(r.range(4.6, 5.4), r.range(6.0, 7.2), r.range(4.4, 5.0)), r.range(0.05, 0.15)),
        };
        let center = Vec3::new(0.0, -radii.y * sunk, 0.0);
        let lobe_count = shape.below(3);
        let first = r.angle();
        let lobes = [0, 1].map(|i| {
            let az = first + i as f32 * r.range(1.6, 3.4);
            let reach = 1.0 / ((az.cos() / radii.x).powi(2) + (az.sin() / radii.z).powi(2)).sqrt();
            let top = (radii.y + center.y) * r.range(0.4, 0.8);
            let wide = Vec2::new(radii.x, radii.z) * r.range(0.5, 0.8);
            // A share of each lobe lies under the ground. Under 3 m across its curve would cap how deep sheets come off.
            let radii = Vec3::new(wide.x, top / (1.0 - r.range(0.15, 0.35)), wide.y).max(Vec3::splat(3.0));
            let out = reach * r.range(0.6, 0.95);
            Lobe { at: Vec3::new(az.cos() * out, top - radii.y - center.y, az.sin() * out), radii }
        });
        let mut joints = Vec::new();
        for _ in 0..1 + r.below(3) {
            let a = r.angle();
            joints.push(Joint { normal: Vec3::new(a.cos(), 0.0, a.sin()), offset: r.range(-0.6, 0.6) * radii.x.min(radii.z) });
        }
        let base = Vec3::from(control(Kind::Dome, seed, Control::Palette).pick(&PALETTES)) * r.range(0.92, 1.06);
        let thickness = r.range(0.14, 0.2);
        let curve = |k: Vec3| k.min_element().powi(2) / k.max_element();
        let tightest = lobes[..lobe_count as usize].iter().fold(curve(radii), |t, l| t.min(curve(l.radii)));
        let deepest = DEEPEST * tightest / thickness;
        let mut dome = Dome {
            nseed,
            rot: Mat3::from_rotation_y(r.angle()),
            center,
            radii,
            lobe_count,
            lobes,
            thickness,
            crown: r.range(0.0, 1.5),
            flank: r.range(FLANK.0, FLANK.1).min(deepest - 1.5),
            deepest,
            joints: heap.list(&joints),
            base,
            stain: Vec3::new(0.62, 0.42, 0.26).lerp(Vec3::new(0.36, 0.33, 0.30), r.f()),
            slab_thickness: r.range(0.22, 0.38),
            slab_line: r.range(0.62, 0.78),
            loose: heap.list(&[]),
        };
        let loose: Vec<Loose> = (0..4 + r.below(6)).map(|_| dome.fallen(r)).collect();
        dome.loose = heap.list(&loose);
        dome
    }

    /// A slab come off the crown and slid down onto the bare face below, a little askew.
    fn fallen(&self, r: &mut Rng) -> Loose {
        let up = r.range(0.35, self.slab_line - 0.05).asin();
        let az = r.angle();
        let dir = self.rot * Vec3::new(up.cos() * az.cos() * self.radii.x, up.sin() * self.radii.y, up.cos() * az.sin() * self.radii.z);
        let mut on = self.center + dir;
        for _ in 0..3 {
            on -= gradient(|q| self.mass(q), on, 0.05).normalize() * self.mass(on);
        }
        let n = gradient(|q| self.mass(q), on, 0.05).normalize();
        let (_, bared, _, _) = self.sheeted(on);
        let half = Vec3::new(r.range(0.3, 0.8), self.slab_thickness * r.range(0.35, 0.6), r.range(0.3, 0.7));
        let tilt = Mat3::from_axis_angle(Vec3::new(r.range(-1.0, 1.0), 0.0, r.range(-1.0, 1.0)).normalize(), r.range(0.02, 0.1));
        let x = n.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
        let frame = Mat3::from_cols(x, n, x.cross(n)) * Mat3::from_rotation_y(r.angle());
        Loose { center: on - n * self.thickness * bared as f32 + n * half.y * 0.2, rot: tilt * frame, half }
    }
}

impl Dome {
    fn local(&self, p: Vec3) -> Vec3 {
        self.rot.transpose() * p + warp(p, 0.12, self.nseed) * WARP - self.center
    }

    fn mass(&self, p: Vec3) -> f32 {
        let q = self.local(p);
        let mut d = ellipsoid(q, self.radii);
        for i in 0..self.lobe_count as usize {
            d = smin(d, ellipsoid(q - self.lobes[i].at, self.lobes[i].radii), SADDLE);
        }
        d
    }

    #[cfg(not(target_arch = "spirv"))]
    /// The main dome and its lobes.
    fn masses(&self) -> impl Iterator<Item = Lobe> + '_ {
        core::iter::once(Lobe { at: Vec3::ZERO, radii: self.radii }).chain(self.lobes[..self.lobe_count as usize].iter().copied())
    }

    /// How many sheets have come off at a point of the surface: few on the crown, more down the steepening flanks, so
    /// an outer sheet ends upslope of the one beneath it, its broken edge facing down the slope.
    fn stripping(&self, s: Vec3) -> f32 {
        let up = (s.y - self.center.y) / self.radii.y;
        let stripped = self.crown
            + (self.flank - self.crown) * smoothstep(0.8, 0.0, up)
            + 4.0 * perlin(s * 0.09, self.nseed ^ 40)
            + 2.0 * perlin(s * 0.25, self.nseed ^ 41);
        stripped.min(self.deepest)
    }

    /// How far sheet `k`'s edge strays from the stripping's, within `STRAY`: arcs, kinked where the second term's
    /// crease turns them, and notched where the third bites pieces out, as a sheet breaks.
    fn stray(&self, s: Vec3, k: usize) -> f32 {
        let n = self.nseed ^ (100 + k as u32);
        STRAY * (0.7 * perlin(s * 0.4, n) + 0.15 * (1.0 - 2.0 * perlin(s * 0.8, n ^ 7).abs()) + 0.15 * perlin(s * 1.6, n ^ 13))
    }

    /// Thin sheets parallel to the surface, stripped in arcs: a low step wherever one ends. Also which sheet is bared,
    /// the stripping around it, and the point's foot on the mass.
    fn sheeted(&self, p: Vec3) -> (f32, usize, f32, Vec3) {
        let m = self.mass(p);
        // Where a sheet broke away is decided on the surface and carried inward along its normal, so each broken edge
        // stands across its sheet rather than meeting it at a grazing angle in rock thinner than a cell.
        let g = gradient(|q| self.mass(q), p, 0.05);
        let s = p - g.normalize_or_zero() * m;
        let e = self.stripping(s);
        let mut d = m + self.thickness * SHEETS as f32;
        let mut bared = SHEETS;
        // Across a stencil wider than the creases in `stray`: a slope measured inside one turns fast, and `past`, divided
        // by it, would change faster than distance.
        let rise = gradient(|q| self.stripping(q), s, 0.4);
        for k in 0..SHEETS {
            let face = m + self.thickness * k as f32;
            let beyond = e + self.stray(s, k) - k as f32 - 0.5;
            let slope = (rise + gradient(|q| self.stray(q, k), s, 0.4)).length() / 1.6;
            let past = (EDGE * beyond / slope.clamp(0.5, STEEPEST)).clamp(-HOLD, HOLD);
            let shell = face.max((past + BEVEL * face.max(-self.thickness)) / (1.0 + BEVEL * BEVEL).sqrt());
            if shell < d {
                bared = k;
            }
            d = d.min(shell);
        }
        (d, bared, e, s)
    }

    /// The thickness of cell `c`'s slab, where the crown's sheet still lies: high on the dome and where it is gentle
    /// enough to hold a slab, patchy, whole cells at a time so its edge steps along the joints.
    fn slab_at(&self, c: [i32; 3]) -> Option<f32> {
        let h = hash(c[0], c[1], c[2], self.nseed ^ 0x51ab);
        let at = self.rot * (Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) + 0.5) * JOINTS;
        let up = (at.y - self.center.y) / self.radii.y;
        let level = gradient(|q| self.mass(q), at, 0.05).normalize_or_zero().y;
        let cover = smoothstep(self.slab_line - 0.15, self.slab_line + 0.25, up)
            * smoothstep(0.7, 0.92, level)
            * (1.0 + 0.8 * perlin(at * 0.12, self.nseed ^ 90));
        (cover > 0.3 + 0.6 * unit(h)).then(|| self.slab_thickness * (THINNEST + (THICKEST - THINNEST) * unit(h.wrapping_mul(0x2545_f491))))
    }

    /// The crown's outer sheet, thicker than those beneath, broken by cross joints into slabs of uneven size and
    /// thickness, some gone; each a block on the sheeted rock `under`, its joints open a few centimetres. `s` is the
    /// point's foot on the dome's mass.
    fn slabs(&self, s: Vec3, under: f32) -> f32 {
        let cell = voronoi3(self.rot.transpose() * s / JOINTS, self.nseed ^ 0x5ab);
        let (inside, lean) = (cell.edge * JOINTS, (1.0 + LEAN * LEAN).sqrt());
        // Every neighbour's slab lies past a wall at least `inside` off, and none is thicker than `THICKEST` sheets:
        // a bound on the distance to them that agrees with this cell's slab at the wall.
        let beyond = ((0.04 + inside) / lean).max(under - THICKEST * self.slab_thickness);
        self.slab_at(cell.id).map_or(beyond, |t| {
            let wall = (0.04 - inside + LEAN * under.clamp(0.0, t)) / lean;
            (under - t).max(wall).min(beyond)
        })
    }

    fn field(&self, w: &[u32], p: Vec3, stage: Stage) -> (f32, f32) {
        let (mut d, mut lag) = (self.mass(p), 0.0);
        if stage >= Stage::Strata {
            let (sheeted, bared, stripping, s) = self.sheeted(p);
            (d, lag) = (sheeted, bared as f32 - stripping);
            if stage.has(Stage::Structure, 0) {
                d = d.min(self.slabs(s, d));
            }
        }
        if stage.has(Stage::Structure, 1) {
            for i in 0..self.loose.len() {
                let l = self.loose.get(w, i);
                d = d.min(rounded_box(l.rot.transpose() * (p - l.center), l.half, 0.06));
            }
        }
        if stage.has(Stage::Structure, 2) {
            for i in 0..self.joints.len() {
                let j = self.joints.get(w, i);
                let across = (p.dot(j.normal) - j.offset + 0.4 * perlin(p * 0.2, self.nseed ^ (60 + i as u32))).abs();
                d += 0.22 * smoothstep(0.9, 0.0, across);
            }
        }
        if stage >= Stage::Weathering {
            let top = self.center.y + self.radii.y;
            let pits = smoothstep(0.55, 0.9, p.y / top) * smoothstep(0.45, 0.05, worley(p * 0.7, self.nseed ^ 71));
            d += 0.16 * pits + 0.012 * grain(p, self.nseed);
        }
        (d * SLOPE, lag)
    }
}

impl Carve for Dome {
    fn carve(&self, w: &[u32], p: Vec3, stage: Stage) -> f32 {
        self.field(w, p, stage).0
    }
}

#[cfg(not(target_arch = "spirv"))]
impl Body for Dome {
    fn steepest(&self) -> Bound {
        // Measured: a sheet's broken edge, scaled by `SLOPE`, leans across its face.
        Bound::Measured(2.2)
    }

    fn surface(&self, w: &[u32], p: Vec3) -> Surface {
        let (_, lag) = self.field(w, p, Stage::Weathering);
        let c = self.base * (0.88 + 0.2 * perlin(p * 0.5, self.nseed ^ 17));
        // A sheet bared deeper than the stripping around it fell lately; one still standing proud has weathered longest.
        let fresh = 0.5 * smoothstep(-1.0, STRAY, lag);
        Surface { color: c, lamination: 0.0, grain: 0.45, cracks: 0.3, fresh }
    }

    fn coats(&self) -> Coats {
        Coats {
            dust: 0.7,
            spalls: 0.3,
            lichen: 0.9,
            moss: 0.6,
            streaks: 0.8,
            stain: WATER.lerp(self.stain * 0.5, 0.35),
            veins: 1.0,
            vein_width: (0.015, 0.06),
        }
    }

    fn extent(&self, _: &[u32]) -> (f32, f32) {
        let side = self.masses().map(|l| Vec2::new(l.at.x, l.at.z).length() + l.radii.x.max(l.radii.z)).fold(0.0, f32::max);
        let top = self.masses().map(|l| l.at.y + l.radii.y).fold(0.0, f32::max);
        (side + WARP + 2.2, self.center.y + top + WARP + 0.7)
    }

    fn scale(&self, _: Stage) -> f32 {
        SLOPE * self.masses().map(|l| l.radii.min_element() / l.radii.max_element()).fold(1.0, f32::min)
    }

    fn debris(&self, _: &[u32]) -> Option<Debris> {
        Some(Debris { block: Some(JOINTS), ..SWELL })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Formation, Kind};

    struct Hit {
        y: f32,
        /// The sheet bared, by how many have come off above it; -1 for the crown's slab sheet.
        sheet: Option<i32>,
    }

    /// Rays from the dome's centre, 2° apart in azimuth and 1° in elevation, each to where it leaves the dome's mass:
    /// the sheet bared there, the crown's slab sheet where it lies, or none where the ground or the swell at its foot
    /// covers it.
    fn survey(seed: u64) -> (Dome, Vec<Vec<Hit>>) {
        let (mut r, nseed) = crate::stream(seed);
        let dome = Dome::new(seed, nseed, &mut r, &mut Heap::default());
        let f = Formation::of_kind(Kind::Dome, seed);
        let hits = (0..180)
            .map(|a| {
                let az = (a as f32 * 2.0).to_radians();
                (0..89)
                    .map(|e| {
                        let el = (e as f32).to_radians();
                        let dir = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
                        let (mut inside, mut t) = (0.0, 0.1);
                        while dome.mass(dome.center + dir * t) < 0.0 {
                            inside = t;
                            t += 0.1;
                        }
                        for _ in 0..12 {
                            let mid = 0.5 * (inside + t);
                            if dome.mass(dome.center + dir * mid) < 0.0 {
                                inside = mid;
                            } else {
                                t = mid;
                            }
                        }
                        let s = dome.center + dir * inside;
                        let n = gradient(|q| dome.mass(q), s, 0.01).normalize();
                        let sheet = dome.sheeted(s - n * 0.5 * dome.thickness).1;
                        let bared = s - n * dome.thickness * sheet as f32 + n * 0.08;
                        let (sheet, out) = match dome.slabs(s, dome.sheeted(bared).0) < 0.0 {
                            true => (-1, s + n * (dome.slab_thickness * 1.4 + 0.08)),
                            false => (sheet as i32, bared),
                        };
                        let open = out.y > 0.0 && f.eval(Vec3::new(out.x, out.y * f.field.proportion, out.z), Stage::Weathering) > 0.0;
                        Hit { y: s.y, sheet: open.then_some(sheet) }
                    })
                    .collect()
            })
            .collect();
        (dome, hits)
    }

    /// Pieces of one sheet each, of at least 8 rays, that no ray of the same sheet joins.
    fn patches(hits: &[Vec<Hit>]) -> usize {
        let (na, ne) = (hits.len(), hits[0].len());
        let mut seen = vec![false; na * ne];
        let mut count = 0;
        for start in 0..na * ne {
            let Some(k) = hits[start / ne][start % ne].sheet.filter(|&k| k >= 0) else { continue };
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let (mut stack, mut size) = (vec![start], 0);
            while let Some(i) = stack.pop() {
                size += 1;
                let (a, e) = (i / ne, i % ne);
                let next = [((a + 1) % na, e), ((a + na - 1) % na, e), (a, e + 1), (a, e.wrapping_sub(1))];
                for (b, f) in next.into_iter().filter(|&(_, f)| f < ne) {
                    let j = b * ne + f;
                    if !seen[j] && hits[b][f].sheet == Some(k) {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
            count += usize::from(size >= 8);
        }
        count
    }

    // A dome bares many separate sheets at several depths, each thin beside the dome; their broken edges reach nearly
    // every side and height of it, the lowest third included, so its swell does not bury them; and on its flanks an
    // outer sheet ends upslope of the one beneath it, its edge facing down the slope, far more often than the other way.
    #[test]
    fn a_dome_bares_many_thin_sheets_lapped_like_slates() {
        for seed in 0..5 {
            let (dome, hits) = survey(seed);
            let top = dome.center.y + dome.radii.y;
            let mut sheets: Vec<i32> = hits.iter().flatten().filter_map(|h| h.sheet).filter(|&k| k >= 0).collect();
            sheets.sort_unstable();
            sheets.dedup();
            let mut regions = [[0usize; 4]; 3];
            let (mut down, mut up) = (0, 0);
            for (a, column) in hits.iter().enumerate() {
                for (e, h) in column.iter().enumerate() {
                    let Some(k) = h.sheet else { continue };
                    let band = ((h.y / top * 3.0) as usize).min(2);
                    let mut edge = |other: &Hit| {
                        if other.sheet.is_some_and(|o| o != k) {
                            regions[band][a * 4 / hits.len()] += 1;
                        }
                    };
                    edge(&hits[(a + 1) % hits.len()][e]);
                    if let Some(above) = column.get(e + 1) {
                        edge(above);
                        // On the crown, nearly level, an edge faces no way in particular.
                        match above.sheet.filter(|_| band < 2) {
                            Some(o) if o < k => down += 1,
                            Some(o) if o > k => up += 1,
                            _ => {}
                        }
                    }
                }
            }
            let lapped = down as f32 / (down + up) as f32;
            let patches = patches(&hits);
            eprintln!(
                "dome seed {seed}: {patches} sheets bared at {} depths, each {:.2} m of a {top:.2} m dome; edges by third of its height (low to high) and quarter: {regions:?}; {:.0}% of those on its flanks lap downslope",
                sheets.len(),
                dome.thickness,
                lapped * 100.0
            );
            assert!(patches >= 10 && sheets.len() >= 3, "seed {seed}: {patches} sheets bared at {} depths", sheets.len());
            assert!(dome.thickness < top / 12.0, "seed {seed}: sheets {} m thick on a dome {top} m high", dome.thickness);
            assert!(regions[0].iter().all(|&n| n > 0), "seed {seed}: the swell hides the low edges on a side: {regions:?}");
            assert!(regions.iter().flatten().filter(|&&n| n > 0).count() >= 10, "seed {seed}: edges reach too few sides and heights: {regions:?}");
            assert!(lapped > 0.6, "seed {seed}: only {lapped} of edges lap downslope");
        }
    }
}
