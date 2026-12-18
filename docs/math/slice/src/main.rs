//! A plane through a formation's field, coloured by sign: stone amber, air blue, the surface mint, a contour every
//! quarter metre.
//!
//! slice <kind> <seed> <stage> <out.png> v <azimuth> <half width> <bottom> <top> [across] [along]
//! slice <kind> <seed> <stage> <out.png> h <height> <half width> [centre x] [centre z]
//!
//! An azimuth is degrees from +x toward +z, `long` for the rock's long axis a metre up, `across` for square to it, or `dip` for the way its beds
//! dip. `PX` sets the pixel's size in metres, `LINE` multiplies the width of its lines, and `AT=x,z` moves the vertical
//! plane's middle off the axis.

use glam::Vec3;
use outcrop::{Formation, Kind, Stage};
use rayon::prelude::*;
use std::io::BufWriter;

const STONE: [f32; 3] = [0.86, 0.60, 0.30];
const AIR: [f32; 3] = [0.36, 0.55, 0.78];
const EDGE: [f32; 3] = [0.55, 0.95, 0.78];

type Plane = Box<dyn Fn(f32, f32) -> Vec3 + Sync>;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let num = |i: usize, default: f32| a.get(i).map_or(default, |s| s.parse().expect("a number"));
    let f = Formation::of_kind(Kind::named(&a[1]).expect("a kind"), a[2].parse().unwrap());
    let stage = Stage::numbered(a[3].parse().unwrap())
        .expect("stage 1 to 4")
        .up_to(std::env::var("TERMS").map_or(u32::MAX, |s| s.parse().expect("TERMS a count")));
    let px: f32 = std::env::var("PX").map_or(0.02, |s| s.parse().expect("PX in metres"));
    let line_weight: f32 = std::env::var("LINE").map_or(1.0, |s| s.parse().expect("LINE a width"));
    let (w, h, at): (usize, usize, Plane) = match a[5].as_str() {
        "v" => {
            let az = match a[6].as_str() {
                "long" => long_axis(&f),
                "across" => long_axis(&f) + std::f32::consts::FRAC_PI_2,
                "dip" => {
                    let n = f.bed_normal();
                    n.z.atan2(n.x)
                }
                deg => deg.parse::<f32>().expect("an azimuth").to_radians(),
            };
            let (half, bottom, top, offset, shift) = (num(7, 10.0), num(8, -0.5), num(9, 10.0), num(10, 0.0), num(11, 0.0));
            let along = Vec3::new(az.cos(), 0.0, az.sin());
            let at = std::env::var("AT").map_or(Vec3::ZERO, |s| {
                let v: Vec<f32> = s.split(',').map(|n| n.parse().expect("AT=x,z")).collect();
                Vec3::new(v[0], 0.0, v[1])
            });
            let across = at + Vec3::new(-az.sin(), 0.0, az.cos()) * offset + along * shift;
            let (w, h) = ((2.0 * half / px) as usize, ((top - bottom) / px) as usize);
            (w, h, Box::new(move |u, v| across + along * (u - half) + Vec3::Y * (top - v)))
        }
        _ => {
            let (y, half, cx, cz) = (num(6, 1.0), num(7, 10.0), num(8, 0.0), num(9, 0.0));
            let n = (2.0 * half / px) as usize;
            (n, n, Box::new(move |u, v| Vec3::new(cx + u - half, y, cz + half - v)))
        }
    };
    let field: Vec<f32> = (0..w * h).into_par_iter().map(|i| f.eval(at((i % w) as f32 * px, (i / w) as f32 * px), stage)).collect();
    let beds = std::env::var("BEDS").is_ok();
    let mut rgb = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let d = field[y * w + x];
            let grad = |dx: usize, dy: usize| (field[(y + dy).min(h - 1) * w + (x + dx).min(w - 1)] - d).abs();
            let step = grad(1, 0).max(grad(0, 1)).max(1e-4) * line_weight;
            // With BEDS set, stone is striped by its bed's softness, soft beds dark.
            let soft = if beds { f.softness(at(x as f32 * px, y as f32 * px)).unwrap_or(0.0) } else { 0.0 };
            let base = if d < 0.0 { STONE.map(|c| c * (1.0 - 0.55 * soft)) } else { AIR };
            let shade = if d < 0.0 { 1.0 - 0.35 * (-d / 1.5).min(1.0) } else { 1.0 - 0.3 * (d / 3.0).min(1.0) };
            let frac = (d / 0.25).rem_euclid(1.0);
            let ring = frac.min(1.0 - frac) * 0.25 / step;
            let line = if d < 0.0 { 1.0 } else { 1.0 - 0.18 * (1.0 - ring.min(1.0)) };
            let edge = (1.0 - d.abs() / (1.5 * step)).clamp(0.0, 1.0);
            for c in 0..3 {
                let v = base[c] * shade * line * (1.0 - edge) + EDGE[c] * edge;
                rgb[(y * w + x) * 3 + c] = (v.clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
    }
    let file = std::fs::File::create(&a[4]).unwrap();
    let mut enc = png::Encoder::new(BufWriter::new(file), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.write_header().unwrap().write_image_data(&rgb).unwrap();
}

/// The direction in plan along which the rock a metre up its mass spreads furthest.
fn long_axis(f: &Formation) -> f32 {
    let (lo, hi) = f.bounds();
    let (mut sxx, mut sxz, mut szz, mut n, mut c) = (0.0, 0.0, 0.0, 0.0, glam::Vec2::ZERO);
    let mut pts = Vec::new();
    let step = 0.1;
    let mut x = lo.x;
    while x < hi.x {
        let mut z = lo.z;
        while z < hi.z {
            if f.eval(Vec3::new(x, 1.0, z), Stage::Mass) < 0.0 {
                pts.push(glam::Vec2::new(x, z));
                c += glam::Vec2::new(x, z);
                n += 1.0;
            }
            z += step;
        }
        x += step;
    }
    c /= n;
    for p in pts {
        let d = p - c;
        (sxx, sxz, szz) = (sxx + d.x * d.x, sxz + d.x * d.y, szz + d.y * d.y);
    }
    0.5 * (2.0 * sxz).atan2(sxx - szz)
}
