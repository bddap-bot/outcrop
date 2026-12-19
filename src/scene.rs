use glam::{Vec2, Vec3};
use outcrop::{generate, setting, unburied, unwrap, Formation, Mesh, Sampled, Sampler, Stage, Vertex};
use std::io::Write;
use std::path::Path;
use wgpu::util::DeviceExt;

const BAKE: &str = include_str!("bake.wgsl");
/// The maps' side at full size; `export` takes a smaller one for a quick look, and every density below shrinks with it.
pub const MAP: u32 = 8192;
/// What the rock's maps hold per metre of its surface: a pixel's width at 4K across a 25 m view.
const ROCK_TEXELS: f32 = 160.0;
/// What a patch's maps hold: a pixel's width at 4K across a view about two metres wide.
const PATCH_TEXELS: f32 = 1600.0;
/// The land in rings around the formation's axis: out to each radius, the share of a map's side it is baked into and
/// the reach of its charts, so the ground near the rock gets the finest texels.
const LAND: [(&str, f32, u32, f32); 3] = [("land-near", 120.0, 1, 20.0), ("land-mid", 1000.0, 1, 100.0), ("land-far", f32::INFINITY, 2, 2000.0)];

/// A box over the ground the rock is meshed again in, finer, from the formation's floor to `top`.
pub struct Patch {
    pub lo: Vec2,
    pub hi: Vec2,
    pub top: f32,
    pub voxel: f32,
}

/// Writes into `dir` what an offline renderer needs to draw `f` in its setting: each piece (the rock, every patch, the
/// land near and far) as a PLY mesh in metres, y up, unwrapped onto a colour map and a normal map in world space that
/// `DETAIL_WGSL`'s `material` is baked into, a patch with a height map too, and `scene.json`, which lists them with the
/// formation's measures. Maps are `map` texels square.
#[allow(clippy::too_many_arguments)]
pub fn export(
    dir: &Path,
    map: u32,
    f: &Formation,
    rock: &Mesh,
    voxel: f32,
    sampled: &Sampled,
    standing: f32,
    patches: &[Patch],
    stage: Stage,
    sampler: Sampler,
) {
    std::fs::create_dir_all(dir).unwrap();
    let baker = Baker::new(f.bed_normal());
    let land = setting(f, sampled, standing);
    let ring = |t: &[u32]| {
        let c = t.iter().map(|&i| Vec3::from(land.vertices[i as usize].pos)).sum::<Vec3>() / 3.0;
        LAND.iter().position(|l| Vec2::new(c.x, c.z).length() < l.1).unwrap()
    };
    let density = map as f32 / MAP as f32;
    let mut pieces: Vec<(String, String)> = strips(rock, ROCK_TEXELS * density, map)
        .iter()
        .enumerate()
        .map(|(k, strip)| (format!("rock-{k}"), baker.piece(dir, &format!("rock-{k}"), strip, map, 2.0, false)))
        .collect();
    for (k, &(name, _, share, reach)) in LAND.iter().enumerate() {
        let part = Mesh { vertices: land.vertices.clone(), indices: land.indices.chunks(3).filter(|t| ring(t) == k).flatten().copied().collect() };
        pieces.push((name.to_string(), baker.piece(dir, name, &part, map / share, reach, false)));
    }
    let floor = f.bounds().0.y;
    for (k, p) in patches.iter().enumerate() {
        let (lo, hi) = (Vec3::new(p.lo.x, floor, p.lo.y), Vec3::new(p.hi.x, p.top, p.hi.y));
        let (mesh, _, t) = generate(f, p.voxel, stage, sampler, Some((lo, hi)));
        println!("patch {k}: {} tris at {} m, field {:.0} ms", mesh.triangles(), p.voxel, t.field_ms);
        for (j, strip) in strips(&unburied(&mesh, floor + p.voxel), PATCH_TEXELS * density, map).iter().enumerate() {
            let name = format!("patch-{k}-{j}");
            let mut entry = baker.piece(dir, &name, strip, map, 0.5, true);
            entry.push_str(&format!(r#", "box": [{}, {}, {}, {}, {}, {}], "voxel": {}"#, lo.x, lo.y, lo.z, hi.x, hi.y, hi.z, p.voxel));
            pieces.push((name, entry));
        }
    }
    let (lo, hi) = f.bounds();
    let bed = f.bed_normal();
    let json = format!(
        "{{\n  \"kind\": \"{}\", \"seed\": {}, \"voxel\": {voxel}, \"standing\": {standing},\n  \"bounds\": [{}, {}, {}, {}, {}, {}], \"top\": {},\n  \"bed\": [{}, {}, {}],\n  \"pieces\": {{\n{}\n  }}\n}}\n",
        f.kind.name(),
        f.seed,
        lo.x,
        lo.y,
        lo.z,
        hi.x,
        hi.y,
        hi.z,
        f.top(),
        bed.x,
        bed.y,
        bed.z,
        pieces.iter().map(|(n, e)| format!("    \"{n}\": {{{e}}}")).collect::<Vec<_>>().join(",\n")
    );
    std::fs::write(dir.join("scene.json"), json).unwrap();
}

/// The rock cut across x into strips of equal area, as many as maps `map` texels square need to hold `texels` per metre.
fn strips(rock: &Mesh, texels: f32, map: u32) -> Vec<Mesh> {
    let tris: Vec<(f32, f32)> = rock
        .indices
        .chunks(3)
        .map(|t| {
            let p = [0, 1, 2].map(|k| Vec3::from(rock.vertices[t[k] as usize].pos));
            ((p[0].x + p[1].x + p[2].x) / 3.0, 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length())
        })
        .collect();
    let area: f32 = tris.iter().map(|t| t.1).sum();
    // Charts and their gutters fill about half a map.
    let count = (area * texels * texels / (0.5 * (map * map) as f32)).ceil().max(1.0) as usize;
    let mut order: Vec<usize> = (0..tris.len()).collect();
    order.sort_by(|&a, &b| tris[a].0.total_cmp(&tris[b].0));
    let mut out = vec![Vec::new(); count];
    let mut so_far = 0.0;
    for i in order {
        let k = ((so_far / area * count as f32) as usize).min(count - 1);
        out[k].extend_from_slice(&rock.indices[i * 3..i * 3 + 3]);
        so_far += tris[i].1;
    }
    out.into_iter().map(|indices| Mesh { vertices: rock.vertices.clone(), indices }).collect()
}

struct Baker {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipe: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
}

const ALBEDO: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const NORMAL: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// The height map's span either side of the mesh, in metres; `bake.wgsl` reads it as `REACH`.
const HEIGHT_REACH: f32 = 0.03;

impl Baker {
    fn new(bed: Vec3) -> Self {
        let (device, queue, _) = crate::opening(crate::device);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(format!("const REACH: f32 = {HEIGHT_REACH};\n{}{BAKE}", outcrop::DETAIL_WGSL).into()),
        });
        let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&[bed.x, bed.y, bed.z, 0.0]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 6 => Float32x2],
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: 8,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![5 => Float32x2],
                    },
                ],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(ALBEDO.into()), Some(NORMAL.into()), Some(NORMAL.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
        });
        Baker { device, queue, pipe, bind }
    }

    /// Unwraps `mesh` onto maps `size` texels square in charts reaching `reach` metres, bakes them, and writes the piece
    /// as `name.ply`, `name-albedo.png` and `name-normal.png`, with `height` the height map in the normal map's alpha.
    /// Returns its entry in `scene.json`.
    fn piece(&self, dir: &Path, name: &str, mesh: &Mesh, size: u32, reach: f32, height: bool) -> String {
        let t = std::time::Instant::now();
        let (mesh, uv, _) = unwrap(mesh, size, reach);
        let [albedo, normal] = self.maps(&mesh, &uv, size, height);
        write_ply(&mesh, &uv, &dir.join(format!("{name}.ply"))).unwrap();
        let write = |map: &str, colour, depth, bytes: &[u8]| {
            let file = std::io::BufWriter::new(std::fs::File::create(dir.join(format!("{name}-{map}.png"))).unwrap());
            let mut e = png::Encoder::new(file, size, size);
            e.set_color(colour);
            e.set_depth(depth);
            e.write_header().unwrap().write_image_data(bytes).unwrap();
        };
        let rgb = |data: &[[u8; 4]]| data.iter().flat_map(|t| [t[0], t[1], t[2]]).collect::<Vec<u8>>();
        write("albedo", png::ColorType::Rgb, png::BitDepth::Eight, &rgb(&albedo));
        if height {
            write("normal", png::ColorType::Rgba, png::BitDepth::Eight, normal.as_flattened());
        } else {
            write("normal", png::ColorType::Rgb, png::BitDepth::Eight, &rgb(&normal));
        }
        let texels = texels_per_metre(&mesh, &uv, size);
        println!("{name}: {} tris, {size}² maps, {texels:.0} texels per metre, {:.1} s", mesh.triangles(), t.elapsed().as_secs_f64());
        let mut entry =
            format!(r#""mesh": "{name}.ply", "albedo": "{name}-albedo.png", "normal": "{name}-normal.png", "texels_per_metre": {texels}"#);
        if height {
            entry.push_str(&format!(r#", "height_reach": {HEIGHT_REACH}"#));
        }
        entry
    }

    /// The colour map (sRGB) and the normal map (world space, half of one plus a half), with `height` the height in the
    /// normal map's alpha, each texel outside every chart taking its nearest chart's.
    fn maps(&self, mesh: &Mesh, uv: &[[f32; 2]], size: u32, height: bool) -> [Vec<[u8; 4]>; 2] {
        let d = &self.device;
        let target = |format| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let targets = [target(ALBEDO), target(NORMAL), target(NORMAL)];
        let views = targets.each_ref().map(|t| t.create_view(&Default::default()));
        let vb = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ub = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(uv),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ib = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let attach = |v| {
                Some(wgpu::RenderPassColorAttachment {
                    view: v,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })
            };
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[attach(&views[0]), attach(&views[1]), attach(&views[2])],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rp.set_pipeline(&self.pipe);
            rp.set_bind_group(0, &self.bind, &[]);
            rp.set_vertex_buffer(0, vb.slice(..));
            rp.set_vertex_buffer(1, ub.slice(..));
            rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            rp.draw_indexed(0..mesh.indices.len() as u32, 0, 0..1);
        }
        self.queue.submit([enc.finish()]);
        let [albedo, normal, heights] = targets;
        let mut normal = dilate(self.read(&normal, size), size as usize);
        if height {
            for (n, h) in normal.iter_mut().zip(dilate(self.read(&heights, size), size as usize)) {
                n[3] = h[0];
            }
        }
        [dilate(self.read(&albedo, size), size as usize), normal]
    }

    fn read(&self, t: &wgpu::Texture, size: u32) -> Vec<[u8; 4]> {
        let row = size * 4;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * size) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::Wait).unwrap();
        let out = bytemuck::cast_slice(&slice.get_mapped_range()).to_vec();
        out
    }
}

/// Texels left empty (alpha 0) take the value of the nearest written one, so filtering at a chart's edge reads no black.
fn dilate(mut texels: Vec<[u8; 4]>, size: usize) -> Vec<[u8; 4]> {
    let mut queue: std::collections::VecDeque<usize> = (0..texels.len()).filter(|&i| texels[i][3] != 0).collect();
    while let Some(i) = queue.pop_front() {
        let (x, y) = (i % size, i / size);
        for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
            if nx < size && ny < size && texels[ny * size + nx][3] == 0 {
                texels[ny * size + nx] = texels[i];
                queue.push_back(ny * size + nx);
            }
        }
    }
    texels
}

/// The square root of the ratio of the charts' area on the map to the surface's.
fn texels_per_metre(mesh: &Mesh, uv: &[[f32; 2]], size: u32) -> f32 {
    let (mut flat, mut surface) = (0.0f64, 0.0f64);
    for t in mesh.indices.chunks(3) {
        let p = [0, 1, 2].map(|k| Vec3::from(mesh.vertices[t[k] as usize].pos));
        let q = [0, 1, 2].map(|k| Vec2::from(uv[t[k] as usize]) * size as f32);
        surface += (p[1] - p[0]).cross(p[2] - p[0]).length() as f64;
        flat += (q[1] - q[0]).perp_dot(q[2] - q[0]).abs() as f64;
    }
    (flat / surface.max(1e-12)).sqrt() as f32
}

/// Binary PLY: each vertex's position, normal and place on the maps (`s`, `t`, with `t` up from the map's bottom row).
fn write_ply(mesh: &Mesh, uv: &[[f32; 2]], path: &Path) -> std::io::Result<()> {
    let mut w = std::io::BufWriter::new(std::fs::File::create(path)?);
    write!(
        w,
        "ply\nformat binary_little_endian 1.0\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nproperty float nx\nproperty float ny\nproperty float nz\nproperty float s\nproperty float t\nelement face {}\nproperty list uchar uint vertex_indices\nend_header\n",
        mesh.vertices.len(),
        mesh.triangles()
    )?;
    for (v, t) in mesh.vertices.iter().zip(uv) {
        for c in v.pos.iter().chain(&v.normal).chain(&[t[0], 1.0 - t[1]]) {
            w.write_all(&c.to_le_bytes())?;
        }
    }
    for t in mesh.indices.chunks(3) {
        w.write_all(&[3])?;
        for i in t {
            w.write_all(&i.to_le_bytes())?;
        }
    }
    w.flush()
}
