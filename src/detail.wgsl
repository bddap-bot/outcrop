fn hash3(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}
fn hash33(p: vec3<f32>) -> vec3<f32> {
    var q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.xxy + q.yxx) * q.zyx);
}
fn vnoise(p: vec3<f32>) -> f32 {
    let i = floor(p); let f = fract(p); let w = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash3(i), hash3(i + vec3(1.,0.,0.)), w.x), mix(hash3(i + vec3(0.,1.,0.)), hash3(i + vec3(1.,1.,0.)), w.x), w.y);
    let b = mix(mix(hash3(i + vec3(0.,0.,1.)), hash3(i + vec3(1.,0.,1.)), w.x), mix(hash3(i + vec3(0.,1.,1.)), hash3(i + vec3(1.,1.,1.)), w.x), w.y);
    return mix(a, b, w.z);
}
fn vnoise1(x: f32) -> f32 {
    let i = floor(x); let f = fract(x); let w = f * f * (3.0 - 2.0 * f);
    return mix(hash3(vec3(i, 7.0, 3.0)), hash3(vec3(i + 1.0, 7.0, 3.0)), w);
}
// An octave fades out before its wavelength shrinks to the pixel footprint, so distant rock does not shimmer.
fn keep(freq: f32, footprint: f32) -> f32 {
    return 1.0 - smoothstep(0.2, 0.5, freq * footprint);
}

// Laminae are not ruled lines: the bed coordinate wobbles by a few centimetres.
fn wavy(bed: f32, p: vec3<f32>) -> f32 {
    return bed + 0.03 * (vnoise(p * 2.3) - 0.5);
}

// Height in metres. m is Vertex::detail: bed coordinate, lamination, grain, cracks.
fn relief(p: vec3<f32>, bed: f32, m: vec4<f32>, fp: f32) -> f32 {
    var h = 0.0;
    var f = 9.0;
    var a = 0.011;
    for (var i = 0; i < 6; i++) {
        h += a * m.z * keep(f, fp) * (vnoise(p * f + f32(i) * 17.3) - 0.5);
        f *= 2.17;
        a *= 0.6;
    }
    let pock = hash33(floor(p * 19.0));
    h -= 0.004 * m.z * keep(40.0, fp) * step(0.8, pock.z) * (1.0 - smoothstep(0.1, 0.3, distance(fract(p * 19.0), 0.3 + 0.4 * pock)));
    let b = wavy(bed, p);
    h += m.y * (0.010 * keep(9.0, fp) * (vnoise1(b * 9.0) - 0.5)
              + 0.006 * keep(31.0, fp) * (vnoise1(b * 31.0) - 0.5)
              + 0.003 * keep(83.0, fp) * (vnoise1(b * 83.0) - 0.5));
    // Hairline cracks run along the level sets of slow noise: long wandering lines that taper and stop.
    let q = p + 0.25 * vec3<f32>(vnoise(p * 3.0), vnoise(p * 3.0 + 9.0), vnoise(p * 3.0 + 23.0));
    let line = min(abs(vnoise(q * 1.7 + 3.0) - 0.5), 1.5 * abs(vnoise(q * vec3<f32>(3.1, 1.3, 3.1) + 11.0) - 0.5));
    let run = smoothstep(0.4, 0.62, vnoise(p * 0.8 + 31.0)) * m.w;
    h -= 0.005 * run * keep(30.0, fp) * (1.0 - smoothstep(0.0, 0.004 + 2.5 * fp, line));
    return h;
}

struct Detail {
    normal: vec3<f32>,
    albedo: f32,
};

// footprint is the width of a pixel at this fragment, in metres.
fn detail(p: vec3<f32>, geo: vec3<f32>, m: vec4<f32>, bed_normal: vec3<f32>, footprint: f32) -> Detail {
    let e = max(0.002, footprint);
    let k = array<vec3<f32>, 4>(vec3(1., -1., -1.), vec3(-1., -1., 1.), vec3(-1., 1., -1.), vec3(1., 1., 1.));
    var g = vec3<f32>(0.0);
    var mean = 0.0;
    for (var t = 0; t < 4; t++) {
        let h = relief(p + k[t] * e, m.x + dot(k[t] * e, bed_normal), m, footprint);
        g += k[t] * h;
        mean += h * 0.25;
    }
    g /= 4.0 * e;
    var out: Detail;
    out.normal = normalize(geo - 1.6 * (g - geo * dot(g, geo)));
    out.albedo = clamp(1.04 + mean * 42.0, 0.62, 1.25);
    out.albedo *= 1.0 + m.y * keep(31.0, footprint) * 0.22 * (vnoise1(wavy(m.x, p) * 31.0 + 40.0) - 0.5);
    out.albedo *= 1.0 + keep(60.0, footprint) * 0.18 * (vnoise(p * 60.0) - 0.5);
    return out;
}
