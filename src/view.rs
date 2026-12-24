use crate::lod::{decimate, unburied};
use crate::mesh::{generate_within, Mesh, Sampled, Sampler};
use crate::{Formation, Stage};
use glam::{BVec3, Vec2, Vec3};
use rayon::prelude::*;

/// A mesh cell's side, in pixels, where a view sees it: `DETAIL_WGSL`'s relief draws what is finer.
const CELL_PIXELS: f32 = 4.0;
/// How many texels a pixel spans: reading a map between its texels blurs over about one.
const TEXELS_A_PIXEL: f32 = 2.0;
/// The most cells along a box, whose one cell suits its nearest point and which stays coarse only wholly out of sight.
const BOX_CELLS: f32 = 128.0;
/// How far past the frame's edges counts as in it, as a share of its width.
const MARGIN: f32 = 0.05;
/// What is out of sight keeps about one triangle in this many, more where its rim is long: it only casts shadows and bounces light.
const UNSEEN_KEPT: usize = 8;
/// The most `DETAIL_WGSL`'s height moves the surface either way, in metres.
pub const RELIEF: f32 = 0.03;
/// The nearest a view resolves, in metres.
const NEAREST: f32 = 0.05;

/// A camera and the picture it takes, which say how fine rock has to be: `pixel` is the width a pixel covers at a point.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub eye: Vec3,
    pub look: Vec3,
    /// Turn about the line of sight, in radians, the picture's up toward its left.
    pub roll: f32,
    /// The focal length over the picture's width.
    pub focal: f32,
    /// Where the line of sight meets the picture, off its middle, over its width: how far the picture is slid right and up.
    pub shift: Vec2,
    /// The picture's size in pixels.
    pub width: u32,
    pub height: u32,
}

impl View {
    fn aspect(&self) -> f32 {
        self.height as f32 / self.width as f32
    }

    /// `p` along the picture's right and up and the line of sight, in metres from the eye.
    fn local(&self, p: Vec3) -> Vec3 {
        let ahead = (self.look - self.eye).normalize();
        let right = ahead.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
        let up = right.cross(ahead);
        let (s, c) = self.roll.sin_cos();
        let d = p - self.eye;
        Vec3::new(d.dot(right * c + up * s), d.dot(up * c - right * s), d.dot(ahead))
    }

    /// Where `p` falls in the picture, in pixels right of and above the lower left corner of the picture and its margin,
    /// and its depth in metres.
    fn place(&self, p: Vec3) -> Vec3 {
        let q = self.local(p);
        let at = q.truncate() * self.focal / q.z - self.shift + 0.5 * Vec2::new(1.0, self.aspect()) + MARGIN;
        (at * self.width as f32).extend(q.z)
    }

    /// The width a pixel covers at `p`, in metres.
    pub fn pixel(&self, p: Vec3) -> f32 {
        self.pixel_at(self.local(p).z)
    }

    fn pixel_at(&self, depth: f32) -> f32 {
        depth.max(NEAREST) / (self.focal * self.width as f32)
    }

    /// Whether any of the ball at `p` is in the picture or just outside it.
    pub fn frames(&self, p: Vec3, radius: f32) -> bool {
        let q = self.local(p);
        let within = |at: f32, shift: f32, half: f32| {
            let (lo, hi) = ((shift - half - MARGIN) / self.focal, (shift + half + MARGIN) / self.focal);
            at - q.z * hi <= radius * (1.0 + hi * hi).sqrt() && q.z * lo - at <= radius * (1.0 + lo * lo).sqrt()
        };
        q.z > -radius && within(q.x, self.shift.x, 0.5) && within(q.y, self.shift.y, 0.5 * self.aspect())
    }
}

/// Part of a surface to be mapped at `texels` per metre, which gives its nearest point `TEXELS_A_PIXEL`.
pub struct Part {
    pub mesh: Mesh,
    pub texels: f32,
}

/// A surface as a view needs it.
pub struct Viewed {
    /// What the picture shows, nearest first.
    pub seen: Vec<Part>,
    /// What only shades it and lights it: past the frame or behind something.
    pub unseen: Mesh,
}

/// `f`'s rock for a picture: meshed again wherever the picture shows it, box by box, at a cell a few of the pixels it
/// falls on, and elsewhere left as `mesh` has it, `f`'s whole mesh at `stage` with the field it was sampled from.
pub fn mesh_for_view(f: &Formation, view: &View, mesh: &Mesh, sampled: &Sampled, stage: Stage, sampler: Sampler) -> Mesh {
    let floor = f.bounds().0.y;
    let within = |p: Vec3, lo: Vec3, hi: Vec3| p.cmpge(lo).all() && p.cmplt(hi).all();
    let mut done: Vec<Region> = Vec::new();
    let mut fine = Mesh { vertices: mesh.vertices.clone(), indices: Vec::new() };
    loop {
        let covered = |&i: &u32| done.iter().any(|&(lo, hi, _)| within(mesh.vertices[i as usize].pos.into(), lo, hi));
        let coarse: Vec<u32> = mesh.indices.par_chunks(3).filter(|t| !t.iter().all(covered)).flatten_iter().copied().collect();
        let all = Mesh { indices: [&coarse[..], &fine.indices].concat(), vertices: std::mem::take(&mut fine.vertices) };
        // A finer mesh opens cracks and thins outlines the coarser one hid boxes behind, so look again until it hides all it did.
        let mut boxes = boxes(f, stage, view, mesh, sampled.voxel, &nearest(view, faces(&all).map(|t| t.1)));
        boxes.retain(|b| !done.contains(b));
        if boxes.is_empty() {
            return all;
        }
        fine.vertices = all.vertices;
        for &(lo, hi, cell) in &boxes {
            // Each box laps the next by a cell, so no crack opens where their grids differ.
            let lap = Vec3::splat(cell);
            let part = unburied(&generate_within(f, cell, stage, sampler, (lo - 3.0 * lap, hi + 3.0 * lap), sampled), floor + cell);
            let first = fine.vertices.len() as u32;
            let keep = faces(&part).filter(|(_, c)| within((c[0] + c[1] + c[2]) / 3.0, lo - lap, hi + lap));
            fine.indices.extend(keep.flat_map(|(t, _)| t.map(|i| i + first)));
            fine.vertices.extend_from_slice(&part.vertices);
        }
        done.extend(boxes);
    }
}

/// Each of `meshes` as a picture of them all sees it, cut into parts that fill a map of about `side` texels a side.
pub fn cut_for_view<const N: usize>(view: &View, meshes: [&Mesh; N], side: u32) -> [Viewed; N] {
    let nearest = nearest(view, meshes.iter().flat_map(|m| faces(m)).map(|t| t.1));
    meshes.map(|m| cut(view, m, &nearest, side))
}

fn cut(view: &View, mesh: &Mesh, nearest: &Depths, side: u32) -> Viewed {
    let corners: Vec<[Vec3; 3]> = faces(mesh).map(|t| t.1).collect();
    let seen: Vec<bool> = corners
        .par_iter()
        .map(|c| {
            let middle = (c[0] + c[1] + c[2]) / 3.0;
            let radius = c.iter().map(|p| p.distance(middle)).fold(0.0, f32::max);
            view.frames(middle, radius) && nearest.reached(view, &c.map(|p| view.place(p)))
        })
        .collect();
    let depth = |t: usize| corners[t].iter().map(|&p| view.local(p).z).fold(f32::MAX, f32::min);
    let mut order: Vec<(f32, usize)> = (0..corners.len()).filter(|&t| seen[t]).map(|t| (depth(t), t)).collect();
    order.par_sort_by(|a, b| a.0.total_cmp(&b.0));
    // Charts and their gutters fill about half a map.
    let holds = 0.5 * (side as f32).powi(2);
    let mut parts: Vec<(Vec<usize>, f32, f32)> = Vec::new();
    for (z, t) in order {
        let own = 0.5 * (corners[t][1] - corners[t][0]).cross(corners[t][2] - corners[t][0]).length();
        match parts.last_mut() {
            Some((tris, area, texels)) if (*area + own) * *texels * *texels <= holds => {
                tris.push(t);
                *area += own;
            }
            _ => parts.push((vec![t], own, TEXELS_A_PIXEL / view.pixel_at(z))),
        }
    }
    let unseen = pick(mesh, (0..corners.len()).filter(|&t| !seen[t]));
    Viewed {
        unseen: decimate(&unseen, unseen.triangles() / UNSEEN_KEPT, true),
        seen: parts.into_iter().map(|(tris, _, texels)| Part { mesh: pick(mesh, tris.into_iter()), texels }).collect(),
    }
}

/// `mesh`'s triangles `tris`, with the vertices they use.
fn pick(mesh: &Mesh, tris: impl Iterator<Item = usize>) -> Mesh {
    let mut at = vec![u32::MAX; mesh.vertices.len()];
    let mut out = Mesh { vertices: Vec::new(), indices: Vec::new() };
    for &i in tris.flat_map(|t| &mesh.indices[t * 3..t * 3 + 3]) {
        let to = &mut at[i as usize];
        if *to == u32::MAX {
            *to = out.vertices.len() as u32;
            out.vertices.push(mesh.vertices[i as usize]);
        }
        out.indices.push(*to);
    }
    out
}

/// Each triangle's vertices and where they are.
fn faces(mesh: &Mesh) -> impl Iterator<Item = ([u32; 3], [Vec3; 3])> + '_ {
    mesh.indices.chunks(3).map(|t| {
        let t = [t[0], t[1], t[2]];
        (t, t.map(|i| Vec3::from(mesh.vertices[i as usize].pos)))
    })
}

/// A box to mesh, by its least and greatest corners, and the cell to mesh it at.
type Region = (Vec3, Vec3, f32);

/// The boxes that hold `f`'s surface or `mesh`'s, its coarse one, in the picture: halved until small. One counts as past
/// the frame, or hidden behind `nearest`, the picture's depths, only with all its coarse triangles may reach out of it to.
fn boxes(f: &Formation, stage: Stage, view: &View, mesh: &Mesh, voxel: f32, nearest: &Depths) -> Vec<Region> {
    let steepest = f.steepest().per_metre();
    // A triangle joins vertices of neighbouring cells.
    let reach = 2.0 * voxel;
    let (lo, hi) = f.bounds();
    let mut open = vec![(lo, hi, mesh.vertices.iter().map(|v| Vec3::from(v.pos)).collect::<Vec<_>>())];
    let mut out = Vec::new();
    while let Some((lo, hi, vertices)) = open.pop() {
        let (middle, radius) = ((lo + hi) / 2.0, lo.distance(hi) / 2.0);
        if !view.frames(middle, radius + reach * 3f32.sqrt()) {
            continue;
        }
        let corners = |past: f32| -> [Vec3; 8] {
            std::array::from_fn(|k| view.place(Vec3::select(BVec3::new(k & 1 != 0, k & 2 != 0, k & 4 != 0), hi + past, lo - past)))
        };
        let cell = CELL_PIXELS * view.pixel_at(corners(0.0).iter().map(|c| c.z).fold(f32::MAX, f32::min));
        // A vertex of the coarse mesh lies up to a cell of its own off the rock, and the mesher moves the surface by about a
        // cell where it breaks off thin rock.
        let holds = !vertices.is_empty() || f.eval(middle, stage).abs() <= steepest * (radius + 2.0 * cell);
        if !holds || cell >= voxel || !nearest.reached(view, &corners(reach)) {
            continue;
        }
        let size = hi - lo;
        if size.max_element() <= BOX_CELLS * cell {
            out.push((lo, hi, cell));
            continue;
        }
        let axis = size.max_position();
        let (mut below, mut above) = (hi, lo);
        below[axis] = middle[axis];
        above[axis] = middle[axis];
        let (left, right) = vertices.into_iter().partition(|p| p[axis] < middle[axis]);
        open.extend([(lo, below, left), (above, hi, right)]);
    }
    out
}

/// The depth of the nearest surface at each pixel of a picture and its margin, in rows from the bottom.
struct Depths {
    width: usize,
    height: usize,
    at: Vec<f32>,
}

impl Depths {
    /// The pixels in the box around `corners`, `past` pixels wider on every side.
    fn around(&self, corners: &[Vec3], past: f32) -> impl Iterator<Item = (usize, usize)> {
        let end = Vec2::new(self.width as f32, self.height as f32);
        let (lo, hi) = corners.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), c| (lo.min(c.truncate()), hi.max(c.truncate())));
        let lo = (lo - past).floor().clamp(Vec2::ZERO, end).as_usizevec2();
        let hi = (hi + past).ceil().clamp(Vec2::ZERO, end).as_usizevec2();
        (lo.y..hi.y).flat_map(move |y| (lo.x..hi.x).map(move |x| (x, y)))
    }

    /// Whether what has these corners, placed in the picture, comes so near behind the nearest surface, or so near
    /// past its outline, that relief, which can sink that one and raise this, may bring it into sight, whichever way it faces.
    fn reached(&self, view: &View, corners: &[Vec3]) -> bool {
        let front = corners.iter().map(|c| c.z).fold(f32::MAX, f32::min);
        front < NEAREST || self.around(corners, 1.0 + RELIEF / view.pixel_at(front)).any(|(x, y)| self.at[y * self.width + x] > front - 2.0 * RELIEF)
    }
}

fn nearest(view: &View, triangles: impl Iterator<Item = [Vec3; 3]>) -> Depths {
    let side = |share: f32| ((share + 2.0 * MARGIN) * view.width as f32).ceil() as usize;
    let (width, height) = (side(1.0), side(view.aspect()));
    let mut out = Depths { width, height, at: vec![f32::MAX; width * height] };
    for c in triangles {
        let c = c.map(|p| view.place(p));
        if c.iter().any(|p| p.z < NEAREST) {
            continue;
        }
        let edge = |a: Vec3, b: Vec3, p: Vec2| (b - a).truncate().perp_dot(p - a.truncate());
        let area = edge(c[0], c[1], c[2].truncate());
        for (x, y) in out.around(&c, 0.0) {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let share = Vec3::new(edge(c[1], c[2], p), edge(c[2], c[0], p), edge(c[0], c[1], p)) / area;
            if share.min_element() >= 0.0 {
                let depth = 1.0 / share.dot(Vec3::new(c[0].z, c[1].z, c[2].z).recip());
                let at = &mut out.at[y * width + x];
                *at = at.min(depth);
            }
        }
    }
    out
}
