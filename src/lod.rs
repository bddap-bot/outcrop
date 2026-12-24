use crate::mesh::{gradients, shade, Bulk};
use crate::{generate, Formation, Mesh, Sampled, Sampler, Stage, Timings, Vertex};
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use std::collections::{HashMap, VecDeque};

/// One level of detail. Level 0 is the full mesh and carries no map; each level after it is the last with a quarter of
/// its triangles, as if meshed at twice the cell, unwrapped onto maps baked from the field.
pub struct Level {
    /// The cell whose grid would mesh about as many triangles.
    pub cell: f32,
    pub mesh: Mesh,
    pub maps: Option<Maps>,
}

/// Where a lighter level's vertices lie on its maps, and what the full surface is at each texel, rows from the top.
pub struct Maps {
    pub uv: Vec<[f32; 2]>,
    /// Per vertex, the direction `uv.x` grows along the surface, and as `w` the sign that turns `normal × tangent` into
    /// the direction a map's green grows (towards the image's top).
    pub tangent: Vec<[f32; 4]>,
    pub size: u32,
    /// The normal in tangent space: red along the tangent, green along the bitangent, blue out of the surface.
    pub normal: Vec<[u8; 3]>,
    /// `Vertex::color`: the rock's colour, and its occlusion as alpha.
    pub colour: Vec<[u8; 4]>,
}

// Texels around each chart that only its dilation fills, so filtering does not reach the next chart.
const GUTTER: f32 = 2.0;
// Rows of four-byte texels are read back from a GPU only in multiples of this many.
const ROW: f32 = 64.0;
// A chart takes in a triangle whose normal lies within this cosine of the normal of the triangle it starts at, onto
// whose plane it is projected: within 40° the projection stretches a texel by less than a third.
const CHART_COS: f32 = 0.766;
// How far, in cells, a chart grows from the triangle it starts at: a long curved chart's box is mostly empty.
const CHART_REACH: f32 = 16.0;

/// `count` levels of `f` at `stage` from the full mesh at `voxel`, level k ≥ 1 with maps `map` texels square at
/// level 1, halved with each level after it, as a level meant for twice the distance needs half the texels. Also
/// returns the full mesh's sampled field and timings, the lighter levels' in `levels_ms`.
pub fn levels(f: &Formation, voxel: f32, count: u32, map: u32, stage: Stage, sampler: Sampler) -> (Vec<Level>, Sampled, Timings) {
    assert!(count >= 1, "level 0 is the full mesh");
    let (full, sampled, mut timings) = generate(f, voxel, stage, sampler);
    let t = std::time::Instant::now();
    let bulk = Bulk::of(sampler, f, stage);
    let many = |points: &[Vec3]| bulk.at(&|p| f.eval(p, stage), points);
    let surface = |points: &[Vec3]| shade(f, stage, bulk, &sampled, points, 0.5 * voxel);
    let mut out = Vec::new();
    let mut last = unburied(&full, f.bounds().0.y + voxel);
    for k in 1..count {
        let cell = voxel * (1u32 << k) as f32;
        last = decimate(&last, last.triangles() / 4, false);
        let size = (map >> (k - 1)).max(16);
        let (mesh, uv, tangent, _) = unwrap(&last, Fit::Across(size), CHART_REACH * cell);
        let maps = bake(&many, &surface, &mesh, uv, tangent, size, voxel, cell);
        out.push(Level { cell, mesh, maps: Some(maps) });
    }
    timings.levels_ms = t.elapsed().as_secs_f64() * 1e3;
    out.insert(0, Level { cell: voxel, mesh: full, maps: None });
    (out, sampled, timings)
}

/// The mesh without the floor that closes it under the ground, which no one sees: triangles facing down with every
/// corner below `floor`.
pub fn unburied(mesh: &Mesh, floor: f32) -> Mesh {
    let at = |i: u32| Vec3::from(mesh.vertices[i as usize].pos);
    let indices = mesh
        .indices
        .chunks(3)
        .filter(|t| {
            let [a, b, c] = [0, 1, 2].map(|k| at(t[k]));
            !(a.y.max(b.y).max(c.y) < floor && (b - a).cross(c - a).y < 0.0)
        })
        .flatten()
        .copied()
        .collect();
    Mesh { vertices: mesh.vertices.clone(), indices }
}

// How much an edge's length counts beside its planes' error: enough to order a flat, too little to sway a crease.
const SHORT: f64 = 1e-3;

/// A plane's squared distance as a symmetric 4×4 matrix (Garland and Heckbert's quadric), by its upper triangle.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);

impl Quadric {
    fn plane(n: Vec3, p: Vec3, weight: f64) -> Self {
        let [a, b, c] = n.as_dvec3().to_array();
        let d = -n.as_dvec3().dot(p.as_dvec3());
        Quadric([a * a, a * b, a * c, a * d, b * b, b * c, b * d, c * c, c * d, d * d].map(|v| v * weight))
    }

    fn add(&mut self, o: &Quadric) {
        for (a, b) in self.0.iter_mut().zip(o.0) {
            *a += b;
        }
    }

    fn at(&self, p: Vec3) -> f64 {
        let [x, y, z] = p.as_dvec3().to_array();
        let q = &self.0;
        q[0] * x * x
            + 2.0 * q[1] * x * y
            + 2.0 * q[2] * x * z
            + 2.0 * q[3] * x
            + q[4] * y * y
            + 2.0 * q[5] * y * z
            + 2.0 * q[6] * y
            + q[7] * z * z
            + 2.0 * q[8] * z
            + q[9]
    }
}

/// The mesh cut to about `target` triangles by collapsing, cheapest first, the edge whose merged vertex strays least
/// from the planes of the faces it gathered (Garland and Heckbert, 1997). The vertex goes to one end or the middle,
/// keeping the attributes of the nearer end. Open edges hold planes across
/// them, or with `rim` stay as they are, however many are left, so what is left never laps over a mesh that filled the opening. No collapse
/// folds a face over or pinches the surface. Normals are the faces' around each vertex.
pub(crate) fn decimate(mesh: &Mesh, target: usize, rim: bool) -> Mesh {
    let mut welded: HashMap<[u32; 3], u32> = HashMap::new();
    let mut vertices: Vec<Vertex> = Vec::new();
    let place: Vec<u32> = mesh
        .vertices
        .iter()
        .map(|v| {
            *welded.entry(v.pos.map(f32::to_bits)).or_insert_with(|| {
                vertices.push(*v);
                (vertices.len() - 1) as u32
            })
        })
        .collect();
    let mut faces: Vec<[u32; 3]> =
        mesh.indices.chunks(3).map(|t| [0, 1, 2].map(|k| place[t[k] as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]).collect();
    let mut pos: Vec<Vec3> = vertices.iter().map(|v| Vec3::from(v.pos)).collect();
    let mut quadric = vec![Quadric::default(); pos.len()];
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); pos.len()];
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    for (f, t) in faces.iter().enumerate() {
        let n = (pos[t[1] as usize] - pos[t[0] as usize]).cross(pos[t[2] as usize] - pos[t[0] as usize]);
        let q = Quadric::plane(n.normalize_or_zero(), pos[t[0] as usize], 0.5 * n.length() as f64);
        for k in 0..3 {
            quadric[t[k] as usize].add(&q);
            around[t[k] as usize].push(f as u32);
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut held = vec![false; pos.len()];
    for (f, t) in faces.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if edges[&(a.min(b), a.max(b))] == 1 {
                let (pa, pb) = (pos[a as usize], pos[b as usize]);
                let n = (pb - pa).cross(face_normal(&pos, &faces[f])).normalize_or_zero();
                let q = Quadric::plane(n, pa, 10.0 * pa.distance_squared(pb) as f64);
                quadric[a as usize].add(&q);
                quadric[b as usize].add(&q);
                held[a as usize] = rim;
                held[b as usize] = rim;
            }
        }
    }
    let mut alive = vec![true; faces.len()];
    let mut version = vec![0u32; pos.len()];
    let mut live = faces.len();
    let best = |q: &Quadric, a: u32, b: u32, pos: &[Vec3], held: &[bool]| {
        let (pa, pb) = (pos[a as usize], pos[b as usize]);
        let places = match (held[a as usize], held[b as usize]) {
            (true, _) => [pa; 3],
            (_, true) => [pb; 3],
            _ => [pa, pb, 0.5 * (pa + pb)],
        };
        places.into_iter().map(|p| (q.at(p).max(0.0), p)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
    };
    let mut heap = std::collections::BinaryHeap::new();
    let push = |heap: &mut std::collections::BinaryHeap<_>, a: u32, b: u32, quadric: &[Quadric], pos: &[Vec3], held: &[bool], version: &[u32]| {
        if held[a as usize] && held[b as usize] {
            return;
        }
        let mut q = quadric[a as usize];
        q.add(&quadric[b as usize]);
        let (cost, _) = best(&q, a, b, pos, held);
        // Where planes cost nothing, as on a flat, the shortest edge goes first, so no vertex gathers a fan.
        let cost = cost + SHORT * (pos[a as usize].distance_squared(pos[b as usize]) as f64).powi(2);
        heap.push(std::cmp::Reverse((cost.to_bits(), a, b, version[a as usize], version[b as usize])));
    };
    for &(a, b) in edges.keys() {
        push(&mut heap, a, b, &quadric, &pos, &held, &version);
    }
    let ring = |v: u32, around: &[Vec<u32>], faces: &[[u32; 3]], alive: &[bool]| -> Vec<u32> {
        let mut r: Vec<u32> =
            around[v as usize].iter().filter(|&&f| alive[f as usize]).flat_map(|&f| faces[f as usize]).filter(|&u| u != v).collect();
        r.sort_unstable();
        r.dedup();
        r
    };
    while live > target {
        let Some(std::cmp::Reverse((_, a, b, va, vb))) = heap.pop() else { break };
        if version[a as usize] != va || version[b as usize] != vb {
            continue;
        }
        let (ra, rb) = (ring(a, &around, &faces, &alive), ring(b, &around, &faces, &alive));
        if !ra.contains(&b) {
            continue;
        }
        let shared = around[a as usize].iter().filter(|&&f| alive[f as usize] && faces[f as usize].contains(&b)).count();
        if ra.iter().filter(|u| rb.binary_search(u).is_ok()).count() != shared {
            continue;
        }
        let mut q = quadric[a as usize];
        q.add(&quadric[b as usize]);
        let (_, p) = best(&q, a, b, &pos, &held);
        let folds = [a, b].iter().any(|&v| {
            around[v as usize].iter().filter(|&&f| alive[f as usize] && !(faces[f as usize].contains(&a) && faces[f as usize].contains(&b))).any(
                |&f| {
                    let before = face_normal(&pos, &faces[f as usize]);
                    let moved = faces[f as usize].map(|u| if u == a || u == b { u32::MAX } else { u });
                    let at = |u: u32| if u == u32::MAX { p } else { pos[u as usize] };
                    let after = (at(moved[1]) - at(moved[0])).cross(at(moved[2]) - at(moved[0])).normalize_or_zero();
                    after.dot(before) < 0.2
                },
            )
        });
        if folds {
            continue;
        }
        if pos[b as usize].distance_squared(p) < pos[a as usize].distance_squared(p) {
            vertices[a as usize] = vertices[b as usize];
        }
        pos[a as usize] = p;
        held[a as usize] |= held[b as usize];
        quadric[a as usize] = q;
        let moved = std::mem::take(&mut around[b as usize]);
        for &f in &moved {
            if !alive[f as usize] {
                continue;
            }
            if faces[f as usize].contains(&a) {
                alive[f as usize] = false;
                live -= 1;
            } else {
                for u in faces[f as usize].iter_mut() {
                    if *u == b {
                        *u = a;
                    }
                }
                around[a as usize].push(f);
            }
        }
        around[a as usize].retain(|&f| alive[f as usize]);
        version[a as usize] += 1;
        version[b as usize] += 1;
        for u in ring(a, &around, &faces, &alive) {
            push(&mut heap, a.min(u), a.max(u), &quadric, &pos, &held, &version);
        }
    }
    let mut index = vec![u32::MAX; pos.len()];
    let mut out = Vec::new();
    let mut indices = Vec::with_capacity(live * 3);
    for (t, _) in faces.iter().zip(&alive).filter(|(_, &a)| a) {
        for &v in t {
            if index[v as usize] == u32::MAX {
                index[v as usize] = out.len() as u32;
                let mut vx = vertices[v as usize];
                vx.pos = pos[v as usize].to_array();
                vx.normal = [0.0; 3];
                out.push(vx);
            }
            indices.push(index[v as usize]);
        }
    }
    for t in indices.chunks(3) {
        let at = |k: usize| Vec3::from(out[t[k] as usize].pos);
        let n = (at(1) - at(0)).cross(at(2) - at(0));
        for &v in t {
            out[v as usize].normal = (Vec3::from(out[v as usize].normal) + n).to_array();
        }
    }
    for v in &mut out {
        v.normal = Vec3::from(v.normal).normalize_or(Vec3::Y).to_array();
    }
    Mesh { vertices: out, indices }
}

fn face_normal(pos: &[Vec3], t: &[u32; 3]) -> Vec3 {
    (pos[t[1] as usize] - pos[t[0] as usize]).cross(pos[t[2] as usize] - pos[t[0] as usize]).normalize_or_zero()
}

/// What a mesh's charts are packed to: a map this many texels across, at the finest scale that fits, or this many texels
/// per metre, on the smallest map that holds them.
#[derive(Clone, Copy)]
pub enum Fit {
    Across(u32),
    PerMetre(f32),
}

/// Cuts the mesh into charts, each a run of triangles within `reach` of its first and facing within 40° of it but for
/// stray ones and twos, projected onto its plane, and packs them into a square map. Returns the map's side in texels last.
pub fn unwrap(mesh: &Mesh, fit: Fit, reach: f32) -> (Mesh, Vec<[f32; 2]>, Vec<[f32; 4]>, u32) {
    let pos = |i: u32| Vec3::from(mesh.vertices[i as usize].pos);
    let tris: Vec<[u32; 3]> = mesh.indices.chunks(3).map(|t| [t[0], t[1], t[2]]).collect();
    let normals: Vec<Vec3> = tris.iter().map(|&[a, b, c]| (pos(b) - pos(a)).cross(pos(c) - pos(a)).try_normalize().unwrap_or(Vec3::Y)).collect();
    let centres: Vec<Vec3> = tris.iter().map(|&[a, b, c]| (pos(a) + pos(b) + pos(c)) / 3.0).collect();
    let edge = |t: usize, e: usize| {
        let (a, b) = (tris[t][e], tris[t][(e + 1) % 3]);
        (a.min(b), a.max(b))
    };
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for t in 0..tris.len() {
        for e in 0..3 {
            by_edge.entry(edge(t, e)).or_default().push(t);
        }
    }
    let mut chart_of = vec![usize::MAX; tris.len()];
    let mut charts: Vec<(Vec3, Vec<usize>)> = Vec::new();
    for seed in 0..tris.len() {
        if chart_of[seed] != usize::MAX {
            continue;
        }
        let axis = normals[seed];
        let id = charts.len();
        let mut members = vec![seed];
        chart_of[seed] = id;
        let mut queue = VecDeque::from([seed]);
        while let Some(t) = queue.pop_front() {
            for e in 0..3 {
                for &n in &by_edge[&edge(t, e)] {
                    if chart_of[n] == usize::MAX && normals[n].dot(axis) > CHART_COS && centres[n].distance(centres[seed]) < reach {
                        chart_of[n] = id;
                        members.push(n);
                        queue.push_back(n);
                    }
                }
            }
        }
        charts.push((axis, members));
    }
    // A chart of a triangle or two, which no neighbour's cone took, joins a neighbour within 60° of it: a few triangles
    // stretched up to twice cost less than a gutter around each.
    for c in 0..charts.len() {
        if charts[c].1.len() > 2 {
            continue;
        }
        let join = charts[c].1.iter().find_map(|&t| {
            (0..3).find_map(|e| {
                by_edge[&edge(t, e)]
                    .iter()
                    .map(|&n| chart_of[n])
                    .find(|&o| o != c && charts[o].1.len() > 2 && charts[c].1.iter().all(|&m| normals[m].dot(charts[o].0) > 0.5))
            })
        });
        if let Some(o) = join {
            let moved = std::mem::take(&mut charts[c].1);
            for &m in &moved {
                chart_of[m] = o;
            }
            charts[o].1.extend(moved);
        }
    }
    charts.retain(|c| !c.1.is_empty());

    // Each chart's plane: u along `across` and v along `down`, so the map reads unmirrored from outside the rock, then
    // turned to the angle whose box around the chart is smallest.
    let mut vertices = Vec::new();
    let mut flat = Vec::new();
    let mut indices = Vec::with_capacity(mesh.indices.len());
    let mut rects = Vec::with_capacity(charts.len());
    for (axis, members) in &charts {
        let across = if axis.y.abs() < 0.9 { Vec3::Y.cross(*axis) } else { Vec3::X.cross(*axis) }.normalize();
        let down = -axis.cross(across);
        let mut local: HashMap<u32, u32> = HashMap::new();
        let first = vertices.len();
        for &t in members {
            for &v in &tris[t] {
                let at = *local.entry(v).or_insert_with(|| {
                    vertices.push(mesh.vertices[v as usize]);
                    (vertices.len() - 1) as u32
                });
                indices.push(at);
            }
        }
        let corners: Vec<Vec3> = vertices[first..].iter().map(|v| Vec3::from(v.pos)).collect();
        let basis = |turn: f32| {
            let (s, c) = turn.sin_cos();
            (across * c + down * s, down * c - across * s)
        };
        let bounds = |(u, v): (Vec3, Vec3)| {
            corners.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), &p| (lo.min(Vec2::new(p.dot(u), p.dot(v))), hi.max(Vec2::new(p.dot(u), p.dot(v)))))
        };
        let area = |turn: f32| {
            let (lo, hi) = bounds(basis(turn));
            (hi - lo).x * (hi - lo).y
        };
        let turn = (0..30).map(|k| k as f32 * std::f32::consts::FRAC_PI_2 / 30.0).min_by(|&a, &b| area(a).total_cmp(&area(b))).unwrap();
        let (u, v) = basis(turn);
        flat.extend(corners.iter().map(|p| Vec2::new(p.dot(u), p.dot(v))));
        let (lo, hi) = bounds((u, v));
        rects.push((first..vertices.len(), lo, hi - lo, u, v));
    }

    let (scale, size, places) = pack(&rects.iter().map(|r| r.2).collect::<Vec<_>>(), fit);
    let mut uv = vec![[0.0; 2]; vertices.len()];
    let mut tangent = vec![[0.0; 4]; vertices.len()];
    for ((range, lo, _, u, v), &corner) in rects.iter().zip(&places) {
        for i in range.clone() {
            uv[i] = ((corner + (flat[i] - *lo) * scale) / size as f32).to_array();
            let n = Vec3::from(vertices[i].normal);
            let along = (*u - n * n.dot(*u)).try_normalize().unwrap_or(*u);
            let w = if n.cross(along).dot(-*v) >= 0.0 { 1.0 } else { -1.0 };
            tangent[i] = [along.x, along.y, along.z, w];
        }
    }
    (Mesh { vertices, indices }, uv, tangent, size)
}

/// Shelf-packs rectangles of the given sizes in metres into a square. Returns the scale in texels per metre, the square's
/// side in texels and each rectangle's corner in texels, inside its gutter.
fn pack(sizes: &[Vec2], fit: Fit) -> (f32, u32, Vec<Vec2>) {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by(|&a, &b| sizes[b].y.total_cmp(&sizes[a].y));
    let place = |scale: f32, size: f32| -> Option<Vec<Vec2>> {
        let mut at = vec![Vec2::ZERO; sizes.len()];
        let (mut x, mut y, mut shelf) = (0.0f32, 0.0f32, 0.0f32);
        for &i in &order {
            let w = (sizes[i].x * scale).ceil() + 2.0 * GUTTER + 1.0;
            let h = (sizes[i].y * scale).ceil() + 2.0 * GUTTER + 1.0;
            if x + w > size {
                (x, y, shelf) = (0.0, y + shelf, 0.0);
            }
            if w > size || y + h > size {
                return None;
            }
            at[i] = Vec2::new(x + GUTTER + 0.5, y + GUTTER + 0.5);
            x += w;
            shelf = shelf.max(h);
        }
        Some(at)
    };
    let area: f32 = sizes.iter().map(|s| s.x * s.y).sum();
    match fit {
        Fit::Across(side) => {
            let (mut lo, mut hi) = (0.0, side as f32 / area.max(1e-6).sqrt());
            for _ in 0..30 {
                let mid = 0.5 * (lo + hi);
                if place(mid, side as f32).is_some() {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let fits = place(lo, side as f32)
                .unwrap_or_else(|| panic!("{} charts do not fit a map {side} texels square: ask for a larger map", sizes.len()));
            (lo, side, fits)
        }
        Fit::PerMetre(scale) => {
            let mut side = (area.sqrt() * scale).max(16.0);
            loop {
                side = (side * 1.02 / ROW).ceil() * ROW;
                if let Some(fits) = place(scale, side) {
                    return (scale, side as u32, fits);
                }
            }
        }
    }
}

/// The full surface at every texel the charts cover: a texel's point on the light mesh is moved along the field's
/// gradient onto the surface the field defines, and `surface` shades it there as it would a vertex of the full mesh,
/// its normal put in the texel's tangent frame. Texels outside every chart take their nearest chart's.
#[allow(clippy::too_many_arguments)]
fn bake(
    many: &(impl Fn(&[Vec3]) -> Vec<f32> + Sync),
    surface: &impl Fn(&[Vec3]) -> Vec<Vertex>,
    mesh: &Mesh,
    uv: Vec<[f32; 2]>,
    tangent: Vec<[f32; 4]>,
    size: u32,
    fine: f32,
    cell: f32,
) -> Maps {
    let s = size as usize;
    let mut at: Vec<Option<(u32, Vec3)>> = vec![None; s * s];
    for (t, tri) in mesh.indices.chunks(3).enumerate() {
        let p = [0, 1, 2].map(|k| Vec2::from(uv[tri[k] as usize]) * size as f32);
        let lo = p[0].min(p[1]).min(p[2]).floor().max(Vec2::ZERO);
        let hi = p[0].max(p[1]).max(p[2]).ceil().min(Vec2::splat(size as f32 - 1.0));
        let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
        if area.abs() < 1e-12 {
            continue;
        }
        for y in lo.y as usize..=hi.y as usize {
            for x in lo.x as usize..=hi.x as usize {
                let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let w = Vec3::new((p[2] - p[1]).perp_dot(q - p[1]), (p[0] - p[2]).perp_dot(q - p[2]), (p[1] - p[0]).perp_dot(q - p[0])) / area;
                if w.min_element() >= -1e-4 {
                    at[y * s + x] = Some((t as u32, w));
                }
            }
        }
    }
    let covered: Vec<usize> = (0..s * s).filter(|&i| at[i].is_some()).collect();
    let corner = |i: usize| {
        let (t, w) = at[i].unwrap();
        let v = |k: usize| mesh.indices[t as usize * 3 + k] as usize;
        let mix = |f: &dyn Fn(usize) -> Vec3| f(v(0)) * w.x + f(v(1)) * w.y + f(v(2)) * w.z;
        let p = mix(&|i| Vec3::from(mesh.vertices[i].pos));
        let n = mix(&|i| Vec3::from(mesh.vertices[i].normal)).normalize_or(Vec3::Y);
        let t = mix(&|i| Vec3::from_slice(&tangent[i][..3]));
        (p, n, t, tangent[v(0)][3])
    };
    let frames: Vec<(Vec3, Vec3, Vec3, f32)> = covered.par_iter().map(|&i| corner(i)).collect();
    let mut points: Vec<Vec3> = frames.iter().map(|f| f.0).collect();
    for _ in 0..3 {
        let h = 0.5 * fine;
        let at = gradients(many, &points, h);
        for (p, (g, d)) in points.iter_mut().zip(at) {
            let g = g / (4.0 * h);
            let step = -d * g / g.length_squared().max(1e-8);
            *p += step.clamp_length_max(cell);
        }
    }
    let shaded = surface(&points);
    let mut normal = vec![[0u8; 3]; s * s];
    let mut colour = vec![[0u8; 4]; s * s];
    for ((&i, &(_, n, t, w)), v) in covered.iter().zip(&frames).zip(shaded) {
        let t = (t - n * n.dot(t)).normalize_or(n.any_orthonormal_vector());
        let b = n.cross(t) * w;
        let m = glam::Mat3::from_cols(t, b, n).inverse() * Vec3::from(v.normal);
        let m = Vec3::new(m.x, m.y, m.z.max(0.05)).normalize();
        normal[i] = (m * 127.5 + 127.5).round().to_array().map(|c| c as u8);
        colour[i] = v.color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    }
    let mut filled: Vec<bool> = at.iter().map(Option::is_some).collect();
    let mut queue: VecDeque<usize> = covered.into();
    while let Some(i) = queue.pop_front() {
        let (x, y) = (i % s, i / s);
        for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
            if nx < s && ny < s && !filled[ny * s + nx] {
                filled[ny * s + nx] = true;
                normal[ny * s + nx] = normal[i];
                colour[ny * s + nx] = colour[i];
                queue.push_back(ny * s + nx);
            }
        }
    }
    Maps { uv, tangent, size, normal, colour }
}

fn png(size: u32, colour: png::ColorType, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, size, size);
    e.set_color(colour);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(data).unwrap();
    out
}

/// Writes `levels` as one glTF binary: a node per level, the first listing the rest with `MSFT_lod`, each lighter level
/// with its colour, normal and occlusion maps, the full mesh with its colour as `COLOR_0` and occlusion as `_OCCLUSION`.
/// Vertices carry as `_DETAIL`, `_COVER` and `_WEATHER` what `DETAIL_WGSL` reads. Returns the bytes each level adds to the file.
pub fn write_glb(levels: &[Level], name: &str, path: &std::path::Path) -> std::io::Result<Vec<usize>> {
    let mut bin: Vec<u8> = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut meshes = Vec::new();
    let mut materials = Vec::new();
    let mut images = Vec::new();
    let mut bytes = Vec::new();
    let mut view = |bin: &mut Vec<u8>, data: &[u8], target: Option<u32>| {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let target = target.map_or(String::new(), |t| format!(",\"target\":{t}"));
        views.push(format!("{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}{target}}}", bin.len(), data.len()));
        bin.extend_from_slice(data);
        views.len() - 1
    };
    for (k, l) in levels.iter().enumerate() {
        let start = bin.len();
        let mut attribute = |bin: &mut Vec<u8>, data: &[f32], kind: &str, bounds: bool| {
            let v = view(bin, bytemuck::cast_slice(data), Some(34962));
            let width = match kind {
                "SCALAR" => 1,
                "VEC2" => 2,
                "VEC3" => 3,
                _ => 4,
            };
            let bounds = if bounds {
                let (lo, hi) = data.chunks(width).fold((vec![f32::MAX; width], vec![f32::MIN; width]), |(mut lo, mut hi), c| {
                    for a in 0..width {
                        lo[a] = lo[a].min(c[a]);
                        hi[a] = hi[a].max(c[a]);
                    }
                    (lo, hi)
                });
                format!(",\"min\":{lo:?},\"max\":{hi:?}")
            } else {
                String::new()
            };
            accessors.push(format!("{{\"bufferView\":{v},\"componentType\":5126,\"count\":{},\"type\":\"{kind}\"{bounds}}}", data.len() / width));
            accessors.len() - 1
        };
        let vs = &l.mesh.vertices;
        let pick = |f: &dyn Fn(&Vertex) -> Vec<f32>| vs.iter().flat_map(f).collect::<Vec<f32>>();
        let mut attrs = vec![
            ("POSITION", attribute(&mut bin, &pick(&|v| v.pos.to_vec()), "VEC3", true)),
            ("NORMAL", attribute(&mut bin, &pick(&|v| v.normal.to_vec()), "VEC3", false)),
            ("_DETAIL", attribute(&mut bin, &pick(&|v| v.detail.to_vec()), "VEC4", false)),
            ("_COVER", attribute(&mut bin, &pick(&|v| v.cover.to_vec()), "VEC4", false)),
            ("_WEATHER", attribute(&mut bin, &pick(&|v| v.weather.to_vec()), "VEC2", false)),
        ];
        let mut material = String::from("{\"pbrMetallicRoughness\":{\"metallicFactor\":0,\"roughnessFactor\":1");
        match &l.maps {
            Some(maps) => {
                attrs.push(("TANGENT", attribute(&mut bin, maps.tangent.as_flattened(), "VEC4", false)));
                attrs.push(("TEXCOORD_0", attribute(&mut bin, maps.uv.as_flattened(), "VEC2", false)));
                let rgb: Vec<u8> = maps.colour.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
                let grey: Vec<u8> = maps.colour.iter().map(|c| c[3]).collect();
                let mut image = |data: Vec<u8>| {
                    let v = view(&mut bin, &data, None);
                    images.push(format!("{{\"bufferView\":{v},\"mimeType\":\"image/png\"}}"));
                    images.len() - 1
                };
                let colour = image(png(maps.size, png::ColorType::Rgb, &rgb));
                let normal = image(png(maps.size, png::ColorType::Rgb, maps.normal.as_flattened()));
                let occlusion = image(png(maps.size, png::ColorType::Grayscale, &grey));
                material += &format!(
                    ",\"baseColorTexture\":{{\"index\":{colour}}}}},\"normalTexture\":{{\"index\":{normal}}},\"occlusionTexture\":{{\"index\":{occlusion}}}"
                );
            }
            None => {
                let linear = |v: &Vertex| v.color[..3].iter().map(|c| c.powf(2.2)).collect();
                attrs.push(("COLOR_0", attribute(&mut bin, &pick(&linear), "VEC3", false)));
                attrs.push(("_OCCLUSION", attribute(&mut bin, &pick(&|v| vec![v.color[3]]), "SCALAR", false)));
                material += "}";
            }
        }
        material += "}";
        materials.push(material);
        let iv = view(&mut bin, bytemuck::cast_slice(&l.mesh.indices), Some(34963));
        accessors.push(format!("{{\"bufferView\":{iv},\"componentType\":5125,\"count\":{},\"type\":\"SCALAR\"}}", l.mesh.indices.len()));
        let attrs: Vec<String> = attrs.iter().map(|(n, a)| format!("\"{n}\":{a}")).collect();
        meshes.push(format!(
            "{{\"name\":\"{name}_LOD{k}\",\"primitives\":[{{\"attributes\":{{{}}},\"indices\":{},\"material\":{k}}}]}}",
            attrs.join(","),
            accessors.len() - 1
        ));
        bytes.push(bin.len() - start);
    }
    let lods: Vec<String> = (1..levels.len()).map(|k| k.to_string()).collect();
    let nodes: Vec<String> = (0..levels.len())
        .map(|k| {
            let lod =
                if k == 0 && levels.len() > 1 { format!(",\"extensions\":{{\"MSFT_lod\":{{\"ids\":[{}]}}}}", lods.join(",")) } else { String::new() };
            format!("{{\"name\":\"{name}_LOD{k}\",\"mesh\":{k}{lod}}}")
        })
        .collect();
    let textures: Vec<String> = (0..images.len()).map(|i| format!("{{\"source\":{i}}}")).collect();
    let mut json = format!(
        "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"outcrop\"}},{}\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],\
         \"nodes\":[{}],\"meshes\":[{}],\"materials\":[{}],\"accessors\":[{}],\"bufferViews\":[{}],\"buffers\":[{{\"byteLength\":{}}}]",
        if levels.len() > 1 { "\"extensionsUsed\":[\"MSFT_lod\"]," } else { "" },
        nodes.join(","),
        meshes.join(","),
        materials.join(","),
        accessors.join(","),
        views.join(","),
        bin.len().next_multiple_of(4)
    );
    if !images.is_empty() {
        json += &format!(",\"images\":[{}],\"textures\":[{}]", images.join(","), textures.join(","));
    }
    json += "}";
    let mut json = json.into_bytes();
    json.resize(json.len().next_multiple_of(4), b' ');
    bin.resize(bin.len().next_multiple_of(4), 0);
    let total = 12 + 8 + json.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    std::fs::write(path, out)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_thinned_with_its_rim_held_keeps_every_vertex_of_it() {
        const SIDE: usize = 41;
        let hole = |x: usize, z: usize| (15..25).contains(&x) && (12..30).contains(&z) && !(x + z).is_multiple_of(5);
        let vertices = (0..SIDE * SIDE).map(|i| {
            let (x, z) = ((i % SIDE) as f32, (i / SIDE) as f32);
            Vertex { pos: [x, 0.3 * (0.5 * x).sin() * (0.4 * z).cos(), z], normal: [0.0, 1.0, 0.0], ..bytemuck::Zeroable::zeroed() }
        });
        let cells = (0..(SIDE - 1) * (SIDE - 1)).map(|i| (i % (SIDE - 1), i / (SIDE - 1))).filter(|&(x, z)| !hole(x, z));
        let indices = cells.flat_map(|(x, z)| {
            let at = |x: usize, z: usize| (z * SIDE + x) as u32;
            [at(x, z), at(x, z + 1), at(x + 1, z), at(x + 1, z), at(x, z + 1), at(x + 1, z + 1)]
        });
        let sheet = Mesh { vertices: vertices.collect(), indices: indices.collect() };
        let thin = decimate(&sheet, sheet.triangles() / 4, true);
        assert!(thin.triangles() < sheet.triangles() / 3, "{} of {} triangles", thin.triangles(), sheet.triangles());
        let mut sides: HashMap<(u32, u32), u32> = HashMap::new();
        for (t, k) in sheet.indices.chunks(3).flat_map(|t| [(t, 0), (t, 1), (t, 2)]) {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *sides.entry((a.min(b), a.max(b))).or_default() += 1;
        }
        let left: std::collections::HashSet<_> = thin.vertices.iter().map(|v| v.pos.map(f32::to_bits)).collect();
        for (&(a, b), _) in sides.iter().filter(|(_, &n)| n == 1) {
            for v in [a, b].map(|i| sheet.vertices[i as usize].pos) {
                assert!(left.contains(&v.map(f32::to_bits)), "the rim moved at {v:?}");
            }
        }
    }
}
