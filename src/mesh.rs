use crate::shape::TETRAHEDRON;
use crate::{Formation, Stage, Surface};
use glam::Vec3;
use rayon::prelude::*;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    pub detail: [f32; 4],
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
    pub floating_dropped: usize,
}

const BLOCK: usize = 4;

pub fn generate(f: &Formation, voxel: f32, stage: Stage) -> (Mesh, Timings) {
    let mut t = Timings::default();
    let t0 = std::time::Instant::now();
    let (lo, hi) = f.bounds();
    let size = hi - lo;
    let cells = (size / voxel).ceil().as_uvec3();
    let nb = [(cells.x as usize).div_ceil(BLOCK), (cells.y as usize).div_ceil(BLOCK), (cells.z as usize).div_ceil(BLOCK)];
    let n = [nb[0] * BLOCK + 1, nb[1] * BLOCK + 1, nb[2] * BLOCK + 1];
    let node = |x: usize, y: usize, z: usize| lo + Vec3::new(x as f32, y as f32, z as f32) * voxel;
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
            let (bx, by, bz) = ((x / BLOCK).min(nb[0] - 1), (y / BLOCK).min(nb[1] - 1), (z / BLOCK).min(nb[2] - 1));
            let (fx, fy, fz) =
                ((x - bx * BLOCK) as f32 / BLOCK as f32, (y - by * BLOCK) as f32 / BLOCK as f32, (z - bz * BLOCK) as f32 / BLOCK as f32);
            let c = |dx, dy, dz| coarse[cidx(bx + dx, by + dy, bz + dz)];
            let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
            l(
                l(l(c(0, 0, 0), c(1, 0, 0), fx), l(c(0, 1, 0), c(1, 1, 0), fx), fy),
                l(l(c(0, 0, 1), c(1, 0, 1), fx), l(c(0, 1, 1), c(1, 1, 1), fx), fy),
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
                        out.push(f.eval(node(bx * BLOCK + x, by * BLOCK + y, bz * BLOCK + z), stage));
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
                    field[idx(blk[0] * BLOCK + x, blk[1] * BLOCK + y, blk[2] * BLOCK + z)] = vals[k];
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
    let corner_off: [[usize; 3]; 8] = [[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0], [0, 0, 1], [1, 0, 1], [0, 1, 1], [1, 1, 1]];
    let edges: [[usize; 2]; 12] = [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]];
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
                        out.extend_from_slice(&[ring[0], ring[1], ring[2], ring[0], ring[2], ring[3]]);
                    }
                }
            }
            out
        })
        .collect();
    let (positions, indices, dropped) = drop_floating(positions, quads.concat(), 0.15 + voxel);
    t.floating_dropped = dropped;
    t.mesh_ms = t1.elapsed().as_secs_f64() * 1e3;

    let t2 = std::time::Instant::now();
    let h = voxel * 0.5;
    let scale = f.scale(stage);
    let vertices: Vec<Vertex> = positions
        .par_iter()
        .map(|&p| {
            let g = TETRAHEDRON.iter().fold(Vec3::ZERO, |acc, &o| acc + o * f.eval(p + o * h, stage));
            let nrm = g.try_normalize().unwrap_or(Vec3::Y);
            // Occlusion reads the field as distance. A scaled-down field is rescaled by its slope here, never below the
            // kind's own factor: in a sharp crease the probes straddle two faces and report a slope that is too small.
            let slope = (g.length() / (4.0 * h)).clamp(scale, 1.0);
            let mut occ = 0.0;
            let mut w = 1.0;
            for k in 1..=3 {
                let hk = 0.2 * k as f32;
                occ += w * (hk - f.eval(p + nrm * hk, stage) / slope).max(0.0);
                w *= 0.6;
            }
            let ao = (1.0 - 1.4 * occ).clamp(0.15, 1.0);
            let s = if stage >= Stage::Weathering {
                f.surface(p, nrm)
            } else {
                Surface { color: Vec3::splat(0.6), lamination: 0.0, grain: 0.0, cracks: 0.0 }
            };
            Vertex {
                pos: p.to_array(),
                normal: nrm.to_array(),
                color: [s.color.x, s.color.y, s.color.z, ao],
                detail: [f.bed(p), s.lamination, s.grain, s.cracks],
            }
        })
        .collect();
    t.shade_ms = t2.elapsed().as_secs_f64() * 1e3;
    (Mesh { vertices, indices }, t)
}

// Warping and thin necks pinch off pieces that touch nothing. Rock does not float, so whatever neither reaches the ground
// nor rests on rock that does is dropped. Resting means a vertex within `rest` of it: a block sitting on another across a crack.
fn drop_floating(positions: Vec<Vec3>, indices: Vec<u32>, rest: f32) -> (Vec<Vec3>, Vec<u32>, usize) {
    const GROUNDED: f32 = 0.3;
    let mut parent: Vec<u32> = (0..positions.len() as u32).collect();
    fn find(p: &mut [u32], mut x: u32) -> u32 {
        while p[x as usize] != x {
            p[x as usize] = p[p[x as usize] as usize];
            x = p[x as usize];
        }
        x
    }
    fn join(p: &mut [u32], a: u32, b: u32) {
        let (a, b) = (find(p, a), find(p, b));
        p[b as usize] = a;
    }
    fn lowest_of(parent: &mut [u32], positions: &[Vec3]) -> Vec<f32> {
        let mut lowest = vec![f32::MAX; positions.len()];
        for (i, p) in positions.iter().enumerate() {
            let root = find(parent, i as u32) as usize;
            lowest[root] = lowest[root].min(p.y);
        }
        lowest
    }
    for t in indices.chunks(3) {
        join(&mut parent, t[0], t[1]);
        join(&mut parent, t[0], t[2]);
    }
    let mut lowest = lowest_of(&mut parent, &positions);
    let hanging: Vec<u32> = (0..positions.len() as u32).filter(|&i| lowest[find(&mut parent, i) as usize] > GROUNDED).collect();
    if !hanging.is_empty() {
        let cell = |p: Vec3| (p / rest).floor().as_ivec3();
        let mut grid: std::collections::HashMap<glam::IVec3, Vec<u32>> = std::collections::HashMap::new();
        for (i, p) in positions.iter().enumerate() {
            grid.entry(cell(*p)).or_default().push(i as u32);
        }
        for &i in &hanging {
            let p = positions[i as usize];
            let at = cell(p);
            for offset in 0..27 {
                let near = at + glam::IVec3::new(offset % 3 - 1, offset / 3 % 3 - 1, offset / 9 - 1);
                for &j in grid.get(&near).map_or(&[][..], Vec::as_slice) {
                    if positions[j as usize].distance_squared(p) <= rest * rest {
                        join(&mut parent, j, i);
                    }
                }
            }
        }
        lowest = lowest_of(&mut parent, &positions);
    }
    let mut floating = std::collections::HashSet::new();
    for t in indices.chunks(3) {
        let root = find(&mut parent, t[0]);
        if lowest[root as usize] > GROUNDED {
            floating.insert(root);
        }
    }
    let mut renumbered = vec![u32::MAX; positions.len()];
    let mut kept = Vec::new();
    for (i, p) in positions.iter().enumerate() {
        if lowest[find(&mut parent, i as u32) as usize] <= GROUNDED {
            renumbered[i] = kept.len() as u32;
            kept.push(*p);
        }
    }
    let indices =
        indices.chunks(3).filter(|t| renumbered[t[0] as usize] != u32::MAX).flat_map(|t| t.iter().map(|&v| renumbered[v as usize])).collect();
    (kept, indices, floating.len())
}

pub fn write_obj(mesh: &Mesh, path: &std::path::Path) -> std::io::Result<()> {
    use std::io::Write;
    let mut w = std::io::BufWriter::new(std::fs::File::create(path)?);
    for v in &mesh.vertices {
        writeln!(w, "v {} {} {} {} {} {}", v.pos[0], v.pos[1], v.pos[2], v.color[0], v.color[1], v.color[2])?;
    }
    for v in &mesh.vertices {
        writeln!(w, "vn {} {} {}", v.normal[0], v.normal[1], v.normal[2])?;
    }
    for t in mesh.indices.chunks(3) {
        writeln!(w, "f {0}//{0} {1}//{1} {2}//{2}", t[0] + 1, t[1] + 1, t[2] + 1)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flake(y: f32) -> [Vec3; 3] {
        [Vec3::new(0.0, y, 0.0), Vec3::new(1.0, y, 0.0), Vec3::new(0.0, y, 1.0)]
    }

    #[test]
    fn a_piece_stays_only_if_it_reaches_the_ground_or_rests_on_rock_that_does() {
        let rest = 0.2;
        let heights = [0.25, 0.25 + 0.9 * rest, 0.25 + 1.8 * rest, 2.0, 2.0 + 0.9 * rest, 5.0];
        let positions: Vec<Vec3> = heights.iter().flat_map(|&y| flake(y)).collect();
        let (kept, indices, dropped) = drop_floating(positions, (0..18).collect(), rest);
        let left: Vec<f32> = kept.iter().step_by(3).map(|p| p.y).collect();
        assert_eq!(left, heights[..3]);
        assert_eq!(indices, (0..9).collect::<Vec<u32>>());
        assert_eq!(dropped, 2);
    }

    #[test]
    fn resting_is_measured_not_binned() {
        let rest = 0.2;
        let positions: Vec<Vec3> = [0.1, 0.1 + 1.1 * rest].iter().flat_map(|&y| flake(y)).collect();
        assert_eq!(drop_floating(positions, (0..6).collect(), rest).2, 1);
    }
}
