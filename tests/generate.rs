use glam::Vec3;
use outcrop::{generate, thin_patches, write_obj, Formation, Kind, Mesh, Stage};
use std::collections::HashSet;

const VOXEL: f32 = 0.3;
// Cracks and flakes narrower than a cell leave some faces ambiguous at this probe distance, so the bar is a
// majority well clear of what a flipped mesh scores (under a tenth), not unanimity.
const PROBE: f32 = 0.15;
const FACING: f32 = 0.7;

fn rock(kind: Kind, seed: u64) -> (Formation, Mesh) {
    let f = Formation::of_kind(kind, seed);
    let mesh = generate(&f, VOXEL, Stage::Weathering).0;
    (f, mesh)
}

fn bytes(mesh: &Mesh) -> (&[u8], &[u8]) {
    (bytemuck::cast_slice(&mesh.vertices), bytemuck::cast_slice(&mesh.indices))
}

#[test]
fn same_seed_same_mesh() {
    for kind in Kind::ALL {
        let (a, b) = (rock(kind, 3).1, rock(kind, 3).1);
        assert!(bytes(&a) == bytes(&b), "{kind:?}");
    }
}

#[test]
fn every_seed_and_every_kind_is_its_own_rock() {
    let mut seen = HashSet::new();
    for kind in Kind::ALL {
        for seed in 0..8 {
            let mesh = rock(kind, seed).1;
            assert!(seen.insert(bytes(&mesh).0.to_vec()), "{kind:?} seed {seed} repeats an earlier rock");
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
    assert_eq!(Stage::ALL.map(|s| Stage::numbered(s as u32)), Stage::ALL.map(Some));
    assert_eq!(Stage::numbered(0), None);
    assert_eq!(Stage::numbered(5), None);
}

#[test]
fn rock_stands_on_the_ground_inside_its_bounds() {
    for kind in Kind::ALL {
        for seed in 0..4 {
            for stage in Stage::ALL {
                let f = Formation::of_kind(kind, seed);
                let (lo, hi) = f.bounds();
                let mesh = generate(&f, VOXEL, stage).0;
                assert!(mesh.triangles() > 1500, "{kind:?} seed {seed}: {} triangles", mesh.triangles());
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
fn weathering_keeps_the_height() {
    let height = |m: &Mesh| m.vertices.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max);
    for kind in Kind::ALL {
        for seed in 0..6 {
            let (f, mesh) = rock(kind, seed);
            let mass = height(&generate(&f, VOXEL, Stage::Mass).0);
            assert!(height(&mesh) > 0.8 * mass, "{kind:?} seed {seed}: {mass} m of rock weathered down to {} m", height(&mesh));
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
fn fractured_rock_leaves_no_flakes_or_specks_off_the_ground() {
    for kind in [Kind::Butte, Kind::Cuesta, Kind::Tor, Kind::Columns] {
        for (seed, voxel) in [(0, VOXEL), (1, VOXEL), (2, VOXEL), (3, VOXEL), (0, 0.06)] {
            let mesh = generate(&Formation::of_kind(kind, seed), voxel, Stage::Weathering).0;
            let specks: Vec<_> = pieces(&mesh).into_iter().filter(|&(across, low)| across < 3.0 * voxel && low > 0.3).collect();
            assert!(specks.is_empty(), "{kind:?} seed {seed} at {voxel} m: pieces of (thinnest extent, lowest point) {specks:?}");
        }
    }
}

#[test]
fn weathered_rock_is_shaded() {
    for kind in Kind::ALL {
        let (f, mesh) = rock(kind, 1);
        let v = &mesh.vertices;
        assert!(v.iter().all(|v| v.pos.iter().chain(&v.normal).chain(&v.color).chain(&v.detail).all(|x| x.is_finite())), "{kind:?}");
        let colours: HashSet<[u32; 3]> = v.iter().map(|v| [0, 1, 2].map(|c| (v.color[c] * 50.0) as u32)).collect();
        assert!(colours.len() > 20, "{kind:?} has {} colours", colours.len());
        assert!(v.iter().all(|v| (0.15..=1.0).contains(&v.color[3])), "{kind:?} occlusion out of range");
        let open = v.iter().filter(|v| v.color[3] > 0.8).count() as f32 / v.len() as f32;
        assert!((0.2..0.98).contains(&open), "{kind:?}: {open} of the surface is unoccluded");
        assert!(v.iter().all(|v| v.detail[2] > 0.0), "{kind:?} has no grain");
        let bedded = f.bed_normal() != Vec3::Y || v.iter().any(|v| v.detail[1] > 0.0);
        assert_eq!(bedded, !matches!(kind, Kind::Columns | Kind::Karst | Kind::Dome), "{kind:?} lamination");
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
fn each_stage_changes_the_shape() {
    for kind in Kind::ALL {
        let f = Formation::of_kind(kind, 1);
        let shapes = Stage::ALL.map(|s| generate(&f, VOXEL, s).0.vertices.iter().map(|v| v.pos).collect::<Vec<_>>());
        for (i, pair) in shapes.windows(2).enumerate() {
            assert!(pair[0] != pair[1], "{kind:?}: stage {} leaves stage {} unchanged", i + 2, i + 1);
        }
    }
}

#[test]
fn a_finer_cell_gives_a_finer_mesh_of_the_same_rock() {
    let f = Formation::of_kind(Kind::Hoodoos, 4);
    let coarse = generate(&f, 0.3, Stage::Weathering).0;
    let fine = generate(&f, 0.15, Stage::Weathering).0;
    assert!(fine.triangles() > 3 * coarse.triangles());
    let top = |m: &Mesh| m.vertices.iter().map(|v| v.pos[1]).fold(f32::MIN, f32::max);
    assert!((top(&fine) - top(&coarse)).abs() < 0.3);
}

#[test]
fn obj_round_trips_the_mesh() {
    let mesh = rock(Kind::Tor, 0).1;
    let path = std::env::temp_dir().join(format!("outcrop-{}.obj", std::process::id()));
    write_obj(&mesh, &path).unwrap();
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

struct Look {
    kind: Kind,
    seed: u64,
    aspect: f32,
    color: Vec3,
}

fn look(seed: u64) -> Look {
    let f = Formation::new(seed);
    let mesh = generate(&f, VOXEL, Stage::Weathering).0;
    let standing: Vec<_> = mesh.vertices.iter().filter(|v| v.pos[1] > 1.0).collect();
    let height = standing.iter().map(|v| v.pos[1]).fold(0.0, f32::max);
    let reach = standing.iter().map(|v| v.pos[0].hypot(v.pos[2])).fold(0.0, f32::max);
    let color = standing.iter().map(|v| Vec3::new(v.color[0], v.color[1], v.color[2])).sum::<Vec3>() / standing.len() as f32;
    Look { kind: f.kind, seed, aspect: height / reach, color }
}

#[test]
fn seeds_of_one_kind_never_share_a_palette_and_vary_in_proportion() {
    let looks: Vec<Look> = (0..36).map(look).collect();
    for kind in Kind::ALL {
        let same: Vec<&Look> = looks.iter().filter(|l| l.kind == kind).collect();
        for (i, a) in same.iter().enumerate() {
            for b in &same[i + 1..] {
                let shift = a.color.distance(b.color);
                assert!(shift > 0.06, "{kind:?} seeds {} and {} share a palette: colours {shift} apart", a.seed, b.seed);
            }
        }
        let aspects = same.iter().map(|l| l.aspect);
        let spread = aspects.clone().fold(0.0, f32::max) / aspects.fold(f32::MAX, f32::min);
        assert!(spread > 1.4, "{kind:?}: height to width varies only x{spread} across seeds");
    }
}

// Patches of wedge or plate thinner than a cell, seeds 0 to 4 at the default cell, as counted when this test was
// written: sharp breaks left these behind, and a change that adds to them fails here.
#[test]
fn fractured_rock_gains_no_rock_thinner_than_a_cell() {
    let cell = 0.06;
    for (kind, most) in [(Kind::Butte, 23), (Kind::Cuesta, 35), (Kind::Tor, 13), (Kind::Columns, 6), (Kind::Dome, 0)] {
        let count: usize = (0..5).map(|seed| thin_patches(&generate(&Formation::of_kind(kind, seed), cell, Stage::Weathering).0, cell).len()).sum();
        assert!(count <= most, "{kind:?}: {count} patches thinner than a cell over seeds 0 to 4, at most {most}");
    }
}
