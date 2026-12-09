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
    let mut surface_nodes: Vec<usize> = near
        .iter()
        .flat_map(|&[bx, by, bz]| {
            (0..(BLOCK + 1).pow(3)).map(move |k| {
                let (x, y, z) = (k % (BLOCK + 1), (k / (BLOCK + 1)) % (BLOCK + 1), k / (BLOCK + 1).pow(2));
                ((bz * BLOCK + z) * n[1] + by * BLOCK + y) * n[0] + bx * BLOCK + x
            })
        })
        .collect();
    surface_nodes.par_sort_unstable();
    surface_nodes.dedup();
    fill_sub_cell(&mut field, n, &surface_nodes, false);
    fill_sub_cell(&mut field, n, &surface_nodes, true);
    let c = [n[0] - 1, n[1] - 1, n[2] - 1];
    let cell = |x: usize, y: usize, z: usize| (z * c[1] + y) * c[0] + x;
    let corner_off: [[usize; 3]; 8] = [[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0], [0, 0, 1], [1, 0, 1], [0, 1, 1], [1, 1, 1]];
    let edges: [(usize, usize); 12] = [(0, 0), (2, 0), (4, 0), (6, 0), (0, 1), (1, 1), (4, 1), (5, 1), (0, 2), (1, 2), (2, 2), (3, 2)];
    // Each edge the surface crosses is shared by four cells, so its crossing and the field's normal there are found
    // once. The list comes out in node order, sorted by key.
    let crossings: Vec<(usize, Vec3, Vec3)> = (0..n[2])
        .into_par_iter()
        .flat_map_iter(|z| {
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
                        if (a < 0.0) != (b < 0.0) {
                            let mut at = node(x, y, z);
                            at[axis] += voxel * a / (a - b);
                            out.push((idx(x, y, z) * 3 + axis, at, gradient(f, at, voxel * GRADIENT_STEP, stage).normalize_or_zero()));
                        }
                    }
                }
            }
            out
        })
        .collect();
    let crossing = |key: usize| crossings.binary_search_by_key(&key, |c| c.0).ok().map(|i| &crossings[i]);
    let slabs: Vec<Vec<(usize, Vec3, f32)>> = (0..c[2])
        .into_par_iter()
        .map(|z| {
            let mut out = Vec::new();
            let mut planes = Vec::with_capacity(12);
            for y in 0..c[1] {
                for x in 0..c[0] {
                    let v: [f32; 8] = corner_off.map(|o| field[idx(x + o[0], y + o[1], z + o[2])]);
                    let neg = v.iter().filter(|&&a| a < 0.0).count();
                    if neg == 0 || neg == 8 {
                        continue;
                    }
                    let origin = node(x, y, z);
                    planes.clear();
                    for (corner, axis) in edges {
                        let o = corner_off[corner];
                        if let Some(&(_, at, normal)) = crossing(idx(x + o[0], y + o[1], z + o[2]) * 3 + axis) {
                            planes.push(((at - origin) / voxel, normal));
                        }
                    }
                    let (local, sharp) = feature_point(&planes);
                    out.push((cell(x, y, z), origin + local * voxel, sharp));
                }
            }
            out
        })
        .collect();
    let mut cell_vert = vec![u32::MAX; c[0] * c[1] * c[2]];
    let mut positions = Vec::new();
    let mut sharpness = Vec::new();
    for slab in &slabs {
        for &(ci, p, sharp) in slab {
            cell_vert[ci] = positions.len() as u32;
            positions.push(p);
            sharpness.push(sharp);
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
                        // An arête crosses a quad between two of its corners; cut along them, or the edge zigzags.
                        let along = |a: usize, b: usize| sharpness[ring[a] as usize] + sharpness[ring[b] as usize];
                        if along(1, 3) > along(0, 2) {
                            out.extend_from_slice(&[ring[0], ring[1], ring[3], ring[1], ring[2], ring[3]]);
                        } else {
                            out.extend_from_slice(&[ring[0], ring[1], ring[2], ring[0], ring[2], ring[3]]);
                        }
                    }
                }
            }
            out
        })
        .collect();
    // Vertices sit up to a cell apart, so pieces within one and a half cells touch as far as the mesh can tell.
    let (positions, indices, dropped) = drop_floating(positions, quads.concat(), 1.5 * voxel);
    t.floating_dropped = dropped;
    t.mesh_ms = t1.elapsed().as_secs_f64() * 1e3;

    let t2 = std::time::Instant::now();
    let h = voxel * 0.5;
    let scale = f.scale(stage);
    let shaded: Vec<Vertex> = positions
        .par_iter()
        .map(|&p| {
            let g = gradient(f, p, h, stage);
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
    let (split, indices) = split_creases(&positions, &indices);
    let vertices = split
        .into_iter()
        .map(|(v, normal)| {
            let mut out = shaded[v as usize];
            if let Some(n) = normal {
                out.normal = n.to_array();
            }
            out
        })
        .collect();
    t.shade_ms = t2.elapsed().as_secs_f64() * 1e3;
    (Mesh { vertices, indices }, t)
}

/// Air, then rock, thinner than a cell is a sign the grid catches at one node and misses at the next: meshed, a crack
/// that narrow becomes a row of holes and rock that thin a flake standing off the rock or a speck in the air. Such a
/// node takes its neighbours' side, until none is left; each pass only ever turns one way, so it ends.
fn fill_sub_cell(field: &mut [f32], n: [usize; 3], nodes: &[usize], rock: bool) {
    let strides = [1, n[0], n[0] * n[1]];
    let mut candidates = nodes.to_vec();
    while !candidates.is_empty() {
        let flips: Vec<(usize, f32)> = candidates
            .par_iter()
            .filter(|&&i| (field[i] < 0.0) == rock)
            .filter_map(|&i| {
                let at = [i % n[0], (i / n[0]) % n[1], i / (n[0] * n[1])];
                let across: Vec<f32> = (0..3)
                    .filter(|&axis| at[axis] > 0 && at[axis] + 1 < n[axis])
                    .map(|axis| (field[i - strides[axis]], field[i + strides[axis]]))
                    .filter(|&(a, b)| (a < 0.0) != rock && (b < 0.0) != rock)
                    .map(|(a, b)| (a + b) * 0.5)
                    .collect();
                // Rock thin across two axes is a spire or the tip of a blade, which the mesh keeps.
                let keep = rock && across.len() == 2;
                across.first().filter(|_| !keep).map(|&v| (i, v))
            })
            .collect();
        candidates.clear();
        for (i, v) in flips {
            field[i] = v;
            for stride in strides {
                candidates.extend([i.wrapping_sub(stride), i + stride].into_iter().filter(|&j| j < field.len()));
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
    }
}

const GRADIENT_STEP: f32 = 0.2;
// A direction the crossings' planes barely constrain is left at their centroid, so a flat cell keeps its vertex central.
const FLAT: f32 = 0.1;
// A face turned further than this from the first face of a vertex's group starts a group of its own.
const CREASE_COS: f32 = 0.8;

/// Four times the step times the gradient, from four samples.
fn gradient(f: &Formation, p: Vec3, h: f32, stage: Stage) -> Vec3 {
    TETRAHEDRON.iter().fold(Vec3::ZERO, |acc, &o| acc + o * f.eval(p + o * h, stage))
}

/// Dual contouring: the vertex goes to the point nearest every tangent plane through the edge crossings, so in a cell
/// that a ridge or corner passes through it sits on it rather than on the crossings' average, which rounds it off.
/// The second number, 0 on a flat face and towards 1 on an arête or a corner, picks how quads are cut.
fn feature_point(planes: &[(Vec3, Vec3)]) -> (Vec3, f32) {
    let centroid = planes.iter().map(|p| p.0).sum::<Vec3>() / planes.len() as f32;
    let mut ata = glam::Mat3::ZERO;
    let mut atb = Vec3::ZERO;
    for &(q, n) in planes {
        ata += glam::Mat3::from_cols(n * n.x, n * n.y, n * n.z);
        atb += n * n.dot(q - centroid);
    }
    let (values, vectors) = symmetric_eigen(ata);
    let largest = values.max_element();
    let mut x = Vec3::ZERO;
    for k in 0..3 {
        if values[k] > FLAT * largest {
            let e = vectors.col(k);
            x += e * (e.dot(atb) / values[k]);
        }
    }
    let middle = values.x + values.y + values.z - largest - values.min_element();
    let sharp = if largest > 0.0 { middle / largest } else { 0.0 };
    let point = centroid + x;
    // Planes that meet outside the cell meet at a feature of a neighbouring cell, and pulling it in makes a spike.
    if point.cmplt(Vec3::ZERO).any() || point.cmpgt(Vec3::ONE).any() {
        (centroid, 0.0)
    } else {
        (point, sharp)
    }
}

/// Eigenvectors as columns. glam has no eigensolver; cyclic Jacobi rotations converge in a few sweeps at 3×3.
fn symmetric_eigen(m: glam::Mat3) -> (Vec3, glam::Mat3) {
    let mut a = m.to_cols_array_2d();
    let mut v = [[1.0f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..8 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-9 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in &mut a {
                let (akp, akq) = (row[p], row[q]);
                row[p] = c * akp - s * akq;
                row[q] = s * akp + c * akq;
            }
            let (ap, aq) = (a[p], a[q]);
            a[p] = [0, 1, 2].map(|k| c * ap[k] - s * aq[k]);
            a[q] = [0, 1, 2].map(|k| s * ap[k] + c * aq[k]);
            for row in &mut v {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let cols = [0, 1, 2].map(|k| Vec3::new(v[0][k], v[1][k], v[2][k]));
    (Vec3::new(a[0][0], a[1][1], a[2][2]), glam::Mat3::from_cols(cols[0], cols[1], cols[2]))
}

/// A vertex on an arête becomes one vertex per face group, each with its faces' normal, so the edge shades hard instead
/// of being smoothed across.
fn split_creases(positions: &[Vec3], indices: &[u32]) -> (Vec<(u32, Option<Vec3>)>, Vec<u32>) {
    let faces: Vec<Vec3> = indices
        .chunks(3)
        .map(|t| {
            let [a, b, c] = [0, 1, 2].map(|k| positions[t[k] as usize]);
            (b - a).cross(c - a)
        })
        .collect();
    let mut incident = vec![Vec::new(); positions.len()];
    for (i, &v) in indices.iter().enumerate() {
        incident[v as usize].push(i);
    }
    let mut corner_vertex = vec![0u32; indices.len()];
    let mut out = Vec::with_capacity(positions.len());
    for (v, corners) in incident.iter().enumerate() {
        let mut groups: Vec<(Vec3, Vec3, Vec<usize>)> = Vec::new();
        let mut degenerate = Vec::new();
        for &corner in corners {
            let n = faces[corner / 3];
            let Some(dir) = n.try_normalize() else {
                degenerate.push(corner);
                continue;
            };
            match groups.iter_mut().find(|g| g.0.dot(dir) > CREASE_COS) {
                Some(g) => {
                    g.1 += n;
                    g.2.push(corner);
                }
                None => groups.push((dir, n, vec![corner])),
            }
        }
        if groups.len() <= 1 {
            for &corner in corners {
                corner_vertex[corner] = out.len() as u32;
            }
            out.push((v as u32, None));
            continue;
        }
        groups[0].2.extend(degenerate);
        for (_, sum, members) in groups {
            for corner in members {
                corner_vertex[corner] = out.len() as u32;
            }
            out.push((v as u32, Some(sum.normalize())));
        }
    }
    (out, corner_vertex)
}

// Warping and thin necks pinch off pieces that touch nothing. Rock does not float, so whatever neither reaches the ground
// nor rests on rock that does is dropped. Resting means a vertex within `rest` of it: a block sitting on another across a
// crack. A chip less than two rests across is no block: it rests on nothing.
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
    let mut span = vec![(Vec3::MAX, Vec3::MIN); positions.len()];
    for (i, p) in positions.iter().enumerate() {
        let s = &mut span[find(&mut parent, i as u32) as usize];
        *s = (s.0.min(*p), s.1.max(*p));
    }
    let chip: Vec<bool> = (0..positions.len() as u32)
        .map(|i| {
            let (lo, hi) = span[find(&mut parent, i) as usize];
            (hi - lo).max_element() < 2.0 * rest
        })
        .collect();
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
                    if !chip[i as usize] && !chip[j as usize] && positions[j as usize].distance_squared(p) <= rest * rest {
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
    fn a_cell_holding_a_corner_puts_its_vertex_on_the_corner_and_a_flat_cell_keeps_it_central() {
        let corner = Vec3::new(0.3, 0.6, 0.45);
        let planes: Vec<(Vec3, Vec3)> =
            [Vec3::X, Vec3::Y, Vec3::Z].iter().flat_map(|&axis| [0.1, 0.9].map(|t| (corner + (Vec3::ONE - axis) * (t - 0.5) * 0.4, axis))).collect();
        let (at, sharp) = feature_point(&planes);
        assert!(at.distance(corner) < 1e-4, "{at:?}");
        assert!(sharp > 0.5);
        let turn = glam::Mat3::from_euler(glam::EulerRot::XYZ, 0.4, 0.7, -0.3);
        let oblique: Vec<(Vec3, Vec3)> = planes.iter().map(|&(q, n)| (corner + turn * (q - corner) * 0.5, turn * n)).collect();
        let (at, _) = feature_point(&oblique);
        assert!(at.distance(corner) < 1e-3, "an oblique corner lands at {at:?}");
        let ridge: Vec<(Vec3, Vec3)> = planes.iter().copied().filter(|p| p.1 != Vec3::Z).collect();
        let (at, sharp) = feature_point(&ridge);
        assert!(at.truncate().distance(corner.truncate()) < 1e-4, "{at:?}");
        assert!((0.5..1.5).contains(&sharp) && (at.z - 0.45).abs() < 0.25, "an arête: {at:?} sharpness {sharp}");
        let flat: Vec<(Vec3, Vec3)> =
            [Vec3::new(0.0, 0.4, 0.0), Vec3::new(1.0, 0.4, 0.0), Vec3::new(0.0, 0.4, 1.0), Vec3::new(1.0, 0.4, 1.0)].map(|q| (q, Vec3::Y)).to_vec();
        let (at, sharp) = feature_point(&flat);
        assert!(at.distance(Vec3::new(0.5, 0.4, 0.5)) < 1e-4, "{at:?}");
        assert!(sharp < 1e-4);
    }

    #[test]
    fn sheets_cracks_and_specks_thinner_than_a_cell_go_and_spires_stay() {
        let n = [9, 9, 9];
        let at = |x: usize, y: usize, z: usize| (z * n[1] + y) * n[0] + x;
        let mut field = vec![1.0f32; 9 * 9 * 9];
        for y in 0..9 {
            for z in 0..9 {
                field[at(2, y, z)] = -1.0;
            }
        }
        field[at(6, 6, 6)] = -1.0;
        for y in 0..9 {
            field[at(6, y, 2)] = -1.0;
        }
        for x in 0..3 {
            for z in 0..9 {
                field[at(x, 4, z)] = if x == 2 { 1.0 } else { field[at(x, 4, z)] };
            }
        }
        let all: Vec<usize> = (0..field.len()).collect();
        let solid = |f: &[f32]| f.iter().filter(|v| **v < 0.0).count();
        fill_sub_cell(&mut field, n, &all, false);
        assert!(field[at(2, 4, 4)] < 0.0, "a crack one node wide is closed");
        fill_sub_cell(&mut field, n, &all, true);
        assert!(field[at(2, 3, 3)] > 0.0, "a sheet one node thick is gone");
        assert!(field[at(6, 6, 6)] > 0.0, "a speck is gone");
        assert_eq!(solid(&field), 9, "the spire stays whole");
    }

    #[test]
    fn resting_is_measured_not_binned() {
        let rest = 0.2;
        let positions: Vec<Vec3> = [0.1, 0.1 + 1.1 * rest].iter().flat_map(|&y| flake(y)).collect();
        assert_eq!(drop_floating(positions, (0..6).collect(), rest).2, 1);
    }
}
