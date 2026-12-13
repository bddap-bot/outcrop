struct Cascade { texel_metres: f32, depth_metres: f32, pad: vec2<f32> };
struct U {
    view_proj: mat4x4<f32>,
    sky_ray: mat4x4<f32>,
    light_vp: array<mat4x4<f32>, CASCADES>,
    cascade: array<Cascade, CASCADES>,
    sun: vec4<f32>,
    ground: vec4<f32>,
    cam: vec4<f32>,
    bed: vec4<f32>,
    opt: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var shadow_tex: texture_depth_2d_array;
@group(0) @binding(2) var shadow_samp: sampler_comparison;

struct VIn { @location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>, @location(2) col: vec4<f32>, @location(3) detail: vec4<f32>, @location(4) cover: vec4<f32> };
struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) wpos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) col: vec4<f32>,
    @location(3) detail: vec4<f32>,
    @location(4) cover: vec4<f32>,
};

@vertex fn vs(v: VIn) -> VOut {
    var o: VOut;
    o.clip = u.view_proj * vec4<f32>(v.pos, 1.0);
    o.wpos = v.pos; o.nrm = v.nrm; o.col = v.col; o.detail = v.detail; o.cover = v.cover;
    return o;
}

@vertex fn vs_shadow(v: VIn, @builtin(instance_index) cascade: u32) -> @builtin(position) vec4<f32> {
    return u.light_vp[cascade] * vec4<f32>(v.pos, 1.0);
}

const SUN: vec3<f32> = vec3<f32>(1.0, 0.82, 0.62) * 3.0;
const ZENITH: vec3<f32> = vec3<f32>(0.16, 0.30, 0.62);
const HORIZON: vec3<f32> = vec3<f32>(0.66, 0.72, 0.80);
// The sun's disc is half a degree across; air and cloud edges spread its shadows' penumbrae wider.
const SUN_SPREAD: f32 = 0.012;
const HAZE_DENSITY: f32 = 0.0016;
const HAZE_HEIGHT: f32 = 350.0;
const TAPS: i32 = 24;
// The widest penumbra in texels; blockers are searched for as far out as it reaches.
const PENUMBRA: f32 = 40.0;
const GOLDEN: f32 = 2.39996;

// Taps spread evenly over the disc, or with `centred` packed toward its middle.
fn spiral(k: i32, n: i32, turn: f32, centred: bool) -> vec2<f32> {
    let t = (f32(k) + 0.5) / f32(n);
    let r = select(sqrt(t), t, centred);
    let a = f32(k) * GOLDEN + turn;
    return r * vec2<f32>(cos(a), sin(a));
}

// Percentage-closer soft shadows: blockers found near the receiver set how wide the penumbra is.
fn shadow(wpos: vec3<f32>, n: vec3<f32>, turn: f32) -> f32 {
    var c = 0;
    var lp = vec3<f32>(0.0);
    var uv = vec2<f32>(0.0);
    for (; c < CASCADES; c++) {
        let texel = u.cascade[c].texel_metres;
        let h = u.light_vp[c] * vec4<f32>(wpos + n * texel * 2.0, 1.0);
        lp = h.xyz / h.w;
        uv = vec2<f32>(lp.x * 0.5 + 0.5, -lp.y * 0.5 + 0.5);
        if (all(uv > vec2<f32>(0.02)) && all(uv < vec2<f32>(0.98)) && lp.z < 1.0) {
            break;
        }
    }
    if (c == CASCADES) {
        return 1.0;
    }
    let texel = u.cascade[c].texel_metres;
    let range = u.cascade[c].depth_metres;
    let size = f32(textureDimensions(shadow_tex).x);
    let bias = texel * 1.5 / range;
    var blockers = 0.0;
    var depth = 0.0;
    // Blockers are searched densest near the receiver, where a thin caster throws a narrow shadow.
    for (var k = 0; k < 24; k++) {
        let at = uv + spiral(k, 24, turn, true) * PENUMBRA / size;
        let d = textureLoad(shadow_tex, vec2<i32>(clamp(at, vec2(0.0), vec2(0.9999)) * size), c, 0);
        if (d < lp.z - bias) {
            blockers += 1.0;
            depth += d;
        }
    }
    if (blockers == 0.0) {
        return 1.0;
    }
    let gap = (lp.z - depth / blockers) * range;
    let radius = clamp(gap * SUN_SPREAD / texel, 1.0, PENUMBRA);
    var s = 0.0;
    for (var k = 0; k < TAPS; k++) {
        s += textureSampleCompareLevel(shadow_tex, shadow_samp, uv + spiral(k, TAPS, turn + 1.3, false) * radius / size, c, lp.z - bias);
    }
    return s / f32(TAPS);
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3(0.0), vec3(1.0));
}

// Haze takes on the sky's colour, glow around the sun included.
fn air(d: vec3<f32>) -> vec3<f32> {
    let up = sqrt(clamp(d.y, 0.0, 1.0));
    let toward = max(dot(d, u.sun.xyz), 0.0);
    let base = mix(HORIZON, ZENITH, up);
    return base + vec3<f32>(1.0, 0.78, 0.55) * (0.5 * pow(toward, 8.0) + 0.12 * pow(toward, 2.0) * (1.0 - up));
}

fn ambient(n: vec3<f32>) -> vec3<f32> {
    let sky = mix(HORIZON * 0.55, ZENITH * 1.6, clamp(n.y * 0.5 + 0.5, 0.0, 1.0)) * (0.6 + 0.4 * clamp(n.y + 0.4, 0.0, 1.0));
    let ground = pow(u.ground.rgb, vec3(2.2)) * (SUN * max(u.sun.y, 0.0) * 0.8 + ZENITH);
    return sky * 0.55 + ground * 0.8 * clamp(0.5 - 0.5 * n.y, 0.0, 1.0);
}

// Haze thins with height above the ground, so the optical depth along a ray follows its mean density.
fn haze(c: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
    let v = p - u.cam.xyz;
    let dist = length(v);
    let k = v.y / HAZE_HEIGHT;
    var mean = exp(-u.cam.y / HAZE_HEIGHT);
    if (abs(k) > 1e-3) {
        mean *= (1.0 - exp(-k)) / k;
    }
    let f = 1.0 - exp(-HAZE_DENSITY * dist * mean);
    return mix(c, air(v / dist), f);
}

fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.547);
}

// Half a step of the 8-bit sRGB output the target encodes to, so slow gradients do not band.
fn dither(c: vec3<f32>, px: vec2<f32>) -> vec3<f32> {
    let encoded = pow(c, vec3<f32>(1.0 / 2.2)) + (hash2(px + 0.5) - 0.5) / 255.0;
    return pow(clamp(encoded, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
}

@fragment fn fs(i: VOut) -> @location(0) vec4<f32> {
    let geo = normalize(i.nrm);
    var n = geo;
    var albedo = pow(i.col.rgb, vec3<f32>(2.2));
    let dist = length(i.wpos - u.cam.xyz);
    // A pixel's footprint stretches along the surface as the view grazes it.
    let footprint = dist * u.opt.x / sqrt(max(abs(dot(geo, (u.cam.xyz - i.wpos) / dist)), 0.02));
    if (u.opt.y > 0.5) {
        let d = detail(i.wpos, geo, i.detail, u.bed.xyz, footprint);
        n = d.normal;
        albedo *= d.albedo;
    }
    let k = coat(i.wpos, albedo, i.cover, footprint);
    albedo = k.albedo;
    n = normalize(mix(n, geo, k.soften));
    let l = normalize(u.sun.xyz);
    let lit = max(dot(n, l), 0.0) * smoothstep(-0.05, 0.12, dot(geo, l));
    let turn = 6.2832 * hash2(i.clip.xy);
    let sun = lit * shadow(i.wpos, geo, turn) * SUN;
    let sky = ambient(n) * mix(0.3, 1.0, i.col.a);
    return vec4<f32>(dither(aces(haze(albedo * (sun + sky), i.wpos)), i.clip.xy), 1.0);
}

fn cloud_noise(p: vec2<f32>) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var o = 0; o < 5; o++) {
        s += a * vnoise(vec3<f32>(q, f32(o) * 3.7));
        a *= 0.5;
        q *= 2.07;
    }
    return s;
}

fn sky(d: vec3<f32>) -> vec3<f32> {
    var c = air(d);
    let toward = dot(d, u.sun.xyz);
    c += SUN * 8.0 * smoothstep(0.99996, 0.99998, toward);
    if (d.y > 0.0) {
        let at = d.xz / max(d.y, 0.02) * 1.4 + 3.0;
        let n = cloud_noise(at);
        let cover = smoothstep(0.52, 0.78, n) * smoothstep(0.02, 0.18, d.y);
        // Cloud thick toward the sun shades the side facing away from it.
        let thick = cloud_noise(at + u.sun.xz * 0.08) - n;
        let lit = mix(vec3<f32>(0.55, 0.60, 0.70), vec3<f32>(1.25, 1.18, 1.08), clamp(0.6 - 4.0 * thick, 0.0, 1.0));
        c = mix(c, mix(lit, air(d), 1.0 - smoothstep(0.0, 0.35, d.y)), cover);
    }
    return c;
}

struct SkyOut { @builtin(position) clip: vec4<f32>, @location(0) ndc: vec2<f32> };

@vertex fn vs_sky(@builtin(vertex_index) i: u32) -> SkyOut {
    let ndc = vec2<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0);
    return SkyOut(vec4<f32>(ndc, 1.0, 1.0), ndc);
}

@fragment fn fs_sky(i: SkyOut) -> @location(0) vec4<f32> {
    let p = u.sky_ray * vec4<f32>(i.ndc, 1.0, 1.0);
    return vec4<f32>(dither(aces(sky(normalize(p.xyz / p.w - u.cam.xyz))), i.clip.xy), 1.0);
}
