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
// A lattice point folded into ±1024 cells: past that the hash's float arithmetic loses the low bits and its values
// line up along the axes, which a fine octave a few metres from the origin reaches. Points within it are unchanged.
fn fold(i: vec3<f32>) -> vec3<f32> {
    return i - 2048.0 * floor((i + 1024.0) / 2048.0);
}
fn corner(i: vec3<f32>, o: vec3<f32>) -> f32 {
    return hash3(fold(i + o));
}
fn vnoise(p: vec3<f32>) -> f32 {
    let i = floor(p); let f = fract(p); let w = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(corner(i, vec3(0.,0.,0.)), corner(i, vec3(1.,0.,0.)), w.x), mix(corner(i, vec3(0.,1.,0.)), corner(i, vec3(1.,1.,0.)), w.x), w.y);
    let b = mix(mix(corner(i, vec3(0.,0.,1.)), corner(i, vec3(1.,0.,1.)), w.x), mix(corner(i, vec3(0.,1.,1.)), corner(i, vec3(1.,1.,1.)), w.x), w.y);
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
    for (var i = 0; i < 8; i++) {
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
    // A crack zigzags between grains as it runs, a few millimetres either side of its course.
    let jag = p + 0.003 * keep(150.0, fp) * (vec3<f32>(vnoise(p * 150.0), vnoise(p * 150.0 + 5.0), vnoise(p * 150.0 + 9.0)) - 0.5);
    let q = jag + 0.25 * vec3<f32>(vnoise(p * 3.0), vnoise(p * 3.0 + 9.0), vnoise(p * 3.0 + 23.0));
    let line = min(abs(vnoise(q * 1.7 + 3.0) - 0.5), 1.5 * abs(vnoise(q * vec3<f32>(3.1, 1.3, 3.1) + 11.0) - 0.5));
    let run = smoothstep(0.4, 0.62, vnoise(p * 0.8 + 31.0)) * m.w;
    // A crack opens and closes along its run, deepest where it is widest, and finer cracks branch off between them.
    let gape = vnoise(p * 4.3 + 51.0);
    let open = 0.2 + 1.8 * gape * gape;
    h -= 0.0075 * open * run * keep(30.0, fp) * (1.0 - smoothstep(0.0, 0.003 * open + 2.5 * fp, line));
    let twig = abs(vnoise(q * vec3<f32>(6.1, 4.3, 6.1) + 71.0) - 0.5);
    let sprig = smoothstep(0.45, 0.7, vnoise(p * 2.6 + 61.0)) * m.w * (0.3 + 1.4 * vnoise(p * 11.0 + 81.0));
    h -= 0.002 * sprig * keep(90.0, fp) * (1.0 - smoothstep(0.0, 0.002 * sprig + 2.5 * fp, twig));
    return h;
}

// The two nearest of points scattered one to a unit cell: their distances, and a value fixed per nearest point.
fn cells(p: vec3<f32>) -> vec3<f32> {
    let i = floor(p);
    var f1 = 9.0;
    var f2 = 9.0;
    var id = 0.0;
    for (var k = 0; k < 27; k++) {
        let c = i + vec3<f32>(f32(k % 3) - 1.0, f32((k / 3) % 3) - 1.0, f32(k / 9) - 1.0);
        let d = distance(p, c + hash33(fold(c)));
        if (d < f1) {
            f2 = f1;
            f1 = d;
            id = hash3(fold(c) + 0.5);
        } else if (d < f2) {
            f2 = d;
        }
    }
    return vec3<f32>(f1, f2, id);
}

// A layer's edge, lacy below the mesh cell down to a fraction of a millimetre; each octave fades to its mean where a
// pixel covers it. `s` sets which edge.
fn ragged(p: vec3<f32>, fp: f32, s: f32) -> f32 {
    var l = 0.22 * keep(14.0, fp) * (vnoise(p * 14.0 + 3.0 + s) - 0.5) + 0.14 * keep(37.0, fp) * (vnoise(p * 37.0 + 7.0 + s) - 0.5);
    var f = 97.0;
    var a = 0.09;
    for (var i = 0; i < 4; i++) {
        l += a * keep(f, fp) * (vnoise(p * f + f32(i) * 5.1 + s) - 0.5);
        f *= 2.6;
        a *= 0.6;
    }
    return l;
}

// Only a view this close resolves what the layers add to the rock's height; from half of it out to it they fade flat.
const SKIN_NEAR: f32 = 0.003;

// What lies on the rock at a millimetre: lichen crusts split into areoles, with stray colonies beyond a crust's edge;
// scars where the rind flaked off, stepped down by its thickness; moss felt.
struct Skin {
    // Metres above the bare rock.
    height: f32,
    // The lichen's value, crust where it is above 0, stray colonies included.
    lichen: f32,
    // 1 in the seams between areoles.
    seam: f32,
    // Fixed per areole.
    tone: f32,
    // Fixed per colony: which kind of lichen grows there.
    colony: f32,
    // 1 on the dark line where two colonies meet.
    border: f32,
    // The scar's value: bare fresh rock where it is above 0.
    scar: f32,
};

// c is Vertex::cover and w Vertex::weather.
fn skin(p: vec3<f32>, c: vec4<f32>, w: vec2<f32>, fp: f32) -> Skin {
    var out: Skin;
    out.lichen = c.y + ragged(p, fp, 0.0);
    out.scar = w.x - 0.5 + 0.8 * ragged(p, fp, 41.0);
    out.seam = 0.0;
    out.tone = 0.5;
    out.colony = 0.0;
    out.border = 0.0;
    out.height = 0.0;
    if (fp > SKIN_NEAR) {
        return out;
    }
    let fade = 1.0 - smoothstep(0.5 * SKIN_NEAR, SKIN_NEAR, fp);
    let stray = cells(p * 160.0);
    let r = 0.12 + 0.25 * fract(stray.z * 7.0);
    let near = smoothstep(-0.2, -0.02, out.lichen);
    out.lichen = max(out.lichen, select(-1.0, 0.25 * (r - stray.x) - 0.3 * r * (1.0 - near) - (1.0 - fade), stray.z < 0.25));
    let areole = cells(p * 330.0);
    out.seam = fade * (1.0 - smoothstep(0.03, 0.1, areole.y - areole.x));
    out.tone = mix(0.5, areole.z, fade);
    let bent = p * 4.0 + 1.2 * vec3<f32>(vnoise(p * 7.0), vnoise(p * 7.0 + 4.0), vnoise(p * 7.0 + 8.0)) + 0.15 * vec3<f32>(vnoise(p * 60.0), vnoise(p * 60.0 + 4.0), 0.0);
    let colony = cells(bent);
    out.colony = colony.z;
    out.border = fade * (1.0 - smoothstep(0.01, 0.05, colony.y - colony.x));
    let crust = 0.002 * smoothstep(0.0, 0.05, out.lichen) * (1.0 - 0.8 * out.seam) * (0.6 + 0.6 * (1.0 - areole.x * areole.x));
    let dish = cells(p * 45.0);
    let bared = smoothstep(-0.02, 0.02, out.scar);
    let moss = 0.003 * smoothstep(0.0, 0.1, c.z + ragged(p, fp, 19.0)) * (0.5 + vnoise(p * 300.0));
    out.height = fade * (crust * (1.0 - bared) - bared * (0.0025 + 0.0015 * (1.0 - dish.x * dish.x)) + moss);
    return out;
}

struct Detail {
    normal: vec3<f32>,
    albedo: f32,
    // The relief's height in metres.
    height: f32,
};

// footprint is the width of a pixel at this fragment, in metres.
fn detail(p: vec3<f32>, geo: vec3<f32>, m: vec4<f32>, c: vec4<f32>, w: vec2<f32>, bed_normal: vec3<f32>, footprint: f32) -> Detail {
    let e = max(0.0004, footprint);
    let k = array<vec3<f32>, 4>(vec3(1., -1., -1.), vec3(-1., -1., 1.), vec3(-1., 1., -1.), vec3(1., 1., 1.));
    var g = vec3<f32>(0.0);
    var mean = 0.0;
    for (var t = 0; t < 4; t++) {
        let h = relief(p + k[t] * e, m.x + dot(k[t] * e, bed_normal), m, footprint);
        g += k[t] * (h + skin(p + k[t] * e, c, w, footprint).height);
        mean += h * 0.25;
    }
    g /= 4.0 * e;
    var out: Detail;
    out.normal = normalize(geo - 1.6 * (g - geo * dot(g, geo)));
    out.height = mean;
    out.albedo = clamp(1.04 + mean * 42.0, 0.62, 1.25);
    out.albedo *= 1.0 + m.y * keep(31.0, footprint) * 0.22 * (vnoise1(wavy(m.x, p) * 31.0 + 40.0) - 0.5);
    out.albedo *= 1.0 + keep(60.0, footprint) * 0.18 * (vnoise(p * 60.0) - 0.5);
    // Grains of different minerals, a couple of millimetres across and smaller, keep a close face matte.
    out.albedo *= 1.0 + keep(150.0, footprint) * 0.35 * m.z * (vnoise(p * 150.0) - 0.5);
    out.albedo *= 1.0 + keep(600.0, footprint) * 0.3 * m.z * (hash3(floor(p * 600.0)) - 0.5);
    return out;
}

fn linear(c: vec3<f32>) -> vec3<f32> {
    return pow(c, vec3<f32>(2.2));
}

// How much of a pixel lies where v is above 0.
fn above(v: f32) -> f32 {
    return clamp(0.5 + v / max(fwidth(v), 1e-5), 0.0, 1.0);
}

// How much of a pixel lies where v is within ±1: the overlap of the pixel's span of v with the vein.
fn within(v: f32) -> f32 {
    let w = max(fwidth(v), 1e-5);
    return max(0.0, min(v + 0.5 * w, 1.0) - max(v - 0.5 * w, -1.0)) / w;
}

struct Coat {
    albedo: vec3<f32>,
    // How far loose grains smooth the relief, 0 to 1.
    soften: f32,
};

// c is Vertex::cover, w Vertex::weather and k the skin at p.
fn coat(p: vec3<f32>, rock: vec3<f32>, c: vec4<f32>, w: vec2<f32>, k: Skin, fp: f32) -> Coat {
    let lace = ragged(p, fp, 0.0);
    let speck = vnoise(p * 90.0 + 11.0) - 0.5;
    let near = keep(150.0, fp);
    // The vertices' colour blurs a scar's rim over a cell; close up it steps where the rind does.
    var a = rock * pow(1.45, keep(60.0, fp) * (above(k.scar) - w.x));
    // Varnish is a film a few hundredths of a millimetre thick: thin and broken over grains, dark where it pooled.
    a *= 1.0 + w.y * keep(80.0, fp) * 0.7 * (vnoise(p * 80.0 + 91.0) + 0.6 * vnoise(p * 230.0 + 93.0) - 0.8);

    // A vein's fill is milky in places and stained with the rock around it in others.
    let fill = mix(rock, linear(vec3<f32>(0.80, 0.79, 0.75)), 0.35 + 0.4 * vnoise(p * 3.0 + 5.0)) * (1.0 + 0.3 * keep(25.0, fp) * (vnoise(p * 25.0) - 0.5));
    // A vein's walls are stained darker where water ran along them.
    a *= 1.0 - 0.25 * (within(c.w * 0.6) - within(c.w));
    a = mix(a, fill, 0.85 * within(c.w));

    let dust = smoothstep(-0.12, 0.2, c.x + lace);
    let sand = mix(rock, linear(vec3<f32>(0.80, 0.70, 0.54)), 0.85) * (1.0 + 0.25 * keep(90.0, fp) * speck);
    a = mix(a, sand, 0.9 * dust);

    let hue = vnoise(p * 0.8 + 5.0);
    var lichen = mix(linear(vec3<f32>(0.42, 0.45, 0.38)), linear(vec3<f32>(0.52, 0.53, 0.48)), smoothstep(0.35, 0.65, vnoise(p * 2.1 + 19.0)));
    lichen = mix(lichen, linear(vec3<f32>(0.72, 0.46, 0.20)), smoothstep(0.8, 0.86, hue));
    lichen = mix(lichen, linear(vec3<f32>(0.56, 0.57, 0.50)), smoothstep(0.82, 0.88, 1.0 - hue));
    // A crust's rim, where it is still growing, is paler than its centre.
    lichen *= mix(1.1, 0.85, smoothstep(0.0, 0.2, c.y + lace)) * (1.0 + 0.45 * keep(90.0, fp) * speck);
    a = mix(a, lichen, 0.55 * above(c.y + lace));
    // Close up a crust is opaque, split into areoles a little lighter or darker than each other, and edged in black
    // where it grows.
    // Colonies of a few kinds share a face: grey-green, yellow-green, orange and chalky white crusts.
    var kind = lichen;
    kind = mix(kind, linear(vec3<f32>(0.62, 0.64, 0.30)), step(0.55, k.colony) * step(k.colony, 0.75));
    kind = mix(kind, linear(vec3<f32>(0.88, 0.6, 0.08)), step(0.75, k.colony) * step(k.colony, 0.88));
    kind = mix(kind, linear(vec3<f32>(0.66, 0.66, 0.61)), step(0.88, k.colony));
    let crust = kind * (0.8 + 0.4 * k.tone) * (1.0 - 0.65 * k.seam) * (1.0 + 0.3 * keep(900.0, fp) * (vnoise(p * 900.0 + 7.0) - 0.5));
    a = mix(a, crust, near * 0.9 * above(k.lichen));
    a *= 1.0 - near * 0.7 * max(above(k.lichen) - above(k.lichen - 0.02), k.border * above(k.lichen));

    // Moss on rock is a thin dull felt, olive to grey-green, through which the rock still shows in places.
    var moss = mix(linear(vec3<f32>(0.21, 0.22, 0.16)), linear(vec3<f32>(0.30, 0.31, 0.22)), vnoise(p * 3.0 + 29.0));
    moss *= 1.0 + 0.8 * keep(120.0, fp) * (vnoise(p * 120.0 + 13.0) - 0.5);
    let felt = 0.55 + 0.3 * smoothstep(0.0, 0.25, c.z) + 0.15 * keep(45.0, fp) * (vnoise(p * 45.0 + 17.0) - 0.5);
    a = mix(a, moss, felt * above(c.z + lace));

    var out: Coat;
    out.albedo = a;
    out.soften = 0.8 * dust;
    return out;
}

struct Material {
    albedo: vec3<f32>,
    normal: vec3<f32>,
    // Metres above the mesh, for a renderer that displaces it.
    height: f32,
};

// What the eye sees of the surface at p, lit by any light: col is Vertex::color, m Vertex::detail, c Vertex::cover, w
// Vertex::weather, geo the mesh's normal there, and fp the width a pixel covers, in metres.
fn material(p: vec3<f32>, geo: vec3<f32>, col: vec3<f32>, m: vec4<f32>, c: vec4<f32>, w: vec2<f32>, bed_normal: vec3<f32>, fp: f32, relief: bool) -> Material {
    var albedo = pow(col, vec3<f32>(2.2));
    var n = geo;
    let s = skin(p, c, w, fp);
    var height = s.height;
    if (relief) {
        let d = detail(p, geo, m, c, w, bed_normal, fp);
        n = d.normal;
        albedo *= d.albedo;
        height += d.height;
    }
    let k = coat(p, albedo, c, w, s, fp);
    var out: Material;
    out.albedo = k.albedo;
    out.normal = normalize(mix(n, geo, k.soften));
    out.height = height;
    return out;
}
