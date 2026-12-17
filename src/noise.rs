use glam::{Vec2, Vec3};
#[cfg(target_arch = "spirv")]
#[allow(unused_imports)]
use spirv_std::num_traits::Float;

#[inline]
pub fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = seed ^ (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ (z as u32).wrapping_mul(0xcb1a_b31f);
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

// Branch-free: a branch per corner mispredicts nearly every time.
#[inline]
fn grad(h: u32, x: f32, y: f32, z: f32) -> f32 {
    let m = h % 12;
    let u = if m < 8 { x } else { y };
    let v = if m < 4 { y } else { z };
    f32::from_bits(u.to_bits() ^ ((m & 1) << 31)) + f32::from_bits(v.to_bits() ^ ((m & 2) << 30))
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

pub fn perlin(p: Vec3, seed: u32) -> f32 {
    let f = p.floor();
    let (ix, iy, iz) = (f.x as i32, f.y as i32, f.z as i32);
    let d = p - f;
    let (u, v, w) = (fade(d.x), fade(d.y), fade(d.z));
    let c = |i: usize, j: usize, k: usize| {
        let (i, j, k) = (i as i32, j as i32, k as i32);
        grad(hash(ix + i, iy + j, iz + k, seed), d.x - i as f32, d.y - j as f32, d.z - k as f32)
    };
    trilinear(c, Vec3::new(u, v, w))
}

/// The value at `f` within a cell from its corners' values `c(dx, dy, dz)`.
pub fn trilinear(c: impl Fn(usize, usize, usize) -> f32, f: Vec3) -> f32 {
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    l(
        l(l(c(0, 0, 0), c(1, 0, 0), f.x), l(c(0, 1, 0), c(1, 1, 0), f.x), f.y),
        l(l(c(0, 0, 1), c(1, 0, 1), f.x), l(c(0, 1, 1), c(1, 1, 1), f.x), f.y),
        f.z,
    )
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

pub struct Cell {
    pub id: [i32; 2],
    pub site: Vec2,
    pub edge: f32,
    /// Distance to the second nearest bisector, which bounds the cell's side next to `edge` near a corner.
    pub edge2: f32,
    pub neighbour: [i32; 2],
    pub neighbour_site: Vec2,
}

const ROW: f32 = 0.866;

fn site(i: i32, j: i32, jitter: f32, seed: u32) -> Vec2 {
    let h = hash(i, j, 0, seed);
    let jx = (unit(h) - 0.5) * 2.0 * jitter;
    let jy = (unit(h.wrapping_mul(0x9e37_79b9)) - 0.5) * 2.0 * jitter;
    Vec2::new(i as f32 + 0.5 * j.rem_euclid(2) as f32 + jx, (j as f32 + jy) * ROW)
}

pub fn voronoi(p: Vec2, jitter: f32, seed: u32) -> Cell {
    let (i0, j0) = (p.x.floor() as i32, (p.y / ROW).floor() as i32);
    let mut best = ([0, 0], Vec2::ZERO, f32::MAX);
    for j in j0 - 2..=j0 + 2 {
        for i in i0 - 2..=i0 + 2 {
            let s = site(i, j, jitter, seed);
            let d = s.distance_squared(p);
            if d < best.2 {
                best = ([i, j], s, d);
            }
        }
    }
    let (id, a, _) = best;
    let (mut edge, mut edge2) = (f32::MAX, f32::MAX);
    let mut neighbour = (id, a);
    for j in id[1] - 2..=id[1] + 2 {
        for i in id[0] - 2..=id[0] + 2 {
            if i == id[0] && j == id[1] {
                continue;
            }
            let b = site(i, j, jitter, seed);
            let e = ((a + b) * 0.5 - p).dot((b - a).normalize());
            if e < edge {
                edge2 = edge;
                edge = e;
                neighbour = ([i, j], b);
            } else if e < edge2 {
                edge2 = e;
            }
        }
    }
    Cell { id, site: a, edge, edge2, neighbour: neighbour.0, neighbour_site: neighbour.1 }
}

pub struct Cell3 {
    pub id: [i32; 3],
    pub edge: f32,
}

fn site3(c: [i32; 3], seed: u32) -> Vec3 {
    let h = hash(c[0], c[1], c[2], seed);
    Vec3::new(c[0] as f32 + unit(h), c[1] as f32 + unit(h.wrapping_mul(0x9e37_79b9)), c[2] as f32 + unit(h.wrapping_mul(0x85eb_ca6b)))
}

// The cell `k` of the `2r + 1` cells to a side around `c`.
fn around(c: [i32; 3], r: i32, k: i32) -> [i32; 3] {
    let w = 2 * r + 1;
    [c[0] + k % w - r, c[1] + k / w % w - r, c[2] + k / (w * w) - r]
}

/// The Voronoi cell of unit spacing that `p` falls in, and how far `p` lies inside it from its nearest wall.
pub fn voronoi3(p: Vec3, seed: u32) -> Cell3 {
    let f = p.floor();
    let here = [f.x as i32, f.y as i32, f.z as i32];
    let (mut id, mut nearest) = (here, f32::INFINITY);
    for k in 0..125 {
        let c = around(here, 2, k);
        let d = site3(c, seed).distance_squared(p);
        if d < nearest {
            (id, nearest) = (c, d);
        }
    }
    let a = site3(id, seed);
    let mut edge = f32::MAX;
    for k in 0..125 {
        let c = around(id, 2, k);
        if c[0] != id[0] || c[1] != id[1] || c[2] != id[2] {
            let b = site3(c, seed);
            edge = edge.min(((a + b) * 0.5 - p).dot((b - a).normalize()));
        }
    }
    Cell3 { id, edge }
}

pub fn worley(p: Vec3, seed: u32) -> f32 {
    let f = p.floor();
    let mut d = f32::MAX;
    for k in 0..27 {
        d = d.min(site3(around([f.x as i32, f.y as i32, f.z as i32], 1, k), seed).distance_squared(p));
    }
    d.sqrt()
}
