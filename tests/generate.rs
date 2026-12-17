use glam::Vec3;
use outcrop::{generate, levels, write_glb, write_obj, Formation, Kind, Layer, Layers, Mesh, Sampler, Stage, Vertex, NO_VEIN};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

const VOXEL: f32 = 0.3;
// Whether a rock comes out the same twice needs only its shape: a coarser cell builds it in an eighth of the time.
const SAME: f32 = 0.6;
// Cracks and flakes narrower than a cell leave some faces ambiguous at this probe distance, so the bar is a
// majority well clear of what a flipped mesh scores (under a tenth), not unanimity.
const PROBE: f32 = 0.15;
const FACING: f32 = 0.7;

type Rock = &'static (Formation, Mesh);
type Rocks = Mutex<HashMap<(Kind, u64, Stage), &'static OnceLock<(Formation, Mesh)>>>;

// Each rock the tests look at is generated once, whichever test asks first.
fn staged(kind: Kind, seed: u64, stage: Stage) -> Rock {
    static ROCKS: OnceLock<Rocks> = OnceLock::new();
    let rock = *ROCKS.get_or_init(Default::default).lock().unwrap().entry((kind, seed, stage)).or_insert_with(|| Box::leak(Box::default()));
    rock.get_or_init(|| {
        let f = Formation::of_kind(kind, seed);
        let mesh = generate(&f, VOXEL, stage, Sampler::Cpu).0;
        (f, mesh)
    })
}

fn rock(kind: Kind, seed: u64) -> Rock {
    staged(kind, seed, Stage::Weathering)
}

fn bytes(mesh: &Mesh) -> (&[u8], &[u8]) {
    (bytemuck::cast_slice(&mesh.vertices), bytemuck::cast_slice(&mesh.indices))
}

#[test]
fn same_seed_same_mesh() {
    for kind in Kind::ALL {
        let make = || generate(&Formation::of_kind(kind, 3), SAME, Stage::Weathering, Sampler::Cpu).0;
        let first = make();
        assert!(!first.indices.is_empty() && bytes(&first) == bytes(&make()), "{kind:?}");
    }
}

#[test]
fn every_seed_and_every_kind_is_its_own_rock() {
    let mut seen = HashSet::new();
    for kind in Kind::ALL {
        for seed in 0..4 {
            assert!(seen.insert(bytes(&rock(kind, seed).1).0.to_vec()), "{kind:?} seed {seed} repeats an earlier rock");
        }
    }
}

#[test]
fn seeds_reach_every_kind_and_names_round_trip() {
    let reached: HashSet<Kind> = (0..64).map(|s| Formation::new(s).kind).collect();
    assert_eq!(reached.len(), Kind::ALL.len());
    for kind in Kind::ALL {
        assert_eq!(Kind::named(kind.name()), Some(kind));
    }
    assert_eq!(Kind::named("brick"), None);
    assert_eq!(Stage::ALL.map(|s| Stage::numbered(s.number())), Stage::ALL.map(Some));
    assert_eq!(Stage::numbered(0), None);
    assert_eq!(Stage::numbered(5), None);
}

#[test]
fn rock_stands_on_the_ground_inside_its_bounds() {
    for kind in Kind::ALL {
        for seed in 0..4 {
            for stage in if seed == 0 { &Stage::ALL[..] } else { &[Stage::Weathering] } {
                let stage = *stage;
                let (f, mesh) = staged(kind, seed, stage);
                let (lo, hi) = f.bounds();
                let mut top = f32::MIN;
                for v in &mesh.vertices {
                    let above_ground = v.pos[1] > 0.2;
                    let inside = (0..3).all(|a| v.pos[a] > lo[a] + VOXEL && v.pos[a] < hi[a] - VOXEL);
                    assert!(!above_ground || inside, "{kind:?} seed {seed} {stage:?}: rock at {:?} is cut off by the bounds {lo:?}..{hi:?}", v.pos);
                    top = top.max(v.pos[1]);
                }
                assert!(top > 3.0, "{kind:?} seed {seed} is only {top} m tall");
            }
        }
    }
}

#[test]
fn triangles_and_normals_face_out_of_the_rock() {
    for kind in Kind::ALL {
        let (f, mesh) = rock(kind, 2);
        let rises = |at: Vec3, n: Vec3| f.eval(at + n * PROBE, Stage::Weathering) > f.eval(at - n * PROBE, Stage::Weathering);
        let faces = mesh.indices.chunks(3).filter(|t| {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(mesh.vertices[t[k] as usize].pos));
            rises((a + b + c) / 3.0, (b - a).cross(c - a).normalize_or_zero())
        });
        assert!(faces.count() as f32 > FACING * mesh.triangles() as f32, "{kind:?} faces");
        let normals = mesh.vertices.iter().filter(|v| rises(Vec3::from(v.pos), Vec3::from(v.normal)));
        assert!(normals.count() as f32 > FACING * mesh.vertices.len() as f32, "{kind:?} normals");
        assert!(mesh.vertices.iter().all(|v| (Vec3::from(v.normal).length() - 1.0).abs() < 1e-3), "{kind:?} normals are not unit length");
    }
}

// The vertices of a piece, welded by position: an arête's vertex is split in two, one for each face.
fn pieces(mesh: &Mesh) -> Vec<(f32, f32)> {
    let mut parent: Vec<usize> = (0..mesh.vertices.len()).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    let mut first = std::collections::HashMap::new();
    let join = |p: &mut [usize], a: usize, b: usize| {
        let (a, b) = (find(p, a), find(p, b));
        p[a] = b;
    };
    for (i, v) in mesh.vertices.iter().enumerate() {
        if let Some(&j) = first.get(&v.pos.map(f32::to_bits)) {
            join(&mut parent, i, j);
        } else {
            first.insert(v.pos.map(f32::to_bits), i);
        }
    }
    for t in mesh.indices.chunks(3) {
        join(&mut parent, t[0] as usize, t[1] as usize);
        join(&mut parent, t[0] as usize, t[2] as usize);
    }
    let mut bounds = std::collections::HashMap::<usize, (Vec3, Vec3)>::new();
    for t in mesh.indices.chunks(3) {
        let piece = bounds.entry(find(&mut parent, t[0] as usize)).or_insert((Vec3::MAX, Vec3::MIN));
        for &v in t {
            let p = Vec3::from(mesh.vertices[v as usize].pos);
            *piece = (piece.0.min(p), piece.1.max(p));
        }
    }
    bounds.into_values().map(|(lo, hi)| ((hi - lo).min_element(), lo.y)).collect()
}

#[test]
fn rock_leaves_no_flakes_or_specks_off_the_ground() {
    for kind in Kind::ALL {
        for seed in 0..4 {
            let specks: Vec<_> = pieces(&rock(kind, seed).1).into_iter().filter(|&(across, low)| across < 3.0 * VOXEL && low > 0.3).collect();
            assert!(specks.is_empty(), "{kind:?} seed {seed}: pieces of (thinnest extent, lowest point) {specks:?}");
        }
    }
}

#[test]
fn weathered_rock_is_shaded() {
    for kind in Kind::ALL {
        let (f, mesh) = rock(kind, 1);
        let v = &mesh.vertices;
        assert!(v.iter().all(|v| v.pos.iter().chain(&v.normal).chain(&v.color).chain(&v.detail).chain(&v.cover).all(|x| x.is_finite())), "{kind:?}");
        let colours: HashSet<[u32; 3]> = v.iter().map(|v| [0, 1, 2].map(|c| (v.color[c] * 50.0) as u32)).collect();
        assert!(colours.len() > 20, "{kind:?} has {} colours", colours.len());
        assert!(v.iter().all(|v| (0.15..=1.0).contains(&v.color[3])), "{kind:?} occlusion out of range");
        let open = v.iter().filter(|v| v.color[3] > 0.8).count() as f32 / v.len() as f32;
        assert!((0.2..0.98).contains(&open), "{kind:?}: {open} of the surface is unoccluded");
        assert!(v.iter().all(|v| v.detail[2] > 0.0), "{kind:?} has no grain");
        let bedded = f.bed_normal() != Vec3::Y || v.iter().any(|v| v.detail[1] > 0.0);
        if bedded {
            let far = v.len() / 2;
            for (a, b) in v.iter().zip(&v[far..]).step_by(53) {
                let step = (Vec3::from(b.pos) - Vec3::from(a.pos)).dot(f.bed_normal());
                assert!((b.detail[0] - a.detail[0] - step).abs() < 1.5, "{kind:?}: bed coordinate does not follow the bedding");
            }
            let spread = v.iter().map(|v| v.detail[0]).fold(f32::MIN, f32::max) - v.iter().map(|v| v.detail[0]).fold(f32::MAX, f32::min);
            assert!(spread > 2.0, "{kind:?}: bed coordinate spans only {spread} m");
        }
    }
}

#[test]
fn each_stage_changes_the_shape_and_weathering_keeps_the_height() {
    let height = |m: &Mesh| m.vertices.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max);
    for kind in Kind::ALL {
        let rocks = Stage::ALL.map(|s| staged(kind, 0, s));
        let shapes = rocks.map(|r| r.1.vertices.iter().map(|v| v.pos).collect::<Vec<_>>());
        for (i, pair) in shapes.windows(2).enumerate() {
            assert!(pair[0] != pair[1], "{kind:?}: stage {} leaves stage {} unchanged", i + 2, i + 1);
        }
        let (mass, weathered) = (height(&rocks[0].1), height(&rocks[3].1));
        assert!(weathered > 0.8 * mass, "{kind:?}: {mass} m of rock weathered down to {weathered} m");
    }
}

#[test]
fn each_lighter_level_keeps_about_a_quarter_of_the_triangles_on_maps_that_face_out() {
    let f = Formation::of_kind(Kind::Hoodoos, 1);
    let (levels, ..) = levels(&f, VOXEL, 3, 512, Stage::Weathering, Sampler::Cpu);
    for pair in levels.windows(2) {
        let (full, light) = (pair[0].mesh.triangles(), pair[1].mesh.triangles());
        assert!(light * 3 < full && light * 8 > full, "{full} triangles became {light}");
    }
    let field = |p: Vec3| {
        let h = 0.5 * VOXEL;
        Vec3::new(
            f.eval(p + Vec3::X * h, Stage::Weathering) - f.eval(p - Vec3::X * h, Stage::Weathering),
            f.eval(p + Vec3::Y * h, Stage::Weathering) - f.eval(p - Vec3::Y * h, Stage::Weathering),
            f.eval(p + Vec3::Z * h, Stage::Weathering) - f.eval(p - Vec3::Z * h, Stage::Weathering),
        )
        .normalize_or_zero()
    };
    for l in &levels[1..] {
        let maps = l.maps.as_ref().unwrap();
        assert!(maps.uv.iter().flatten().all(|c| (0.0..=1.0).contains(c)));
        let inward = l
            .mesh
            .indices
            .chunks(3)
            .filter(|t| {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(l.mesh.vertices[t[k] as usize].pos));
                (b - a).cross(c - a).dot(field((a + b + c) / 3.0)) < 0.0
            })
            .count();
        assert!(inward * 20 < l.mesh.triangles(), "{inward} of {} faces point into the rock", l.mesh.triangles());
        // At a vertex the map's normal, read in the vertex's tangent frame, is nearer the field's than the vertex's own.
        let (mut baked, mut smooth) = (0.0, 0.0);
        for (v, (uv, t)) in l.mesh.vertices.iter().zip(maps.uv.iter().zip(&maps.tangent)) {
            let at = |c: f32| ((c * maps.size as f32) as usize).min(maps.size as usize - 1);
            let m = Vec3::from(maps.normal[at(uv[1]) * maps.size as usize + at(uv[0])].map(|c| c as f32 / 127.5 - 1.0));
            let n = Vec3::from(v.normal);
            let tangent = (Vec3::new(t[0], t[1], t[2]) - n * n.dot(Vec3::new(t[0], t[1], t[2]))).normalize_or(n.any_orthonormal_vector());
            let g = field(Vec3::from(v.pos));
            baked += (tangent * m.x + n.cross(tangent) * t[3] * m.y + n * m.z).normalize().dot(g);
            smooth += n.dot(g);
        }
        assert!(baked > smooth, "the maps' normals agree with the field by {baked}, the vertices' by {smooth}");
    }
    let path = std::env::temp_dir().join(format!("outcrop-{}.glb", std::process::id()));
    let bytes = write_glb(&levels, "hoodoos", &path).unwrap();
    let file = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(&file[..4], b"glTF");
    assert_eq!(u32::from_le_bytes(file[8..12].try_into().unwrap()) as usize, file.len());
    assert!(bytes.iter().sum::<usize>() < file.len());
}

#[test]
fn obj_round_trips_the_mesh() {
    let mesh = &rock(Kind::Tor, 0).1;
    let path = std::env::temp_dir().join(format!("outcrop-{}.obj", std::process::id()));
    write_obj(mesh, &path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let count = |prefix: &str| text.lines().filter(|l| l.starts_with(prefix)).count();
    assert_eq!((count("v "), count("vn "), count("f ")), (mesh.vertices.len(), mesh.vertices.len(), mesh.triangles()));
    let first: Vec<usize> =
        text.lines().find(|l| l.starts_with("f ")).unwrap()[2..].split(' ').map(|c| c.split("//").next().unwrap().parse().unwrap()).collect();
    assert_eq!(first, mesh.indices[..3].iter().map(|i| *i as usize + 1).collect::<Vec<_>>());
    let largest = text
        .lines()
        .filter(|l| l.starts_with("f "))
        .flat_map(|l| l[2..].split(' '))
        .map(|c| c.split("//").next().unwrap().parse::<usize>().unwrap())
        .max();
    assert_eq!(largest, Some(mesh.vertices.len()));
}

// Where a pair starts, the offset to its other point, and how far the field jumps between them.
type Step = (Vec3, Vec3, f32);

// A field that steps, or eases a step over a sliver of a cell, puts its surface wherever the grid happens to sample it,
// so cracks, seams and walls serrate. Pairs of points within 15 cm of the exposed surface of the jointed kinds (above
// the ground, talus included), seeds 0 and 1, 2 mm apart and a fifth of the default 6 cm cell apart, are drawn from a fixed sequence
// until each chunk keeps its share: a step of 2 cm shows in the first, and a 12 cm one eased over a fifth of a cell in
// the second.
#[test]
fn jointed_fields_have_no_steps() {
    use rayon::prelude::*;
    const BAND: f32 = 0.15;
    const PAIRS: [(f32, f32); 2] = [(0.002, 0.02), (0.012, 0.06)];
    const LEAST: usize = 40_000;
    const CHUNKS: u64 = 64;
    const SEEDS: u64 = 2;
    const KEEP: usize = LEAST.div_ceil((SEEDS * CHUNKS) as usize);
    const DRAWS: u64 = 60_000;
    const COARSE: f32 = 0.2;
    // The field grows by at most about 3 per metre, so the band lies within this field value of the surface.
    const STEEPEST: f32 = 3.0;
    let unit = |h: u64| {
        let h = (h ^ (h >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
        let h = (h ^ (h >> 33)).wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        ((h ^ (h >> 33)) >> 40) as f32 / (1u64 << 24) as f32
    };
    let mut failures = Vec::new();
    for kind in [Kind::Butte, Kind::Cuesta, Kind::Tor] {
        for stage in [Stage::Structure, Stage::Weathering] {
            let mut pairs = 0;
            let mut steps: [Vec<(u64, Step)>; 2] = Default::default();
            for seed in 0..SEEDS {
                let f = Formation::of_kind(kind, seed);
                let (lo, hi) = f.bounds();
                let n = ((hi - lo) / COARSE).ceil().as_uvec3();
                let cells: Vec<Vec3> = (0..n.x * n.y * n.z)
                    .into_par_iter()
                    .filter_map(|i| {
                        let corner = lo + Vec3::new((i % n.x) as f32, (i / n.x % n.y) as f32, (i / (n.x * n.y)) as f32) * COARSE;
                        let near = f.eval(corner + Vec3::splat(COARSE * 0.5), stage).abs() < STEEPEST * (BAND + COARSE);
                        (corner.y + COARSE > 0.0 && near).then_some(corner)
                    })
                    .collect();
                let found: Vec<(usize, Vec<(usize, Step)>)> = (0..CHUNKS)
                    .into_par_iter()
                    .map(|chunk| {
                        let (mut kept, mut found) = (0, Vec::new());
                        for i in 0..DRAWS {
                            if kept == KEEP {
                                break;
                            }
                            let h = |k: u64| unit((seed << 48) ^ (chunk << 40) ^ (i << 4) ^ k);
                            let cell = cells[((h(0) * cells.len() as f32) as usize).min(cells.len() - 1)];
                            let p = cell + Vec3::new(h(1), h(2), h(3)) * COARSE;
                            if p.y <= 0.0 {
                                continue;
                            }
                            let v = f.eval(p, stage);
                            if v.abs() > STEEPEST * BAND {
                                continue;
                            }
                            let g = Vec3::AXES.map(|a| f.eval(p + a * 0.001, stage) - f.eval(p - a * 0.001, stage));
                            if v.abs() > BAND * Vec3::from(g).length() / 0.002 {
                                continue;
                            }
                            kept += 1;
                            let z = h(4) * 2.0 - 1.0;
                            let a = h(5) * std::f32::consts::TAU;
                            let dir = Vec3::new((1.0 - z * z).sqrt() * a.cos(), z, (1.0 - z * z).sqrt() * a.sin());
                            for (k, (apart, most)) in PAIRS.into_iter().enumerate() {
                                let jump = (f.eval(p + dir * apart, stage) - v).abs();
                                if jump > most {
                                    found.push((k, (p, dir * apart, jump)));
                                }
                            }
                        }
                        (kept, found)
                    })
                    .collect();
                for (kept, found) in found {
                    pairs += kept;
                    for (k, step) in found {
                        steps[k].push((seed, step));
                    }
                }
            }
            println!("{kind:?} {stage:?}: {} steps 2 mm apart and {} 12 mm apart over {pairs} pairs", steps[0].len(), steps[1].len());
            if pairs < LEAST || steps.iter().any(|s| !s.is_empty()) {
                failures.push(format!("{kind:?} {stage:?}: {pairs} pairs, steps {steps:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

fn layered(kind: Kind, layers: Layers) -> Mesh {
    generate(&Formation::of_kind(kind, 1).with_layers(layers), VOXEL, Stage::Weathering, Sampler::Cpu).0
}

fn covered(v: &Vertex, layer: Layer) -> bool {
    match layer {
        Layer::Dust => v.cover[0] > 0.0,
        Layer::Lichen => v.cover[1] > 0.0,
        Layer::Moss => v.cover[2] > 0.0,
        Layer::Veins => v.cover[3].abs() < 1.0,
        Layer::Streaks => unreachable!("streaks are in the vertex colour"),
    }
}

#[test]
fn each_layer_switches_off_alone_and_leaves_the_shape() {
    let kind = Kind::Dome;
    let all = &rock(kind, 1).1;
    let bare = layered(kind, Layers::NONE);
    assert!(bare.vertices.iter().all(|v| v.cover == [-1.0, -1.0, -1.0, NO_VEIN]), "{kind:?}");
    for layer in Layer::ALL {
        let one = layered(kind, Layers::NONE.with(layer));
        let all_but = layered(kind, Layers::ALL.without(layer));
        for m in [&one, &all_but] {
            assert!(
                m.indices == bare.indices && m.vertices.iter().zip(&bare.vertices).all(|(a, b)| a.pos == b.pos && a.normal == b.normal),
                "{kind:?} {layer:?}"
            );
        }
        let channel = match layer {
            Layer::Dust => Some(0),
            Layer::Lichen => Some(1),
            Layer::Moss => Some(2),
            Layer::Veins => Some(3),
            Layer::Streaks => None,
        };
        let changed = |a: &Vertex, b: &Vertex| match channel {
            Some(c) => a.cover[c] != b.cover[c],
            None => a.color != b.color,
        };
        let others_same =
            |a: &Vertex, b: &Vertex| (0..4).all(|c| Some(c) == channel || a.cover[c] == b.cover[c]) && (channel.is_none() || a.color == b.color);
        assert!(one.vertices.iter().zip(&bare.vertices).any(|(a, b)| changed(a, b)), "{kind:?}: {layer:?} on changes nothing");
        assert!(one.vertices.iter().zip(&bare.vertices).all(|(a, b)| others_same(a, b)), "{kind:?}: {layer:?} changes another layer");
        assert!(all_but.vertices.iter().zip(&all.vertices).all(|(a, b)| others_same(a, b)), "{kind:?}: {layer:?} off changes another layer");
        assert!(all_but.vertices.iter().zip(&bare.vertices).all(|(a, b)| !changed(a, b)), "{kind:?}: {layer:?} off still shows");
    }
}

#[test]
fn layers_lie_by_slope_and_exposure() {
    let meshes: Vec<&Mesh> = Kind::ALL.into_iter().map(|k| &rock(k, 1).1).collect();
    let v: Vec<&Vertex> = meshes.iter().flat_map(|m| &m.vertices).collect();
    let mean = |layer: Option<Layer>, of: fn(&Vertex) -> f32| {
        let s: Vec<f32> = v.iter().filter(|x| layer.is_none_or(|l| covered(x, l))).map(|x| of(x)).collect();
        assert!(s.len() > 100, "{layer:?} covers {} vertices", s.len());
        s.iter().sum::<f32>() / s.len() as f32
    };
    let up = |x: &Vertex| x.normal[1];
    let open = |x: &Vertex| x.color[3];
    assert!(
        mean(Some(Layer::Dust), up) > mean(None, up) + 0.3,
        "dust does not lie on ledges: {} against {}",
        mean(Some(Layer::Dust), up),
        mean(None, up)
    );
    assert!(
        mean(Some(Layer::Moss), open) < mean(None, open) - 0.25,
        "moss is not in the shade: {} against {}",
        mean(Some(Layer::Moss), open),
        mean(None, open)
    );
    assert!(
        mean(Some(Layer::Lichen), open) > mean(Some(Layer::Moss), open) + 0.2,
        "lichen is no more open than moss: {}",
        mean(Some(Layer::Lichen), open)
    );
    let veins = meshes.iter().filter(|m| m.vertices.iter().any(|x| x.cover[3].abs() < 4.0)).count();
    assert!(veins >= 4, "veins come near the surface of only {veins} kinds");
}

// Granite stands long exposed: only scars where its rind flaked off and rock under overhangs are fresh, so lichen crusts
// much of the rock that faces the sky above the swell of ground it stands in.
#[test]
fn a_tor_is_old_rock() {
    for seed in 0..4 {
        let m = &rock(Kind::Tor, seed).1;
        let height = m.vertices.iter().map(|v| v.pos[1]).fold(0.0, f32::max);
        let open: Vec<&Vertex> = m.vertices.iter().filter(|x| x.pos[1] > 0.25 * height && x.normal[1] > 0.3 && x.color[3] > 0.8).collect();
        let lichen = open.iter().filter(|x| covered(x, Layer::Lichen)).count() as f32 / open.len() as f32;
        println!("tor seed {seed}: lichen crusts {lichen} of {} open vertices", open.len());
        assert!(open.len() > 200 && lichen > 0.2, "seed {seed}: lichen crusts {lichen} of {} open vertices", open.len());
    }
}
