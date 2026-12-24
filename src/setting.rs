use crate::cover::Laid;
use crate::noise::{fbm, ridged};
use crate::shape::{smoothstep, Rng};
use crate::talus::{Lump, Talus};
use crate::{Formation, Mesh, Sampled, Stage, Vertex};
use core::f32::consts::{FRAC_PI_2, FRAC_PI_3};
use glam::{Mat3, Vec2, Vec3};
use rayon::prelude::*;

const SEGMENTS: usize = 720;
const FINEST: f32 = 0.25;
/// How far out the land runs, in metres.
pub const EXTENT: f32 = 8000.0;
const STONES: usize = 600;
const BANDS: usize = 64;

/// The land a formation stands in: a floor of sand out to `standing` metres from its axis (where the viewer stands),
/// drifted against the rock's foot unless a cliff's talus runs out over it, swelling low past it, rising past where the viewer stands into hills and,
/// kilometres out, ridges; loose stones of the formation's own rock lie on it. The rock is read as the mesher sampled
/// it.
pub fn setting(f: &Formation, rock: &Sampled, standing: f32) -> Mesh {
    let land = Land::new(f, standing, Near::new(f, &|p| rock.at(p)));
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
            let bands = &bands;
            let mean = &mean;
            (0..SEGMENTS).map(move |s| {
                let a = s as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
                let (x, z) = (r * a.cos(), r * a.sin());
                // Far off, beds thinner than the spacing of the land's vertices blend into their mean.
                land.vertex(x, z, |p| {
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
    stones(f, &land, &mut mesh);
    mesh
}

// How far banked sand reaches out from the rock, least and most, and how much further downwind.
const BANK_REACH: (f32, f32) = (1.0, 3.0);
const BANK_DOWNWIND: f32 = 0.8;

// Hummocks stand this share of the formation's height, within a least and a most, and thin out from this share of the
// way from the bounds to where the viewer stands.
const HUMMOCKS: (f32, f32, f32) = (0.03, 0.1, 0.25);
const HUMMOCKS_TO: f32 = 0.4;

// A cliff's debris thins out over the sand this share of the formation's height before the sand's relief rises.
const SETTLED: f32 = 0.6;

// Exposed rock darkens as it weathers, so the hills and loose stones are darker than the formation's fresh colour.
const WEATHERED: f32 = 0.85;

struct Land<'a> {
    f: &'a Formation,
    seed: u32,
    top: f32,
    bounds: f32,
    standing: f32,
    near: Near,
    /// Which way the wind that drifts the sand blows, from the seed.
    wind: Vec2,
}

impl<'a> Land<'a> {
    fn new(f: &'a Formation, standing: f32, near: Near) -> Self {
        let bounds = f.bounds().1.x;
        let wind = Vec2::from_angle(Rng(f.seed ^ 0x3d1f).angle());
        Land { f, seed: f.seed as u32 ^ 0x1a2d, top: f.top(), bounds, standing: standing.max(bounds * 1.2), near, wind }
    }

    /// Sand banked against the rock's foot: deepest against it and thinning outward, in drifts that run furthest
    /// downwind, so the rock meets the floor on a line that wanders up and down its debris.
    fn banked(&self, p: Vec2) -> f32 {
        // A cliff's talus runs out over the plain itself, its pieces thinning onto the sand; a drift over its toe would
        // bury them on a line.
        if self.f.apron_top() > 0.0 {
            return 0.0;
        }
        let t = self.top;
        let lee = p.normalize_or_zero().dot(self.wind).max(0.0);
        let reach = (0.1 * t).clamp(BANK_REACH.0, BANK_REACH.1) * (1.0 + BANK_DOWNWIND * lee);
        let q = Vec3::new(p.x, 0.0, p.y);
        let heap = (0.5 + 1.2 * fbm(q / 2.5, 3, self.seed ^ 23)).max(0.0);
        (0.04 * t).clamp(0.2, 0.6) * heap * (0.7 + 0.3 * lee) * (-self.near.gap(p.x, p.y).max(0.0) / reach).exp()
    }

    /// How far from the rock the sand's ridges and hummocks rise: clear of a cliff's talus, whose pieces thin out over
    /// the sand past its toe, and close against other rock.
    fn settled(&self) -> f32 {
        if self.f.apron_top() > 0.0 {
            SETTLED * self.top
        } else {
            2.0
        }
    }

    /// The land's height, and the country rock's top where that is what the land is.
    fn ground(&self, x: f32, z: f32) -> (f32, Option<f32>) {
        let p = Vec2::new(x, z);
        let r = p.length();
        let q = Vec3::new(x, 0.0, z);
        let t = self.top;
        let s = self.seed;
        // Low swells on the floor, small enough that a person standing on it still sees over them.
        let swell = (0.25f32).min(0.04 * t) * (0.5 + fbm(q / (2.5 * t), 3, s)) * smoothstep(self.bounds, self.bounds + 0.8 * t, r);
        // Wind-cut ridges of sand across the wind, a few metres apart, low enough to walk over.
        let (along, across) = (p.dot(self.wind), p.perp_dot(self.wind));
        let cut = 0.35 * ridged(Vec3::new(along / 9.0, 0.0, across / 20.0), 2, s ^ 29) * (0.4 + fbm(q / 30.0, 2, s ^ 31)).clamp(0.0, 1.0);
        let swell = swell + cut * smoothstep(0.0, self.settled(), self.near.gap(x, z));
        let past = r - self.standing;
        let rolling = 0.5 + fbm(q / (7.0 * t), 5, s ^ 5);
        let crest = ridged(q / (13.0 * t), 4, s ^ 7);
        let hills = t * (0.3 + 1.8 * smoothstep(0.0, 14.0 * t, past)) * (rolling * 0.8 + crest * crest * 1.2) * smoothstep(0.0, 3.0 * t, past);
        let ridges = 260.0 * ridged(q / 1800.0, 5, s ^ 13) * smoothstep(600.0, 3000.0, r);
        // Hummocks of sand and grit between the rock and where a person stands, which hide stretches of its foot.
        let thinning = self.bounds + HUMMOCKS_TO * (self.standing - self.bounds);
        let hummocks = (HUMMOCKS.0 * t).clamp(HUMMOCKS.1, HUMMOCKS.2)
            * (0.3 + fbm(q / 4.0, 3, s ^ 37)).max(0.0)
            * smoothstep(0.0, 0.75 * self.settled(), self.near.gap(x, z))
            * (1.0 - smoothstep(thinning, self.standing, r));
        let plain = swell + hills + hummocks + self.banked(p);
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
    fn vertex(&self, x: f32, z: f32, rock: impl Fn(Vec3) -> Vec3) -> Vertex {
        let sky = self.near.sky(x, z);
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
            cover: Laid::BARE.cover,
            weather: Laid::BARE.weather,
        }
    }
}

/// What the ground near the formation sees of it, on a grid over its bounds read through the sampled rock (its exact
/// field costs a thousand samples a node): about how far off the rock is, out to where banked sand has thinned to
/// nothing, and, nearer, how much sky shows past it.
struct Near {
    lo: f32,
    n: usize,
    gap: Vec<f32>,
    /// How far out from the axis the sky is marched; past it the rock hides little of it.
    sky_side: f32,
    sky: Vec<f32>,
}

const NEAR_STEP: f32 = 0.3;
// The sky is marched this far past the bounds, as a share of the formation's height.
const SKY_OUT: f32 = 0.4;
// Banked sand has thinned to a twentieth this many of its reaches out.
const BANK_GONE: f32 = 3.0;

impl Near {
    fn new(f: &Formation, rock: &(impl Fn(Vec3) -> f32 + Sync)) -> Self {
        let sky_side = f.bounds().1.x + SKY_OUT * f.top();
        // The gap is read up to 0.9 of the way out (`gap`), past the sky's reach and the sand's.
        let side = sky_side.max(f.bounds().1.x + BANK_GONE * BANK_REACH.1 * (1.0 + BANK_DOWNWIND)) / 0.9;
        let n = (2.0 * side / NEAR_STEP).ceil() as usize + 1;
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
        let (gap, sky) = (0..n * n)
            .into_par_iter()
            .map(|i| {
                // Above the formation's buried base and its debris toe, which lie level with the floor.
                let p = Vec3::new(-side + (i % n) as f32 * NEAR_STEP, 0.3, -side + (i / n) as f32 * NEAR_STEP);
                let gap = rock(p);
                if gap < 0.0 {
                    return (gap, 0.3);
                }
                if p.x.abs().max(p.z.abs()) > sky_side {
                    return (gap, 1.0);
                }
                let open: f32 = dirs
                    .iter()
                    .filter(|(d, _)| {
                        let mut t = 0.1;
                        for _ in 0..40 {
                            let h = rock(p + *d * t);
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
                (gap, open / total)
            })
            .unzip();
        Near { lo: -side, n, gap, sky_side, sky }
    }

    // Bilinear on the grid, and `outside` past its edge.
    fn read(&self, v: &[f32], x: f32, z: f32, outside: f32) -> f32 {
        let (u, w) = ((x - self.lo) / NEAR_STEP, (z - self.lo) / NEAR_STEP);
        if u < 0.0 || w < 0.0 || u >= (self.n - 1) as f32 || w >= (self.n - 1) as f32 {
            return outside;
        }
        let (i, j) = (u as usize, w as usize);
        let (fu, fw) = (u - i as f32, w - j as f32);
        let g = |a: usize, b: usize| v[b * self.n + a];
        let near = g(i, j) * (1.0 - fu) + g(i + 1, j) * fu;
        let far = g(i, j + 1) * (1.0 - fu) + g(i + 1, j + 1) * fu;
        near * (1.0 - fw) + far * fw
    }

    fn sky(&self, x: f32, z: f32) -> f32 {
        let edge = x.abs().max(z.abs()) / self.sky_side;
        self.read(&self.sky, x, z, 1.0).max(smoothstep(0.7, 1.0, edge))
    }

    /// About how many metres off the rock is, 0.3 m above the floor: the sampled field, which is a distance bound.
    fn gap(&self, x: f32, z: f32) -> f32 {
        let edge = x.abs().max(z.abs()) / -self.lo;
        self.read(&self.gap, x, z, f32::INFINITY) + 1e3 * smoothstep(0.9, 1.0, edge)
    }
}

/// Loose stones of the formation's rock: most lie near it, a few out across the floor and up the hills, in drifts; and
/// where the formation is the edge of a larger body of rock, more on the debris slope below its rim.
fn stones(f: &Formation, land: &Land, mesh: &mut Mesh) {
    let mut r = Rng(f.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x570e);
    let t = f.top();
    let strays = f.field.talus.get().map(|talus| {
        let (lump, colors) = talus.strays(&f.words);
        Strays { talus, lump, colors }
    });
    lay(f, land, &mut r, &LOOSE, strays.as_ref().filter(|s| !s.colors.is_empty()), mesh, |r| {
        let far = r.f() < 0.3;
        let out = if far { r.f().powi(2) * land.standing * 3.0 } else { -0.7 * t * (1.0 - r.f()).ln() };
        let way = Vec2::from_angle(r.angle());
        // Counted from where the talus gives out that way, which lies nearer the rock on some sides than others.
        let dist = out + f.field.talus.get().map_or(f.field.clear, |talus| talus.runout(&f.words, way));
        let at = way * dist;
        // The pieces that rolled furthest lie on in the runs and on the side the talus's pieces do.
        f.field.talus.get().is_none_or(|talus| r.f() * 1.5 < talus.drift(at, dist)).then_some(at)
    });
    if f.country_top(0.0, 0.0).is_none() {
        return;
    }
    // A stream of its own, so the loose stones' draws leave the rubble where it lies.
    let mut r = Rng(f.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x2b1e);
    lay(f, land, &mut r, &RUBBLE, None, mesh, |r| {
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
    /// The scale of their sizes, as a share of the formation's height, and the least and most in metres.
    size: f32,
    least: f32,
    most: f32,
    /// The ranges of the exponent that sharpens the edges between its faces, and of the share of the ground's dust on it.
    sharp: (f32, f32),
    dust: (f32, f32),
}

/// What rolled out over the plain from a formation's talus: how its rock breaks, and its biggest pieces' colours.
struct Strays<'a> {
    talus: &'a Talus,
    lump: Lump,
    colors: Vec<Vec3>,
}

const LOOSE: Stones = Stones { count: STONES, levels: 3, size: 0.03, least: 0.06, most: 0.9, sharp: (16.0, 32.0), dust: (0.1, 0.35) };
// A slope's rubble is many small pieces, fresh from the rim and too often moved to gather dust; coarser spheres serve,
// since most are far off.
const RUBBLE: Stones = Stones { count: 5000, levels: 2, size: 0.012, least: 0.06, most: 0.4, sharp: (25.0, 40.0), dust: (0.0, 0.1) };

/// Lays `stones`, each one of `strays`' pieces where there are any, at the places `pick` gives.
fn lay(
    f: &Formation,
    land: &Land,
    r: &mut Rng,
    stones: &Stones,
    strays: Option<&Strays>,
    mesh: &mut Mesh,
    mut pick: impl FnMut(&mut Rng) -> Option<Vec2>,
) {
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
        let open = !f.field.talus.some && Vec2::new(x, z).length() > f.field.clear + 2.0 * size;
        if !open && f.eval(at + Vec3::Y * 0.2, Stage::Weathering) < size * 1.9 {
            continue;
        }
        laid += 1;
        let stray = strays.map(|s| (s, s.colors[r.below(s.colors.len() as u32) as usize]));
        let square = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z, Vec3::Y, Vec3::NEG_Y].map(|n| (n, 1.0));
        // A piece keeps the faces it broke along, with an edge or a corner knocked off where it fell; a drum lies on
        // its side. Only chunks roll this far: a flat slab slides and stops on the slope.
        let chunk = |r: &mut Rng| Vec3::new(1.0, r.range(0.45, 0.8), r.range(0.6, 1.0));
        let (planes, sharp, squash, lie): (Vec<(Vec3, f32)>, f32, Vec3, Mat3) = match stray {
            Some((s, _)) => {
                let (faces, sharp, lie) = match s.lump {
                    Lump::Block => (square.to_vec(), r.range(40.0, 60.0), Mat3::IDENTITY),
                    Lump::Boulder => (square.to_vec(), r.range(6.0, 10.0), Mat3::IDENTITY),
                    Lump::Prism(_) => {
                        let sides = (0..6).map(|k| (Vec3::new(((k as f32 + 0.5) * FRAC_PI_3).cos(), 0.0, ((k as f32 + 0.5) * FRAC_PI_3).sin()), 1.0));
                        (sides.chain([(Vec3::Y, 1.4), (Vec3::NEG_Y, 1.4)]).collect(), r.range(40.0, 60.0), Mat3::from_rotation_x(FRAC_PI_2))
                    }
                };
                let knocked = oblique(r, 3).into_iter().map(|(n, d)| (n, d * 1.4));
                (faces.into_iter().chain(knocked).collect(), sharp, chunk(r), lie)
            }
            None => {
                let planes = oblique(r, 14).into_iter().chain([(Vec3::NEG_Y, 0.55)]).collect();
                (planes, r.range(stones.sharp.0, stones.sharp.1), chunk(r), Mat3::IDENTITY)
            }
        };
        let squash = squash * size;
        let turn = Mat3::from_rotation_y(r.angle());
        let height = (lie * squash).y.abs();
        let sink = Vec3::Y * height * r.range(0.15, 0.45);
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
                at + turn * tilt * lie * (v * rad * squash) - sink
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
            let ao = (0.55 + 0.45 * smoothstep(-0.6, 0.7, n.y)) * (0.6 + 0.4 * smoothstep(0.0, 0.3 * height, p.y - ground));
            let (color, laid) = stray.map_or((color, Laid::BARE), |(s, c)| f.stray(s.talus, c, *p, n));
            mesh.vertices.push(Vertex {
                pos: p.to_array(),
                normal: n.to_array(),
                color: [color.x, color.y, color.z, ao],
                detail: [p.y, 0.0, 1.0, 0.6],
                cover: laid.cover,
                weather: laid.weather,
            });
        }
        mesh.indices.extend(faces.iter().map(|&i| base + i));
    }
}

/// `n` planes cutting a stone, each a direction and how far out it cuts.
fn oblique(r: &mut Rng, n: usize) -> Vec<(Vec3, f32)> {
    (0..n)
        .map(|_| {
            let n = Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0)).normalize_or(Vec3::Y);
            (n, r.range(0.78, 1.0))
        })
        .collect()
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

    // Rock that is far from everywhere: no sand banked against it, and all of the sky.
    fn open(f: &Formation) -> Near {
        Near::new(f, &|_| 1e6)
    }

    // Out on the floor, which is all of it but the valley side a cut face runs on into, and always where the viewer
    // stands before the formation.
    #[test]
    fn the_floor_is_low_where_the_debris_ends_and_rises_past_where_a_person_stands() {
        for kind in Kind::ALL {
            let f = Formation::of_kind(kind, 0);
            let standing = 3.0 * f.top();
            let land = Land::new(&f, standing, open(&f));
            let mut far = 0.0f32;
            for i in 0..=64 {
                let a = if i == 64 { crate::FRONT.to_radians() } else { i as f32 / 64.0 * std::f32::consts::TAU };
                let floor = |r: f32| land.ground(r * a.cos(), r * a.sin()).1.is_none();
                let at = |r: f32| land.height(r * a.cos(), r * a.sin());
                assert!(i < 64 || (floor(land.bounds * 0.99) && floor(standing)), "{kind:?}: the viewer stands on a valley side");
                if floor(land.bounds * 0.99) {
                    assert!(at(land.bounds * 0.99) < 0.36 + 1.3 * HUMMOCKS.2, "{kind:?}: {} m where the debris ends", at(land.bounds * 0.99));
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
            let land = Land::new(&f, 3.0 * f.top(), open(&f));
            let a = crate::FRONT.to_radians();
            for i in 0..=40 {
                let r = land.bounds + i as f32 / 40.0 * (land.standing - land.bounds);
                let (h, country) = land.ground(r * a.cos(), r * a.sin());
                assert!(
                    country.is_none() && h < 0.36 + 1.3 * HUMMOCKS.2,
                    "columns seed {seed}: {h} m of valley side {r} m out where the viewer stands"
                );
            }
        }
    }

    // A field that bounds the distance to the rock only near it leaves no stone room beside it.
    #[test]
    fn loose_stones_lie_beside_every_kind() {
        for kind in Kind::ALL {
            let f = Formation::of_kind(kind, 0);
            let land = Land::new(&f, 3.0 * f.top(), open(&f));
            let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new() };
            let mut r = Rng(1);
            lay(&f, &land, &mut r, &LOOSE, None, &mut mesh, |r| {
                Some(Vec2::from_angle(r.angle()) * f.field.talus.get().map_or(f.field.clear, |t| t.outer()) * r.range(1.0, 2.0))
            });
            let laid = mesh.vertices.len() / icosphere(LOOSE.levels).0.len();
            assert!(laid == LOOSE.count, "{kind:?}: {laid} of {} stones found room", LOOSE.count);
        }
    }
}
