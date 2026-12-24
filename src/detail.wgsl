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

// Rock breaks along planes: a face is a mosaic of flat facets, each tilted a little from the next, meeting in creases
// that weathering has rounded. Each nearby facet's plane is weighed by how near its centre lies. In cell units.
fn facet(p: vec3<f32>) -> f32 {
    let i = floor(p);
    var h = 0.0;
    var total = 0.0;
    for (var k = 0; k < 27; k++) {
        let c = i + vec3<f32>(f32(k % 3) - 1.0, f32((k / 3) % 3) - 1.0, f32(k / 9) - 1.0);
        let s = c + hash33(fold(c));
        let tilt = hash33(fold(c) + 3.7) - 0.5;
        let weight = exp(-12.0 * distance(p, s));
        h += weight * (dot(p - s, tilt) + 0.6 * (hash3(fold(c) + 0.5) - 0.5));
        total += weight;
    }
    return h / total;
}

struct Relief {
    // Metres above the mesh.
    height: f32,
    // What of it darkens or lightens the rock: hollows and cracks, not the tilt of a facet.
    shade: f32,
};

// A slow wander that keeps facets and grains off any lattice.
fn flow(p: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(vnoise(p * 6.0), vnoise(p * 6.0 + 4.0), vnoise(p * 6.0 + 8.0)) - 0.5;
}

// Where p lies among the mineral grains.
fn grain_at(p: vec3<f32>) -> vec3<f32> {
    return p * 420.0 + 2.0 * flow(p);
}

// m is Vertex::detail: bed coordinate, lamination, grain, cracks.
fn relief(p: vec3<f32>, bed: f32, m: vec4<f32>, fp: f32) -> Relief {
    let wander = flow(p);
    var flakes = 0.0;
    var chips = 0.0;
    var grains = 0.0;
    if (keep(32.0, fp) > 0.0) {
        flakes = 0.006 * m.z * keep(32.0, fp) * facet((p + 0.04 * wander) * vec3<f32>(14.0, 22.0, 14.0));
    }
    if (keep(110.0, fp) > 0.0) {
        chips = 0.0018 * m.z * keep(110.0, fp) * facet((p + 0.01 * wander) * vec3<f32>(55.0, 75.0, 55.0) + 13.0);
    }
    // Grains a couple of millimetres across, each standing a little proud or sunk, with a groove between neighbours.
    if (keep(420.0, fp) > 0.0) {
        let g = cells(grain_at(p));
        grains = m.z * keep(420.0, fp) * (0.00022 * smoothstep(0.0, 0.3, g.f2 - g.f1) + 0.00018 * (g.id - 0.5));
    }
    var h = 0.0;
    var f = 9.0;
    var a = 0.008;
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
    let run = smoothstep(0.5, 0.7, vnoise(p * 0.8 + 31.0)) * m.w;
    // A crack opens and closes along its run, deepest where it is widest, and finer cracks branch off between them.
    let gape = vnoise(p * 4.3 + 51.0) + 0.55 * (vnoise(p * 24.0 + 17.0) - 0.5);
    let joint = smoothstep(0.22, 0.55, vnoise(p * 85.0 + 37.0));
    let open = 2.1 * joint * smoothstep(0.23, 0.91, gape);
    h -= 0.0045 * open * run * keep(30.0, fp) * (1.0 - smoothstep(0.0, 0.0035 * open + fp, line));
    let twig = abs(vnoise(q * vec3<f32>(6.1, 4.3, 6.1) + 71.0) - 0.5);
    let sprig = smoothstep(0.45, 0.7, vnoise(p * 2.6 + 61.0)) * m.w * (0.3 + 1.4 * vnoise(p * 11.0 + 81.0));
    h -= 0.0015 * joint * sprig * keep(90.0, fp) * (1.0 - smoothstep(0.0, 0.002 * sprig + fp, twig));
    var out: Relief;
    out.shade = h + grains;
    out.height = h + grains + flakes + chips;
    return out;
}

// The two nearest of points scattered one to a unit cell: their distances, a value fixed per nearest point, and where
// that point lies.
struct Cells {
    f1: f32,
    f2: f32,
    id: f32,
    at: vec3<f32>,
};

fn cells(p: vec3<f32>) -> Cells {
    let i = floor(p);
    var out: Cells;
    out.f1 = 9.0;
    out.f2 = 9.0;
    out.id = 0.0;
    out.at = p;
    for (var k = 0; k < 27; k++) {
        let c = i + vec3<f32>(f32(k % 3) - 1.0, f32((k / 3) % 3) - 1.0, f32(k / 9) - 1.0);
        let s = c + hash33(fold(c));
        let d = distance(p, s);
        if (d < out.f1) {
            out.f2 = out.f1;
            out.f1 = d;
            out.id = hash3(fold(c) + 0.5);
            out.at = s;
        } else if (d < out.f2) {
            out.f2 = d;
        }
    }
    return out;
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

// What lies on the rock at a millimetre: lichen colonies, each round from where it started and lobed at its edge, their
// crust split into areoles over a black under-layer that shows between them, scattered as islands at the rim, with
// black fruiting discs sunk in some; scars where the rind flaked off, stepped down by its thickness; moss felt.
struct Skin {
    // Metres above the bare rock.
    height: f32,
    lichen: f32,
    // How far in from its colony's edge, in metres: 0 at the rim, more toward where it started.
    grown: f32,
    // How black it shows: the under-layer between areoles and where two colonies meet, and the fruiting discs.
    black: f32,
    // Fixed per areole.
    tone: f32,
    // Fixed per colony: which kind of lichen grows there.
    colony: f32,
    // The scar's value: bare fresh rock where it is above 0.
    scar: f32,
};

// c is Vertex::cover and w Vertex::weather.
fn skin(p: vec3<f32>, c: vec4<f32>, w: vec2<f32>, fp: f32) -> Skin {
    var out: Skin;
    out.lichen = above(c.y + ragged(p, fp, 0.0));
    out.scar = w.x - 0.5 + 1.6 * ragged(p, fp, 41.0);
    out.grown = 0.0;
    out.black = 0.0;
    out.tone = 0.5;
    out.colony = 0.0;
    out.height = 0.0;
    if (fp > SKIN_NEAR) {
        return out;
    }
    let fade = 1.0 - smoothstep(0.5 * SKIN_NEAR, SKIN_NEAR, fp);
    // Where the vertices carry more lichen, more colonies have started and each has grown wider, until they crowd.
    let crowd = smoothstep(-0.45, 0.35, c.y);
    let lobes = 0.25 * vec3<f32>(vnoise(p * 30.0), vnoise(p * 30.0 + 4.0), vnoise(p * 30.0 + 8.0)) + 0.06 * vec3<f32>(vnoise(p * 140.0), vnoise(p * 140.0 + 4.0), vnoise(p * 140.0 + 8.0));
    let col = cells(p * 9.0 + lobes);
    let started = hash3(fold(floor(col.at)) + 9.1) < 1.1 * crowd - 0.05;
    let reach = (0.1 + 0.5 * crowd) * (0.55 + 0.9 * fract(col.id * 13.0));
    let grown = select(-0.05, (reach - col.f1) / 9.0 + 0.004 + 0.17 * ragged(p, fp, 12.0), started);
    out.grown = grown;
    out.colony = col.id;
    let meet = 1.0 - smoothstep(0.015, 0.05, col.f2 - col.f1);

    let warp = 0.86 * vec3<f32>(vnoise(p * 215.0), vnoise(p * 215.0 + 8.0), vnoise(p * 215.0 + 16.0));
    let pitch = 185.0 + 235.0 * fract(col.id * 17.0);
    let a = cells(p * pitch + warp);
    let vigour = vnoise(p * 63.0 + 3.0);
    let gap = 0.015 + 0.18 * (1.0 - vigour);
    let plate = smoothstep(gap, gap + 0.12, a.f2 - a.f1 + 0.6 * (vigour - 0.5));
    // Bare grains show between the outlying islands and through holes in older crust.
    let island = smoothstep(0.0, 0.009, grown + 0.011 * (a.id - 0.5));
    let cover = island * smoothstep(0.19, 0.47, vigour + 0.32 * (a.id - 0.5));
    out.lichen = mix(out.lichen, cover, fade);
    let fruit = cells(p * 420.0);
    let disc = (1.0 - smoothstep(0.16, 0.24, fruit.f1)) * step(fruit.id, 0.12) * smoothstep(0.006, 0.014, grown);
    out.black = fade * max(max((1.0 - plate) * (0.95 - 0.6 * vigour), disc), meet * 0.7);
    out.tone = mix(0.5, a.id, fade);
    let crust = cover * ((0.0002 + 0.0008 * vigour) * plate + 0.00025 - 0.00035 * disc);
    let dish = cells(p * 45.0);
    let bared = smoothstep(-0.02, 0.02, out.scar);
    let moss = 0.003 * smoothstep(0.0, 0.1, c.z + ragged(p, fp, 19.0)) * (0.5 + vnoise(p * 300.0));
    out.height = fade * (crust * (1.0 - bared) - bared * (0.0025 + 0.0015 * (1.0 - dish.f1 * dish.f1)) + moss);
    return out;
}

struct Detail {
    normal: vec3<f32>,
    albedo: f32,
    // The relief's height in metres.
    height: f32,
    // Its hollows: pits, cracks and the grooves between grains, without the tilt of facets.
    shade: f32,
};

// footprint is the width of a pixel at this fragment, in metres.
fn detail(p: vec3<f32>, geo: vec3<f32>, m: vec4<f32>, c: vec4<f32>, w: vec2<f32>, bed_normal: vec3<f32>, footprint: f32) -> Detail {
    let e = max(0.0004, footprint);
    let k = array<vec3<f32>, 4>(vec3(1., -1., -1.), vec3(-1., -1., 1.), vec3(-1., 1., -1.), vec3(1., 1., 1.));
    var g = vec3<f32>(0.0);
    var mean = 0.0;
    var shade = 0.0;
    for (var t = 0; t < 4; t++) {
        let r = relief(p + k[t] * e, m.x + dot(k[t] * e, bed_normal), m, footprint);
        g += k[t] * (r.height + skin(p + k[t] * e, c, w, footprint).height);
        mean += r.height * 0.25;
        shade += r.shade * 0.25;
    }
    g /= 4.0 * e;
    var out: Detail;
    out.normal = normalize(geo - 1.6 * (g - geo * dot(g, geo)));
    out.height = mean;
    out.shade = shade;
    out.albedo = clamp(1.04 + shade * 30.0, 0.75, 1.2);
    out.albedo *= 1.0 + m.y * keep(31.0, footprint) * 0.22 * (vnoise1(wavy(m.x, p) * 31.0 + 40.0) - 0.5);
    // Grains of different minerals: most near the rock's mean, a few dark, a few pale and glassy.
    if (keep(420.0, footprint) > 0.0) {
        let id = cells(grain_at(p)).id;
        let mineral = select(select(0.25 * (id - 0.5), 0.3, id > 0.85), -0.55, id < 0.08);
        out.albedo *= 1.0 + keep(420.0, footprint) * m.z * mineral;
    }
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
// h is the relief's hollows there.
fn coat(p: vec3<f32>, rock: vec3<f32>, c: vec4<f32>, w: vec2<f32>, k: Skin, h: f32, fp: f32) -> Coat {
    let lace = ragged(p, fp, 0.0);
    let speck = vnoise(p * 90.0 + 11.0) - 0.5;
    let near = keep(150.0, fp);
    // The vertices' colour blurs a scar's rim over a cell; close up it steps where the rind does.
    var a = rock * pow(1.3, keep(60.0, fp) * (above(k.scar) - w.x));
    // Varnish is a film a few hundredths of a millimetre thick: thin and broken over grains, dark where it pooled.
    a *= 1.0 + w.y * keep(80.0, fp) * 0.7 * (vnoise(p * 80.0 + 91.0) + 0.6 * vnoise(p * 230.0 + 93.0) - 0.8);

    // A vein's fill is milky in places and stained with the rock around it in others.
    let fill = mix(rock, linear(vec3<f32>(0.80, 0.79, 0.75)), 0.08 + 0.17 * vnoise(p * 3.0 + 5.0)) * (1.0 + 0.3 * keep(25.0, fp) * (vnoise(p * 25.0) - 0.5));
    // A vein's walls are stained darker where water ran along them.
    let vein = c.w + 4.0 * ragged(p, fp, 73.0);
    let stain = smoothstep(0.2, 0.7, vnoise(p * 6.0 + 13.0));
    a *= 1.0 - 0.12 * stain * (within(vein * 0.6) - within(vein));
    a = mix(a, fill, 0.85 * stain * within(vein));

    // Dust lies on ledges and in hollows; close up it is grit lodged in pits, cracks and between grains, filling them to
    // an edge, not a haze over the rock.
    let ledge = smoothstep(0.0, 0.12, c.x + 0.3 * lace);
    let lodged = ledge * smoothstep(0.003, 0.0045, -h);
    let dust = mix(smoothstep(0.0, 0.12, c.x + 0.3 * lace - 60.0 * h), lodged, keep(60.0, fp));
    let sand = mix(rock * 1.2, linear(vec3<f32>(0.80, 0.70, 0.54)), 0.6) * (1.0 + 0.25 * keep(90.0, fp) * speck);
    a = mix(a, sand, 0.8 * dust);

    let hue = vnoise(p * 0.8 + 5.0);
    var lichen = mix(linear(vec3<f32>(0.42, 0.45, 0.38)), linear(vec3<f32>(0.52, 0.53, 0.48)), smoothstep(0.35, 0.65, vnoise(p * 2.1 + 19.0)));
    lichen = mix(lichen, linear(vec3<f32>(0.72, 0.46, 0.20)), smoothstep(0.8, 0.86, hue));
    lichen = mix(lichen, linear(vec3<f32>(0.56, 0.57, 0.50)), smoothstep(0.82, 0.88, 1.0 - hue));
    // A crust's rim, where it is still growing, is paler than its centre.
    lichen *= mix(1.1, 0.85, smoothstep(0.0, 0.2, c.y + lace)) * (1.0 + 0.45 * keep(90.0, fp) * speck);
    a = mix(a, lichen, 0.55 * above(c.y + lace));
    // Close up a crust is opaque: areoles a little lighter or darker than each other over the black under-layer,
    // darker toward the middle where the colony is oldest. Colonies of a few kinds share a face: map-green, grey-green,
    // sooty grey, orange and chalky white crusts.
    var kind = linear(vec3<f32>(0.62, 0.64, 0.34));
    kind = mix(kind, linear(vec3<f32>(0.58, 0.60, 0.52)), step(0.45, k.colony));
    kind = mix(kind, linear(vec3<f32>(0.33, 0.32, 0.27)), step(0.68, k.colony));
    kind = mix(kind, linear(vec3<f32>(0.70, 0.47, 0.22)), step(0.84, k.colony));
    kind = mix(kind, linear(vec3<f32>(0.76, 0.75, 0.70)), step(0.9, k.colony));
    let aged = mix(1.0, 0.8, smoothstep(0.01, 0.05, k.grown));
    let shift = vec3<f32>(1.0 + 0.12 * (fract(k.tone * 7.0) - 0.5), 1.0, 1.0 - 0.2 * (fract(k.tone * 13.0) - 0.5));
    kind = mix(kind, vec3<f32>(dot(kind, vec3<f32>(0.3, 0.59, 0.11))), 0.25);
    let crust = kind * shift * aged * (0.61 + 0.54 * k.tone) * (1.0 + 0.3 * keep(900.0, fp) * (vnoise(p * 900.0 + 7.0) - 0.5));
    let black = linear(vec3<f32>(0.05, 0.05, 0.045));
    a = mix(a, mix(crust, black, k.black), near * k.lichen);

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
    var hollows = 0.0;
    if (relief) {
        let d = detail(p, geo, m, c, w, bed_normal, fp);
        n = d.normal;
        albedo *= d.albedo;
        height += d.height;
        hollows = d.shade;
    }
    let k = coat(p, albedo, c, w, s, hollows, fp);
    var out: Material;
    out.albedo = k.albedo;
    out.normal = normalize(mix(n, geo, k.soften));
    out.height = height;
    return out;
}
