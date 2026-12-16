use crate::cover::NO_VEIN;
use crate::noise::{fbm, ridged};
use crate::shape::{smoothstep, Rng};
use crate::{Formation, Mesh, Sampled, Stage, Vertex};
use glam::{Mat3, Vec2, Vec3};
use rayon::prelude::*;

const SEGMENTS: usize = 720;
const FINEST: f32 = 0.25;
/// How far out the land runs, in metres.
pub const EXTENT: f32 = 8000.0;
const STONES: usize = 300;
const BANDS: usize = 64;

/// The land a formation stands in: a level floor out to `standing` metres from its axis (where the viewer stands),
/// rising past it into hills and, kilometres out, ridges; loose stones of the formation's own rock lie on it. The floor
/// meets the formation at height 0, where its debris ends. The rock is read as the mesher sampled it.
pub fn setting(f: &Formation, rock: &Sampled, standing: f32) -> Mesh {
    let land = Land::new(f, standing);
    let sky = SkyGrid::new(f, rock);
    let mut rings = vec![0.0f32];
    while *rings.last().unwrap() < EXTENT {
        let r = *rings.last().unwrap();
        rings.push(r + FINEST.max(r * std::f32::consts::TAU / SEGMENTS as f32));
    }
    let mut bands: Vec<Vec3> = (0..BANDS).map(|i| f.rock_color_at((i as f32 + 0.5) / BANDS as f32) * WEATHERED).collect();
    let top_bed = f.bed(Vec3::new(0.0, f.top(), 0.0)).abs().max(1.0);
    let mean = bands.iter().sum::<Vec3>() / BANDS as f32;
    // Rock without beds bares no bands: what its colour does with height on its own axis (a column's cross joints) is
    // no bed of the land.
    if !f.bedded() {
        bands.fill(mean);
    }
    let vertices: Vec<Vertex> = rings
        .par_iter()
        .flat_map_iter(|&r| {
            let land = &land;
            let sky = &sky;
            let bands = &bands;
            let mean = &mean;
            (0..SEGMENTS).map(move |s| {
                let a = s as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
                let (x, z) = (r * a.cos(), r * a.sin());
                // Far off, beds thinner than the spacing of the land's vertices blend into their mean.
                land.vertex(x, z, sky.at(x, z), |p| {
                    let band = bands[((f.bed(p) / top_bed).rem_euclid(1.0) * BANDS as f32) as usize % BANDS];
                    band.lerp(*mean, smoothstep(0.15, 0.6, r * std::f32::consts::TAU / SEGMENTS as f32 / f.top()))
                })
            })
        })
        .collect();
    let mut indices = Vec::with_capacity(rings.len() * SEGMENTS * 6);
    let n = SEGMENTS as u32;
    for ring in 0..rings.len() as u32 - 1 {
        for s in 0..n {
            let t = (s + 1) % n;
            let (a, b, c, d) = (ring * n + s, ring * n + t, (ring + 1) * n + s, (ring + 1) * n + t);
            indices.extend([a, b, c, b, d, c]);
        }
    }
    let mut mesh = Mesh { vertices, indices };
    stones(f, &land, f.talus.as_ref().map_or(f.clear, |t| t.outer()), &mut mesh);
    mesh
}

// Exposed rock darkens as it weathers, so the hills and loose stones are darker than the formation's fresh colour.
const WEATHERED: f32 = 0.85;

struct Land<'a> {
    f: &'a Formation,
    seed: u32,
    top: f32,
    bounds: f32,
    standing: f32,
}

impl<'a> Land<'a> {
    fn new(f: &'a Formation, standing: f32) -> Self {
        let bounds = f.bounds().1.x;
        Land { f, seed: f.seed as u32 ^ 0x1a2d, top: f.top(), bounds, standing: standing.max(bounds * 1.2) }
    }

    /// The land's height, and the country rock's top where that is what the land is.
    fn ground(&self, x: f32, z: f32) -> (f32, Option<f32>) {
        let p = Vec2::new(x, z);
        let r = p.length();
        let q = Vec3::new(x, 0.0, z);
        let t = self.top;
        let s = self.seed;
        // Low swells on the floor, small enough that a person standing on it still sees over them.
        let swell = (0.35f32).min(0.04 * t) * (0.5 + fbm(q / (2.5 * t), 3, s)) * smoothstep(self.bounds, self.bounds + 0.8 * t, r);
        let past = r - self.standing;
        let rolling = 0.5 + fbm(q / (7.0 * t), 5, s ^ 5);
        let crest = ridged(q / (13.0 * t), 4, s ^ 7);
        let hills = t * (0.3 + 1.8 * smoothstep(0.0, 14.0 * t, past)) * (rolling * 0.8 + crest * crest * 1.2) * smoothstep(0.0, 3.0 * t, past);
        let ridges = 260.0 * ridged(q / 1800.0, 5, s ^ 13) * smoothstep(600.0, 3000.0, r);
        let plain = swell + hills;
        let country = self.f.country_top(x, z).filter(|&c| c > 0.0 && c >= plain);
        (country.unwrap_or(plain) + ridges, country)
    }

    fn height(&self, x: f32, z: f32) -> f32 {
        self.ground(x, z).0
    }

    fn normal(&self, x: f32, z: f32) -> Vec3 {
        let e = 0.05 + 0.002 * Vec2::new(x, z).length();
        let dx = self.height(x + e, z) - self.height(x - e, z);
        let dz = self.height(x, z + e) - self.height(x, z - e);
        Vec3::new(-dx, 2.0 * e, -dz).normalize()
    }

    /// The hills are the formation's country rock: soil on the flats, its beds bared on slopes and high ground.
    fn vertex(&self, x: f32, z: f32, sky: f32, rock: impl Fn(Vec3) -> Vec3) -> Vertex {
        let (y, country) = self.ground(x, z);
        let n = self.normal(x, z);
        let p = Vec3::new(x, y, z);
        let t = self.top;
        let high = smoothstep(0.3 * t, 1.5 * t, y + t * fbm(p / (3.0 * t), 2, self.seed ^ 17)) * smoothstep(0.0, 0.3 * t, y);
        let mut bare = smoothstep(0.97, 0.82, n.y).max(0.75 * high);
        let mut color = crate::shape::ground_at(p).lerp(rock(p), bare);
        // Where the land is a valley side, its debris slope is the rim's rubble down to its toe, with no soil on it, and
        // its rim is the rock in place, darker than its rubble.
        if country.is_some() {
            bare = bare.max(smoothstep(0.998, 0.95, n.y));
            color = crate::shape::ground_at(p).lerp(rock(p), bare) * (1.0 - 0.3 * smoothstep(0.6, 0.35, n.y));
        }
        Vertex {
            pos: p.to_array(),
            normal: n.to_array(),
            color: [color.x, color.y, color.z, sky],
            detail: [y, 0.0, 0.3 + 0.7 * bare, 0.3 * bare],
            cover: [-1.0, -1.0, -1.0, NO_VEIN],
        }
    }
}

/// How much sky the ground near the formation sees past it, on a grid over the formation's bounds, marched through the
/// sampled rock: its exact field costs a thousand samples a node.
struct SkyGrid {
    lo: f32,
    step: f32,
    n: usize,
    v: Vec<f32>,
}

const SKY_STEP: f32 = 0.3;

impl SkyGrid {
    fn new(f: &Formation, rock: &Sampled) -> Self {
        let side = f.bounds().1.x + 0.4 * f.top();
        let n = (2.0 * side / SKY_STEP).ceil() as usize + 1;
        let reach = 2.5 * f.top();
        let dirs: Vec<(Vec3, f32)> = [(0.35f32, 8usize), (0.8, 8), (1.4, 4)]
            .iter()
            .flat_map(|&(el, k)| {
                (0..k).map(move |i| {
                    let az = (i as f32 + 0.5 * el) / k as f32 * std::f32::consts::TAU;
                    (Vec3::new(az.cos() * el.cos(), el.sin(), az.sin() * el.cos()), el.sin() * el.cos())
                })
            })
            .chain([(Vec3::Y, 0.25)])
            .collect();
        let total: f32 = dirs.iter().map(|d| d.1).sum();
        let v = (0..n * n)
            .into_par_iter()
            .map(|i| {
                // Above the formation's buried base and its debris toe, which lie level with the floor.
                let p = Vec3::new(-side + (i % n) as f32 * SKY_STEP, 0.3, -side + (i / n) as f32 * SKY_STEP);
                if rock.at(p) < 0.0 {
                    return 0.3;
                }
                let open: f32 = dirs
                    .iter()
                    .filter(|(d, _)| {
                        let mut t = 0.1;
                        for _ in 0..40 {
                            let h = rock.at(p + *d * t);
                            if h < 0.02 {
                                return false;
                            }
                            t += (0.9 * h).max(0.05);
                            if t > reach {
                                break;
                            }
                        }
                        true
                    })
                    .map(|d| d.1)
                    .sum();
                open / total
            })
            .collect();
        SkyGrid { lo: -side, step: SKY_STEP, n, v }
    }

    fn at(&self, x: f32, z: f32) -> f32 {
        let (u, w) = ((x - self.lo) / self.step, (z - self.lo) / self.step);
        if u < 0.0 || w < 0.0 || u >= (self.n - 1) as f32 || w >= (self.n - 1) as f32 {
            return 1.0;
        }
        let (i, j) = (u as usize, w as usize);
        let (fu, fw) = (u - i as f32, w - j as f32);
        let g = |a: usize, b: usize| self.v[b * self.n + a];
        let near = g(i, j) * (1.0 - fu) + g(i + 1, j) * fu;
        let far = g(i, j + 1) * (1.0 - fu) + g(i + 1, j + 1) * fu;
        let edge = x.abs().max(z.abs()) / -self.lo;
        (near * (1.0 - fw) + far * fw).max(smoothstep(0.7, 1.0, edge))
    }
}

/// Loose stones of the formation's rock: most lie near it, a few out across the floor and up the hills, in drifts; and
/// where the formation is the edge of a larger body of rock, more on the debris slope below its rim.
fn stones(f: &Formation, land: &Land, debris_end: f32, mesh: &mut Mesh) {
    let mut r = Rng(f.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x570e);
    let t = f.top();
    lay(f, land, &mut r, &LOOSE, mesh, |r| {
        let far = r.f() < 0.3;
        let dist = debris_end + if far { r.f().powi(2) * land.standing * 3.0 } else { -0.7 * t * (1.0 - r.f()).ln() };
        let at = Vec2::from_angle(r.angle()) * dist;
        // The pieces that rolled furthest lie on in the runs and on the side the talus's pieces do.
        f.talus.as_ref().is_none_or(|talus| r.f() * 1.5 < talus.drift(at, dist)).then_some(at)
    });
    if f.country_top(0.0, 0.0).is_none() {
        return;
    }
    lay(f, land, &mut r, &RUBBLE, mesh, |r| {
        // As many at each distance out, so they lie thickest near the formation.
        let at = Vec2::from_angle(r.angle()) * SLOPE_REACH * r.f();
        let h = land.ground(at.x, at.y).1?;
        (h > 0.05 && h < SLOPE_TOP * t).then_some(at)
    });
}

// Stones on a valley side's debris slope lie out to this far, below this share of the formation's height.
const SLOPE_REACH: f32 = 160.0;
const SLOPE_TOP: f32 = 0.6;

struct Stones {
    count: usize,
    /// Subdivisions of the sphere each is cut from.
    levels: u32,
    /// The typical size, as a share of the formation's height, and the least and most in metres.
    size: f32,
    least: f32,
    most: f32,
    /// The ranges of the exponent that sharpens the edges between its faces, and of the share of the ground's dust on it.
    sharp: (f32, f32),
    dust: (f32, f32),
}

const LOOSE: Stones = Stones { count: STONES, levels: 3, size: 0.03, least: 0.06, most: 0.9, sharp: (16.0, 32.0), dust: (0.1, 0.35) };
// A slope's rubble is many small pieces, fresh from the rim and too often moved to gather dust; coarser spheres serve,
// since most are far off.
const RUBBLE: Stones = Stones { count: 5000, levels: 2, size: 0.012, least: 0.06, most: 0.4, sharp: (25.0, 40.0), dust: (0.0, 0.1) };

fn lay(f: &Formation, land: &Land, r: &mut Rng, stones: &Stones, mesh: &mut Mesh, mut pick: impl FnMut(&mut Rng) -> Option<Vec2>) {
    let (sphere, faces) = icosphere(stones.levels);
    let t = f.top();
    let mut laid = 0;
    let mut tries = 0;
    while laid < stones.count && tries < stones.count * 40 {
        tries += 1;
        let Some(at) = pick(r) else { continue };
        let (x, z) = (at.x, at.y);
        if fbm(Vec3::new(x, 0.0, z) / (0.8 * t), 3, land.seed ^ 3) < r.range(-0.1, 0.25) {
            continue;
        }
        let size = (t * stones.size * r.range(-2.6, 0.7).exp()).clamp(stones.least, stones.most);
        let y = land.height(x, z);
        let at = Vec3::new(x, y, z);
        // Past `clear` only debris can be, so without debris there is nothing to ask.
        let open = f.talus.is_none() && Vec2::new(x, z).length() > f.clear + 2.0 * size;
        if !open && f.eval(at + Vec3::Y * 0.2, Stage::Weathering) < size * 1.9 {
            continue;
        }
        laid += 1;
        let planes: Vec<(Vec3, f32)> = (0..14)
            .map(|_| {
                let n = Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0)).normalize_or(Vec3::Y);
                (n, r.range(0.78, 1.0))
            })
            .chain([(Vec3::NEG_Y, 0.55)])
            .collect();
        let sharp = r.range(stones.sharp.0, stones.sharp.1);
        let squash = Vec3::new(1.0, r.range(0.45, 0.8), r.range(0.6, 1.0)) * size;
        let turn = Mat3::from_rotation_y(r.angle());
        let sink = Vec3::Y * squash.y * r.range(0.15, 0.45);
        let tilt = Mat3::from_rotation_x(r.range(-0.25, 0.25)) * Mat3::from_rotation_z(r.range(-0.25, 0.25));
        let dust = r.range(stones.dust.0, stones.dust.1);
        let color = (f.rock_color_at(r.range(0.1, 0.9)) * WEATHERED * r.range(0.75, 1.0)).lerp(crate::shape::ground_at(at), dust);
        let nseed = r.next() as u32;
        let base = mesh.vertices.len() as u32;
        let pos: Vec<Vec3> = sphere
            .iter()
            .map(|&v| {
                let inv: f32 = planes.iter().map(|(n, d)| (v.dot(*n).max(0.0) / d).powf(sharp)).sum::<f32>().powf(1.0 / sharp);
                let rad = (1.0 / inv.max(0.6)) * (1.0 + 0.1 * fbm(v * 3.0, 3, nseed));
                at + turn * tilt * (v * rad * squash) - sink
            })
            .collect();
        let mut normals = vec![Vec3::ZERO; pos.len()];
        for tri in faces.chunks(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| i as usize);
            let n = (pos[b] - pos[a]).cross(pos[c] - pos[a]);
            for i in [a, b, c] {
                normals[i] += n;
            }
        }
        for (p, n) in pos.iter().zip(normals) {
            let n = n.normalize_or(Vec3::Y);
            let ground = land.height(p.x, p.z);
            let ao = (0.55 + 0.45 * smoothstep(-0.6, 0.7, n.y)) * (0.6 + 0.4 * smoothstep(0.0, 0.3 * squash.y, p.y - ground));
            mesh.vertices.push(Vertex {
                pos: p.to_array(),
                normal: n.to_array(),
                color: [color.x, color.y, color.z, ao],
                detail: [p.y, 0.0, 1.0, 0.6],
                cover: [-1.0, -1.0, -1.0, NO_VEIN],
            });
        }
        mesh.indices.extend(faces.iter().map(|&i| base + i));
    }
}

/// A unit sphere subdivided from an icosahedron `levels` times, wound outward.
fn icosphere(levels: u32) -> (Vec<Vec3>, Vec<u32>) {
    let g = (1.0 + 5f32.sqrt()) / 2.0;
    let mut v: Vec<Vec3> = [
        (-1.0, g, 0.0),
        (1.0, g, 0.0),
        (-1.0, -g, 0.0),
        (1.0, -g, 0.0),
        (0.0, -1.0, g),
        (0.0, 1.0, g),
        (0.0, -1.0, -g),
        (0.0, 1.0, -g),
        (g, 0.0, -1.0),
        (g, 0.0, 1.0),
        (-g, 0.0, -1.0),
        (-g, 0.0, 1.0),
    ]
    .iter()
    .map(|&(x, y, z)| Vec3::new(x, y, z).normalize())
    .collect();
    let mut f: Vec<u32> = vec![
        0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11, 1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6, 7, 1, 8, 3, 9, 4, 3, 4, 2, 3, 2, 6, 3, 6, 8, 3, 8,
        9, 4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9, 8, 1,
    ];
    for _ in 0..levels {
        let mut mid = std::collections::HashMap::new();
        let mut half = |a: u32, b: u32, v: &mut Vec<Vec3>| {
            *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
                v.push((v[a as usize] + v[b as usize]).normalize());
                v.len() as u32 - 1
            })
        };
        let mut next = Vec::with_capacity(f.len() * 4);
        for t in f.chunks(3) {
            let (a, b, c) = (t[0], t[1], t[2]);
            let (ab, bc, ca) = (half(a, b, &mut v), half(b, c, &mut v), half(c, a, &mut v));
            next.extend([a, ab, ca, b, bc, ab, c, ca, bc, ab, bc, ca]);
        }
        f = next;
    }
    (v, f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    // Out on the floor, which is all of it but the valley side a cut face runs on into, and always where the viewer
    // stands before the formation.
    #[test]
    fn the_floor_is_level_where_the_debris_ends_and_rises_past_where_a_person_stands() {
        for kind in Kind::ALL {
            let f = Formation::of_kind(kind, 0);
            let standing = 3.0 * f.top();
            let land = Land::new(&f, standing);
            let mut far = 0.0f32;
            for i in 0..=64 {
                let a = if i == 64 { crate::FRONT.to_radians() } else { i as f32 / 64.0 * std::f32::consts::TAU };
                let floor = |r: f32| land.ground(r * a.cos(), r * a.sin()).1.is_none();
                let at = |r: f32| land.height(r * a.cos(), r * a.sin());
                assert!(i < 64 || (floor(land.bounds * 0.99) && floor(standing)), "{kind:?}: the viewer stands on a valley side");
                if floor(land.bounds * 0.99) {
                    assert_eq!(at(land.bounds * 0.99), 0.0, "{kind:?}");
                }
                if floor(standing) {
                    assert!(at(standing) < 0.36, "{kind:?}: {} m under the viewer", at(standing));
                }
                far = far.max(at(standing + 20.0 * f.top()));
            }
            assert!(far > 0.5 * f.top(), "{kind:?}: hills reach only {far} m");
        }
        for seed in 0..16 {
            let f = Formation::of_kind(Kind::Columns, seed);
            let land = Land::new(&f, 3.0 * f.top());
            let a = crate::FRONT.to_radians();
            for i in 0..=40 {
                let r = land.bounds + i as f32 / 40.0 * (land.standing - land.bounds);
                let (h, country) = land.ground(r * a.cos(), r * a.sin());
                assert!(country.is_none() && h < 0.36, "columns seed {seed}: {h} m of valley side {r} m out where the viewer stands");
            }
        }
    }

    // A field that bounds the distance to the rock only near it leaves no stone room beside it.
    #[test]
    fn loose_stones_lie_beside_every_kind() {
        for kind in Kind::ALL {
            let f = Formation::of_kind(kind, 0);
            let land = Land::new(&f, 3.0 * f.top());
            let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new() };
            let mut r = Rng(1);
            lay(&f, &land, &mut r, &LOOSE, &mut mesh, |r| {
                Some(Vec2::from_angle(r.angle()) * f.talus.as_ref().map_or(f.clear, |t| t.outer()) * r.range(1.0, 2.0))
            });
            let laid = mesh.vertices.len() / icosphere(LOOSE.levels).0.len();
            assert!(laid == LOOSE.count, "{kind:?}: {laid} of {} stones found room", LOOSE.count);
        }
    }
}
