use glam::{Mat3, Vec3};
use rayon::prelude::*;

pub mod noise {
    use glam::Vec3;

    #[inline]
    pub fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
        let mut h = seed
            ^ (x as u32).wrapping_mul(0x8da6_b343)
            ^ (y as u32).wrapping_mul(0xd816_3841)
            ^ (z as u32).wrapping_mul(0xcb1a_b31f);
        h ^= h >> 16;
        h = h.wrapping_mul(0x7feb_352d);
        h ^= h >> 15;
        h = h.wrapping_mul(0x846c_a68b);
        h ^= h >> 16;
        h
    }

    #[inline]
    pub fn unit(h: u32) -> f32 {
        (h >> 8) as f32 / (1u32 << 24) as f32
    }

    #[inline]
    fn grad(h: u32, x: f32, y: f32, z: f32) -> f32 {
        match h % 12 {
            0 => x + y,
            1 => -x + y,
            2 => x - y,
            3 => -x - y,
            4 => x + z,
            5 => -x + z,
            6 => x - z,
            7 => -x - z,
            8 => y + z,
            9 => -y + z,
            10 => y - z,
            _ => -y - z,
        }
    }

    #[inline]
    fn fade(t: f32) -> f32 {
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
    }

    /// Gradient noise, roughly in [-1, 1].
    pub fn perlin(p: Vec3, seed: u32) -> f32 {
        let f = p.floor();
        let (ix, iy, iz) = (f.x as i32, f.y as i32, f.z as i32);
        let d = p - f;
        let (u, v, w) = (fade(d.x), fade(d.y), fade(d.z));
        let c = |i: i32, j: i32, k: i32| {
            grad(
                hash(ix + i, iy + j, iz + k, seed),
                d.x - i as f32,
                d.y - j as f32,
                d.z - k as f32,
            )
        };
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let x00 = lerp(c(0, 0, 0), c(1, 0, 0), u);
        let x10 = lerp(c(0, 1, 0), c(1, 1, 0), u);
        let x01 = lerp(c(0, 0, 1), c(1, 0, 1), u);
        let x11 = lerp(c(0, 1, 1), c(1, 1, 1), u);
        lerp(lerp(x00, x10, v), lerp(x01, x11, v), w)
    }

    pub fn fbm(p: Vec3, octaves: u32, seed: u32) -> f32 {
        let (mut sum, mut amp, mut q) = (0.0, 0.5, p);
        for o in 0..octaves {
            sum += amp * perlin(q, seed.wrapping_add(o * 7919));
            amp *= 0.5;
            q *= 2.03;
        }
        sum
    }

    pub fn ridged(p: Vec3, octaves: u32, seed: u32) -> f32 {
        let (mut sum, mut amp, mut q) = (0.0, 0.5, p);
        for o in 0..octaves {
            let n = 1.0 - perlin(q, seed.wrapping_add(o * 104_729)).abs();
            sum += amp * n * n;
            amp *= 0.5;
            q *= 2.1;
        }
        sum
    }
}

use noise::{fbm, hash, perlin, ridged, unit};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    fn below(&mut self, n: u32) -> u32 {
        (self.next() % n as u64) as u32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Butte,
    Cuesta,
    Tor,
}

/// How far the build-up goes; each stage adds one geological process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Mass = 1,
    Strata = 2,
    Joints = 3,
    Weathering = 4,
}

type PlaneCache = std::collections::HashMap<[i32; 3], (Vec3, f32, Vec3)>;

struct Blob {
    center: Vec3,
    half: Vec3,
    rot: Mat3,
    radius: f32,
}

struct Layer {
    bottom: f32,
    hardness: f32,
    color: Vec3,
}

struct JointSet {
    normal: Vec3,
    spacing: f32,
}

struct Debris {
    center: Vec3,
    half: Vec3,
    rot: Mat3,
    color: Vec3,
}

pub struct Formation {
    pub seed: u64,
    pub kind: Kind,
    nseed: u32,
    blobs: Vec<Blob>,
    blob_k: f32,
    dip_cut: Option<(Vec3, f32)>,
    warp_amp: f32,
    warp_freq: f32,
    bed_normal: Vec3,
    fold_dir: Vec3,
    fold_amp: f32,
    fold_freq: f32,
    layers: Vec<Layer>,
    recess: f32,
    notch: f32,
    joints: Vec<JointSet>,
    facet_depth: f32,
    facet_round: f32,
    crack_gap: f32,
    crack_depth: f32,
    crack_persistence: f32,
    flute_amp: f32,
    grain_amp: f32,
    apron_k: f32,
    debris: Vec<Debris>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
}

fn rot_y(a: f32) -> Mat3 {
    Mat3::from_rotation_y(a)
}

fn rounded_box(p: Vec3, half: Vec3, r: f32) -> f32 {
    let q = p.abs() - (half - Vec3::splat(r));
    q.max(Vec3::ZERO).length() + q.x.max(q.y.max(q.z)).min(0.0) - r
}

#[inline]
fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

#[inline]
fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

const PALETTES: [[[f32; 3]; 3]; 4] = [
    [[0.58, 0.27, 0.14], [0.70, 0.42, 0.24], [0.48, 0.22, 0.12]],
    [[0.66, 0.52, 0.34], [0.78, 0.68, 0.50], [0.55, 0.42, 0.28]],
    [[0.52, 0.51, 0.48], [0.64, 0.62, 0.58], [0.42, 0.41, 0.40]],
    [[0.74, 0.62, 0.46], [0.62, 0.36, 0.22], [0.82, 0.76, 0.64]],
];

/// What a surface point is made of, for colouring.
pub struct Sample {
    pub d: f32,
    pub layer: usize,
    pub crack: f32,
    pub debris: Option<usize>,
}

impl Formation {
    pub fn new(seed: u64) -> Self {
        let mut r = Rng(seed.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ 0x5eed);
        let kind = match seed % 3 {
            0 => Kind::Butte,
            1 => Kind::Cuesta,
            _ => Kind::Tor,
        };
        let nseed = r.next() as u32;
        let mut blobs = Vec::new();
        let mut dip_cut = None;
        let tilt;
        let blob_k;
        let (thick_lo, thick_hi, recess, facet_depth, facet_round, spacing_lo, spacing_hi);
        match kind {
            Kind::Butte => {
                let n = 1 + r.below(3);
                for i in 0..n {
                    let h = if i == 0 {
                        r.range(3.0, 4.2)
                    } else {
                        r.range(1.8, 3.2)
                    };
                    let half = Vec3::new(r.range(1.8, 3.2), h, r.range(1.6, 2.8));
                    let c = if i == 0 {
                        Vec3::new(0.0, h - 0.6, 0.0)
                    } else {
                        Vec3::new(r.range(-2.5, 2.5), h - 0.6, r.range(-2.0, 2.0))
                    };
                    blobs.push(Blob {
                        center: c,
                        half,
                        rot: rot_y(r.range(0.0, std::f32::consts::PI)),
                        radius: 0.5,
                    });
                }
                tilt = r.range(0.0, 0.1);
                blob_k = 0.9;
                (thick_lo, thick_hi, recess) = (0.3, 1.3, 0.4);
                (facet_depth, facet_round) = (0.25, 0.25);
                (spacing_lo, spacing_hi) = (1.4, 3.0);
            }
            Kind::Cuesta => {
                let half = Vec3::new(r.range(4.5, 5.5), r.range(2.6, 3.4), r.range(2.0, 2.8));
                blobs.push(Blob {
                    center: Vec3::new(0.0, half.y - 0.8, 0.0),
                    half,
                    rot: rot_y(r.range(-0.3, 0.3)),
                    radius: 0.8,
                });
                tilt = r.range(0.35, 0.6);
                blob_k = 0.6;
                (thick_lo, thick_hi, recess) = (0.25, 1.0, 0.35);
                (facet_depth, facet_round) = (0.3, 0.12);
                (spacing_lo, spacing_hi) = (1.4, 2.8);
            }
            Kind::Tor => {
                let n = 3 + r.below(4);
                let mut y = 0.0f32;
                let mut x = r.range(-1.0, 1.0);
                for _ in 0..n {
                    let hh = r.range(0.7, 1.4);
                    let half = Vec3::new(r.range(1.0, 2.2), hh, r.range(1.0, 2.0));
                    blobs.push(Blob {
                        center: Vec3::new(x, y + hh - 0.25, r.range(-0.6, 0.6)),
                        half,
                        rot: rot_y(r.range(0.0, std::f32::consts::PI)),
                        radius: 0.6,
                    });
                    y += 2.0 * hh - 0.9;
                    x += r.range(-0.8, 0.8);
                    if r.f() < 0.35 {
                        let hh2 = r.range(0.8, 1.6);
                        blobs.push(Blob {
                            center: Vec3::new(
                                x + r.range(2.0, 3.2) * if r.f() < 0.5 { -1.0 } else { 1.0 },
                                hh2 - 0.3,
                                r.range(-1.5, 1.5),
                            ),
                            half: Vec3::new(r.range(0.9, 1.6), hh2, r.range(0.9, 1.5)),
                            rot: rot_y(r.range(0.0, std::f32::consts::PI)),
                            radius: 0.6,
                        });
                    }
                }
                tilt = r.range(0.0, 0.15);
                blob_k = 0.25;
                (thick_lo, thick_hi, recess) = (0.6, 1.6, 0.25);
                (facet_depth, facet_round) = (0.2, 0.45);
                (spacing_lo, spacing_hi) = (1.2, 2.4);
            }
        }
        let tilt_az = r.range(0.0, std::f32::consts::TAU);
        let bed_normal = Vec3::new(
            tilt.sin() * tilt_az.cos(),
            tilt.cos(),
            tilt.sin() * tilt_az.sin(),
        )
        .normalize();
        if kind == Kind::Cuesta {
            let top = blobs[0].center.y + blobs[0].half.y * 0.6;
            dip_cut = Some((bed_normal, top));
        }
        let fold_az = r.range(0.0, std::f32::consts::TAU);
        let fold_dir = Vec3::new(fold_az.cos(), 0.0, fold_az.sin());

        let palette = PALETTES[r.below(PALETTES.len() as u32) as usize];
        let mut layers = Vec::new();
        let mut b = -12.0f32;
        let mut hard_run = r.f() < 0.5;
        while b < 14.0 {
            let thick = r.range(thick_lo, thick_hi);
            if r.f() < 0.55 {
                hard_run = !hard_run;
            }
            let hardness = if hard_run {
                r.range(0.65, 1.0)
            } else {
                r.range(0.0, 0.4)
            };
            let base = Vec3::from(palette[0]).lerp(Vec3::from(palette[r.below(3) as usize]), 0.55);
            let color = (base * r.range(0.88, 1.1) * (0.85 + 0.3 * hardness)).min(Vec3::ONE);
            layers.push(Layer {
                bottom: b,
                hardness,
                color,
            });
            b += thick;
        }
        if kind == Kind::Butte {
            let cap = blobs[0].center.y + blobs[0].half.y - r.range(0.6, 1.2);
            for l in layers.iter_mut().filter(|l| l.bottom > cap - 0.8) {
                l.hardness = 1.0;
            }
        }

        let a0 = r.range(0.0, std::f32::consts::PI);
        let a1 = a0 + std::f32::consts::FRAC_PI_2 + r.range(-0.3, 0.3);
        let joints = [a0, a1]
            .iter()
            .map(|a| {
                let n = Vec3::new(a.cos(), r.range(-0.1, 0.1), a.sin()).normalize();
                JointSet {
                    normal: n,
                    spacing: r.range(spacing_lo, spacing_hi),
                }
            })
            .collect();

        let mut f = Formation {
            seed,
            kind,
            nseed,
            blobs,
            blob_k,
            dip_cut,
            warp_amp: r.range(0.25, 0.5),
            warp_freq: r.range(0.18, 0.3),
            bed_normal,
            fold_dir,
            fold_amp: r.range(0.0, 0.5),
            fold_freq: r.range(0.2, 0.5),
            layers,
            recess,
            notch: 0.06,
            joints,
            facet_depth,
            facet_round,
            crack_gap: r.range(0.05, 0.09),
            crack_depth: 0.6,
            crack_persistence: r.range(0.45, 0.8),
            flute_amp: if kind == Kind::Butte { 0.22 } else { 0.1 },
            grain_amp: 0.05,
            apron_k: if kind == Kind::Tor { 0.6 } else { 1.4 },
            debris: Vec::new(),
            bounds_min: Vec3::ZERO,
            bounds_max: Vec3::ZERO,
        };
        f.place_debris(&mut r);
        f.compute_bounds();
        f
    }

    fn compute_bounds(&mut self) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for b in &self.blobs {
            let ext = b.half.length();
            lo = lo.min(b.center - Vec3::splat(ext));
            hi = hi.max(b.center + Vec3::splat(ext));
        }
        for d in &self.debris {
            lo = lo.min(d.center - Vec3::splat(1.0));
            hi = hi.max(d.center + Vec3::splat(1.0));
        }
        let pad = Vec3::splat(self.apron_k * 1.6 + 0.5);
        lo -= pad;
        hi += Vec3::splat(0.6);
        lo.y = -0.6;
        hi.x += pad.x;
        hi.z += pad.z;
        self.bounds_min = lo;
        self.bounds_max = hi;
    }

    fn place_debris(&mut self, r: &mut Rng) {
        let n = match self.kind {
            Kind::Tor => 10 + r.below(10),
            _ => 25 + r.below(25),
        };
        for _ in 0..n {
            let a = r.range(0.0, std::f32::consts::TAU);
            let dir = Vec3::new(a.cos(), 0.0, a.sin());
            let mut t = 0.0;
            while t < 12.0 && self.mass(dir * t + Vec3::Y * 0.4) < 0.0 {
                t += 0.1;
            }
            let s = r.range(0.12, 0.55);
            let half = Vec3::new(
                s * r.range(0.7, 1.3),
                s * r.range(0.4, 0.9),
                s * r.range(0.7, 1.3),
            );
            let out = t + r.range(-0.2, 1.8) + self.apron_k * 0.5;
            let rot = Mat3::from_euler(
                glam::EulerRot::XYZ,
                r.range(-0.4, 0.4),
                r.range(0.0, std::f32::consts::PI),
                r.range(-0.4, 0.4),
            );
            let layer = r.below(self.layers.len() as u32) as usize;
            self.debris.push(Debris {
                center: dir * out + Vec3::Y * (half.y * 0.4),
                half,
                rot,
                color: self.layers[layer].color,
            });
        }
    }

    /// The bulk outline before any geology: blended blocks, gently warped.
    fn mass(&self, p: Vec3) -> f32 {
        let s = self.nseed;
        let q = p * self.warp_freq;
        let w = Vec3::new(fbm(q, 2, s ^ 11), fbm(q, 2, s ^ 23), fbm(q, 2, s ^ 37));
        let pw = p + w * self.warp_amp * 2.0;
        let mut d = f32::MAX;
        for b in &self.blobs {
            let local = b.rot.transpose() * (pw - b.center);
            d = smin(d, rounded_box(local, b.half, b.radius), self.blob_k);
        }
        if let Some((n, off)) = self.dip_cut {
            d = smax(d, pw.dot(n) - off, 0.3);
        }
        d
    }

    fn bed_coord(&self, p: Vec3) -> f32 {
        p.dot(self.bed_normal)
            + self.fold_amp * (p.dot(self.fold_dir) * self.fold_freq).sin()
            + 0.12 * perlin(p * 0.35, self.nseed ^ 51)
    }

    /// Layer index, distance down to its base and up to its top.
    fn layer_at(&self, b: f32) -> (usize, f32, f32) {
        let i = self
            .layers
            .partition_point(|l| l.bottom <= b)
            .saturating_sub(1);
        let bottom = self.layers[i].bottom;
        let top = self.layers.get(i + 1).map_or(bottom + 1.0, |l| l.bottom);
        (i, b - bottom, top - b)
    }

    fn layer_recess(&self, i: usize) -> f32 {
        self.recess * (1.0 - self.layers[i].hardness).powf(1.5)
    }

    /// Mass with differential erosion of the strata: soft beds pulled back, partings notched.
    fn stratified(&self, p: Vec3, stage: Stage) -> f32 {
        let m = self.mass(p);
        if stage < Stage::Strata {
            return m;
        }
        let (i, below, above) = self.layer_at(self.bed_coord(p));
        let ri = self.layer_recess(i);
        let w = 0.12;
        let mut r = ri;
        if below < w && i > 0 {
            r = (ri + self.layer_recess(i - 1)) * 0.5
                + (ri - (ri + self.layer_recess(i - 1)) * 0.5) * smoothstep(0.0, w, below);
        } else if above < w && i + 1 < self.layers.len() {
            let avg = (ri + self.layer_recess(i + 1)) * 0.5;
            r = avg + (ri - avg) * smoothstep(0.0, w, above);
        }
        r += self.notch * (1.0 - smoothstep(0.0, 0.05, below.min(above)));
        m + r
    }

    fn stagger(&self, layer: usize, set: usize) -> f32 {
        unit(hash(layer as i32, set as i32, 7, self.nseed))
    }

    /// The flat face a joint block weathers to: a tangent plane of the eroded surface near the block centre,
    /// tilted per block. Depends only on the block, so it is computed once per block per thread.
    fn block_plane(&self, ids: [i32; 3], stage: Stage) -> (Vec3, f32, Vec3) {
        thread_local! {
            static CACHE: std::cell::RefCell<(u64, u32, PlaneCache)> =
                std::cell::RefCell::new((u64::MAX, 0, std::collections::HashMap::new()));
        }
        CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            let key = (self as *const Self as u64) ^ (self.seed << 20);
            if cache.0 != key || cache.1 != stage as u32 {
                *cache = (key, stage as u32, std::collections::HashMap::new());
            }
            if let Some(v) = cache.2.get(&ids) {
                return *v;
            }
            let li = ids[0] as usize;
            let bottom = self.layers[li].bottom;
            let top = self.layers.get(li + 1).map_or(bottom + 1.0, |l| l.bottom);
            let rows = [
                self.bed_normal,
                self.joints[0].normal,
                self.joints[1].normal,
            ];
            let rhs = [
                (bottom + top) * 0.5,
                (ids[1] as f32 + 0.5 - self.stagger(li, 0)) * self.joints[0].spacing,
                (ids[2] as f32 + 0.5 - self.stagger(li, 1)) * self.joints[1].spacing,
            ];
            let m = Mat3::from_cols(rows[0], rows[1], rows[2]).transpose();
            let c = m.inverse() * Vec3::from(rhs);
            let t = [
                Vec3::new(1.0, -1.0, -1.0),
                Vec3::new(-1.0, -1.0, 1.0),
                Vec3::new(-1.0, 1.0, -1.0),
                Vec3::new(1.0, 1.0, 1.0),
            ];
            let probe = t.map(|o| self.stratified(c + o * 0.15, stage));
            let dc = probe.iter().sum::<f32>() * 0.25;
            let mut g = t[0] * probe[0] + t[1] * probe[1] + t[2] * probe[2] + t[3] * probe[3];
            if g.length_squared() < 1e-8 {
                g = Vec3::Y;
            }
            let jitter = Vec3::new(
                unit(hash(ids[0], ids[1], ids[2], 1)) - 0.5,
                unit(hash(ids[0], ids[1], ids[2], 2)) - 0.5,
                unit(hash(ids[0], ids[1], ids[2], 3)) - 0.5,
            );
            let v = (c, dc, (g.normalize() + jitter * 0.5).normalize());
            cache.2.insert(ids, v);
            v
        })
    }

    pub fn eval(&self, p: Vec3, stage: Stage) -> f32 {
        self.sample(p, stage).d
    }

    pub fn sample(&self, p: Vec3, stage: Stage) -> Sample {
        let mut d = self.stratified(p, stage);
        let mut layer = 0;
        let mut crack = 1.0;
        if stage >= Stage::Joints {
            let b = self.bed_coord(p);
            let (li, below, above) = self.layer_at(b);
            layer = li;
            let hard = |i: usize| self.layers.get(i).map_or(1.0, |l| l.hardness);
            let parting = |a: usize, b: usize| (hard(a) - hard(b)).abs() > 0.35;
            let mut dj = 10.0f32;
            if li > 0 && parting(li, li - 1) {
                dj = below;
            }
            if parting(li, li + 1) {
                dj = dj.min(above);
            }
            let mut ids = [li as i32, 0, 0];
            for (j, set) in self.joints.iter().enumerate() {
                let s = p.dot(set.normal) / set.spacing
                    + 0.35 * perlin(p * 0.22 + Vec3::splat(j as f32 * 9.1), self.nseed ^ 77)
                    + self.stagger(li, j);
                let k = s.floor();
                let fr = s - k;
                let plane_id = if fr < 0.5 { k as i32 } else { k as i32 + 1 };
                if unit(hash(li as i32, plane_id, j as i32, self.nseed ^ 0x0be4))
                    < self.crack_persistence
                {
                    dj = dj.min(fr.min(1.0 - fr) * set.spacing);
                }
                ids[j + 1] = k as i32;
            }
            let h = hash(ids[0], ids[1], ids[2], self.nseed ^ 0xb10c);
            let (c, dc, g) = self.block_plane(ids, stage);
            let inset = self.facet_depth * (0.2 + 0.8 * unit(h));
            let plane = (dc + (p - c).dot(g) + inset).min(d + self.facet_depth * 1.5);
            d = smax(d, plane, self.facet_round);
            let gap = self.crack_gap
                * (0.5 + unit(h >> 3))
                * (1.0 + d / self.crack_depth).clamp(0.2, 1.0);
            d = smax(d, (gap - dj).min(d + self.crack_depth), 0.02);
            crack = (dj / (self.crack_gap * 3.0)).min(1.0);
        }
        if stage >= Stage::Weathering {
            let soft = 1.0 - self.layers[layer].hardness;
            let flute = ridged(
                Vec3::new(p.x * 1.1, p.y * 0.12, p.z * 1.1),
                3,
                self.nseed ^ 99,
            );
            d += self.flute_amp * flute * smoothstep(0.3, 1.5, p.y);
            d += self.grain_amp * (0.6 + 0.8 * soft) * fbm(p * 3.0, 4, self.nseed ^ 5);
            let pits = perlin(p * 1.7, self.nseed ^ 1234);
            d += 0.12 * soft * smoothstep(0.35, 0.7, pits);
            d = smin(
                d,
                p.y + self.apron_k * 0.25 + 0.06 + 0.04 * fbm(p * Vec3::new(0.6, 0.0, 0.6), 2, 3),
                self.apron_k,
            )
            .max(d - self.apron_k * 2.0);
        }
        let mut deb = None;
        if stage >= Stage::Weathering {
            for (i, db) in self.debris.iter().enumerate() {
                let rel = p - db.center;
                if rel.length_squared() > (db.half.max_element() * 2.0 + 0.2).powi(2) {
                    continue;
                }
                let local = db.rot.transpose() * rel;
                let dd = rounded_box(local, db.half, db.half.min_element() * 0.45)
                    + 0.04 * perlin(p * 5.0, i as u32);
                if dd < d {
                    deb = Some(i);
                }
                d = smin(d, dd, 0.03);
            }
        }
        d = d.max(-(p.y + 0.5));
        Sample {
            d,
            layer,
            crack,
            debris: deb,
        }
    }

    pub fn color(&self, p: Vec3, n: Vec3, s: &Sample) -> Vec3 {
        if let Some(i) = s.debris {
            return self.debris[i].color * (0.85 + 0.15 * perlin(p * 2.0, 9));
        }
        let b = self.bed_coord(p);
        let mut c = self.layers[s.layer].color;
        c *= 0.9 + 0.2 * perlin(p * 0.7, self.nseed ^ 17);
        c *= 1.0 - 0.05 * (b * 35.0).sin().abs();
        let streak = perlin(Vec3::new(p.x * 2.5, p.y * 0.25, p.z * 2.5), self.nseed ^ 31);
        c *= 1.0 - 0.22 * smoothstep(0.15, 0.6, streak) * smoothstep(0.2, 2.0, p.y);
        c *= 0.65 + 0.35 * s.crack;
        let dust = smoothstep(0.55, 0.95, n.y) * (0.5 + 0.5 * perlin(p * 1.3, 3));
        c = c.lerp(self.layers[0].color * 0.5 + Vec3::splat(0.35), dust * 0.55);
        if p.y < 0.25 {
            c = c.lerp(Vec3::new(0.55, 0.47, 0.37), smoothstep(0.25, -0.05, p.y));
        }
        c
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Timings {
    pub field_ms: f64,
    pub mesh_ms: f64,
    pub shade_ms: f64,
    pub samples: usize,
    pub specks_dropped: usize,
}

const BLOCK: usize = 4;

/// Samples the field near the surface only, meshes it by surface nets, and shades the vertices.
pub fn generate(f: &Formation, voxel: f32, stage: Stage) -> (Mesh, Timings) {
    let mut t = Timings::default();
    let t0 = std::time::Instant::now();
    let size = f.bounds_max - f.bounds_min;
    let cells = (size / voxel).ceil().as_uvec3();
    let nb = [
        (cells.x as usize).div_ceil(BLOCK),
        (cells.y as usize).div_ceil(BLOCK),
        (cells.z as usize).div_ceil(BLOCK),
    ];
    let n = [nb[0] * BLOCK + 1, nb[1] * BLOCK + 1, nb[2] * BLOCK + 1];
    let node = |x: usize, y: usize, z: usize| {
        f.bounds_min + Vec3::new(x as f32, y as f32, z as f32) * voxel
    };
    let idx = |x: usize, y: usize, z: usize| (z * n[1] + y) * n[0] + x;

    let cn = [nb[0] + 1, nb[1] + 1, nb[2] + 1];
    let coarse: Vec<f32> = (0..cn[0] * cn[1] * cn[2])
        .into_par_iter()
        .map(|i| {
            let (x, y, z) = (i % cn[0], (i / cn[0]) % cn[1], i / (cn[0] * cn[1]));
            f.eval(node(x * BLOCK, y * BLOCK, z * BLOCK), stage)
        })
        .collect();
    let cidx = |x: usize, y: usize, z: usize| (z * cn[1] + y) * cn[0] + x;
    let reach = 0.5 * BLOCK as f32 * voxel * 3f32.sqrt() * 1.6 + 0.08;
    let near: Vec<[usize; 3]> = (0..nb[0] * nb[1] * nb[2])
        .filter_map(|i| {
            let (x, y, z) = (i % nb[0], (i / nb[0]) % nb[1], i / (nb[0] * nb[1]));
            let mut lo = f32::MAX;
            for c in 0..8 {
                lo = lo.min(coarse[cidx(x + (c & 1), y + ((c >> 1) & 1), z + (c >> 2))].abs());
            }
            (lo < reach).then_some([x, y, z])
        })
        .collect();

    let mut field: Vec<f32> = (0..n[0] * n[1] * n[2])
        .into_par_iter()
        .map(|i| {
            let (x, y, z) = (i % n[0], (i / n[0]) % n[1], i / (n[0] * n[1]));
            let (bx, by, bz) = (
                (x / BLOCK).min(nb[0] - 1),
                (y / BLOCK).min(nb[1] - 1),
                (z / BLOCK).min(nb[2] - 1),
            );
            let (fx, fy, fz) = (
                (x - bx * BLOCK) as f32 / BLOCK as f32,
                (y - by * BLOCK) as f32 / BLOCK as f32,
                (z - bz * BLOCK) as f32 / BLOCK as f32,
            );
            let c = |dx, dy, dz| coarse[cidx(bx + dx, by + dy, bz + dz)];
            let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
            l(
                l(
                    l(c(0, 0, 0), c(1, 0, 0), fx),
                    l(c(0, 1, 0), c(1, 1, 0), fx),
                    fy,
                ),
                l(
                    l(c(0, 0, 1), c(1, 0, 1), fx),
                    l(c(0, 1, 1), c(1, 1, 1), fx),
                    fy,
                ),
                fz,
            )
        })
        .collect();
    let exact: Vec<Vec<f32>> = near
        .par_iter()
        .map(|&[bx, by, bz]| {
            let mut out = Vec::with_capacity((BLOCK + 1).pow(3));
            for z in 0..=BLOCK {
                for y in 0..=BLOCK {
                    for x in 0..=BLOCK {
                        out.push(
                            f.eval(node(bx * BLOCK + x, by * BLOCK + y, bz * BLOCK + z), stage),
                        );
                    }
                }
            }
            out
        })
        .collect();
    for (blk, vals) in near.iter().zip(&exact) {
        let mut k = 0;
        for z in 0..=BLOCK {
            for y in 0..=BLOCK {
                for x in 0..=BLOCK {
                    field[idx(blk[0] * BLOCK + x, blk[1] * BLOCK + y, blk[2] * BLOCK + z)] =
                        vals[k];
                    k += 1;
                }
            }
        }
    }
    t.samples = coarse.len() + near.len() * (BLOCK + 1).pow(3);
    t.field_ms = t0.elapsed().as_secs_f64() * 1e3;

    let t1 = std::time::Instant::now();
    let c = [n[0] - 1, n[1] - 1, n[2] - 1];
    let cell = |x: usize, y: usize, z: usize| (z * c[1] + y) * c[0] + x;
    let corner_off: [[usize; 3]; 8] = [
        [0, 0, 0],
        [1, 0, 0],
        [0, 1, 0],
        [1, 1, 0],
        [0, 0, 1],
        [1, 0, 1],
        [0, 1, 1],
        [1, 1, 1],
    ];
    let edges: [[usize; 2]; 12] = [
        [0, 1],
        [2, 3],
        [4, 5],
        [6, 7],
        [0, 2],
        [1, 3],
        [4, 6],
        [5, 7],
        [0, 4],
        [1, 5],
        [2, 6],
        [3, 7],
    ];
    let slabs: Vec<Vec<(usize, Vec3)>> = (0..c[2])
        .into_par_iter()
        .map(|z| {
            let mut out = Vec::new();
            for y in 0..c[1] {
                for x in 0..c[0] {
                    let v: [f32; 8] = corner_off.map(|o| field[idx(x + o[0], y + o[1], z + o[2])]);
                    let neg = v.iter().filter(|&&a| a < 0.0).count();
                    if neg == 0 || neg == 8 {
                        continue;
                    }
                    let mut sum = Vec3::ZERO;
                    let mut cnt = 0.0;
                    for e in edges {
                        let (a, b) = (v[e[0]], v[e[1]]);
                        if (a < 0.0) != (b < 0.0) {
                            let tt = a / (a - b);
                            let pa = Vec3::from(corner_off[e[0]].map(|q| q as f32));
                            let pb = Vec3::from(corner_off[e[1]].map(|q| q as f32));
                            sum += pa + (pb - pa) * tt;
                            cnt += 1.0;
                        }
                    }
                    let local = sum / cnt;
                    out.push((cell(x, y, z), node(x, y, z) + local * voxel));
                }
            }
            out
        })
        .collect();
    let mut cell_vert = vec![u32::MAX; c[0] * c[1] * c[2]];
    let mut positions = Vec::new();
    for slab in &slabs {
        for &(ci, p) in slab {
            cell_vert[ci] = positions.len() as u32;
            positions.push(p);
        }
    }
    let quads: Vec<Vec<u32>> = (0..n[2])
        .into_par_iter()
        .map(|z| {
            let mut out = Vec::new();
            for y in 0..n[1] {
                for x in 0..n[0] {
                    let a = field[idx(x, y, z)];
                    for axis in 0..3 {
                        let mut q = [x, y, z];
                        q[axis] += 1;
                        if q[axis] >= n[axis] {
                            continue;
                        }
                        let b = field[idx(q[0], q[1], q[2])];
                        if (a < 0.0) == (b < 0.0) {
                            continue;
                        }
                        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                        let base = [x, y, z];
                        if base[u] == 0 || base[v] == 0 || base[u] > c[u] || base[v] > c[v] {
                            continue;
                        }
                        let mut ring = [0u32; 4];
                        let mut ok = true;
                        for (k, (du, dv)) in [(1, 1), (0, 1), (0, 0), (1, 0)].iter().enumerate() {
                            let mut cc = base;
                            cc[u] -= du;
                            cc[v] -= dv;
                            if cc[u] >= c[u] || cc[v] >= c[v] || cc[axis] >= c[axis] {
                                ok = false;
                                break;
                            }
                            let vi = cell_vert[cell(cc[0], cc[1], cc[2])];
                            if vi == u32::MAX {
                                ok = false;
                                break;
                            }
                            ring[k] = vi;
                        }
                        if !ok {
                            continue;
                        }
                        if a >= 0.0 {
                            ring.reverse();
                        }
                        out.extend_from_slice(&[
                            ring[0], ring[1], ring[2], ring[0], ring[2], ring[3],
                        ]);
                    }
                }
            }
            out
        })
        .collect();
    let (indices, dropped) = drop_specks(quads.concat(), positions.len(), 40);
    t.specks_dropped = dropped;
    t.mesh_ms = t1.elapsed().as_secs_f64() * 1e3;

    let t2 = std::time::Instant::now();
    let h = voxel * 0.5;
    let vertices: Vec<Vertex> = positions
        .par_iter()
        .map(|&p| {
            let t = [
                Vec3::new(1.0, -1.0, -1.0),
                Vec3::new(-1.0, -1.0, 1.0),
                Vec3::new(-1.0, 1.0, -1.0),
                Vec3::new(1.0, 1.0, 1.0),
            ];
            let g = t
                .iter()
                .fold(Vec3::ZERO, |acc, &o| acc + o * f.eval(p + o * h, stage));
            let nrm = g.try_normalize().unwrap_or(Vec3::Y);
            let s = f.sample(p, stage);
            let mut occ = 0.0;
            let mut w = 1.0;
            for k in 1..=3 {
                let hk = 0.2 * k as f32;
                occ += w * (hk - f.eval(p + nrm * hk, stage)).max(0.0);
                w *= 0.6;
            }
            let ao = (1.0 - 1.4 * occ).clamp(0.15, 1.0);
            let col = if stage >= Stage::Weathering {
                f.color(p, nrm, &s)
            } else {
                Vec3::splat(0.6)
            };
            Vertex {
                pos: p.to_array(),
                normal: nrm.to_array(),
                color: [col.x, col.y, col.z, ao],
            }
        })
        .collect();
    t.shade_ms = t2.elapsed().as_secs_f64() * 1e3;
    (Mesh { vertices, indices }, t)
}

/// Removes connected pieces smaller than `min_tris`: domain warping pinches off specks of rock that float in the air.
fn drop_specks(indices: Vec<u32>, nverts: usize, min_tris: usize) -> (Vec<u32>, usize) {
    let mut parent: Vec<u32> = (0..nverts as u32).collect();
    fn find(p: &mut [u32], mut x: u32) -> u32 {
        while p[x as usize] != x {
            p[x as usize] = p[p[x as usize] as usize];
            x = p[x as usize];
        }
        x
    }
    for t in indices.chunks(3) {
        let a = find(&mut parent, t[0]);
        for &v in &t[1..] {
            let b = find(&mut parent, v);
            if a != b {
                parent[b as usize] = a;
            }
        }
    }
    let mut size = vec![0usize; nverts];
    for t in indices.chunks(3) {
        size[find(&mut parent, t[0]) as usize] += 1;
    }
    let mut dropped = 0;
    let mut kept = Vec::with_capacity(indices.len());
    for t in indices.chunks(3) {
        let root = find(&mut parent, t[0]) as usize;
        if size[root] >= min_tris {
            kept.extend_from_slice(t);
        } else if size[root] > 0 {
            dropped += 1;
            size[root] = 0;
        }
    }
    (kept, dropped)
}

pub fn write_obj(mesh: &Mesh, path: &std::path::Path) -> std::io::Result<()> {
    use std::io::Write;
    let mut w = std::io::BufWriter::new(std::fs::File::create(path)?);
    for v in &mesh.vertices {
        writeln!(
            w,
            "v {} {} {} {} {} {}",
            v.pos[0], v.pos[1], v.pos[2], v.color[0], v.color[1], v.color[2]
        )?;
    }
    for v in &mesh.vertices {
        writeln!(w, "vn {} {} {}", v.normal[0], v.normal[1], v.normal[2])?;
    }
    for t in mesh.indices.chunks(3) {
        writeln!(
            w,
            "f {0}//{0} {1}//{1} {2}//{2}",
            t[0] + 1,
            t[1] + 1,
            t[2] + 1
        )?;
    }
    Ok(())
}
