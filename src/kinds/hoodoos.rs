#[cfg(not(target_arch = "spirv"))]
use crate::cover::{Coats, VARNISH};
#[cfg(not(target_arch = "spirv"))]
use crate::noise::{hash, unit};
use crate::noise::{perlin, ridged};
#[cfg(not(target_arch = "spirv"))]
use crate::shape::{control, Control, Rng};
use crate::shape::{grain, rect, smax, smin, smoothstep, xz, Strata};
#[cfg(not(target_arch = "spirv"))]
use crate::talus::{Debris, TALUS};
#[cfg(not(target_arch = "spirv"))]
use crate::words::Heap;
use crate::words::{words, List, Maybe};
#[cfg(not(target_arch = "spirv"))]
use crate::Kind;
#[cfg(not(target_arch = "spirv"))]
use crate::{Body, Bound, Surface};
use crate::{Carve, Stage};
use glam::{Vec2, Vec3};
#[cfg(target_arch = "spirv")]
#[allow(unused_imports)]
use spirv_std::num_traits::Float;

#[cfg(not(target_arch = "spirv"))]
const PALETTES: [[[f32; 3]; 3]; 5] = [
    [[0.80, 0.45, 0.28], [0.90, 0.72, 0.58], [0.70, 0.34, 0.22]],
    [[0.80, 0.78, 0.74], [0.92, 0.90, 0.86], [0.62, 0.58, 0.54]],
    [[0.74, 0.60, 0.46], [0.88, 0.82, 0.72], [0.62, 0.44, 0.34]],
    [[0.80, 0.66, 0.40], [0.90, 0.82, 0.62], [0.66, 0.50, 0.30]],
    [[0.84, 0.56, 0.36], [0.92, 0.84, 0.72], [0.76, 0.42, 0.30]],
];

#[cfg(not(target_arch = "spirv"))]
#[derive(Clone, Copy)]
enum Form {
    /// One fin, cut through into a row of spires.
    Row,
    /// Two fins side by side, the back one lower: the edge of an amphitheatre stepping back.
    Fins,
    /// What is left when a fin has worn down to its stoutest spire.
    Tower,
    /// A short fin of stocky spires of uneven heights and spacing, shoulder to shoulder, grown together at the waist
    /// below slots cut about halfway down.
    Crown,
}

#[cfg(not(target_arch = "spirv"))]
const FORMS: [Form; 4] = [Form::Row, Form::Fins, Form::Tower, Form::Crown];

#[cfg(not(target_arch = "spirv"))]
/// How a fin weathered: how alike its spires stand and how deep and wide its slots go.
struct Habit {
    /// Each spire's stretch of the fin, least and most, as a share of the fin's width.
    stretch: (f32, f32),
    /// Each spire's width at its foot, least and most, as a share of its stretch: past one, neighbours stand shoulder to
    /// shoulder.
    girth: (f32, f32),
    /// A capped spire's height, least and most, as a share of the fin's at that point along it.
    capped: (f32, f32),
    /// The share of spires that lost their caps.
    bare: f32,
    /// A cap's width, least and most, as a share of the spire's under it: each cap is its own piece of the hard bed.
    brim: (f32, f32),
    /// How far a shallow slot cuts down from its lower spire's top, least and most, as a share of that spire.
    notch: (f32, f32),
    /// Whether some slots cut down nearly to the talus, more of them toward the fin's ends.
    deep: bool,
    /// Half a shallow slot's width, least and most, as a share of the narrower spire's stretch beside it: spires
    /// shoulder to shoulder are parted by the slot alone, and a slit thinner than the mesh's cells would close.
    slit: (f32, f32),
    /// Whether the spires grow together below each slot's floor, bulging and necking with the beds all along the row,
    /// rather than standing on a wall: where a soft bed pulls them in, a window opens through the row.
    waisted: bool,
}

#[cfg(not(target_arch = "spirv"))]
const WALL: Habit = Habit {
    stretch: (0.6, 1.5),
    girth: (0.8, 1.0),
    capped: (0.8, 1.0),
    bare: 0.25,
    brim: (1.0, 1.35),
    notch: (0.05, 0.45),
    deep: true,
    slit: (0.05, 0.25),
    waisted: false,
};
#[cfg(not(target_arch = "spirv"))]
const CROWN: Habit = Habit {
    stretch: (0.7, 1.45),
    girth: (1.0, 1.15),
    capped: (0.88, 1.0),
    bare: 0.25,
    brim: (1.0, 1.3),
    notch: (0.3, 0.58),
    deep: false,
    slit: (0.15, 0.3),
    waisted: true,
};

// Bed relief and taper make the field change faster with height than distance does; this brings it back under.
const SLOPE: f32 = 0.35;
// Points within this many metres of a parting ease from one bed's width to the next, as a fraction of the bed.
const BLEND: f32 = 0.5;
// How steeply the wall's top climbs from a slot's floor toward the spires either side, least and most.
const CLIMB: (f32, f32) = (0.8, 2.5);
// How much further a spire's soft beds retreat once it has lost its cap.
const WORN_NECK: f32 = 1.4;
// The most a spire's axis leans, in metres per metre up, and the least and most its soft beds are cut as a share of the
// formation's.
const LEAN: f32 = 0.04;
const PINCH: (f32, f32) = (0.85, 1.1);
// How far a spire's sides swell and sink around it, as a fraction of its width.
const LOBES: f32 = 0.14;
// How far a worn spire is drawn in along each bed's contact, as a fraction of its width.
const PARTING: f32 = 0.15;

words! {
    struct Spire {
        along: f32,
        /// Half the stretch of the fin it was cut from.
        span: f32,
        height: f32,
        /// Half its width along the fin and across it, at its foot, standing free.
        half: Vec2,
        capped: bool,
        /// Its cap's width as a share of its own.
        brim: f32,
        phase: f32,
        /// How far its axis leans, in metres along the fin and across it per metre up: no two stand plumb alike.
        lean: Vec2,
        /// How deep its soft beds are cut, as a share of the formation's: each spire's beds lie open to its own weather.
        pinch: f32,
        /// The highest the wall's top climbs on it before it stands free.
        shoulder: f32,
    }
}

words! {
    /// Between waisted spires, a window worn through the join under a bridge below the floor.
    struct Window {
        middle: f32,
        /// Its half width and half height.
        radius: Vec2,
    }
}

words! {
    /// Where the fin is cut through between two spires: down to `floor`, below which the wall stays whole.
    struct Slot {
        along: f32,
        floor: f32,
        /// How steeply the wall's top climbs from the floor toward the spires either side.
        climb: f32,
        /// How deep a gully the slot runs down the wall's faces, as a fraction of the wall's width.
        gully: f32,
        /// Half the width of the cut through the fin above its floor.
        half_width: f32,
        window: Maybe<Window>,
    }
}

words! {
    struct Fin {
        origin: Vec2,
        dir: Vec2,
        half_length: f32,
        half_width: f32,
        height: f32,
        bend: f32,
        waisted: bool,
        spires: List<Spire>,
        slots: List<Slot>,
    }
}

/// What stands at a spire's top.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Top {
    /// Before the caps form, every spire narrows to its top alike.
    Rising,
    /// A cap of the hard bed shelters the spire under it.
    Capped,
    /// Its cap fell: rain reaches its top, which wears blunt and knobbed, and where it stands out of its talus its soft
    /// beds retreat further and it is drawn in along each bed's contact, so it stands as a stack of its beds.
    Worn,
}

fn profile(height: f32, half_length: f32, along: f32) -> f32 {
    let end = (along / half_length).clamp(-1.0, 1.0);
    height * (1.0 - 0.15 * end * end)
}

/// A slab standing on its long axis, rounded at its ends, its faces worn back by `wear`; `above` is how far the point is
/// over its top.
fn slab(at: Vec2, half: Vec2, wear: f32, above: f32, k: f32) -> f32 {
    smax(rect(at, half, half.y) + wear, above, k)
}

words! {
    pub struct Hoodoos {
        nseed: u32,
        fins: List<Fin>,
        strata: Strata,
        /// How far a soft bed pulls a spire's sides in, as a fraction of its width.
        neck: f32,
        cap_color: Vec3,
    }
}

impl Fin {
    #[cfg(not(target_arch = "spirv"))]
    #[allow(clippy::too_many_arguments)]
    fn new(r: &mut Rng, heap: &mut Heap, habit: &Habit, origin: Vec2, dir: Vec2, count: usize, half_width: f32, height: f32) -> Self {
        let widths: Vec<f32> = (0..count).map(|_| 2.0 * half_width * r.range(habit.stretch.0, habit.stretch.1)).collect();
        let half_length = widths.iter().sum::<f32>() * 0.5;
        // The bow from end to end is the same share of the fin's length however long it is.
        let bend = if count > 2 { r.range(-0.25, 0.25) / half_length } else { 0.0 };
        let mut start = -half_length;
        let mut spires = widths
            .iter()
            .map(|&w| {
                let along = start + w * 0.5;
                start += w;
                // Caps are one hard bed, so they stand level; a spire that lost its cap wears down faster.
                let capped = count == 1 || r.f() >= habit.bare;
                let height = profile(height, half_length, along) * if capped { r.range(habit.capped.0, habit.capped.1) } else { r.range(0.6, 0.85) };
                let half = Vec2::new(w * 0.5 * r.range(habit.girth.0, habit.girth.1), half_width * r.range(0.6, 0.95));
                let brim = r.range(habit.brim.0, habit.brim.1);
                let phase = r.range(0.0, 40.0);
                // From its phase, not the stream: the fin's other spires and slots are drawn as if the spire stood plumb.
                let h = |k: i32| unit(hash(phase.to_bits() as i32, k, 0, 0x1ea9));
                let lean = Vec2::new(LEAN * (2.0 * h(1) - 1.0), LEAN * (2.0 * h(2) - 1.0));
                let pinch = PINCH.0 + (PINCH.1 - PINCH.0) * h(3);
                Spire { along, span: w * 0.5, height, half, capped, brim, phase, lean, pinch, shoulder: 0.0 }
            })
            .collect::<Vec<_>>();
        let posts = (habit.deep && count > 1).then(|| r.below(count as u32 - 1) as usize);
        let slots: Vec<Slot> = spires
            .windows(2)
            .enumerate()
            .map(|(i, pair)| {
                let low = pair[0].height.min(pair[1].height);
                let along = (pair[0].along + pair[0].half.x + pair[1].along - pair[1].half.x) * 0.5;
                let end = along / half_length;
                let narrow = pair[0].span.min(pair[1].span);
                // Most notches are shallow and the wall runs on over them; a few cut down nearly to the talus, and there
                // the wall stands as separate posts. A cut takes less than half of either spire beside it.
                let deep = posts == Some(i) || habit.deep && r.f() < 0.15 + 0.4 * end.powi(4);
                let (floor, half_width) = if deep {
                    (height * r.range(0.2, 0.3), narrow * r.range(0.3, 0.45))
                } else {
                    let notch = r.range(habit.notch.0, habit.notch.1);
                    ((low * (1.0 - notch)).max(0.3 * height), narrow * r.range(habit.slit.0, habit.slit.1))
                };
                // A window stays clear of the talus banked against the foot.
                let window = (habit.waisted && r.f() < 0.6)
                    .then(|| {
                        let top = floor - r.range(0.4, 0.7);
                        let radius = Vec2::new(narrow * r.range(0.45, 0.6), r.range(0.7, 1.1).min((top - 0.32 * height) * 0.5));
                        (top - radius.y, radius)
                    })
                    .filter(|&(_, radius)| radius.y >= 0.5)
                    .map(|(middle, radius)| Window { middle, radius });
                Slot { along, floor, climb: r.range(CLIMB.0, CLIMB.1), gully: r.range(0.15, 0.35), half_width, window: Maybe::of(window) }
            })
            .collect();
        for (i, s) in spires.iter_mut().enumerate() {
            let floors = [i.checked_sub(1), Some(i)].into_iter().flatten().filter_map(|j| slots.get(j)).map(|t: &Slot| t.floor);
            let floor = floors.fold(0.0, f32::max);
            s.shoulder = floor + (s.height - 1.0 - floor).max(0.0) * r.range(0.2, 1.0);
        }
        Fin { origin, dir, half_length, half_width, height, bend, waisted: habit.waisted, spires: heap.list(&spires), slots: heap.list(&slots) }
    }

    /// How far spire `i` is grown together with the neighbour on the side `x` points to, from none above the slot's floor
    /// to whole below it.
    fn join(&self, w: &[u32], i: usize, x: f32, y: f32) -> f32 {
        let joined = |j: usize| {
            if j < self.slots.len() {
                let floor = self.slots.get(w, j).floor;
                smoothstep(floor + 1.2, floor - 0.8, y)
            } else {
                0.0
            }
        };
        let (before, after) = (if i > 0 { joined(i - 1) } else { 0.0 }, joined(i));
        before + (after - before) * smoothstep(-0.3, 0.3, x)
    }

    /// The windows as one cutter, open through the fin; `ragged` wobbles their outline.
    fn windows(&self, w: &[u32], at: Vec2, y: f32, ragged: f32) -> f32 {
        let mut d = f32::INFINITY;
        for i in 0..self.slots.len() {
            let s = self.slots.get(w, i);
            if s.window.some {
                let Window { middle, radius } = s.window.value;
                d = d.min(((Vec2::new(at.x - s.along, y - middle) / radius).length() - 1.0 + ragged) * radius.min_element());
            }
        }
        d
    }

    /// The slots as one cutter, open through the fin above each floor.
    fn opening(&self, w: &[u32], at: Vec2, y: f32) -> f32 {
        let mut d = f32::INFINITY;
        for i in 0..self.slots.len() {
            let s = self.slots.get(w, i);
            d = d.min(smax((at.x - s.along).abs() - s.half_width, s.floor - y, 0.3));
        }
        d
    }

    #[cfg(test)]
    fn world(&self, along: f32) -> Vec2 {
        self.origin + self.dir * along + self.dir.perp() * self.bend * along * along
    }

    fn local(&self, p: Vec3) -> Vec2 {
        let q = xz(p) - self.origin;
        let along = q.dot(self.dir);
        Vec2::new(along, q.dot(self.dir.perp()) - self.bend * along * along)
    }

    /// The fin as it stood before it was cut.
    fn block(&self, at: Vec2, y: f32, width: f32) -> f32 {
        slab(at, Vec2::new(self.half_length, self.half_width * width), 0.0, y - profile(self.height, self.half_length, at.x), 0.6)
    }

    /// The fin below its slots, whole from the first spire's axis to the last's, its faces drawn in by the soft beds and
    /// by a gully under each slot. Its top dips to each slot's floor and climbs toward the spires either side, no higher
    /// than their shoulders.
    fn wall(&self, w: &[u32], at: Vec2, y: f32, width: f32, rills: f32) -> f32 {
        let dip = |i: usize| {
            let s = self.slots.get(w, i);
            s.floor + s.climb * (at.x - s.along).abs()
        };
        let mut shoulders = f32::INFINITY;
        for i in 0..self.spires.len() {
            let s = self.spires.get(w, i);
            shoulders = shoulders.min(s.shoulder + CLIMB.1 * ((at.x - s.along).abs() - s.span).max(0.0));
        }
        let top = if self.slots.len() > 0 {
            let mut dips = dip(0);
            for i in 1..self.slots.len() {
                dips = smin(dips, dip(i), 0.5);
            }
            dips.min(shoulders)
        } else {
            shoulders
        };
        let mut gully = 0.0f32;
        for i in 0..self.slots.len() {
            let s = self.slots.get(w, i);
            gully = gully.max(s.gully * (-((at.x - s.along) / 0.7).powi(2)).exp());
        }
        let half_width = self.half_width * width * (1.0 - gully);
        let (first, last) = (self.spires.get(w, 0).along, self.spires.get(w, self.spires.len() - 1).along);
        let at = Vec2::new(at.x - (first + last) * 0.5, at.y);
        // Rills alone cut less than half of the way in, so they never open the wall through.
        let wear = 0.5 * half_width * rills;
        slab(at, Vec2::new((last - first) * 0.5, half_width), wear, (y - top) / (1.0 + CLIMB.1 * CLIMB.1).sqrt(), 0.5)
    }
}

#[cfg(not(target_arch = "spirv"))]
impl Hoodoos {
    pub fn new(seed: u64, nseed: u32, r: &mut Rng, heap: &mut Heap) -> Self {
        // Broadside to a viewer standing to the north-east, give or take, so a row does not hide behind itself.
        let az = 125f32.to_radians() + r.range(-0.6, 0.6);
        let dir = Vec2::new(az.cos(), az.sin());
        let height = r.range(8.0, 11.0);
        let (fins, neck) = match control(Kind::Hoodoos, seed, Control::Form).pick(&FORMS) {
            Form::Row => {
                let (count, half_width) = (8 + r.below(6) as usize, r.range(0.7, 1.0));
                (vec![Fin::new(r, heap, &WALL, Vec2::ZERO, dir, count, half_width, height)], r.range(0.38, 0.5))
            }
            Form::Crown => {
                let (count, half_width, low) = (5 + r.below(3) as usize, r.range(0.85, 1.1), r.range(0.7, 0.85));
                (vec![Fin::new(r, heap, &CROWN, Vec2::ZERO, dir, count, half_width, height * low)], r.range(0.48, 0.58))
            }
            Form::Fins => {
                let (half_width, count) = (r.range(0.7, 0.95), 5 + r.below(4) as usize);
                let front = Fin::new(r, heap, &WALL, -dir.perp() * half_width * 1.15, dir, count, half_width, height);
                let back_dir = (dir + dir.perp() * r.range(-0.12, 0.12)).normalize();
                let (shift, count, low) = (r.range(-1.0, 1.0), 5 + r.below(4) as usize, r.range(0.75, 0.9));
                let back = Fin::new(r, heap, &WALL, dir.perp() * half_width * 1.15 + dir * shift, back_dir, count, half_width, height * low);
                (vec![front, back], r.range(0.38, 0.5))
            }
            Form::Tower => {
                let (half_width, tall) = (r.range(1.3, 1.6), r.range(1.0, 1.15));
                (vec![Fin::new(r, heap, &WALL, Vec2::ZERO, dir, 1, half_width, height * tall)], r.range(0.5, 0.6))
            }
        };
        let palette = control(Kind::Hoodoos, seed, Control::Palette).pick(&PALETTES);
        let tilt = r.range(0.0, 0.04);
        let strata = Strata::new(r, nseed, tilt, (0.4, 1.1), palette, heap);
        Hoodoos { nseed, fins: heap.list(&fins), strata, neck, cap_color: Vec3::from(palette[1]).lerp(Vec3::splat(0.82), 0.4) }
    }
}

impl Hoodoos {
    fn softness(&self, w: &[u32], p: Vec3) -> f32 {
        self.strata.smooth_softness(w, self.strata.coord(p), BLEND)
    }

    /// How near `p` lies to a contact between two beds, from 1 on it to 0 a fifth of a metre off.
    fn parting(&self, w: &[u32], p: Vec3) -> f32 {
        let (_, below, above) = self.strata.layer_at(w, self.strata.seen(p));
        smoothstep(0.2, 0.0, below.min(above))
    }

    /// How far a spire stands in the open at height `y`: from 0 a quarter of the way up it to 1 at nearly half, about
    /// where the talus banked at its foot gives way.
    fn exposed(s: &Spire, y: f32) -> f32 {
        smoothstep(0.25 * s.height, 0.45 * s.height, y)
    }

    /// How much of a spire's top bed is its cap: the harder stone that sheltered it.
    fn cap(s: &Spire, y: f32) -> f32 {
        if s.capped {
            smoothstep(s.height - 1.0, s.height - 0.6, y)
        } else {
            0.0
        }
    }

    /// `join` is how far a waisted spire reaches toward its neighbours where it is grown together with them.
    #[allow(clippy::too_many_arguments)]
    fn spire(&self, w: &[u32], s: &Spire, top: Top, at: Vec2, p: Vec3, soft: f32, rills: f32, join: f32) -> f32 {
        let t = (p.y / s.height).clamp(0.0, 1.0);
        let (taper, cap, worn) = match top {
            Top::Rising => (1.0 - 0.7 * t * t, 0.0, 0.0),
            Top::Capped => (1.0 - 0.2 * t, Self::cap(s, p.y), 0.0),
            Top::Worn => ((1.0 - 0.7 * t * t).max(1.0 - 0.3 * t), 0.0, Self::exposed(s, p.y)),
        };
        let neck = self.neck * s.pinch * soft * (1.0 - 0.5 * cap) * (1.0 + (WORN_NECK - 1.0) * worn);
        let fret = if worn > 0.0 { PARTING * worn * self.parting(w, p) } else { 0.0 };
        // A soft bed that is also a contact would otherwise cut a worn spire through.
        let mut width = taper * (1.0 - neck - fret).max(0.3) * (1.0 + (s.brim - 1.0) * cap);
        let rel = Vec2::new(at.x - s.along, at.y) - s.lean * p.y;
        // Held off the axis, deep inside the rock, where the direction around it turns faster than distance.
        let around = rel / rel.length().max(0.4 * s.half.min_element() * (0.875 * width).max(0.18));
        width *= 1.0 + LOBES * perlin(Vec3::new(around.x * 1.3 + s.phase, p.y * 0.45, around.y * 1.3), self.nseed ^ 13);
        let width = width.max(0.18);
        let half = Vec2::new(s.half.x * width + join * s.span * (0.5 + 0.6 * width), s.half.y * width);
        // A rounded rectangle rather than an ellipse: its distance grows by no more than its half widths do with height.
        let side = rect(rel, half, 0.8 * half.min_element());
        let knobs = perlin(Vec3::new(p.x * 0.6, s.phase, p.z * 0.6), self.nseed ^ 29);
        let (top, k) = match top {
            Top::Rising => (s.height, 0.8),
            Top::Capped => (s.height + 0.3 * knobs, 0.35),
            Top::Worn => (s.height + 0.6 * knobs, (0.7 * half.min_element()).max(0.3)),
        };
        // The cap is too hard to take rills.
        smax(side + 0.6 * half.min_element() * rills * (1.0 - cap), p.y - top, k)
    }

    fn fin(&self, w: &[u32], fin: &Fin, p: Vec3, stage: Stage) -> f32 {
        let at = fin.local(p);
        if stage == Stage::Mass {
            return fin.block(at, p.y, 1.0);
        }
        let soft = self.softness(w, p);
        let width = 1.0 - self.neck * soft;
        if stage == Stage::Strata {
            return fin.block(at, p.y, width);
        }
        // Rain runs straight down every bed in rills, cutting the soft ones a little deeper.
        let rills = if stage.has(Stage::Structure, 2) {
            ridged(Vec3::new(p.x * 1.1, p.y * 0.05, p.z * 1.1), 3, self.nseed ^ 99) * (0.75 + 0.25 * soft)
        } else {
            0.0
        };
        let necked = if stage.has(Stage::Structure, 1) { soft } else { 0.0 };
        let spire = |i: usize| {
            let s = fin.spires.get(w, i);
            let top = if !stage.has(Stage::Structure, 4) {
                Top::Rising
            } else if s.capped {
                Top::Capped
            } else {
                Top::Worn
            };
            let join = if fin.waisted && stage.has(Stage::Structure, 3) { fin.join(w, i, at.x - s.along, p.y) } else { 0.0 };
            self.spire(w, &s, top, at, p, necked, rills, join)
        };
        let mut spires = spire(0);
        for i in 1..fin.spires.len() {
            spires = smin(spires, spire(i), 0.4);
        }
        if !stage.has(Stage::Structure, 3) {
            return spires;
        }
        if fin.waisted {
            let ragged = 0.4 * perlin(p * 0.7, self.nseed ^ 41);
            let windows = fin.windows(w, at, p.y, ragged);
            return if windows.is_finite() { smax(spires, -windows, 0.2) } else { spires };
        }
        if fin.slots.len() == 0 {
            return spires;
        }
        // The wall's broad faces stand in the weather longer than a spire's, so its soft beds have retreated further.
        let recessed = (1.0 - 1.4 * self.neck * soft).max(0.35);
        smax(smin(spires, fin.wall(w, at, p.y, recessed, rills), 0.5), -fin.opening(w, at, p.y), 0.15)
    }
}

impl Carve for Hoodoos {
    fn carve(&self, w: &[u32], p: Vec3, stage: Stage) -> f32 {
        let fin = |i: usize| self.fin(w, &self.fins.get(w, i), p, stage);
        let mut d = fin(0);
        for i in 1..self.fins.len() {
            d = smin(d, fin(i), 0.5);
        }
        if stage >= Stage::Weathering {
            d += 0.06 * grain(p, self.nseed);
        }
        d * SLOPE
    }
}

#[cfg(not(target_arch = "spirv"))]
impl Body for Hoodoos {
    fn steepest(&self) -> Bound {
        // Measured: `SLOPE` scales a field whose terms' slopes sum to several times what they reach together.
        Bound::Measured(1.2)
    }

    fn surface(&self, w: &[u32], p: Vec3) -> Surface {
        let (mut cap, mut worn) = (0.0f32, 0.0f32);
        for f in self.fins.iter(w) {
            let at = f.local(p);
            for s in f.spires.iter(w) {
                let on = smoothstep(1.1, 0.8, ((at - Vec2::new(s.along, 0.0) - s.lean * p.y) / s.half).length());
                cap = cap.max(Self::cap(&s, p.y) * on);
                if !s.capped {
                    worn = worn.max(Self::exposed(&s, p.y) * on);
                }
            }
        }
        // Rain washes a spire that lost its cap clean, so its beds show their own colours.
        let c = self.strata.banded(w, p).lerp(self.strata.plain(w, p), 0.5 * (1.0 - worn));
        let pale = c.lerp(self.cap_color, 0.45) * (0.92 + 0.12 * perlin(p * 1.1, self.nseed ^ 19));
        Surface { color: c.lerp(pale, cap), lamination: 0.4 - 0.2 * cap, grain: 0.75, cracks: 0.1 + 0.3 * cap, fresh: 0.0 }
    }

    fn coats(&self) -> Coats {
        Coats { dust: 0.9, spalls: 0.3, lichen: 0.2, moss: 0.0, streaks: 0.45, stain: VARNISH, veins: 0.0, vein_width: (0.008, 0.03) }
    }

    fn strata(&self) -> Option<&Strata> {
        Some(&self.strata)
    }

    fn extent(&self, w: &[u32]) -> (f32, f32) {
        let reach = self
            .fins
            .iter(w)
            .map(|f| {
                let along = f.half_length + f.half_width;
                f.origin.length() + Vec2::new(along, f.half_width + f.bend.abs() * along * along).length() + 1.0
            })
            .fold(0.0, f32::max);
        (reach, self.fins.iter(w).map(|f| f.height).fold(0.0, f32::max) + 0.5)
    }

    fn scale(&self, _: Stage) -> f32 {
        SLOPE
    }

    fn debris(&self, w: &[u32]) -> Option<Debris> {
        // A fin stands between two joints, so its rock breaks square to it.
        Some(Debris { height: (0.18, 0.28), joint: Some(self.fins.get(w, 0).dir), ..TALUS })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Along the middle of every fin, from the ground to a little below its lowest slot, there is rock but for a crown's
    /// windows: the wall below the spires has no other hole through it and no spire stands apart from its neighbours
    /// down to the ground.
    #[test]
    fn spires_stand_on_one_unbroken_wall() {
        for seed in 0..24 {
            let (mut r, nseed) = crate::stream(seed);
            let mut heap = Heap::default();
            let h = Hoodoos::new(seed, nseed, &mut r, &mut heap);
            let w = &heap.0;
            for fin in h.fins.iter(w).filter(|f| f.spires.len() > 1) {
                let floor = fin.slots.iter(w).map(|s| s.floor).fold(f32::INFINITY, f32::min);
                let (first, last) = (fin.spires.get(w, 0).along, fin.spires.get(w, fin.spires.len() - 1).along);
                assert!(floor >= 0.2 * fin.height, "seed {seed}: a slot reaches down to {floor} m");
                for i in 0..=200 {
                    let along = first + (last - first) * i as f32 / 200.0;
                    let q = fin.world(along);
                    for j in 0..=20 {
                        let y = (floor - 0.5) * j as f32 / 20.0;
                        if fin.windows(w, Vec2::new(along, 0.0), y, -0.5) <= 0.0 {
                            continue;
                        }
                        let d = h.carve(w, Vec3::new(q.x, y, q.y), Stage::Weathering);
                        assert!(d < 0.0, "seed {seed}: open at {along:.2} m along the fin, {y:.2} m up ({d})");
                    }
                }
            }
        }
    }

    /// Some crowns have a window, open through the row at its middle and clear of the talus.
    #[test]
    fn some_crowns_have_a_window() {
        let mut open = 0;
        for seed in (0..48).filter(|&s| matches!(control(Kind::Hoodoos, s, Control::Form).pick(&FORMS), Form::Crown)) {
            let (mut r, nseed) = crate::stream(seed);
            let mut heap = Heap::default();
            let h = Hoodoos::new(seed, nseed, &mut r, &mut heap);
            let w = &heap.0;
            for fin in h.fins.iter(w) {
                for (s, Window { middle, .. }) in fin.slots.iter(w).filter_map(|s| s.window.get().map(|&win| (s, win))) {
                    assert!(middle > 0.3 * fin.height, "seed {seed}: a window at {middle:.2} m is in the talus");
                    let q = fin.world(s.along);
                    assert!(h.carve(w, Vec3::new(q.x, middle, q.y), Stage::Weathering) > 0.0, "seed {seed}: the window at {:.2} m is shut", s.along);
                    open += 1;
                }
            }
        }
        assert!(open >= 3, "only {open} windows among the crowns of seeds 0 to 47");
    }

    /// Every fin of more than one spire, but a crown's, has a slot cut down to three tenths of its height or lower; every
    /// such slot is open across the whole fin from just above its floor, and every spire beside it stands whole on its
    /// axis.
    #[test]
    fn a_slot_cuts_nearly_to_the_talus_and_leaves_its_posts_standing() {
        for seed in 0..24 {
            let (mut r, nseed) = crate::stream(seed);
            let mut heap = Heap::default();
            let h = Hoodoos::new(seed, nseed, &mut r, &mut heap);
            let w = &heap.0;
            let rock = |q: Vec2, y: f32| h.carve(w, Vec3::new(q.x, y, q.y), Stage::Weathering);
            for fin in h.fins.iter(w) {
                for s in fin.spires.iter(w) {
                    let axis = |y: f32| fin.world(s.along + s.lean.x * y) + fin.dir.perp() * s.lean.y * y;
                    assert!(
                        (0..=20).map(|j| 0.5 + (s.height - 2.0) * j as f32 / 20.0).all(|y| rock(axis(y), y) < 0.0),
                        "seed {seed}: a spire is cut away"
                    );
                }
                if fin.spires.len() == 1 || matches!(control(Kind::Hoodoos, seed, Control::Form).pick(&FORMS), Form::Crown) {
                    continue;
                }
                let deep: Vec<Slot> = fin.slots.iter(w).filter(|s| s.floor <= 0.3 * fin.height).collect();
                assert!(!deep.is_empty(), "seed {seed}: no slot reaches down to {:.2} m", 0.3 * fin.height);
                for s in deep {
                    for j in 0..=26 {
                        let along = s.along + s.half_width * 0.7 * ((j % 3) as f32 - 1.0);
                        let q = fin.world(along) + fin.dir.perp() * fin.half_width * (0.25 * (j / 3) as f32 - 1.0);
                        let shut = (0..=8)
                            .map(|k| s.floor + 0.8 + 2.0 * k as f32 / 8.0)
                            .find(|&y| h.fin(w, &fin, Vec3::new(q.x, y, q.y), Stage::Weathering) <= 0.0);
                        assert!(shut.is_none(), "seed {seed}: the slot at {:.2} m is shut {:.2} m up", s.along, shut.unwrap_or(0.0));
                    }
                }
            }
        }
    }
}
