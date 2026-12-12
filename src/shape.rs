use crate::noise::{fbm, perlin};
use glam::{Vec2, Vec3};

pub struct Rng(pub u64);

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
        self.range(0.0, std::f32::consts::TAU)
    }
    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as u32) as usize]
    }
}

/// A kind's form and palette are chosen by the seed itself, so that seeds of one kind side by side never share either.
/// Seeds of one kind come `Kind::ALL.len()` apart; a list whose length shares no factor with that still steps through
/// every entry before it repeats.
pub fn by_seed<T: Copy>(seed: u64, items: &[T]) -> T {
    let (mut a, mut b) = (items.len(), crate::Kind::ALL.len());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    assert_eq!(a, 1, "{} choices repeat for seeds {} apart", items.len(), crate::Kind::ALL.len());
    items[(seed % items.len() as u64) as usize]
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

struct Layer {
    bottom: f32,
    hardness: f32,
    color: Vec3,
}

pub struct Strata {
    pub normal: Vec3,
    fold_dir: Vec3,
    fold_amp: f32,
    fold_freq: f32,
    nseed: u32,
    layers: Vec<Layer>,
}

impl Strata {
    pub fn new(r: &mut Rng, nseed: u32, tilt: f32, thickness: (f32, f32), palette: [[f32; 3]; 3]) -> Self {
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
            layers,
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

    pub fn layer_at(&self, b: f32) -> (usize, f32, f32) {
        let i = self.layers.partition_point(|l| l.bottom <= b).saturating_sub(1);
        let (bottom, top) = self.span(i);
        (i, b - bottom, top - b)
    }

    pub fn softness(&self, i: usize) -> f32 {
        1.0 - self.layers.get(i).map_or(1.0, |l| l.hardness)
    }

    /// Where bed `i` starts and ends; past the last, beds a metre thick go on.
    pub fn span(&self, i: usize) -> (f32, f32) {
        let last = self.layers.len() - 1;
        let bottom = |i: usize| self.layers.get(i).map_or_else(|| self.layers[last].bottom + (i - last) as f32, |l| l.bottom);
        (bottom(i), bottom(i + 1))
    }

    /// A per-layer value, eased across each parting over `width` metres either side so the profile has no step.
    pub fn blended(&self, b: f32, width: impl Fn(f32) -> f32, value: impl Fn(usize) -> f32) -> f32 {
        let (i, below, above) = self.layer_at(b);
        let v = value(i);
        let w = width(below + above);
        if below < w && i > 0 {
            let edge = (v + value(i - 1)) * 0.5;
            edge + (v - edge) * smoothstep(0.0, w, below)
        } else if above < w {
            let edge = (v + value(i + 1)) * 0.5;
            edge + (v - edge) * smoothstep(0.0, w, above)
        } else {
            v
        }
    }

    pub fn smooth_softness(&self, b: f32, blend: f32) -> f32 {
        self.blended(b, |thickness| blend * thickness, |i| self.softness(i))
    }

    pub fn harden_above(&mut self, b: f32) {
        for l in self.layers.iter_mut().filter(|l| l.bottom > b) {
            l.hardness = 1.0;
        }
    }

    pub fn banded(&self, p: Vec3, layer: usize) -> Vec3 {
        self.layers[layer].color * self.mottle(p) * (1.0 - 0.05 * (self.coord(p) * 35.0).sin().abs())
    }

    /// The beds' colours mixed: rock with no beds to show.
    pub fn plain(&self, p: Vec3) -> Vec3 {
        self.layers.iter().map(|l| l.color).sum::<Vec3>() / self.layers.len() as f32 * self.mottle(p)
    }

    fn mottle(&self, p: Vec3) -> f32 {
        0.9 + 0.2 * perlin(p * 0.7, self.nseed ^ 17)
    }
}

pub const GROUND: Vec3 = Vec3::new(0.55, 0.47, 0.37);

const TETRAHEDRON: [Vec3; 4] = [Vec3::new(1.0, -1.0, -1.0), Vec3::new(-1.0, -1.0, 1.0), Vec3::new(-1.0, 1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)];

/// Four times the step times the gradient, from four samples.
pub fn gradient(f: impl Fn(Vec3) -> f32, p: Vec3, h: f32) -> Vec3 {
    TETRAHEDRON.iter().fold(Vec3::ZERO, |acc, &o| acc + o * f(p + o * h))
}

pub fn warp(p: Vec3, freq: f32, seed: u32) -> Vec3 {
    let q = p * freq;
    Vec3::new(fbm(q, 2, seed ^ 11), fbm(q, 2, seed ^ 23), fbm(q, 2, seed ^ 37))
}

pub fn ground_tint(c: Vec3, p: Vec3) -> Vec3 {
    c.lerp(GROUND, smoothstep(0.25, -0.05, p.y))
}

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

#[cfg(test)]
mod tests {
    #[test]
    fn neighbouring_seeds_of_a_kind_never_share_a_form_or_palette() {
        let n = crate::Kind::ALL.len() as u64;
        for len in [3, 5] {
            let items: Vec<usize> = (0..len).collect();
            for first in 0..n {
                let mut picks: Vec<usize> = (0..len as u64).map(|j| super::by_seed(first + n * j, &items)).collect();
                picks.sort_unstable();
                assert_eq!(picks, items, "{len} choices for seeds {first} + {n}k");
            }
        }
    }
}
