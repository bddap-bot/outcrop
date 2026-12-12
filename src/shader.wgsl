struct U {
    view_proj: mat4x4<f32>,
    sky_ray: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    sun: vec4<f32>,
    cam: vec4<f32>,
    bed: vec4<f32>,
    opt: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var shadow_tex: texture_depth_2d;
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
@vertex fn vs_shadow(v: VIn) -> @builtin(position) vec4<f32> {
    return u.light_vp * vec4<f32>(v.pos, 1.0);
}

fn shadow(wpos: vec3<f32>, n: vec3<f32>) -> f32 {
    let lp = u.light_vp * vec4<f32>(wpos + n * 0.04, 1.0);
    let ndc = lp.xyz / lp.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, -ndc.y * 0.5 + 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || ndc.z > 1.0) {
        return 1.0;
    }
    let texel = 1.0 / f32(textureDimensions(shadow_tex).x);
    var s = 0.0;
    for (var i = -2; i <= 2; i++) {
        for (var j = -2; j <= 2; j++) {
            s += textureSampleCompareLevel(shadow_tex, shadow_samp, uv + vec2<f32>(f32(i), f32(j)) * texel * 1.2, ndc.z - 0.0015);
        }
    }
    return s / 25.0;
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3(0.0), vec3(1.0));
}

@fragment fn fs(i: VOut) -> @location(0) vec4<f32> {
    let geo = normalize(i.nrm);
    var n = geo;
    var albedo = pow(i.col.rgb, vec3<f32>(2.2));
    let dist = length(i.wpos - u.cam.xyz);
    if (u.opt.y > 0.5) {
        let d = detail(i.wpos, geo, i.detail, u.bed.xyz, dist * u.opt.x);
        n = d.normal;
        albedo *= d.albedo;
    }
    let k = coat(i.wpos, albedo, i.cover, dist * u.opt.x);
    albedo = k.albedo;
    n = normalize(mix(n, geo, k.soften));
    let l = normalize(u.sun.xyz);
    let lit = max(dot(n, l), 0.0) * smoothstep(-0.05, 0.12, dot(geo, l));
    let sun = lit * shadow(i.wpos, geo) * vec3<f32>(1.0, 0.82, 0.62) * 3.0;
    let ambient = mix(vec3<f32>(0.42, 0.34, 0.26), vec3<f32>(0.42, 0.52, 0.70), n.y * 0.5 + 0.5) * 0.7 * mix(0.35, 1.0, i.col.a);
    var c = albedo * (sun + ambient);
    c = mix(c, sky((i.wpos - u.cam.xyz) / dist), 1.0 - exp(-dist * 0.004));
    return vec4<f32>(aces(c), 1.0);
}

fn sky(d: vec3<f32>) -> vec3<f32> {
    let up = sqrt(max(d.y, 0.0));
    let toward = max(dot(d, u.sun.xyz), 0.0);
    let base = mix(vec3<f32>(0.62, 0.67, 0.74), vec3<f32>(0.22, 0.36, 0.62), up);
    return base + vec3<f32>(1.0, 0.78, 0.55) * (0.45 * pow(toward, 6.0) + 0.12 * pow(toward, 2.0) * (1.0 - up));
}

struct SkyOut { @builtin(position) clip: vec4<f32>, @location(0) ndc: vec2<f32> };

@vertex fn vs_sky(@builtin(vertex_index) i: u32) -> SkyOut {
    let ndc = vec2<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0);
    return SkyOut(vec4<f32>(ndc, 1.0, 1.0), ndc);
}

@fragment fn fs_sky(i: SkyOut) -> @location(0) vec4<f32> {
    let p = u.sky_ray * vec4<f32>(i.ndc, 1.0, 1.0);
    return vec4<f32>(aces(sky(normalize(p.xyz / p.w - u.cam.xyz))), 1.0);
}
