use crate::noise::{fbm, perlin};
#[cfg(not(target_arch = "spirv"))]
use crate::words::Heap;
use crate::words::{words, List};
use glam::{Vec2, Vec3};
#[cfg(target_arch = "spirv")]
#[allow(unused_imports)]
use spirv_std::num_traits::Float;

#[cfg(not(target_arch = "spirv"))]
pub struct Rng(pub u64);

#[cfg(not(target_arch = "spirv"))]
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn below(&mut self, n: u32) -> u32 {
        (self.next() % n as u64) as u32
    }
    pub fn angle(&mut self) -> f32 {
        self.range(0.0, core::f32::consts::TAU)
    }
    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as u32) as usize]
    }
}

/// What a kind's seed chooses outright, each drawn from a stream of its own for that kind: drawing more for one, or
/// elsewhere, leaves the rest as they were, and the same seed of two kinds chooses apart.
#[cfg(not(target_arch = "spirv"))]
#[derive(Clone, Copy)]
pub enum Control {
    Form = 1,
    Palette = 2,
    Bow = 3,
    Proportion = 4,
}

#[cfg(not(target_arch = "spirv"))]
pub fn control(kind: crate::Kind, seed: u64, c: Control) -> Rng {
    let salt = (kind as u64) << 8 | c as u64;
    Rng(seed.wrapping_mul(0xd1b5_4a32_d192_ed03) ^ salt.wrapping_mul(0x8cb9_2ba7_2f3d_8dd7))
}

pub fn rect(p: Vec2, half: Vec2, r: f32) -> f32 {
    let r = r.min(half.min_element());
    let q = p.abs() - (half - Vec2::splat(r));
    q.max(Vec2::ZERO).length() + q.max_element().min(0.0) - r
}

pub fn rounded_box(p: Vec3, half: Vec3, r: f32) -> f32 {
    let q = p.abs() - (half - Vec3::splat(r));
    q.max(Vec3::ZERO).length() + q.x.max(q.y.max(q.z)).min(0.0) - r
}

/// A bound on the distance to an ellipsoid centred at the origin: exact on its surface, never more than the true distance.
pub fn ellipsoid(q: Vec3, radii: Vec3) -> f32 {
    let (k0, k1) = ((q / radii).length(), (q / (radii * radii)).length());
    if k1 < 1e-4 {
        -radii.min_element()
    } else {
        k0 * (k0 - 1.0) / k1
    }
}

pub fn hex_prism(p: Vec3, radius: f32, half_len: f32) -> f32 {
    let k = Vec2::new(-0.866_025_4, 0.5);
    let mut q = Vec2::new(p.x.abs(), p.z.abs());
    q -= 2.0 * k.dot(q).min(0.0) * k;
    let side = (q - Vec2::new(q.x.clamp(-0.577_350_3 * radius, 0.577_350_3 * radius), radius)).length() * (q.y - radius).signum();
    let cap = p.y.abs() - half_len;
    side.max(cap).min(0.0) + Vec2::new(side.max(0.0), cap.max(0.0)).length()
}

#[inline]
pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

#[inline]
pub fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn xz(p: Vec3) -> Vec2 {
    Vec2::new(p.x, p.z)
}

const COORD_NOISE: f32 = 0.12;
const COORD_NOISE_FREQ: f32 = 0.35;
// The steepest `perlin` gets: twice the fade's slope at a cell's middle, 1.875.
pub const PERLIN_SLOPE: f32 = 3.75;
// The most `perlin` reaches either way, whatever its hashes: its corners' gradients all leaning toward one point.
pub const PERLIN_MOST: f32 = 1.04;

words! {
    struct Layer {
        bottom: f32,
        hardness: f32,
        color: Vec3,
    }
}

words! {
    pub struct Strata {
        pub normal: Vec3,
        fold_dir: Vec3,
        fold_amp: f32,
        fold_freq: f32,
        nseed: u32,
        layers: List<Layer>,
    }
}

impl Strata {
    #[cfg(not(target_arch = "spirv"))]
    pub fn new(r: &mut Rng, nseed: u32, tilt: f32, thickness: (f32, f32), palette: [[f32; 3]; 3], heap: &mut Heap) -> Self {
        let az = r.angle();
        let normal = Vec3::new(tilt.sin() * az.cos(), tilt.cos(), tilt.sin() * az.sin()).normalize();
        let fold_az = r.angle();
        let mut layers = Vec::new();
        let mut b = -24.0f32;
        let mut hard_run = r.f() < 0.5;
        while b < 16.0 {
            if r.f() < 0.55 {
                hard_run = !hard_run;
            }
            let hardness = if hard_run { r.range(0.65, 1.0) } else { r.range(0.0, 0.4) };
            let base = Vec3::from(palette[0]).lerp(Vec3::from(r.pick(&palette)), 0.55);
            let color = (base * r.range(0.88, 1.1) * (0.85 + 0.3 * hardness)).min(Vec3::ONE);
            layers.push(Layer { bottom: b, hardness, color });
            b += r.range(thickness.0, thickness.1);
        }
        Strata {
            normal,
            fold_dir: Vec3::new(fold_az.cos(), 0.0, fold_az.sin()),
            fold_amp: r.range(0.0, 0.5),
            fold_freq: r.range(0.2, 0.5),
            nseed,
            layers: heap.list(&layers),
        }
    }

    pub fn coord(&self, p: Vec3) -> f32 {
        p.dot(self.normal)
            + self.fold_amp * (p.dot(self.fold_dir) * self.fold_freq).sin()
            + COORD_NOISE * perlin(p * COORD_NOISE_FREQ, self.nseed ^ 51)
    }

    /// The most `coord` can grow per metre near `p`: its plane and folds exactly, its noise at the noise's steepest.
    pub fn coord_slope(&self, p: Vec3) -> f32 {
        let fold = self.fold_amp * self.fold_freq * (p.dot(self.fold_dir) * self.fold_freq).cos();
        (self.normal + self.fold_dir * fold).length() + COORD_NOISE * COORD_NOISE_FREQ * PERLIN_SLOPE
    }

    /// How far `coord` strays either way from the plane through the origin square to `normal`, and the most it grows per
    /// metre anywhere.
    #[cfg(not(target_arch = "spirv"))]
    pub fn wander(&self) -> (f32, f32) {
        (
            self.fold_amp + COORD_NOISE * PERLIN_MOST,
            self.normal.length() + self.fold_amp * self.fold_freq + COORD_NOISE * COORD_NOISE_FREQ * PERLIN_SLOPE,
        )
    }

    pub fn layer_at(&self, w: &[u32], b: f32) -> (usize, f32, f32) {
        // The first bed starting above `b`, less one.
        let (mut lo, mut hi) = (0, self.layers.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.layers.get(w, mid).bottom <= b {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let i = lo.max(1) - 1;
        let (bottom, top) = self.span(w, i);
        (i, b - bottom, top - b)
    }

    pub fn softness(&self, w: &[u32], i: usize) -> f32 {
        if i < self.layers.len() {
            1.0 - self.layers.get(w, i).hardness
        } else {
            0.0
        }
    }

    /// Where bed `i` starts and ends; past the last, beds a metre thick go on.
    pub fn span(&self, w: &[u32], i: usize) -> (f32, f32) {
        let last = self.layers.len() - 1;
        let bottom =
            |i: usize| if i < self.layers.len() { self.layers.get(w, i).bottom } else { self.layers.get(w, last).bottom + (i - last) as f32 };
        (bottom(i), bottom(i + 1))
    }

    /// A per-layer value, eased across each parting over `width` metres either side so the profile has no step.
    pub fn blended(&self, w: &[u32], b: f32, width: impl Fn(f32) -> f32, value: impl Fn(usize) -> f32) -> f32 {
        let (i, below, above) = self.layer_at(w, b);
        let v = value(i);
        let width = width(below + above);
        if below < width && i > 0 {
            let edge = (v + value(i - 1)) * 0.5;
            edge + (v - edge) * smoothstep(0.0, width, below)
        } else if above < width {
            let edge = (v + value(i + 1)) * 0.5;
            edge + (v - edge) * smoothstep(0.0, width, above)
        } else {
            v
        }
    }

    pub fn smooth_softness(&self, w: &[u32], b: f32, blend: f32) -> f32 {
        self.blended(w, b, |thickness| blend * thickness, |i| self.softness(w, i))
    }

    /// Makes the beds above `b` one massive cap, hard and near one colour, over beds that lie flat.
    #[cfg(not(target_arch = "spirv"))]
    pub fn harden_above(&mut self, heap: &mut Heap, b: f32) {
        self.fold_amp = 0.0;
        let cap: Vec<usize> = (0..self.layers.len()).filter(|&i| self.layers.get(&heap.0, i).bottom > b).collect();
        let mean = cap.iter().map(|&i| self.layers.get(&heap.0, i).color).sum::<Vec3>() / cap.len().max(1) as f32;
        for i in cap {
            let l = self.layers.get(&heap.0, i);
            heap.set(self.layers, i, Layer { hardness: 1.0, color: l.color.lerp(mean, 0.7), ..l });
        }
    }

    /// The bed coordinate as the rock's colours and relief show it, its contacts wandering.
    pub fn seen(&self, p: Vec3) -> f32 {
        self.coord(p) + 0.12 * perlin(p * 0.9, self.nseed ^ 61)
    }

    /// A bed's colour, grading into its neighbours' across a contact that wanders, and stained below by the bed above,
    /// whose colour washes down over it in streaks that fade with depth under the contact.
    #[cfg(not(target_arch = "spirv"))]
    pub fn banded(&self, w: &[u32], p: Vec3) -> Vec3 {
        let b = self.seen(p);
        let (i, below, above) = self.layer_at(w, b);
        let color = |k: usize| self.layers.get(w, k.min(self.layers.len() - 1)).color;
        let grade = 0.2 * (below + above);
        let mut c = color(i);
        if i > 0 && below < grade {
            c = c.lerp(color(i - 1), 0.5 * smoothstep(grade, 0.0, below));
        }
        if above < grade {
            c = c.lerp(color(i + 1), 0.5 * smoothstep(grade, 0.0, above));
        }
        let streak = smoothstep(0.1, 0.6, perlin(Vec3::new(p.x * 2.2, p.y * 0.12, p.z * 2.2), self.nseed ^ 63));
        let run = 0.5 + 1.2 * unit_noise(perlin(p * 0.3, self.nseed ^ 67));
        let stain = streak * (-above / run).exp();
        c = c.lerp(color(i + 1) * 0.8, 0.55 * stain);
        c * self.mottle(p) * (1.0 - 0.05 * (b * 35.0).sin().abs())
    }

    /// The beds' colours mixed: rock with no beds to show.
    #[cfg(not(target_arch = "spirv"))]
    pub fn plain(&self, w: &[u32], p: Vec3) -> Vec3 {
        (0..self.layers.len()).map(|i| self.layers.get(w, i).color).sum::<Vec3>() / self.layers.len() as f32 * self.mottle(p)
    }

    #[cfg(not(target_arch = "spirv"))]
    fn mottle(&self, p: Vec3) -> f32 {
        0.9 + 0.2 * perlin(p * 0.7, self.nseed ^ 17)
    }
}

fn unit_noise(n: f32) -> f32 {
    (n * 0.5 + 0.5).clamp(0.0, 1.0)
}

pub const GROUND: Vec3 = Vec3::new(0.55, 0.47, 0.37);

pub const TETRAHEDRON: [Vec3; 4] = [Vec3::new(1.0, -1.0, -1.0), Vec3::new(-1.0, -1.0, 1.0), Vec3::new(-1.0, 1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)];

/// Four times the step times the gradient, from four samples.
#[allow(clippy::needless_range_loop, reason = "the GPU takes no iterators")]
pub fn gradient(f: impl Fn(Vec3) -> f32, p: Vec3, h: f32) -> Vec3 {
    let mut g = Vec3::ZERO;
    for k in 0..4 {
        g += TETRAHEDRON[k] * f(p + TETRAHEDRON[k] * h);
    }
    g
}

pub fn warp(p: Vec3, freq: f32, seed: u32) -> Vec3 {
    let q = p * freq;
    Vec3::new(fbm(q, 2, seed ^ 11), fbm(q, 2, seed ^ 23), fbm(q, 2, seed ^ 37))
}

/// The bare ground's colour: dry soil, mottled at a few metres and a few tens.
pub fn ground_at(p: Vec3) -> Vec3 {
    let q = Vec3::new(p.x, 0.0, p.z);
    let mottle = 1.0 + 0.16 * fbm(q / 23.0, 3, 0x6e0) + 0.07 * fbm(q / 2.7, 2, 0x6e1);
    let scrub = smoothstep(0.1, 0.45, fbm(q / 9.0, 3, 0x6e2)) * 0.35;
    (GROUND * mottle).lerp(Vec3::new(0.36, 0.36, 0.27), scrub)
}

/// The plain's dust on whatever stands within `depth` of it.
pub fn ground_tint(c: Vec3, p: Vec3, depth: f32) -> Vec3 {
    c.lerp(ground_at(p), smoothstep(depth, -0.2 * depth, p.y))
}

pub const DUSTED: f32 = 0.25;

/// Roughness the mesh carries. Its finest octave spans a few cells at the default cell size; anything finer cannot be
/// meshed, only aliased into lumps and flakes, and is drawn per pixel instead (`DETAIL_WGSL`).
pub fn grain(p: Vec3, seed: u32) -> f32 {
    fbm(p * 3.0, 2, seed ^ 5)
}

pub fn bury(d: f32, p: Vec3) -> f32 {
    d.max(-(p.y + 0.5))
}

/// Lowers a height map's empty surroundings below the ground plane, so the two never share a surface.
pub fn sink(h: f32) -> f32 {
    h - 0.4 * smoothstep(0.6, 0.0, h)
}
