struct Bake { bed: vec4<f32> };
@group(0) @binding(0) var<uniform> b: Bake;

struct VIn { @location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>, @location(2) col: vec4<f32>, @location(3) detail: vec4<f32>, @location(4) cover: vec4<f32>, @location(6) weather: vec2<f32>, @location(5) uv: vec2<f32> };
struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) wpos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) col: vec4<f32>,
    @location(3) detail: vec4<f32>,
    @location(4) cover: vec4<f32>,
    @location(5) weather: vec2<f32>,
};

@vertex fn vs(v: VIn) -> VOut {
    var o: VOut;
    o.clip = vec4<f32>(v.uv.x * 2.0 - 1.0, 1.0 - v.uv.y * 2.0, 0.0, 1.0);
    o.wpos = v.pos; o.nrm = v.nrm; o.col = v.col; o.detail = v.detail; o.cover = v.cover; o.weather = v.weather;
    return o;
}

struct Maps { @location(0) albedo: vec4<f32>, @location(1) normal: vec4<f32>, @location(2) height: vec4<f32> };

// Each texel holds the surface where the chart puts it, drawn as a pixel one texel wide would draw it.
@fragment fn fs(i: VOut) -> Maps {
    let geo = normalize(i.nrm);
    let footprint = max(length(dpdx(i.wpos)), length(dpdy(i.wpos)));
    let m = material(i.wpos, geo, i.col.rgb, i.detail, i.cover, i.weather, b.bed.xyz, footprint, true);
    var out: Maps;
    out.albedo = vec4<f32>(m.albedo, 1.0);
    out.normal = vec4<f32>(m.normal * 0.5 + 0.5, 1.0);
    out.height = vec4<f32>(clamp(0.5 + 0.5 * m.height / REACH, 0.0, 1.0), 0.0, 0.0, 1.0);
    return out;
}
