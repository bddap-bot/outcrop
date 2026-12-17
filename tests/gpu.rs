#![cfg(feature = "gpu")]
//! The GPU evaluates the field from the same source as the CPU, compiled for it; the two agree at points through every
//! kind's rock and around it, to within the GPU's rounding.

use glam::Vec3;
use outcrop::{Formation, Gpu, Kind, Points, Stage};

// The GPU's sines, roots and powers round differently from the CPU's, and noise sums many of them.
const AGREE: f32 = 2e-4;

#[test]
fn the_gpu_evaluates_the_same_field_as_the_cpu() {
    let gpu = Gpu::new().expect("this test needs a GPU");
    let mut failures = Vec::new();
    for kind in Kind::ALL {
        let f = Formation::of_kind(kind, 2);
        let (lo, hi) = f.bounds();
        let mut state = 0x9e37_79b9_7f4a_7c15u64 ^ kind as u64;
        let mut unit = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 40) as f32 / (1u64 << 24) as f32
        };
        // Points anywhere in the bounds, and as many again within half a metre of the rock, where the mesh is made.
        let mut points: Vec<Vec3> = (0..1000).map(|_| lo + (hi - lo) * Vec3::new(unit(), unit(), unit())).collect();
        while points.len() < 2000 {
            let p = lo + (hi - lo) * Vec3::new(unit(), unit(), unit());
            if f.eval(p, Stage::Weathering).abs() < 0.5 {
                points.push(p);
            }
        }
        for stage in Stage::ALL {
            let on_gpu = gpu.eval(&f, stage, Points::At(&points));
            let worst = points.iter().zip(&on_gpu).map(|(&p, &g)| ((f.eval(p, stage) - g).abs(), p)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
            println!("{} {stage:?}: largest difference {:.2e} m at {:?}", kind.name(), worst.0, worst.1);
            if worst.0.is_nan() || worst.0 > AGREE {
                failures.push(format!("{} {stage:?}: {:.2e} at {:?}", kind.name(), worst.0, worst.1));
            }
        }
    }
    assert!(failures.is_empty(), "the GPU's field differs: {failures:#?}");
}
