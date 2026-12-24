use crate::cover::{Exposure, Laid};
use crate::noise::trilinear;
use crate::shape::{gradient, smoothstep, TETRAHEDRON};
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
    /// The layers drawn per pixel (`DETAIL_WGSL`'s `coat`): dust, lichen and moss cover where theirs is above 0, and a
    /// vein by its value, the nearest vein's signed distance in half-widths.
    pub cover: [f32; 4],
    /// What `coat` draws per pixel of the weathering: a scar where the rind flaked off, its rim where this is 0.5, and
    /// how much a streak stains, 0 to 0.6.
    pub weather: [f32; 2],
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
    /// Cutting down, unwrapping and baking the lighter levels of detail.
    pub levels_ms: f64,
    pub samples: usize,
    pub floating_dropped: usize,
}

const BLOCK: usize = 4;

// A grid edge's crossing by key (its first node times three plus its axis), where it lies and the normal there.
type Crossing = (usize, Vec3, Vec3);
// An edge still to search for its crossing: its key, first end, direction, the field at both ends, and steps to take.
type Probe = (usize, Vec3, Vec3, f32, f32, usize);
// A rock node the break examined: its value in cells (positive: broken) and the break's normal.
type Break = (usize, f32, Vec3);
// The chords through a node, by direction and length in cells.
type Chords = Vec<(Vec3, f32)>;
// Heights above a vertex probed for rock overhead, which keeps rain off it.
const SHELTER: [f32; 3] = [0.4, 1.2, 2.5];
// Distances up the face probed for the lip that sheds water down it, and what is taken when none is found.
const LIP: [f32; 5] = [0.3, 0.8, 1.6, 2.8, 4.5];
const LIP_FAR: f32 = 6.0;
// Deep enough under the face that its grain and the recesses of its beds do not count as a lip.
const LIP_DEPTH: f32 = 0.5;
// Half the span the fall line is read over: wider than a granite block's lumps, narrower than a dome's curve.
const BROAD: f32 = 1.0;

/// The field as the mesher sampled and cleaned it, on its grid: exact near the surface, interpolated elsewhere.
pub struct Sampled {
    lo: Vec3,
    pub(crate) voxel: f32,
    n: [usize; 3],
    field: Vec<f32>,
}

impl Sampled {
    /// The field at `p`, interpolated between nodes; outside the grid, where there is no rock, that at the grid's edge
    /// plus the way to it.
    pub fn at(&self, p: Vec3) -> f32 {
        let g = (p - self.lo) / self.voxel;
        let last = Vec3::new(self.n[0] as f32, self.n[1] as f32, self.n[2] as f32) - 1.0;
        let inside = g.clamp(Vec3::ZERO, last);
        let i = inside.as_uvec3().min(last.as_uvec3() - 1);
        let (x, y, z) = (i.x as usize, i.y as usize, i.z as usize);
        let d = trilinear(|dx, dy, dz| self.field[((z + dz) * self.n[1] + y + dy) * self.n[0] + x + dx], inside - i.as_vec3());
        d + (g - inside).length() * self.voxel
    }
}

/// Where the mesher samples the field on its grid.
#[derive(Clone, Copy)]
pub enum Sampler<#[cfg(feature = "gpu")] 'a> {
    Cpu,
    #[cfg(feature = "gpu")]
    Gpu(&'a crate::Gpu),
}

// The field in bulk at grid nodes, by index.
#[derive(Clone, Copy)]
pub(crate) enum Bulk<'a> {
    Cpu(core::marker::PhantomData<&'a ()>),
    #[cfg(feature = "gpu")]
    Gpu(&'a crate::Gpu, &'a Formation, Stage),
}

impl<'a> Bulk<'a> {
    #[cfg(feature = "gpu")]
    pub(crate) fn of(sampler: Sampler<'a>, f: &'a Formation, stage: Stage) -> Self {
        match sampler {
            Sampler::Gpu(g) => Bulk::Gpu(g, f, stage),
            Sampler::Cpu => Bulk::Cpu(core::marker::PhantomData),
        }
    }

    #[cfg(not(feature = "gpu"))]
    pub(crate) fn of(_: Sampler, _: &'a Formation, _: Stage) -> Self {
        Bulk::Cpu(core::marker::PhantomData)
    }

    /// The body's own field of `f` at `points`, without its talus or the ground.
    fn carve(self, f: &Formation, stage: Stage, points: &[Vec3]) -> Vec<f32> {
        match self {
            Bulk::Cpu(_) => points.par_iter().map(|&p| f.carve(p, stage)).collect(),
            #[cfg(feature = "gpu")]
            Bulk::Gpu(g, ..) => g.carve(f, stage, crate::gpu::Points::At(points)),
        }
    }

    /// The field at `points`, which `eval` gives one at a time.
    pub(crate) fn at(self, eval: &(impl Fn(Vec3) -> f32 + Sync), points: &[Vec3]) -> Vec<f32> {
        match self {
            Bulk::Cpu(_) => points.par_iter().map(|&p| eval(p)).collect(),
            #[cfg(feature = "gpu")]
            Bulk::Gpu(g, f, stage) => g.eval(f, stage, crate::gpu::Points::At(points)),
        }
    }
}

/// `f`'s mesh and the field it was sampled from.
pub fn generate(f: &Formation, voxel: f32, stage: Stage, sampler: Sampler) -> (Mesh, Sampled, Timings) {
    let mut t = Timings::default();
    let bulk = Bulk::of(sampler, f, stage);
    let (lo, hi) = f.bounds();
    let (positions, indices, sampled) = contour(&|p| f.eval(p, stage), bulk, lo, hi, voxel, f.steepest().per_metre(), false, &mut t);
    (shaded(f, stage, bulk, &sampled, &positions, &indices, voxel, &mut t), sampled, t)
}

/// The part of `f`'s mesh inside the box `lo..hi`, cut open on the box's faces: rock reaching them is held by what lies
/// past them, so none of it is dropped as floating, and what shades it is read from `whole`, the whole rock's field.
pub(crate) fn generate_within(f: &Formation, voxel: f32, stage: Stage, sampler: Sampler, (lo, hi): (Vec3, Vec3), whole: &Sampled) -> Mesh {
    let mut t = Timings::default();
    let bulk = Bulk::of(sampler, f, stage);
    let (positions, indices, _) = contour(&|p| f.eval(p, stage), bulk, lo, hi, voxel, f.steepest().per_metre(), true, &mut t);
    shaded(f, stage, bulk, whole, &positions, &indices, voxel, &mut t)
}

#[allow(clippy::too_many_arguments)]
fn shaded(f: &Formation, stage: Stage, bulk: Bulk, sampled: &Sampled, positions: &[Vec3], indices: &[u32], voxel: f32, t: &mut Timings) -> Mesh {
    let t2 = std::time::Instant::now();
    let shaded = shade(f, stage, bulk, sampled, positions, voxel * 0.5);
    let (split, indices) = split_creases(positions, indices);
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
    Mesh { vertices, indices }
}

/// The field samples the mesher takes for `f` on its grid skipping the blocks its bound rules out, then sampling every
/// node exactly, and whether the two meshes are the same to the bit.
pub fn samples_both_ways(f: &Formation, voxel: f32, stage: Stage, sampler: Sampler) -> ([usize; 2], bool) {
    let (lo, hi) = f.bounds();
    let bulk = Bulk::of(sampler, f, stage);
    let [skipping, every] = [f.steepest().per_metre(), f32::INFINITY].map(|steepest| {
        let mut t = Timings::default();
        let (positions, indices, _) = contour(&|p| f.eval(p, stage), bulk, lo, hi, voxel, steepest, false, &mut t);
        (positions, indices, t.samples)
    });
    ([skipping.2, every.2], skipping.0 == every.0 && skipping.1 == every.1)
}

/// One plane of the mesher's grid, on the face of a layer of blocks, as the mesher samples it.
pub struct GridPlane {
    /// The world position of its first node, and the axes its rows and its columns run along.
    pub origin: Vec3,
    pub dirs: [usize; 2],
    pub voxel: f32,
    pub block: usize,
    /// Nodes along each direction; the field at each node, row by row, and whether it lies in a block sampled at every node.
    pub nodes: [usize; 2],
    pub field: Vec<f32>,
    pub exact: Vec<bool>,
    /// Per block of the layer on the plane's far side, row by row: the least |f| at its eight corners.
    pub least: Vec<f32>,
    /// The least |f| at every corner that rules a block out.
    pub reach: f32,
    pub bound: f32,
}

/// The plane of `f`'s grid square to `axis` (0 x, 1 y, 2 z) on the block face nearest `at` metres along it.
pub fn grid_plane(f: &Formation, voxel: f32, stage: Stage, sampler: Sampler, axis: usize, at: f32) -> GridPlane {
    let (lo, hi) = f.bounds();
    let bound = f.steepest().per_metre();
    let mut t = Timings::default();
    let grid = sample(&|p| f.eval(p, stage), Bulk::of(sampler, f, stage), lo, hi, voxel, bound, &mut t);
    let n = grid.n;
    let nb = n.map(|c| (c - 1) / BLOCK);
    let layer = (((at - lo[axis]) / (voxel * BLOCK as f32)).round().max(0.0) as usize).min(nb[axis] - 1);
    let dirs = match axis {
        0 => [2, 1],
        1 => [0, 2],
        _ => [0, 1],
    };
    let at_index = |a: usize, b: usize, depth: usize, size: [usize; 3]| {
        let mut c = [0; 3];
        (c[dirs[0]], c[dirs[1]], c[axis]) = (a, b, depth);
        (c[2] * size[1] + c[1]) * size[0] + c[0]
    };
    let exact: std::collections::HashSet<usize> = grid.surface.iter().copied().collect();
    let nodes = || (0..n[dirs[1]]).flat_map(|b| (0..n[dirs[0]]).map(move |a| at_index(a, b, layer * BLOCK, n)));
    let mut origin = lo;
    origin[axis] += (layer * BLOCK) as f32 * voxel;
    GridPlane {
        origin,
        dirs,
        voxel,
        block: BLOCK,
        nodes: [n[dirs[0]], n[dirs[1]]],
        field: nodes().map(|i| grid.field[i]).collect(),
        exact: nodes().map(|i| exact.contains(&i)).collect(),
        least: (0..nb[dirs[1]]).flat_map(|b| (0..nb[dirs[0]]).map(move |a| at_index(a, b, layer, nb))).map(|i| grid.least[i]).collect(),
        reach: grid.reach,
        bound,
    }
}

/// The vertex at each of `positions` on the surface of `f`: its normal from the field's gradient over `h`, its occlusion
/// and exposure read from `sampled`, and what the rock is made of and carries there.
pub(crate) fn shade(f: &Formation, stage: Stage, bulk: Bulk, sampled: &Sampled, positions: &[Vec3], h: f32) -> Vec<Vertex> {
    let scale = f.scale(stage);
    let grads = gradients(&|points: &[Vec3]| bulk.at(&|p| f.eval(p, stage), points), positions, h);
    let rock =
        if stage >= Stage::Weathering && f.field.talus.some { bulk.carve(f, Stage::Weathering, positions) } else { vec![0.0; positions.len()] };
    positions
        .par_iter()
        .zip(&grads)
        .zip(&rock)
        .map(|((&p, &(g, _)), &rock)| {
            let nrm = g.try_normalize().unwrap_or(Vec3::Y);
            // Occlusion reads the field as distance. A scaled-down field is rescaled by its slope here, never below the
            // kind's own factor: in a sharp crease the probes straddle two faces and report a slope that is too small.
            let slope = (g.length() / (4.0 * h)).clamp(scale, 1.0);
            let mut occ = 0.0;
            let mut w = 1.0;
            for k in 1..=3 {
                let hk = 0.2 * k as f32;
                occ += w * (hk - sampled.at(p + nrm * hk) / slope).max(0.0);
                w *= 0.6;
            }
            let ao = (1.0 - 1.4 * occ).clamp(0.15, 1.0);
            let (s, laid) = if stage >= Stage::Weathering {
                let shelter: f32 = SHELTER.iter().map(|&up| smoothstep(0.15, -0.15, sampled.at(p + nrm * 0.1 + Vec3::Y * up))).sum();
                // Water reaches a face from the lip above it: walk up the face inside the rock until it leaves.
                let upslope = (Vec3::Y - nrm * nrm.y).try_normalize().unwrap_or(Vec3::Y);
                let mut lip = LIP_FAR;
                let mut below = (0.0, -LIP_DEPTH);
                for up in LIP {
                    let d = sampled.at(p - nrm * LIP_DEPTH + upslope * up);
                    if d > 0.0 {
                        lip = below.0 + (up - below.0) * below.1 / (below.1 - d);
                        break;
                    }
                    below = (up, d);
                }
                let broad = gradient(|q| sampled.at(q), p, BROAD).try_normalize().unwrap_or(nrm);
                f.surface(p, nrm, &Exposure { sky: ao, shelter: shelter / SHELTER.len() as f32, lip, broad }, rock, stage)
            } else {
                (Surface { color: Vec3::splat(0.6), lamination: 0.0, grain: 0.0, cracks: 0.0, fresh: 0.0 }, Laid::BARE)
            };
            Vertex {
                pos: p.to_array(),
                normal: nrm.to_array(),
                color: [s.color.x, s.color.y, s.color.z, ao],
                detail: [f.bed(p), s.lamination, s.grain, s.cracks],
                cover: laid.cover,
                weather: laid.weather,
            }
        })
        .collect()
}

// The node and the 26 around it, inside the grid. Away from the grid's faces, which is nearly every node, no bound is
// checked: the meshing passes ask this of millions of nodes.
fn around(i: usize, n: [usize; 3]) -> impl Iterator<Item = usize> {
    let at = [i % n[0], (i / n[0]) % n[1], i / (n[0] * n[1])];
    let inner = (0..3).all(|a| at[a] > 0 && at[a] + 1 < n[a]);
    (0..27).filter_map(move |k| {
        let d = [k % 3, k / 3 % 3, k / 9];
        if inner {
            return Some(i + d[0] + d[1] * n[0] + d[2] * n[0] * n[1] - 1 - n[0] - n[0] * n[1]);
        }
        let c: [isize; 3] = std::array::from_fn(|a| at[a] as isize + d[a] as isize - 1);
        (0..3).all(|a| c[a] >= 0 && (c[a] as usize) < n[a]).then(|| (c[2] as usize * n[1] + c[1] as usize) * n[0] + c[0] as usize)
    })
}

// The six nodes beside a node, inside the grid.
fn six(i: usize, n: [usize; 3]) -> impl Iterator<Item = usize> {
    let strides = [1, n[0], n[0] * n[1]];
    (0..3)
        .flat_map(move |a| {
            let c = (i / strides[a]) % n[a];
            [(c > 0).then(|| i - strides[a]), (c + 1 < n[a]).then(|| i + strides[a])]
        })
        .flatten()
}

struct Grid {
    n: [usize; 3],
    field: Vec<f32>,
    /// Nodes within a block of the surface, sorted.
    surface: Vec<usize>,
    /// Nodes of blocks away from the surface whose corners still differ in sign, which only a field steeper than its
    /// bound makes: a measured bound is the most a sample found, and a seed no sample saw may exceed it. Their crossings
    /// are found on the interpolated field. Unsorted, and a node may repeat.
    mixed: Vec<usize>,
    /// Per block, the least |f| at its eight corners, and the least that rules a crossing out.
    least: Vec<f32>,
    reach: f32,
}

/// The field sampled on the grid: exactly near the surface, interpolated from a coarser grid elsewhere. A block is away
/// from the surface where its corners' values rule out a crossing inside it, given that the field changes by at most
/// `steepest` per metre.
fn sample(eval: &(impl Fn(Vec3) -> f32 + Sync), bulk: Bulk, lo: Vec3, hi: Vec3, voxel: f32, steepest: f32, t: &mut Timings) -> Grid {
    let t0 = std::time::Instant::now();
    let size = hi - lo;
    let cells = (size / voxel).ceil().as_uvec3();
    let nb = [(cells.x as usize).div_ceil(BLOCK), (cells.y as usize).div_ceil(BLOCK), (cells.z as usize).div_ceil(BLOCK)];
    let n = [nb[0] * BLOCK + 1, nb[1] * BLOCK + 1, nb[2] * BLOCK + 1];
    let node = |x: usize, y: usize, z: usize| lo + Vec3::new(x as f32, y as f32, z as f32) * voxel;
    let idx = |x: usize, y: usize, z: usize| (z * n[1] + y) * n[0] + x;

    let at_nodes = |nodes: &[usize]| -> Vec<f32> {
        match bulk {
            Bulk::Cpu(_) => nodes.par_iter().map(|&i| eval(node(i % n[0], (i / n[0]) % n[1], i / (n[0] * n[1])))).collect(),
            #[cfg(feature = "gpu")]
            Bulk::Gpu(g, f, stage) => {
                let nodes: Vec<u32> = nodes.iter().map(|&i| u32::try_from(i).expect("the grid fits 32-bit indices")).collect();
                g.eval(f, stage, crate::gpu::Points::Nodes { lo, voxel, n, nodes: &nodes })
            }
        }
    };
    let cn = [nb[0] + 1, nb[1] + 1, nb[2] + 1];
    let coarse_nodes: Vec<usize> = (0..cn[0] * cn[1] * cn[2])
        .map(|i| {
            let (x, y, z) = (i % cn[0], (i / cn[0]) % cn[1], i / (cn[0] * cn[1]));
            idx(x * BLOCK, y * BLOCK, z * BLOCK)
        })
        .collect();
    let coarse = at_nodes(&coarse_nodes);
    let cidx = |x: usize, y: usize, z: usize| (z * cn[1] + y) * cn[0] + x;
    // Every point of a block lies within half its diagonal of a corner.
    let reach = steepest * 0.5 * BLOCK as f32 * voxel * 3f32.sqrt();
    let least: Vec<f32> = (0..nb[0] * nb[1] * nb[2])
        .into_par_iter()
        .map(|i| {
            let (x, y, z) = (i % nb[0], (i / nb[0]) % nb[1], i / (nb[0] * nb[1]));
            (0..8).map(|c| coarse[cidx(x + (c & 1), y + ((c >> 1) & 1), z + (c >> 2))].abs()).fold(f32::MAX, f32::min)
        })
        .collect();
    let near: Vec<bool> = least.iter().map(|&lo| lo < reach).collect();
    // The blocks a node lies in along one axis: its own, and the one before where it is on their shared face.
    let blocks = |c: usize, count: usize| {
        let own = (c / BLOCK).min(count - 1);
        (if c.is_multiple_of(BLOCK) && c > 0 { own.min(c / BLOCK - 1) } else { own }, own)
    };
    let row_blocks = |r: usize| {
        let (y, z) = (r % n[1], r / n[1]);
        let (by, bz) = ((y / BLOCK).min(nb[1] - 1), (z / BLOCK).min(nb[2] - 1));
        let (fy, fz) = ((y - by * BLOCK) as f32 / BLOCK as f32, (z - bz * BLOCK) as f32 / BLOCK as f32);
        (by, bz, fy, fz)
    };
    let mut field = vec![0.0f32; n[0] * n[1] * n[2]];
    field.par_chunks_mut(n[0]).enumerate().for_each(|(r, row)| {
        let (by, bz, fy, fz) = row_blocks(r);
        for (x, v) in row.iter_mut().enumerate() {
            let bx = (x / BLOCK).min(nb[0] - 1);
            let fx = (x - bx * BLOCK) as f32 / BLOCK as f32;
            *v = trilinear(|dx, dy, dz| coarse[cidx(bx + dx, by + dy, bz + dz)], Vec3::new(fx, fy, fz));
        }
    });
    let surface_nodes: Vec<usize> = (0..n[1] * n[2])
        .into_par_iter()
        .flat_map_iter(|r| {
            let (y, z) = (blocks(r % n[1], nb[1]), blocks(r / n[1], nb[2]));
            let near_x: Vec<bool> = (0..nb[0]).map(|bx| (z.0..=z.1).any(|bz| (y.0..=y.1).any(|by| near[(bz * nb[1] + by) * nb[0] + bx]))).collect();
            (0..n[0])
                .filter(move |&x| {
                    let b = blocks(x, nb[0]);
                    near_x[b.0] || near_x[b.1]
                })
                .map(move |x| r * n[0] + x)
        })
        .collect();
    let exact = at_nodes(&surface_nodes);
    for (&i, &v) in surface_nodes.iter().zip(&exact) {
        field[i] = v;
    }
    let mixed: Vec<usize> = (0..nb[0] * nb[1] * nb[2])
        .into_par_iter()
        .filter(|&b| {
            let (x, y, z) = (b % nb[0], (b / nb[0]) % nb[1], b / (nb[0] * nb[1]));
            let rock = (0..8).filter(|c| coarse[cidx(x + (c & 1), y + ((c >> 1) & 1), z + (c >> 2))] < 0.0).count();
            !near[b] && rock != 0 && rock != 8
        })
        .flat_map_iter(|b| {
            let at = [b % nb[0], (b / nb[0]) % nb[1], b / (nb[0] * nb[1])].map(|c| c * BLOCK);
            (0..(BLOCK + 1).pow(3)).map(move |k| idx(at[0] + k % (BLOCK + 1), at[1] + k / (BLOCK + 1) % (BLOCK + 1), at[2] + k / (BLOCK + 1).pow(2)))
        })
        .collect();
    t.samples = coarse.len() + exact.len();
    t.field_ms = t0.elapsed().as_secs_f64() * 1e3;
    Grid { n, field, surface: surface_nodes, mixed, least, reach }
}

/// Breaks off rock thinner than the grid holds and cleans up what is thinner than a cell. Returns, sorted by node, each
/// rock node the break examined with its value in cells (positive: broken) and the break's normal, the nodes the cleanup
/// changed, and the nodes that had a neighbour across the surface before either.
fn break_rock(
    eval: &(impl Fn(Vec3) -> f32 + Sync),
    many: &(impl Fn(&[Vec3]) -> Vec<f32> + Sync),
    lo: Vec3,
    voxel: f32,
    open: bool,
    grid: &mut Grid,
) -> (Vec<Break>, Vec<usize>, Vec<usize>) {
    let Grid { n, field, surface, .. } = grid;
    let n = *n;
    // Only a node with a neighbour on the other side of the surface can break, be too thin, or end a crossed edge;
    // nodes the passes below change are added as they change.
    let boundary: Vec<usize> = surface.par_iter().copied().filter(|&i| around(i, n).any(|j| (field[j] < 0.0) != (field[i] < 0.0))).collect();
    let above_ground = |i: usize| lo.y + ((i / n[0]) % n[1]) as f32 * voxel >= 0.0;
    let mut breaks = break_wedges(field, n, &boundary, above_ground, |gs: &[Vec3]| many(&gs.iter().map(|&g| lo + g * voxel).collect::<Vec<_>>()));
    let node = |i: usize| lo + Vec3::new((i % n[0]) as f32, ((i / n[0]) % n[1]) as f32, (i / (n[0] * n[1])) as f32) * voxel;
    for b in breaks.iter().filter(|b| b.1 > 0.0) {
        field[b.0] = b.1 * voxel;
    }
    let broken: Vec<usize> = breaks.iter().filter(|b| b.1 > 0.0).map(|b| b.0).collect();
    let mut candidates = boundary.clone();
    candidates.extend(beside(&broken, n, surface));
    candidates.sort_unstable();
    candidates.dedup();
    let mut changed = fill_sub_cell(field, n, &candidates, false);
    candidates.extend(beside(&changed, n, surface));
    candidates.sort_unstable();
    candidates.dedup();
    changed.extend(fill_sub_cell(field, n, &candidates, true));
    changed.sort_unstable();
    changed.dedup();
    breaks.retain(|b| (b.1 > 0.0) == (field[b.0] >= 0.0));
    let past = |y: usize, z: usize, from: usize, to: usize| open && (from == 0 || to == n[0] || y == 0 || y + 1 == n[1] || z == 0 || z + 1 == n[2]);
    keep_support(field, n, &mut breaks, |y, z, from, to| lo.y + y as f32 * voxel < GROUNDED || past(y, z, from, to), |i| eval(node(i)));
    (breaks, changed, boundary)
}

fn beside(nodes: &[usize], n: [usize; 3], within: &[usize]) -> Vec<usize> {
    nodes.iter().flat_map(|&i| std::iter::once(i).chain(six(i, n))).filter(|j| within.binary_search(j).is_ok()).collect()
}

/// The surface where `eval` crosses zero inside `lo..hi`, as vertices and triangles. With `open` the box cuts through
/// rock that runs on past it, so rock reaching its faces is held by what lies beyond them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn contour(
    eval: &(impl Fn(Vec3) -> f32 + Sync),
    bulk: Bulk,
    lo: Vec3,
    hi: Vec3,
    voxel: f32,
    steepest: f32,
    open: bool,
    t: &mut Timings,
) -> (Vec<Vec3>, Vec<u32>, Sampled) {
    let many = |points: &[Vec3]| bulk.at(eval, points);
    let mut grid = sample(eval, bulk, lo, hi, voxel, steepest, t);
    let t1 = std::time::Instant::now();
    let (breaks, changed, boundary) = break_rock(eval, &many, lo, voxel, open, &mut grid);
    let Grid { n, field, mixed, .. } = grid;
    let node = |x: usize, y: usize, z: usize| lo + Vec3::new(x as f32, y as f32, z as f32) * voxel;
    let idx = |x: usize, y: usize, z: usize| (z * n[1] + y) * n[0] + x;
    let examined = |i: usize| breaks.binary_search_by_key(&i, |b| b.0).ok().map(|k| &breaks[k]);
    // A node the cleanup changed no longer agrees with the field, which would reopen what it closed.
    let refine = |i: usize, j: usize| changed.binary_search(&i).is_err() && changed.binary_search(&j).is_err();
    let c = [n[0] - 1, n[1] - 1, n[2] - 1];
    let cell = |x: usize, y: usize, z: usize| (z * c[1] + y) * c[0] + x;
    let corner_off: [[usize; 3]; 8] = [[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0], [0, 0, 1], [1, 0, 1], [0, 1, 1], [1, 1, 1]];
    let edges: [(usize, usize); 12] = [(0, 0), (2, 0), (4, 0), (6, 0), (0, 1), (1, 1), (4, 1), (5, 1), (0, 2), (1, 2), (2, 2), (3, 2)];
    // Each grid edge the surface crosses, in node order: its first node, its axis, and both ends' coordinates. Only an
    // edge with an end on the boundary, changed by the cleanup, or in a mixed block can cross.
    let strides = [1, n[0], n[0] * n[1]];
    let mut keys: Vec<usize> = boundary
        .par_iter()
        .chain(changed.par_iter())
        .chain(mixed.par_iter())
        .flat_map_iter(|&i| {
            let at = [i % n[0], (i / n[0]) % n[1], i / (n[0] * n[1])];
            (0..3).flat_map(move |axis| {
                [(at[axis] + 1 < n[axis]).then_some(i), (at[axis] > 0).then(|| i - strides[axis])].into_iter().flatten().map(move |j| j * 3 + axis)
            })
        })
        .filter(|&k| (field[k / 3] < 0.0) != (field[k / 3 + strides[k % 3]] < 0.0))
        .collect();
    keys.par_sort_unstable();
    keys.dedup();
    let crossed: Vec<(usize, usize, [usize; 3], [usize; 3])> = keys
        .par_iter()
        .map(|&k| {
            let (i, axis) = (k / 3, k % 3);
            let at = [i % n[0], (i / n[0]) % n[1], i / (n[0] * n[1])];
            let mut q = at;
            q[axis] += 1;
            (i, axis, at, q)
        })
        .collect();
    // Each edge the surface crosses is shared by four cells, so its crossing and the field's normal there are found
    // once. The list comes out sorted by key.
    let ends: Vec<Result<Crossing, Probe>> = crossed
        .par_iter()
        .map(|&(i, axis, [x, y, z], q)| {
            let j = idx(q[0], q[1], q[2]);
            let (pi, pj) = (node(x, y, z), node(q[0], q[1], q[2]));
            let broken = |k: usize| examined(k).filter(|b| b.1 > 0.0);
            // A crossing on a break lies where the thickness reaches the break, on its plane.
            let on_break = match (broken(i), broken(j)) {
                (Some(b), _) => Some((b, examined(j), pi, pj)),
                (_, Some(b)) => Some((b, examined(i), pj, pi)),
                _ => None,
            };
            if let Some((&(_, value, normal), kept, from, to)) = on_break {
                let kept = kept.map_or(DEEPEST, |b| b.1.min(0.0));
                return Ok((i * 3 + axis, from.lerp(to, value / (value - kept)), normal));
            }
            let steps = if refine(i, j) { CROSSING_STEPS } else { 0 };
            Err((i * 3 + axis, pi, Vec3::AXES[axis], field[i], field[j], steps))
        })
        .collect();
    let probes: Vec<_> = ends.iter().filter_map(|e| e.err()).collect();
    let found = crossings_along(&many, &probes.iter().map(|&(_, from, dir, a, b, steps)| (from, dir, voxel, a, b, steps)).collect::<Vec<_>>());
    let normals = gradients(&many, &found, voxel * GRADIENT_STEP);
    let mut probed = probes.iter().zip(found.iter().zip(&normals)).map(|(p, (&at, &(g, _)))| (p.0, at, g.normalize_or_zero()));
    let crossings: Vec<Crossing> = ends.iter().map(|e| e.unwrap_or_else(|_| probed.next().expect("a crossing per probe"))).collect();
    let crossing = |key: usize| crossings.binary_search_by_key(&key, |c| c.0).ok().map(|i| &crossings[i]);
    let mut cells: Vec<usize> = crossed
        .par_iter()
        .flat_map_iter(|&(_, axis, base, _)| {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().filter_map(move |(du, dv)| {
                let mut cc = base;
                cc[u] = cc[u].checked_sub(du)?;
                cc[v] = cc[v].checked_sub(dv)?;
                (cc[0] < c[0] && cc[1] < c[1] && cc[2] < c[2]).then(|| cell(cc[0], cc[1], cc[2]))
            })
        })
        .collect();
    cells.par_sort_unstable();
    cells.dedup();
    let (positions, sharpness): (Vec<Vec3>, Vec<f32>) = cells
        .par_iter()
        .map_init(
            || Vec::with_capacity(12),
            |planes, &ci| {
                let (x, y, z) = (ci % c[0], (ci / c[0]) % c[1], ci / (c[0] * c[1]));
                let origin = node(x, y, z);
                planes.clear();
                for (corner, axis) in edges {
                    let o = corner_off[corner];
                    if let Some(&(_, at, normal)) = crossing(idx(x + o[0], y + o[1], z + o[2]) * 3 + axis) {
                        planes.push(((at - origin) / voxel, normal));
                    }
                }
                let (local, sharp) = feature_point(planes);
                (origin + local * voxel, sharp)
            },
        )
        .unzip();
    let quads: Vec<u32> = crossed
        .par_iter()
        .flat_map_iter(|&(i, axis, base, _)| {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            if base[u] == 0 || base[v] == 0 || base[u] > c[u] || base[v] > c[v] {
                return None;
            }
            let mut ring = [0u32; 4];
            for (k, (du, dv)) in [(1, 1), (0, 1), (0, 0), (1, 0)].iter().enumerate() {
                let mut cc = base;
                cc[u] -= du;
                cc[v] -= dv;
                if cc[u] >= c[u] || cc[v] >= c[v] || cc[axis] >= c[axis] {
                    return None;
                }
                ring[k] = cells.binary_search(&cell(cc[0], cc[1], cc[2])).ok()? as u32;
            }
            if field[i] >= 0.0 {
                ring.reverse();
            }
            // An arête crosses a quad between two of its corners; cut along them, or the edge zigzags.
            let along = |a: usize, b: usize| sharpness[ring[a] as usize] + sharpness[ring[b] as usize];
            Some(if along(1, 3) > along(0, 2) {
                [ring[0], ring[1], ring[3], ring[1], ring[2], ring[3]]
            } else {
                [ring[0], ring[1], ring[2], ring[0], ring[2], ring[3]]
            })
        })
        .flatten()
        .collect();
    // Vertices sit up to a cell apart, so pieces within one and a half cells touch as far as the mesh can tell.
    let far = lo + Vec3::new((n[0] - 1) as f32, (n[1] - 1) as f32, (n[2] - 1) as f32) * voxel;
    let past = |p: Vec3| open && ((p - lo).min_element() < 1.5 * voxel || (far - p).min_element() < 1.5 * voxel);
    let (positions, indices, dropped) = drop_floating(positions, quads, 1.5 * voxel, |p| if past(p) { f32::MIN } else { p.y });
    t.floating_dropped = dropped;
    t.mesh_ms = t1.elapsed().as_secs_f64() * 1e3;
    (positions, indices, Sampled { lo, voxel, n, field })
}

/// Air, then rock, thinner than a cell is a sign the grid catches at one node and misses at the next: meshed, a crack
/// that narrow becomes a row of holes and rock that thin a flake standing off the rock or a speck in the air. Such a
/// node takes its neighbours' side, until none is left; each pass only ever turns one way, so it ends. Returns the
/// nodes it changed.
///
/// Rock thin across one axis, with rock thick across it on one side and air on the other, is the apex of an arête, not a
/// sheet: removing it would bevel every edge that runs along the grid by a cell, so it stays. A lip one node thick and
/// longer than a node is removed back to the thick rock it juts from.
fn fill_sub_cell(field: &mut [f32], n: [usize; 3], nodes: &[usize], rock: bool) -> Vec<usize> {
    let mut changed = Vec::new();
    let strides = [1, n[0], n[0] * n[1]];
    let side = |v: f32| (v < 0.0) == rock;
    let mut candidates = nodes.to_vec();
    while !candidates.is_empty() {
        let flips: Vec<(usize, f32)> = candidates
            .par_iter()
            .filter(|&&i| side(field[i]))
            .filter_map(|&i| {
                let at = [i % n[0], (i / n[0]) % n[1], i / (n[0] * n[1])];
                let inner = |axis: usize| at[axis] > 0 && at[axis] + 1 < n[axis];
                let thin = |j: usize, axis: usize| !side(field[j - strides[axis]]) && !side(field[j + strides[axis]]);
                let across: Vec<usize> = (0..3).filter(|&axis| inner(axis) && thin(i, axis)).collect();
                let keep = match across[..] {
                    // Rock thin across both level axes with nothing in the nine nodes below is the tip of a spire hanging
                    // from an overhang, a drip, which rock does not grow; it goes from the tip up to rock thick enough to
                    // hold it. A spire that leans steps aside a node at a time and still rests on one of the nine.
                    [0, 2]
                        if inner(1)
                            && (0..9)
                                .all(|k| !side(field[i - strides[1] + (k % 3) * strides[0] + (k / 3) * strides[2] - strides[0] - strides[2]])) =>
                    {
                        false
                    }
                    // Rock thin across two axes is a spire or the tip of a blade, which the mesh keeps.
                    [_, _] => rock,
                    [axis] => {
                        rock && (0..3).filter(|&o| o != axis && inner(o)).any(|o| {
                            let (a, b) = (i - strides[o], i + strides[o]);
                            let rests_on = |j: usize, open: usize| side(field[j]) && !thin(j, axis) && !side(field[open]);
                            rests_on(a, b) || rests_on(b, a)
                        })
                    }
                    _ => false,
                };
                let &axis = across.first().filter(|_| !keep)?;
                Some((i, (field[i - strides[axis]] + field[i + strides[axis]]) * 0.5))
            })
            .collect();
        candidates.clear();
        for (i, v) in flips {
            field[i] = v;
            changed.push(i);
            for stride in strides {
                candidates.extend([i.wrapping_sub(stride), i + stride].into_iter().filter(|&j| j < field.len()));
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
    }
    changed
}

// Rock tapering sharper than `WEDGE` degrees ends where it is `BREAK_CELLS` thick; a 60° arête stays whole. A cell whose
// faces close that sharp holds a tooth smaller than a node, and its vertex goes to its crossings' centroid.
const BREAK_CELLS: f32 = 2.0;
const WEDGE: f32 = 55.0;
const PROBE_CELLS: f32 = 3.0;
// No direction is further than this factor in length from the nearest of the 13 grid directions' chords.
const OBLIQUE: f32 = 1.25;
// Rock no chord crosses within the probe is at least this far, in cells, from being broken.
const DEEPEST: f32 = BREAK_CELLS - 2.0 * PROBE_CELLS;
// Two chords between faces closing sharper than `WEDGE`, this close to the thinnest such chord, this near square to each
// other, about an axis this near vertical, cross a spire.
const SPIRE_CHORD: f32 = 1.25;
const SPIRE_SQUARE: f32 = 0.3;
const SPIRE_UPRIGHT: f32 = 0.7;

/// Rock that tapers to an edge sharper than the grid can hold, or stands as a plate thinner than it, ends in a flat break
/// square to the wedge's bisector where it is `BREAK_CELLS` thick, as rock that thin breaks in nature. Each surface rock
/// node probes the 13 grid directions for chords through the rock and, for each short one, takes the faces' normals where
/// it leaves and the rock's width square to their bisector; rock narrower than the break between faces closing sharp
/// enough turns the node to air. A spire, thin in two directions square to each other about an upright axis, stays.
///
/// Returns, per rock node examined, sorted by node, its value in cells (positive: past the break) and the bisector,
/// pointing out of the rock, so crossings on a break lie on one plane.
fn break_wedges(
    field: &[f32],
    n: [usize; 3],
    nodes: &[usize],
    above_ground: impl Fn(usize) -> bool + Sync,
    many: impl Fn(&[Vec3]) -> Vec<f32> + Sync,
) -> Vec<Break> {
    let sample = |g: Vec3| -> Option<f32> {
        let base = g.floor();
        if base.cmplt(Vec3::ZERO).any() || base.x as usize + 1 >= n[0] || base.y as usize + 1 >= n[1] || base.z as usize + 1 >= n[2] {
            return None;
        }
        let f = g - base;
        let b = [base.x as usize, base.y as usize, base.z as usize];
        Some(trilinear(|dx, dy, dz| field[((b[2] + dz) * n[1] + b[1] + dy) * n[0] + b[0] + dx], f))
    };
    let directions: Vec<Vec3> =
        (14..27).map(|k| Vec3::new((k % 3) as f32 - 1.0, ((k / 3) % 3) as f32 - 1.0, (k / 9) as f32 - 1.0).normalize()).collect();
    // Where along `dir` from `at` rock gives way to air, in cells, within the probe, on the samples.
    let exit = |at: Vec3, dir: Vec3, v: f32| -> Option<f32> {
        let (mut t0, mut v0) = (0.0, v);
        for k in 1..=(PROBE_CELLS * 2.0) as usize {
            let t = k as f32 * 0.5;
            let vt = sample(at + dir * t)?;
            if vt >= 0.0 {
                let p = crossing_along(&|p| sample(p).unwrap_or(0.0), at + dir * t0, dir, t - t0, v0, vt, 0);
                return Some((p - at).dot(dir));
            }
            (t0, v0) = (t, vt);
        }
        None
    };
    // Each surface rock node that is not buried in rock, and the chords through it that the samples find.
    let probed: Vec<(usize, Vec3, Chords)> = nodes
        .par_iter()
        .filter_map(|&i| {
            // A node at zero is air.
            let mine = |j: usize| field[j] < 0.0;
            let v = field[i];
            if !mine(i) || !above_ground(i) || around(i, n).all(mine) {
                return None;
            }
            let at = Vec3::new((i % n[0]) as f32, ((i / n[0]) % n[1]) as f32, (i / (n[0] * n[1])) as f32);
            Some((i, at, directions.iter().filter_map(|&d| Some((d, exit(at, d, v)? + exit(at, -d, v)?))).collect()))
        })
        .collect();
    // A chord that may cross rock thin enough to matter is measured again on the field itself, for its faces: the samples
    // round a sharp edge and lose its faces' normals. Its two ends are found together for every such chord at once.
    let ends: Vec<(usize, Vec3, Vec3)> = probed
        .iter()
        .enumerate()
        .filter(|(_, (_, _, chords))| chords.iter().map(|c| c.1).fold(f32::MAX, f32::min) < BREAK_CELLS * OBLIQUE)
        .flat_map(|(k, (_, at, chords))| chords.iter().filter(|c| c.1 < BREAK_CELLS * OBLIQUE).flat_map(move |&(d, _)| [(k, *at, d), (k, *at, -d)]))
        .collect();
    let faces = field_faces(&many, &ends.iter().map(|e| (e.1, e.2)).collect::<Vec<_>>());
    let mut e = 0;
    let mut out: Vec<Break> = Vec::with_capacity(probed.len());
    for (k, (i, _, chords)) in probed.iter().enumerate() {
        let thinnest = chords.iter().map(|c| c.1).fold(f32::MAX, f32::min);
        if thinnest >= BREAK_CELLS * OBLIQUE {
            out.push((*i, (BREAK_CELLS - thinnest).max(DEEPEST), Vec3::ZERO));
            continue;
        }
        // Each chord that may cross rock thin enough to matter as its direction, its length, the angle its faces close at,
        // their bisector, and the rock's width at the node square to the bisector, which no grid direction measures.
        let mut thin: Vec<(Vec3, f32, f32, Vec3, f32)> = Vec::new();
        while e < ends.len() && ends[e].0 == k {
            let d = ends[e].2;
            if let (Some((ta, n1)), Some((tb, n2))) = (faces[e], faces[e + 1]) {
                let closing = (-n1.dot(n2)).clamp(-1.0, 1.0).acos();
                let (bisector, across) = ((n1 + n2).normalize_or_zero(), (n1 - n2).normalize_or_zero());
                let width = (ta + tb) * d.dot(across).abs() - (closing * 0.5).tan() * (tb - ta) * d.dot(bisector);
                thin.push((d, ta + tb, closing, bisector, width));
            }
            e += 2;
        }
        let sharp: Vec<_> = thin.iter().filter(|c| c.2 < WEDGE.to_radians()).collect();
        let sharp_thinnest = sharp.iter().map(|c| c.1).fold(f32::MAX, f32::min);
        let narrow: Vec<Vec3> = sharp.iter().filter(|c| c.1 <= SPIRE_CHORD * sharp_thinnest).map(|c| c.0).collect();
        let spire = narrow.iter().any(|a| narrow.iter().any(|b| a.dot(*b).abs() < SPIRE_SQUARE && a.cross(*b).normalize().y.abs() > SPIRE_UPRIGHT));
        let mut best = ((BREAK_CELLS - thinnest).min(0.0), Vec3::ZERO);
        for &(_, _, closing, bisector, width) in &thin {
            let value = if !spire && closing < WEDGE.to_radians() { BREAK_CELLS } else { 0.0 } - width;
            if value > best.0 {
                best = (value, bisector);
            }
        }
        out.push((*i, best.0, best.1));
    }
    out.sort_unstable_by_key(|b| b.0);
    out
}

/// A break that cuts rock loose from the ground, the stem a block stands on, is no break: each run of broken nodes next
/// to rock that no longer reaches the ground is rock again, until all rock that reached the ground still does.
/// `grounded(y, z, from, to)` says whether the run of rock nodes `from..to` along x, in row `y` up and `z` across the
/// grid, is held.
fn keep_support(
    field: &mut [f32],
    n: [usize; 3],
    breaks: &mut [Break],
    grounded: impl Fn(usize, usize, usize, usize) -> bool,
    restore: impl Fn(usize) -> f32,
) {
    let neighbours = |i: usize| six(i, n);
    // Rock this many cells across along every axis is a block the mesh keeps if it rests on other rock; less is a chip.
    const CHIP_CELLS: usize = 3;
    let rows = n[1] * n[2];
    loop {
        let broken: Vec<usize> = breaks.iter().filter(|b| b.1 > 0.0).map(|b| b.0).collect();
        if broken.is_empty() {
            return;
        }
        // Rock as runs along x, row by row, joined where they overlap the row below or behind: the pieces are joined run
        // by run, not node by node.
        let per_row: Vec<Vec<(u32, u32)>> = (0..rows)
            .into_par_iter()
            .map(|r| {
                let row = &field[r * n[0]..(r + 1) * n[0]];
                let mut out = Vec::new();
                let mut x = 0;
                while x < n[0] {
                    if row[x] < 0.0 {
                        let from = x;
                        while x < n[0] && row[x] < 0.0 {
                            x += 1;
                        }
                        out.push((from as u32, x as u32));
                    } else {
                        x += 1;
                    }
                }
                out
            })
            .collect();
        let mut start = Vec::with_capacity(rows + 1);
        start.push(0);
        for r in &per_row {
            start.push(start.last().unwrap() + r.len());
        }
        let runs: Vec<(u32, u32)> = per_row.into_iter().flatten().collect();
        let run_of = |i: usize| -> Option<u32> {
            let r = i / n[0];
            let x = (i % n[0]) as u32;
            let row = &runs[start[r]..start[r + 1]];
            let k = row.partition_point(|run| run.1 <= x);
            (k < row.len() && row[k].0 <= x).then(|| (start[r] + k) as u32)
        };
        let mut parent: Vec<u32> = (0..runs.len() as u32).collect();
        for r in 0..rows {
            for other in [(r % n[1] > 0).then(|| r - 1), (r >= n[1]).then(|| r - n[1])].into_iter().flatten() {
                let (mut a, mut b) = (start[r], start[other]);
                while a < start[r + 1] && b < start[other + 1] {
                    if runs[a].0 < runs[b].1 && runs[b].0 < runs[a].1 {
                        let (x, y) = (find(&mut parent, a as u32), find(&mut parent, b as u32));
                        parent[x as usize] = y;
                    }
                    if runs[a].1 < runs[b].1 {
                        a += 1;
                    } else {
                        b += 1;
                    }
                }
            }
        }
        let mut held = vec![false; runs.len()];
        let mut span: Vec<([usize; 3], [usize; 3])> = vec![([usize::MAX; 3], [0; 3]); runs.len()];
        for r in 0..rows {
            let (y, z) = (r % n[1], r / n[1]);
            for (k, &(from, to)) in runs.iter().enumerate().take(start[r + 1]).skip(start[r]) {
                let root = find(&mut parent, k as u32) as usize;
                held[root] |= grounded(y, z, from as usize, to as usize);
                let (lo, hi) = &mut span[root];
                for (a, (l, h)) in [(from as usize, to as usize - 1), (y, y), (z, z)].into_iter().enumerate() {
                    lo[a] = lo[a].min(l);
                    hi[a] = hi[a].max(h);
                }
            }
        }
        // Loose rock too small to stand as a block is dropped from the mesh anyway, as a chip.
        for k in 0..runs.len() {
            if parent[k] == k as u32 && !held[k] {
                let (lo, hi) = span[k];
                held[k] = (0..3).any(|a| hi[a] - lo[a] < CHIP_CELLS);
            }
        }
        // Broken nodes joined into runs; a run touching loose rock is restored whole.
        let mut run: Vec<u32> = (0..broken.len() as u32).collect();
        for (k, &i) in broken.iter().enumerate() {
            for j in neighbours(i).filter(|&j| j < i) {
                if let Ok(m) = broken.binary_search(&j) {
                    let (x, y) = (find(&mut run, k as u32), find(&mut run, m as u32));
                    run[x as usize] = y;
                }
            }
        }
        let mut loose_runs = vec![false; broken.len()];
        for (k, &i) in broken.iter().enumerate() {
            if neighbours(i).any(|j| run_of(j).is_some_and(|piece| !held[find(&mut parent, piece) as usize])) {
                let r = find(&mut run, k as u32);
                loose_runs[r as usize] = true;
            }
        }
        let restored: Vec<usize> = (0..broken.len()).filter(|&k| loose_runs[find(&mut run, k as u32) as usize]).map(|k| broken[k]).collect();
        if restored.is_empty() {
            return;
        }
        for b in breaks.iter_mut().filter(|b| restored.binary_search(&b.0).is_ok()) {
            field[b.0] = restore(b.0);
            b.1 = -b.1;
        }
    }
}

// Rock this low, in metres, stands on the ground.
pub(crate) const GROUNDED: f32 = 0.3;

pub(crate) fn find(p: &mut [u32], mut x: u32) -> u32 {
    while p[x as usize] != x {
        p[x as usize] = p[p[x as usize] as usize];
        x = p[x as usize];
    }
    x
}

// A crossing's normal is taken this close to it, in cells, so one near a crease sees only its own face.
const GRADIENT_STEP: f32 = 0.01;
// How strongly a vertex is held to its crossings' centroid, per crossing, against 1 for each crossing's plane: a direction
// the planes barely constrain stays central. On rough rock a weaker pull lets neighbouring vertices cross each other: at
// 0.01 a columns mesh has ten times the crossing triangles.
const PULL: f32 = 0.06;
const SOLVE_SWEEPS: usize = 32;
const CROSSING_STEPS: usize = 4;
// The pull while looking for the point where the faces meet, how far past the cell it may lie, and how near every plane
// passes to it, in cells.
const APEX_PULL: f32 = 0.01;
const MARGIN: f32 = 0.5;
const MEETING: f32 = 0.04;
// A face turned further than this from the first face of a vertex's group starts a group of its own.
const CREASE_COS: f32 = 0.8;

// Where a sign change lies between two samples `a` and `b` a span apart: regula falsi, halving the value at a stuck end
// (the Illinois variant), so a curved field still closes in from both sides.
#[derive(Clone, Copy)]
struct Bracket {
    t0: f32,
    f0: f32,
    t1: f32,
    f1: f32,
    side: i8,
}

impl Bracket {
    fn new(span: f32, a: f32, b: f32) -> Self {
        Bracket { t0: 0.0, f0: a, t1: span, f1: b, side: 0 }
    }

    fn guess(&self) -> f32 {
        self.t0 + (self.t1 - self.t0) * self.f0 / (self.f0 - self.f1)
    }

    fn take(&mut self, t: f32, ft: f32) {
        if (ft < 0.0) == (self.f0 < 0.0) {
            (self.t0, self.f0) = (t, ft);
            if self.side == -1 {
                self.f1 *= 0.5;
            }
            self.side = -1;
        } else {
            (self.t1, self.f1) = (t, ft);
            if self.side == 1 {
                self.f0 *= 0.5;
            }
            self.side = 1;
        }
    }
}

fn crossing_along(eval: &(impl Fn(Vec3) -> f32 + Sync), from: Vec3, dir: Vec3, span: f32, a: f32, b: f32, steps: usize) -> Vec3 {
    let mut br = Bracket::new(span, a, b);
    for _ in 0..steps {
        let t = br.guess();
        br.take(t, eval(from + dir * t));
    }
    from + dir * br.guess()
}

/// `crossing_along` for many edges (from, dir, span, a, b, steps), each step's samples taken together.
fn crossings_along(many: &impl Fn(&[Vec3]) -> Vec<f32>, edges: &[(Vec3, Vec3, f32, f32, f32, usize)]) -> Vec<Vec3> {
    let mut brackets: Vec<Bracket> = edges.iter().map(|&(_, _, span, a, b, _)| Bracket::new(span, a, b)).collect();
    for step in 0..edges.iter().map(|e| e.5).max().unwrap_or(0) {
        let live: Vec<usize> = (0..edges.len()).filter(|&k| edges[k].5 > step).collect();
        let ts: Vec<f32> = live.iter().map(|&k| brackets[k].guess()).collect();
        let points: Vec<Vec3> = live.iter().zip(&ts).map(|(&k, &t)| edges[k].0 + edges[k].1 * t).collect();
        for ((&k, &t), ft) in live.iter().zip(&ts).zip(many(&points)) {
            brackets[k].take(t, ft);
        }
    }
    edges.iter().zip(&brackets).map(|(e, br)| e.0 + e.1 * br.guess()).collect()
}

/// Where rock gives way to air along each ray (from, direction) within the probe, on the field itself: how far, and the
/// field's normal there; none where no face is found. The rays' samples are taken together, a step at a time.
fn field_faces(many: &impl Fn(&[Vec3]) -> Vec<f32>, rays: &[(Vec3, Vec3)]) -> Vec<Option<(f32, Vec3)>> {
    let start = many(&rays.iter().map(|r| r.0).collect::<Vec<_>>());
    let mut last: Vec<(f32, f32)> = start.iter().map(|&v| (0.0, v)).collect();
    let mut found: Vec<Option<(f32, f32)>> = vec![None; rays.len()];
    for k in 1..=(PROBE_CELLS * 2.0) as usize {
        let t = k as f32 * 0.5;
        let live: Vec<usize> = (0..rays.len()).filter(|&r| found[r].is_none()).collect();
        let values = many(&live.iter().map(|&r| rays[r].0 + rays[r].1 * t).collect::<Vec<_>>());
        for (&r, vt) in live.iter().zip(values) {
            if vt >= 0.0 {
                found[r] = Some((t, vt));
            } else {
                last[r] = (t, vt);
            }
        }
    }
    let hit: Vec<usize> = (0..rays.len()).filter(|&r| found[r].is_some()).collect();
    let edges: Vec<_> = hit
        .iter()
        .map(|&r| {
            let ((from, dir), (t0, v0), (t, vt)) = (rays[r], last[r], found[r].expect("a hit"));
            (from + dir * t0, dir, t - t0, v0, vt, CROSSING_STEPS)
        })
        .collect();
    let along: Vec<f32> = crossings_along(many, &edges).iter().zip(&hit).map(|(&p, &r)| (p - rays[r].0).dot(rays[r].1)).collect();
    let normals = gradients(many, &hit.iter().zip(&along).map(|(&r, &t)| rays[r].0 + rays[r].1 * t).collect::<Vec<_>>(), GRADIENT_STEP);
    let mut faces = vec![None; rays.len()];
    for ((&r, &t), (g, _)) in hit.iter().zip(&along).zip(normals) {
        faces[r] = g.try_normalize().map(|n| (t, n));
    }
    faces
}

/// `gradient` at many points, their samples taken together.
/// At each point, four times `h` times the field's gradient, and the field there, from four samples `h` off along each axis.
pub(crate) fn gradients(many: &impl Fn(&[Vec3]) -> Vec<f32>, points: &[Vec3], h: f32) -> Vec<(Vec3, f32)> {
    let probes: Vec<Vec3> = points.iter().flat_map(|&p| TETRAHEDRON.map(|o| p + o * h)).collect();
    many(&probes)
        .chunks(4)
        .map(|v| {
            let mut g = Vec3::ZERO;
            for k in 0..4 {
                g += TETRAHEDRON[k] * v[k];
            }
            (g, v.iter().sum::<f32>() * 0.25)
        })
        .collect()
}

/// Dual contouring: the vertex goes to the point nearest every tangent plane through the edge crossings, so in a cell
/// that a ridge or corner passes through it sits on it rather than on the crossings' average, which rounds it off. The
/// second number, 0 on a flat face and rising with the turn between faces, picks how quads are cut.
fn feature_point(planes: &[(Vec3, Vec3)]) -> (Vec3, f32) {
    let count = planes.len() as f32;
    let centroid = planes.iter().map(|p| p.0).sum::<Vec3>() / count;
    let sharpest = WEDGE.to_radians().cos();
    if planes.iter().any(|a| planes.iter().any(|b| -a.1.dot(b.1) > sharpest)) {
        return (centroid, 0.0);
    }
    let sharp = 1.0 - planes.iter().map(|p| p.1).sum::<Vec3>().length() / count;
    let mut ata = glam::Mat3::ZERO;
    let mut atb = Vec3::ZERO;
    for &(q, n) in planes {
        ata += glam::Mat3::from_cols(n * n.x, n * n.y, n * n.z);
        atb += n * n.dot(q - centroid);
    }
    let pulled = |pull: f32| ata + glam::Mat3::from_diagonal(Vec3::splat(pull * count));
    let apex = centroid + pulled(APEX_PULL).inverse() * atb;
    let near = apex.cmpge(Vec3::splat(-MARGIN)).all() && apex.cmple(Vec3::splat(1.0 + MARGIN)).all();
    if near && planes.iter().all(|&(q, n)| n.dot(apex - q).abs() < MEETING) {
        return (apex, sharp);
    }
    // Clamping the free optimum to the cell would not give the best point in it; descending one coordinate at a time
    // inside the cell does, since the pull makes the error strictly convex.
    let a = pulled(PULL);
    let mut x = Vec3::ZERO;
    for _ in 0..SOLVE_SWEEPS {
        for k in 0..3 {
            let rest = a.col(k).dot(x) - a.col(k)[k] * x[k];
            x[k] = ((atb[k] - rest) / a.col(k)[k]).clamp(-centroid[k], 1.0 - centroid[k]);
        }
    }
    (centroid + x, sharp)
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
// crack. A chip or a sliver, less than two rests thick along any axis, is no block: it
// rests on nothing.
fn drop_floating(positions: Vec<Vec3>, indices: Vec<u32>, rest: f32, height: impl Fn(Vec3) -> f32) -> (Vec<Vec3>, Vec<u32>, usize) {
    let mut parent: Vec<u32> = (0..positions.len() as u32).collect();
    fn join(p: &mut [u32], a: u32, b: u32) {
        let (a, b) = (find(p, a), find(p, b));
        p[b as usize] = a;
    }
    fn lowest_of(parent: &mut [u32], positions: &[Vec3], height: &impl Fn(Vec3) -> f32) -> Vec<f32> {
        let mut lowest = vec![f32::MAX; positions.len()];
        for (i, p) in positions.iter().enumerate() {
            let root = find(parent, i as u32) as usize;
            lowest[root] = lowest[root].min(height(*p));
        }
        lowest
    }
    for t in indices.chunks(3) {
        join(&mut parent, t[0], t[1]);
        join(&mut parent, t[0], t[2]);
    }
    let mut lowest = lowest_of(&mut parent, &positions, &height);
    let mut span = vec![(Vec3::MAX, Vec3::MIN); positions.len()];
    for (i, p) in positions.iter().enumerate() {
        let s = &mut span[find(&mut parent, i as u32) as usize];
        *s = (s.0.min(*p), s.1.max(*p));
    }
    let chip: Vec<bool> = (0..positions.len() as u32)
        .map(|i| {
            let (lo, hi) = span[find(&mut parent, i) as usize];
            (hi - lo).min_element() < 2.0 * rest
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
        lowest = lowest_of(&mut parent, &positions, &height);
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

    /// Skipping the blocks a field's bound rules out loses no surface: every kind's mesh, seeds 0 to 2 at every stage,
    /// is the same to the bit as the one made from the field sampled exactly at every node.
    #[test]
    fn skipping_blocks_by_the_bound_loses_no_surface() {
        use crate::Kind;
        let mut differ = Vec::new();
        for kind in Kind::ALL {
            for seed in 0..3 {
                let f = Formation::of_kind(kind, seed);
                let voxel = if kind == Kind::Columns { 0.3 } else { 0.15 };
                for stage in Stage::ALL {
                    let ([skipping, every], same) = samples_both_ways(&f, voxel, stage, Sampler::Cpu);
                    println!("{kind:?} seed {seed} {stage:?}: {skipping} of {every} samples");
                    if !same {
                        differ.push(format!("{kind:?} seed {seed} {stage:?}"));
                    }
                }
            }
        }
        assert!(differ.is_empty(), "{differ:#?}");
    }

    fn block(y: f32) -> [Vec3; 4] {
        [Vec3::new(0.0, y, 0.0), Vec3::new(1.0, y, 0.0), Vec3::new(0.0, y, 1.0), Vec3::new(2.0, y + 0.5, 2.0)]
    }

    fn faces_of(pieces: u32) -> Vec<u32> {
        (0..pieces).flat_map(|k| [0, 1, 2, 0, 1, 3].map(|v| 4 * k + v)).collect()
    }

    #[test]
    fn a_piece_stays_only_if_it_reaches_the_ground_or_rests_on_rock_that_does() {
        let rest = 0.2;
        let heights = [0.25, 0.25 + 0.9 * rest, 0.25 + 1.8 * rest, 2.0, 2.0 + 0.9 * rest, 5.0];
        let positions: Vec<Vec3> = heights.iter().flat_map(|&y| block(y)).collect();
        let (kept, indices, dropped) = drop_floating(positions, faces_of(6), rest, |p| p.y);
        let left: Vec<f32> = kept.iter().step_by(4).map(|p| p.y).collect();
        assert_eq!(left, heights[..3]);
        assert_eq!(indices, faces_of(3));
        assert_eq!(dropped, 2);
    }

    // Off a corner or an arête by what the pull to the centroid costs, and no more.
    const NEAR: f32 = 0.05;

    #[test]
    fn a_cell_holding_a_corner_puts_its_vertex_on_the_corner_and_a_flat_cell_keeps_it_central() {
        let corner = Vec3::new(0.3, 0.6, 0.45);
        let planes: Vec<(Vec3, Vec3)> =
            [Vec3::X, Vec3::Y, Vec3::Z].iter().flat_map(|&axis| [0.1, 0.9].map(|t| (corner + (Vec3::ONE - axis) * (t - 0.5) * 0.4, axis))).collect();
        let (at, sharp) = feature_point(&planes);
        assert!(at.distance(corner) < NEAR, "{at:?}");
        assert!(sharp > 0.4);
        let turn = glam::Mat3::from_euler(glam::EulerRot::XYZ, 0.4, 0.7, -0.3);
        let oblique: Vec<(Vec3, Vec3)> = planes.iter().map(|&(q, n)| (corner + turn * (q - corner) * 0.5, turn * n)).collect();
        let (at, _) = feature_point(&oblique);
        assert!(at.distance(corner) < NEAR, "an oblique corner lands at {at:?}");
        let ridge: Vec<(Vec3, Vec3)> = planes.iter().copied().filter(|p| p.1 != Vec3::Z).collect();
        let (at, sharp) = feature_point(&ridge);
        assert!(at.truncate().distance(corner.truncate()) < NEAR, "{at:?}");
        assert!((0.2..0.4).contains(&sharp) && (at.z - 0.45).abs() < 0.25, "an arête: {at:?} sharpness {sharp}");
        let flat: Vec<(Vec3, Vec3)> =
            [Vec3::new(0.0, 0.4, 0.0), Vec3::new(1.0, 0.4, 0.0), Vec3::new(0.0, 0.4, 1.0), Vec3::new(1.0, 0.4, 1.0)].map(|q| (q, Vec3::Y)).to_vec();
        let (at, sharp) = feature_point(&flat);
        assert!(at.distance(Vec3::new(0.5, 0.4, 0.5)) < 1e-4, "{at:?}");
        assert!(sharp < 1e-4);
    }

    // Two clean faces meet a third of a cell past the cell's top.
    #[test]
    fn a_vertex_goes_to_an_apex_just_past_its_cell() {
        let apex = Vec3::new(0.5, 1.3, 0.5);
        let planes: Vec<(Vec3, Vec3)> = [-1.0f32, 1.0]
            .iter()
            .flat_map(|&side| [0.0, 1.0].map(|z| (Vec3::new(0.5 + side * 0.5, 0.8, z), Vec3::new(side, 1.0, 0.0).normalize())))
            .collect();
        let (at, _) = feature_point(&planes);
        assert!(at.distance(apex) < NEAR, "the vertex is at {at:?}, not {apex:?}");
    }

    // Two rough faces lean together past the cell's top, no two of their planes through one point. No point of the cell, on
    // a grid of 21³, fits their planes and the pull better than the vertex.
    #[test]
    fn a_vertex_whose_planes_disagree_goes_to_the_best_point_inside_its_cell() {
        let normals = [Vec3::new(0.8, 0.6, 0.1).normalize(), Vec3::new(-0.7, 0.6, 0.3).normalize()];
        let planes = [
            (Vec3::new(0.9, 0.8, 0.0), normals[0]),
            (Vec3::new(1.0, 0.9, 0.3), normals[0]),
            (Vec3::new(0.2, 0.95, 1.0), normals[1]),
            (Vec3::new(0.0, 0.95, 0.9), normals[1]),
        ];
        let centroid = planes.iter().map(|p| p.0).sum::<Vec3>() / 4.0;
        let error = |x: Vec3| planes.iter().map(|&(q, n)| n.dot(x - q).powi(2)).sum::<f32>() + PULL * 4.0 * x.distance_squared(centroid);
        let (at, _) = feature_point(&planes);
        assert!(at.cmpge(Vec3::ZERO).all() && at.cmple(Vec3::ONE).all(), "{at:?} is outside the cell");
        assert!(at.max_element() == 1.0, "the planes meet inside the cell: {at:?}");
        let best =
            (0..21 * 21 * 21).map(|i| error(Vec3::new((i % 21) as f32, (i / 21 % 21) as f32, (i / 441) as f32) / 20.0)).fold(f32::MAX, f32::min);
        assert!(error(at) <= best + 1e-5, "{at:?} errs by {}, the best grid point by {best}", error(at));
    }

    #[test]
    fn a_cell_whose_faces_close_under_55_degrees_keeps_its_vertex_at_the_centroid() {
        let apex = Vec3::new(0.4, 0.8, 0.5);
        for (inside, blunt) in [(50f32, true), (60.0, false)] {
            let half = (inside * 0.5).to_radians();
            let planes: Vec<(Vec3, Vec3)> = [-1.0f32, 1.0]
                .iter()
                .flat_map(|&side| {
                    let down = Vec3::new(side * half.sin(), -half.cos(), 0.0);
                    let out = Vec3::new(side * half.cos(), half.sin(), 0.0);
                    [0.2, 0.8].map(|z| (apex + down * 0.5 + Vec3::Z * (z - 0.5), out))
                })
                .collect();
            let centroid = planes.iter().map(|p| p.0).sum::<Vec3>() / planes.len() as f32;
            let (at, _) = feature_point(&planes);
            let landed = if blunt { centroid } else { Vec3::new(apex.x, apex.y, at.z) };
            assert!(at.distance(landed) < NEAR, "faces closing at {inside}°: the vertex is at {at:?}, not {landed:?}");
        }
    }

    #[test]
    fn a_standing_plate_breaks_off_while_a_post_and_a_block_on_a_stem_stay() {
        let cell = 0.06;
        let slab = |p: Vec3, lo: Vec3, hi: Vec3| (lo - p).max(p - hi).max_element();
        let base = |p: Vec3| slab(p, Vec3::new(-1.1, -1.0, -1.1), Vec3::new(1.1, 0.4, 1.1));
        let thick = 1.6 * cell;
        let plate = |p: Vec3| slab(p, Vec3::new(-0.6, 0.0, -0.013), Vec3::new(0.6, 1.4, -0.013 + thick));
        let post = |p: Vec3| slab(p, Vec3::new(0.807, 0.0, 0.507), Vec3::new(0.807 + thick, 1.4, 0.507 + thick));
        let stem = |p: Vec3| slab(p, Vec3::new(-0.6, 0.0, 0.707), Vec3::new(0.2, 0.9, 0.707 + thick));
        let block = |p: Vec3| slab(p, Vec3::new(-0.6, 0.9, 0.5), Vec3::new(0.2, 1.4, 1.0));
        let field = |p: Vec3| base(p).min(plate(p)).min(post(p)).min(stem(p)).min(block(p));
        let (positions, ..) = contour(
            &field,
            Bulk::Cpu(core::marker::PhantomData),
            Vec3::new(-1.2, -0.1, -1.2),
            Vec3::new(1.2, 1.6, 1.2),
            cell,
            1.0,
            false,
            &mut Timings::default(),
        );
        let top = |inside: &dyn Fn(Vec3) -> f32| positions.iter().filter(|&&p| inside(p) < 2.0 * cell).map(|p| p.y).fold(f32::MIN, f32::max);
        let plate_top = top(&|p| plate(p).max(-base(p) - 2.0 * cell));
        assert!(plate_top < 0.4 + 2.5 * cell, "a plate {thick} m thick still stands {plate_top} m high");
        assert!(top(&post) > 1.4 - cell, "a post {thick} m across is cut to {} m", top(&post));
        assert!(top(&block) > 1.4 - cell, "a block on a {thick} m stem is gone: the top is {} m", top(&block));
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
    fn a_spire_hanging_from_an_overhang_goes_and_the_overhang_stays() {
        let n = [9, 9, 9];
        let at = |x: usize, y: usize, z: usize| (z * n[1] + y) * n[0] + x;
        let mut field = vec![1.0f32; 9 * 9 * 9];
        for x in 0..9 {
            for z in 0..9 {
                for y in 6..9 {
                    field[at(x, y, z)] = -1.0;
                }
            }
        }
        for y in 2..6 {
            field[at(4, y, 4)] = -1.0;
        }
        let all: Vec<usize> = (0..field.len()).collect();
        fill_sub_cell(&mut field, n, &all, true);
        assert!((2..6).all(|y| field[at(4, y, 4)] > 0.0), "the drip is gone");
        assert_eq!(field.iter().filter(|v| **v < 0.0).count(), 9 * 9 * 3, "the overhang stays whole");

        let mut field = vec![1.0f32; 9 * 9 * 9];
        for y in 0..4 {
            field[at(4, y, 4)] = -1.0;
        }
        for y in 4..7 {
            field[at(5, y, 4)] = -1.0;
        }
        fill_sub_cell(&mut field, n, &all, true);
        assert_eq!(field.iter().filter(|v| **v < 0.0).count(), 7, "a spire that leans stays whole");
    }

    #[test]
    fn resting_is_measured_not_binned_and_a_sliver_rests_on_nothing() {
        let rest = 0.2;
        let positions: Vec<Vec3> = [0.1, 0.1 + 1.1 * rest].iter().flat_map(|&y| block(y)).collect();
        assert_eq!(drop_floating(positions, faces_of(2), rest, |p| p.y).2, 1);
        let mut positions = block(0.25).to_vec();
        positions.extend(block(0.25 + 0.9 * rest).map(|p| Vec3::new(p.x, p.y, p.z * 0.1)));
        assert_eq!(drop_floating(positions, faces_of(2), rest, |p| p.y).2, 1, "a sliver 0.2 m thick rests on nothing");
    }

    // The nearest hit along the line from `from` in `dir`.
    fn cast(positions: &[Vec3], indices: &[u32], from: Vec3, dir: Vec3) -> Option<f32> {
        indices.chunks(3).filter_map(|t| crate::thin::hit([0, 1, 2].map(|k| positions[t[k] as usize]), from, dir)).min_by(f32::total_cmp)
    }

    #[test]
    fn two_planes_meet_in_a_crease_at_any_cell() {
        let voxel = 0.3;
        for (turn, tilt) in [(90f32, 0.3f32), (60.0, 0.7), (120.0, 1.1)] {
            let half = (turn * 0.5).to_radians();
            let frame = glam::Mat3::from_euler(glam::EulerRot::XYZ, 0.37, tilt, 0.21);
            let (n1, n2) = (frame * Vec3::new(half.sin(), half.cos(), 0.0), frame * Vec3::new(-half.sin(), half.cos(), 0.0));
            let (along, up, across) = (frame * Vec3::Z, frame * Vec3::Y, frame * Vec3::X);
            let c = Vec3::new(0.013, 0.071, -0.029);
            let field = |p: Vec3| (p - c).dot(n1).max((p - c).dot(n2)).max((p - c).length() - 2.0);
            let (positions, indices, _) = contour(
                &field,
                Bulk::Cpu(core::marker::PhantomData),
                Vec3::splat(-2.5),
                Vec3::splat(2.5),
                voxel,
                1.0,
                false,
                &mut Timings::default(),
            );
            let (mut depth, mut width) = (0.0f32, 0.0f32);
            for k in -4..=4 {
                let on = c + along * (k as f32 * 0.11);
                let below: Vec<(f32, f32)> = (-60..=60)
                    .map(|i| {
                        let s = i as f32 * 0.025 * voxel;
                        let hit = cast(&positions, &indices, on + across * s + up, -up).expect("the ray meets the rock");
                        (s, hit - 1.0 - s.abs() * half.tan())
                    })
                    .collect();
                depth = depth.max(below.iter().map(|b| b.1).fold(0.0, f32::max));
                let cut: Vec<f32> = below.iter().filter(|b| b.1 > 0.01 * voxel).map(|b| b.0).collect();
                width = width.max(cut.iter().copied().fold(f32::MIN, f32::max) - cut.iter().copied().fold(f32::MAX, f32::min));
            }
            let proud = positions.iter().filter(|p| (**p - c).length() < 1.5).map(|p| field(*p)).fold(0.0f32, f32::max);
            println!(
                "faces turning {turn}° at a {voxel} m cell: the crease is cut at most {:.3} cells deep and {:.2} wide, no vertex stands more than {:.3} proud",
                depth / voxel,
                width.max(0.0) / voxel,
                proud / voxel
            );
            assert!(depth < 0.15 * voxel && width < 1.1 * voxel, "faces turning {turn}°: cut {depth} m deep and {width} m wide");
            assert!(proud < 0.1 * voxel, "faces turning {turn}°: a vertex stands {proud} m proud");
        }
    }
}
