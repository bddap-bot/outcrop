use crate::noise::{fbm, perlin};
use crate::shape::{smoothstep, Rng};
use glam::{Vec2, Vec3};

/// What weathering and life leave on bare rock, each placed by slope and exposure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// Sand and dust lying on ledges and in hollows.
    Dust,
    /// Crusts of lichen on open, stable rock.
    Lichen,
    /// Moss in damp shade: low on the rock, in hollows and cracks, where rain still reaches.
    Moss,
    /// Dark streaks where rain runs down steep faces: desert varnish on dry rock, water stains on wet.
    Streaks,
    /// Sheets of quartz or calcite that filled old fractures.
    Veins,
}

impl Layer {
    pub const ALL: [Layer; 5] = [Layer::Dust, Layer::Lichen, Layer::Moss, Layer::Streaks, Layer::Veins];

    pub fn name(self) -> &'static str {
        match self {
            Layer::Dust => "dust",
            Layer::Lichen => "lichen",
            Layer::Moss => "moss",
            Layer::Streaks => "streaks",
            Layer::Veins => "veins",
        }
    }

    pub fn named(name: &str) -> Option<Layer> {
        Layer::ALL.into_iter().find(|l| l.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layers(u8);

impl Layers {
    pub const NONE: Layers = Layers(0);
    pub const ALL: Layers = Layers((1 << Layer::ALL.len()) - 1);

    pub fn with(self, l: Layer) -> Layers {
        Layers(self.0 | 1 << l as u8)
    }

    pub fn without(self, l: Layer) -> Layers {
        Layers(self.0 & !(1 << l as u8))
    }

    pub fn has(self, l: Layer) -> bool {
        self.0 & 1 << l as u8 != 0
    }
}

/// `Vertex::cover[3]` where no vein is near: a vein covers only where its value lies within ±1.
pub const NO_VEIN: f32 = 1e4;

/// What `DETAIL_WGSL` draws per pixel over a vertex: its `Vertex::cover` and `Vertex::weather`.
#[derive(Clone, Copy)]
pub(crate) struct Laid {
    pub cover: [f32; 4],
    pub weather: [f32; 2],
}

impl Laid {
    pub const BARE: Laid = Laid { cover: [-1.0, -1.0, -1.0, NO_VEIN], weather: [0.0, 0.0] };
}
const VEIN_REACH: f32 = 0.2;
// The most a face's turning moves a streak across the fall line, in metres per radian. A rough cliff's face turns by
// tenths of a radian from metre to metre; a larger reach swings its streaks sideways as they run down, into whorls.
const STREAK_RADIUS: f32 = 2.5;

/// How much of each layer a kind's rock and climate carry, 0 to about 1.
#[derive(Clone, Copy)]
pub(crate) struct Coats {
    pub dust: f32,
    /// How fresh a scar where the rind flaked off, or a steep face out of the rain, shows: 0 to 1.
    pub spalls: f32,
    pub lichen: f32,
    pub moss: f32,
    pub streaks: f32,
    /// What a streak darkens the rock towards: brown-black varnish, or grey where water stains.
    pub stain: Vec3,
    pub veins: f32,
    /// Vein half-widths in metres.
    pub vein_width: (f32, f32),
}

pub(crate) const VARNISH: Vec3 = Vec3::new(0.19, 0.12, 0.08);
pub(crate) const WATER: Vec3 = Vec3::new(0.21, 0.21, 0.20);

struct Vein {
    origin: Vec3,
    normal: Vec3,
    half: f32,
    seed: u32,
}

/// What a vertex needs to know about its place on the rock.
pub(crate) struct Exposure {
    /// Ambient occlusion, 0.15 in a deep hollow to 1 in the open.
    pub sky: f32,
    /// 0 where rain falls straight on the rock, 1 under an overhang.
    pub shelter: f32,
    /// How far up the face, in metres, its lip lies: where water running off the rock above starts down it.
    pub lip: f32,
    /// The face's normal over about a metre, which the fall line follows without the grain's jitter.
    pub broad: Vec3,
}

pub(crate) struct Cover {
    coats: Coats,
    veins: Vec<Vein>,
    seed: u32,
    /// Height of the rock's top above the ground.
    top: f32,
    /// Sets how far apart streaks lie around a curved face.
    radius: f32,
    pub layers: Layers,
}

impl Cover {
    /// Veins cut the rock between `lo` and `hi`. They come from their own stream so the shape of a seed never depends
    /// on them.
    pub fn new(coats: Coats, seed: u64, lo: Vec3, hi: Vec3) -> Self {
        let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x7e1d);
        let seed = r.next() as u32;
        let count = (coats.veins * r.range(2.0, 6.0)).round() as u32;
        let veins = (0..count)
            .map(|i| {
                let (a, tilt) = (r.angle(), r.range(-0.55, 0.55));
                Vein {
                    origin: Vec3::new(r.range(lo.x, hi.x) * 0.5, r.range(0.0, hi.y * 0.8), r.range(lo.z, hi.z) * 0.5),
                    normal: Vec3::new(a.cos(), tilt, a.sin()).normalize(),
                    half: r.range(coats.vein_width.0, coats.vein_width.1),
                    seed: seed ^ (i * 0x51),
                }
            })
            .collect();
        Cover { coats, veins, seed, top: hi.y, radius: (0.3 * (hi.x - lo.x).max(hi.z - lo.z)).min(STREAK_RADIUS), layers: Layers::ALL }
    }

    /// Gives the rock its weathered rind or fresh break, darkens it along streaks, and gives the per-pixel layers'
    /// values (`Laid`). A `loose` piece has lain in the open since it fell and shows no scars.
    pub fn apply(&self, color: Vec3, fresh: f32, loose: bool, p: Vec3, n: Vec3, e: &Exposure) -> (Vec3, f32, Laid) {
        let c = &self.coats;
        let s = self.seed;
        let open = smoothstep(0.15, 1.0, e.sky);
        let rained = 1.0 - e.shelter;
        let ledge = smoothstep(0.55, 0.9, n.y);
        let steep = smoothstep(0.75, 0.35, n.y);
        let low = smoothstep(1.6, 0.0, p.y);
        // Rock under an overhang, out of the rain, keeps shedding grains and flakes and never builds a rind; on open
        // steep faces the rind flakes off in scars a hand to an arm across.
        let spalls = if loose { 0.0 } else { c.spalls };
        let scarred = smoothstep(0.35, 0.55, e.shelter).max(if self.spalled(p) { 1.0 } else { 0.0 });
        let scar = spalls * steep * scarred;
        let fresh = fresh.max(spalls * steep * scarred);
        let old = 1.0 - fresh;
        // Long exposure leaves a rind darker than the rock it coats, tinted by what stains it; a fresh break shows the
        // rock's own colour.
        let tint = (c.stain / (c.stain.element_sum() / 3.0)).powf(0.25);
        let mut color = (color * tint * 0.85).lerp(color * 1.25f32.min(1.0 / color.max_element()), fresh);
        let mut stain = 0.0;
        if self.layers.has(Layer::Streaks) {
            // Water runs off any face steeper than a few tens of degrees, a dome's flanks included.
            let sloped = smoothstep(0.93, 0.65, e.broad.y);
            let w = sloped * rained * old * smoothstep(0.1, 0.8, p.y) * self.streak(p, e);
            stain = (0.9 * c.streaks * w).min(0.6);
            color = color.lerp(c.stain, stain);
        }
        let off = -1.0;
        let dust = if self.layers.has(Layer::Dust) {
            let lie = ledge * (0.45 + 0.9 * (1.0 - open) + 0.3 * low) + 0.35 * low * smoothstep(0.2, 0.6, n.y);
            c.dust * lie * (0.8 + 0.5 * fbm(p * 1.1, 2, s ^ 41)) - 0.42
        } else {
            off
        };
        let lichen = if self.layers.has(Layer::Lichen) {
            let home = old * open * smoothstep(-0.45, 0.35, n.y) * smoothstep(0.0, 0.8, p.y) * (1.0 - 0.7 * e.shelter);
            let colony = 0.45 + 0.6 * perlin(p * 0.45, s ^ 43);
            let crusts = perlin(p * 7.0, s ^ 47) + 0.5 * perlin(p * 13.0, s ^ 61);
            c.lichen * home * colony + 0.35 * crusts - 0.6
        } else {
            off
        };
        let moss = if self.layers.has(Layer::Moss) {
            // A loose piece lies in the open and is turned by every fall; moss takes only in the shade of its foot.
            let damp = (1.0 - open) * (1.2 + 0.8 * low + 0.3 * ledge) * if loose { 0.35 } else { 1.0 };
            let home = (0.4 + 0.6 * old) * damp * rained * smoothstep(-0.5, 0.0, n.y);
            c.moss * home * (0.6 + 0.6 * perlin(p * 1.3, s ^ 53) + 0.4 * perlin(p * 4.1, s ^ 59)) - 0.6
        } else {
            off
        };
        let vein = if self.layers.has(Layer::Veins) { self.vein(p) } else { NO_VEIN };
        (color, fresh, Laid { cover: [dust, lichen, moss, vein], weather: [scar, stain] })
    }

    // How strongly a streak stains here, 0 to 1. A streak is fed from a lip or from high on the face, runs straight
    // down the fall line, fades, and breaks off. Across the fall line it is told apart by the face's horizontal
    // tangent and by which way the face looks: on a dome the first is constant along each fall line and the second
    // turns around it, on a cliff the second is constant and the first slides along it, so either way a streak keeps
    // its place across the fall line however far it runs.
    fn streak(&self, p: Vec3, e: &Exposure) -> f32 {
        let s = self.seed;
        let facing = Vec2::new(e.broad.x, e.broad.z).try_normalize().unwrap_or(Vec2::X);
        let along = facing.perp().dot(Vec2::new(p.x, p.z));
        let q = Vec3::new(facing.x * self.radius, along, facing.y * self.radius);
        let across = perlin(q * 2.6, s ^ 31) + 0.5 * perlin(q * 7.0, s ^ 37);
        let start = self.top * (0.6 + 0.4 * perlin(q * 0.5, s ^ 41));
        let length = self.top * (0.45 + 0.4 * perlin(q * 0.7, s ^ 43).max(-0.9));
        let run = 1.5 + 4.0 * (0.5 + 0.5 * perlin(q * 0.9, s ^ 47));
        // How far down its run a streak is, 0 where water first runs over the rock to 1 where it gives out: a streak is
        // darkest and widest where it starts and thins and pales as it falls.
        let high = smoothstep(start - length, start - 0.5 * length, p.y) * smoothstep(start + 0.5, start, p.y);
        let lipped = smoothstep(run, 0.3 * run, e.lip);
        // Each source's own run, weighed by how much of the streak it feeds here.
        let fed = high + lipped;
        let down = (high * ((start - p.y) / length).clamp(0.0, 1.0) + lipped * (e.lip / run).clamp(0.0, 1.0)) / fed.max(1e-4);
        let stripe = smoothstep(0.06 + 0.25 * down, 0.2 + 0.25 * down, across + 0.15 * perlin(q * 0.4, s ^ 39));
        let unbroken = smoothstep(-0.6, -0.05, perlin(Vec3::new(q.x * 1.6, p.y * 0.5, q.z * 1.6) + Vec3::Y * along, s ^ 49));
        // Each streak has its own strength: a few runs a year, or many.
        let strength = 0.45 + 0.55 * smoothstep(-0.4, 0.4, perlin(q * 3.1, s ^ 51));
        stripe * high.max(lipped) * unbroken * strength * (1.0 - 0.6 * down)
    }

    // Where the weathered rind has flaked off, leaving a scar of fresh rock. A threshold eased over a band would blur
    // the rim wherever the face runs along the noise's level sets, so the scar ends within a cell.
    fn spalled(&self, p: Vec3) -> bool {
        let q = 1.8 * p + 0.5 * Vec3::new(perlin(p * 2.5, self.seed ^ 67), perlin(p * 2.5, self.seed ^ 71), perlin(p * 2.5, self.seed ^ 73));
        fbm(q, 3, self.seed ^ 79) > 0.3
    }

    // The nearest vein's signed distance in half-widths: linear across a triangle, so the shader can draw a vein
    // narrower than a cell with crisp walls. Beyond `VEIN_REACH` it jumps to ±NO_VEIN: where the nearest vein changes,
    // the sign may flip, and a flip between values that large covers almost none of any pixel it crosses.
    fn vein(&self, p: Vec3) -> f32 {
        let mut best = (f32::MAX, NO_VEIN);
        for v in &self.veins {
            let d = (p - v.origin).dot(v.normal) + 0.35 * fbm(p * 0.3, 2, v.seed);
            let gives_out = smoothstep(-0.25, 0.15, perlin(p * 0.35, v.seed ^ 3));
            let swell = 0.3 + 1.4 * smoothstep(-0.3, 0.3, perlin(p * 1.6, v.seed ^ 5));
            let half = v.half * gives_out * swell;
            if half < 1e-3 {
                continue;
            }
            if d.abs() - half < best.0 {
                best = (d.abs() - half, if d.abs() < VEIN_REACH { d / half } else { NO_VEIN.copysign(d) });
            }
        }
        best.1
    }
}
