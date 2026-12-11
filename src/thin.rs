use crate::Mesh;
use glam::{IVec3, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;

// Near the ground the rock meets the plain at a grazing angle, which is the contact, not a wedge.
const ABOVE_GROUND: f32 = 0.3;
const MIN_PATCH_CELLS: f32 = 4.0;

/// Rock thinner than a cell where it is not an edge: each patch of the surface at least four cells² in area whose
/// inward normal comes out of the mesh again within `cell`, returned as its area in m². A plate thinner than a cell is
/// one; so is a wedge sharper than about 45° beyond its apex at vertices about a cell apart, since the normal from either
/// face of a right-angled edge runs along the other face and never meets it.
pub fn thin_patches(mesh: &Mesh, cell: f32) -> Vec<f32> {
    patches(mesh, cell, Side::Rock, cell)
}

/// Air narrower than two cells: each patch of the surface at least four cells² in area whose outward normal meets the
/// mesh again within two cells, returned as its area in m². A crack or a contact between blocks that narrows below two
/// cells is one, and so is a re-entrant corner sharper than about 60°; a right-angled one is not.
pub fn narrow_patches(mesh: &Mesh, cell: f32) -> Vec<f32> {
    patches(mesh, cell, Side::Air, 2.0 * cell)
}

enum Side {
    Rock,
    Air,
}

fn patches(mesh: &Mesh, cell: f32, side: Side, reach: f32) -> Vec<f32> {
    let (pos, tris) = welded(mesh);
    let mut normal = vec![Vec3::ZERO; pos.len()];
    for t in &tris {
        let [a, b, c] = t.map(|i| pos[i as usize]);
        let n = (b - a).cross(c - a);
        for &i in t {
            normal[i as usize] += n;
        }
    }
    let key = |p: Vec3| (p / cell).floor().as_ivec3();
    let mut buckets: HashMap<IVec3, Vec<usize>> = HashMap::new();
    for (ti, t) in tris.iter().enumerate() {
        let [a, b, c] = t.map(|i| pos[i as usize]);
        let (lo, hi) = (key(a.min(b).min(c)), key(a.max(b).max(c)));
        for x in lo.x..=hi.x {
            for y in lo.y..=hi.y {
                for z in lo.z..=hi.z {
                    buckets.entry(IVec3::new(x, y, z)).or_default().push(ti);
                }
            }
        }
    }
    let thin: Vec<bool> = (0..pos.len())
        .into_par_iter()
        .map(|i| {
            let n = normal[i].normalize_or_zero();
            if pos[i].y < ABOVE_GROUND || n == Vec3::ZERO {
                return false;
            }
            let dir = match side {
                Side::Rock => -n,
                Side::Air => n,
            };
            let from = pos[i] + dir * (0.03 * cell);
            let (lo, hi) = (key(from.min(from + dir * reach)), key(from.max(from + dir * reach)));
            (lo.x..=hi.x).any(|x| {
                (lo.y..=hi.y).any(|y| {
                    (lo.z..=hi.z).any(|z| {
                        buckets.get(&IVec3::new(x, y, z)).is_some_and(|ts| {
                            ts.iter().any(|&t| {
                                !tris[t].contains(&(i as u32)) && hit(tris[t].map(|k| pos[k as usize]), from, dir).is_some_and(|d| d < reach)
                            })
                        })
                    })
                })
            })
        })
        .collect();
    let mut parent: Vec<usize> = (0..pos.len()).collect();
    for t in &tris {
        for k in 0..3 {
            let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize);
            if thin[a] && thin[b] {
                let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                parent[ra] = rb;
            }
        }
    }
    let mut area: HashMap<usize, f32> = HashMap::new();
    for t in &tris {
        let [a, b, c] = t.map(|i| pos[i as usize]);
        let share = (b - a).cross(c - a).length() / 6.0;
        for &i in t.iter().filter(|&&i| thin[i as usize]) {
            *area.entry(root(&mut parent, i as usize)).or_default() += share;
        }
    }
    area.into_values().filter(|&a| a >= MIN_PATCH_CELLS * cell * cell).collect()
}

fn root(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

// An edge's vertices are split, one for each face, so the surface is joined up by position first.
fn welded(mesh: &Mesh) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut first: HashMap<[u32; 3], u32> = HashMap::new();
    let mut pos = Vec::new();
    let index: Vec<u32> = mesh
        .vertices
        .iter()
        .map(|v| {
            *first.entry(v.pos.map(f32::to_bits)).or_insert_with(|| {
                pos.push(Vec3::from(v.pos));
                pos.len() as u32 - 1
            })
        })
        .collect();
    let tris = mesh.indices.chunks(3).map(|t| [index[t[0] as usize], index[t[1] as usize], index[t[2] as usize]]).collect();
    (pos, tris)
}

fn hit([a, b, c]: [Vec3; 3], from: Vec3, dir: Vec3) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let t = from - a;
    let u = t.dot(p) / det;
    let q = t.cross(e1);
    let v = dir.dot(q) / det;
    let d = e2.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && d > 0.0).then_some(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mesh::contour, Timings, Vertex};

    const CELL: f32 = 0.06;

    // Standing on the ground, or the mesher drops it as floating.
    fn meshed(field: impl Fn(Vec3) -> f32 + Sync) -> Mesh {
        let (positions, indices) = contour(&field, Vec3::new(-1.2, -0.1, -1.2), Vec3::new(1.2, 2.3, 1.2), CELL, &mut Timings::default());
        Mesh { vertices: positions.iter().map(|p| Vertex { pos: p.to_array(), ..bytemuck::Zeroable::zeroed() }).collect(), indices }
    }

    // Built by hand: the mesher itself removes a plate thinner than a cell.
    fn plate(thick: f32) -> Mesh {
        let half = Vec3::new(0.5, thick * 0.5, 0.5);
        let corner = |i: usize| Vec3::select(glam::BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0), half, -half) + Vec3::Y * 2.0;
        let faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let vertices = faces.iter().flatten().map(|&k| Vertex { pos: corner(k).to_array(), ..bytemuck::Zeroable::zeroed() }).collect();
        let indices = (0..6).flat_map(|f| [0, 1, 2, 0, 2, 3].map(|k| f * 4 + k)).collect();
        Mesh { vertices, indices }
    }

    // The two faces of an edge with `inside` degrees of rock between them, vertices a cell apart as the mesher spaces
    // them, each triangle wound to face out of the rock.
    fn wedge(inside: f32) -> Mesh {
        let half = (inside * 0.5).to_radians();
        let apex = Vec3::Y * 2.0;
        let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new() };
        for side in [-1.0f32, 1.0] {
            let down = Vec3::new(side * half.sin(), -half.cos(), 0.0);
            let out = Vec3::new(side * half.cos(), half.sin(), 0.0);
            let at = |i: usize, j: usize| apex + down * (i as f32 * CELL) + Vec3::Z * (j as f32 * CELL);
            for i in 0..8 {
                for j in 0..16 {
                    let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                    for tri in [[a, b, c], [a, c, d]] {
                        let tri = if (tri[1] - tri[0]).cross(tri[2] - tri[0]).dot(out) > 0.0 { tri } else { [tri[0], tri[2], tri[1]] };
                        for p in tri {
                            mesh.indices.push(mesh.vertices.len() as u32);
                            mesh.vertices.push(Vertex { pos: p.to_array(), ..bytemuck::Zeroable::zeroed() });
                        }
                    }
                }
            }
        }
        mesh
    }

    #[test]
    fn plates_and_sharp_wedges_are_thin_and_right_angles_are_not() {
        assert!(!thin_patches(&plate(0.04), CELL).is_empty(), "a 4 cm plate");
        assert!(!thin_patches(&wedge(30.0), CELL).is_empty(), "a 30° wedge");
        assert!(thin_patches(&wedge(60.0), CELL).is_empty(), "a 60° wedge");
        assert!(thin_patches(&wedge(90.0), CELL).is_empty(), "a right-angled edge");
        assert!(
            thin_patches(&meshed(|p| ((p - Vec3::Y * 0.5).abs() - Vec3::splat(0.5)).max_element()), CELL).is_empty(),
            "a metre block from the mesher"
        );
    }

    // Off-grid wedges, upright, leaning about their edge, with the edge tilted, and both, away from their ends. Below 55°
    // each ends in a plane where it is two cells wide, every vertex within a third of a cell of that, and nothing thin is
    // left; above, the apex stays.
    #[test]
    fn wedges_sharper_than_55_degrees_break_flat_where_two_cells_thick_and_others_keep_their_edge() {
        let apex = Vec3::new(0.013, 1.8, 0.007);
        for (lean, tilt) in [(0.0f32, 0.0f32), (0.5, 0.0), (0.0, 0.5), (0.4, 0.6)] {
            let frame = glam::Mat3::from_euler(glam::EulerRot::XYZ, tilt, 0.0, lean);
            for inside in [20.0f32, 30.0, 40.0, 50.0, 54.0, 56.0, 60.0, 90.0] {
                let at = format!("a {inside}° wedge leaning {lean} and tilted {tilt}");
                let half = (inside * 0.5).to_radians();
                let (a, b) = (Vec3::new(half.cos(), half.sin(), 0.0), Vec3::new(-half.cos(), half.sin(), 0.0));
                let local = |p: Vec3| frame.transpose() * (p - apex);
                let mesh = meshed(|p| local(p).dot(a).max(local(p).dot(b)).max(local(p).z.abs() - 0.6).max(-p.y));
                let near: Vec<Vec3> =
                    mesh.vertices.iter().map(|v| local(Vec3::from(v.pos))).filter(|q| q.y > -3.0 * CELL / half.tan() && q.z.abs() < 0.4).collect();
                let top = near.iter().map(|q| q.y).fold(f32::MIN, f32::max);
                if inside > 55.0 {
                    assert!(top > -0.5 * CELL, "{at}: the apex is cut to {top} m below it");
                    continue;
                }
                let brk = -CELL / half.tan();
                let off = near.iter().map(|q| q.dot(a).max(q.dot(b)).max(q.y - brk).abs()).fold(0.0, f32::max);
                assert!(off < 0.35 * CELL, "{at}: a vertex lies {off} m off the wedge broken {brk} m from its apex");
                let on_break = near.iter().filter(|q| (q.y - brk).abs() < 0.02 * CELL).count();
                assert!(
                    (top - brk).abs() < 0.3 * CELL && on_break > 10,
                    "{at}: it ends {top} m from its apex, {on_break} vertices on the break at {brk} m"
                );
                assert!(thin_patches(&mesh, CELL).is_empty(), "{at} leaves rock thinner than a cell");
            }
        }
    }
}
