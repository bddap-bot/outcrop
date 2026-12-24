use glam::{Vec2, Vec3};
use outcrop::{cut_for_view, mesh_for_view, setting, unwrap, Fit, Formation, Mesh, Sampled, Sampler, Stage, Vertex, View, RELIEF};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use wgpu::util::DeviceExt;

const BAKE: &str = include_str!("bake.wgsl");
/// About how many texels across the maps of what the picture shows run to.
const MAP: u32 = 8192;
/// How far their charts reach, in texels.
const CHART_REACH: f32 = 500.0;
/// The maps that only colour the light bouncing off what the picture does not show: their side in texels, and how far
/// the rock's and the land's charts reach, in metres.
const UNSEEN_MAP: u32 = 4096;
const UNSEEN_REACH: [f32; 2] = [2.0, 2000.0];

/// Writes into `dir` what an offline renderer needs to draw `f` in its setting as `view` sees it: each piece of the rock
/// and the land as a PLY mesh in metres, y up, unwrapped onto a colour map and a normal map in world space that
/// `DETAIL_WGSL`'s `material` is baked into, two texels to a pixel, and its relief moving the mesh where the picture shows it, and
/// `scene.json`, which lists them.
#[allow(clippy::too_many_arguments)]
pub fn export(dir: &Path, f: &Formation, view: &View, rock: &Mesh, sampled: &Sampled, standing: f32, stage: Stage, sampler: Sampler) {
    std::fs::create_dir_all(dir).unwrap();
    let baker = Baker::new(f.bed_normal());
    let land = setting(f, sampled, standing);
    let rock = mesh_for_view(f, view, rock, sampled, stage, sampler);
    let [rock, land] = cut_for_view(view, [&rock, &land], MAP);
    let mut pieces = Vec::new();
    for ((name, part), reach) in [("rock", rock), ("land", land)].into_iter().zip(UNSEEN_REACH) {
        let mut seen: Vec<Lifted> = Vec::new();
        for (k, p) in part.seen.iter().enumerate() {
            let (mesh, uv, height, size) = baker.piece(dir, &format!("{name}-{k}"), &p.mesh, Fit::PerMetre(p.texels), CHART_REACH / p.texels);
            seen.push(Lifted::new(mesh, uv, &height, size as usize));
        }
        close(&mut seen);
        let (unseen, uv, ..) = baker.piece(dir, &format!("{name}-unseen"), &part.unseen, Fit::Across(UNSEEN_MAP), reach);
        let names = (0..seen.len()).map(|k| format!("{name}-{k}")).chain([format!("{name}-unseen")]);
        for (name, (mesh, uv)) in names.zip(seen.iter().map(|l| (&l.mesh, &l.uv)).chain([(&unseen, &uv)])) {
            write_ply(mesh, uv, &dir.join(format!("{name}.ply"))).unwrap();
            pieces.push(format!(r#"    "{name}": {{"mesh": "{name}.ply", "albedo": "{name}-albedo.png", "normal": "{name}-normal.png"}}"#));
        }
    }
    let json = format!("{{\n  \"kind\": \"{}\", \"seed\": {},\n  \"pieces\": {{\n{}\n  }}\n}}\n", f.kind.name(), f.seed, pieces.join(",\n"));
    std::fs::write(dir.join("scene.json"), json).unwrap();
}

struct Baker {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipe: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
}

const ALBEDO: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const NORMAL: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
impl Baker {
    fn new(bed: Vec3) -> Self {
        let (device, queue, _) = crate::opening(crate::device);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(format!("const REACH: f32 = {RELIEF};\n{}{BAKE}", outcrop::DETAIL_WGSL).into()),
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

    /// Unwraps `mesh` onto maps that `fit` in charts reaching `reach` metres, bakes them, and writes `name-albedo.png` and
    /// `name-normal.png`. Returns the unwrapped mesh, its place on the maps, the height map and the maps' side.
    fn piece(&self, dir: &Path, name: &str, mesh: &Mesh, fit: Fit, reach: f32) -> (Mesh, Vec<[f32; 2]>, Vec<[u8; 4]>, u32) {
        let t = std::time::Instant::now();
        let (mesh, uv, _, size) = unwrap(mesh, fit, reach);
        let [albedo, normal, height] = self.maps(&mesh, &uv, size);
        let texels = texels_per_metre(&mesh, &uv, size);
        for (map, data) in [("albedo", &albedo), ("normal", &normal)] {
            let file = std::io::BufWriter::new(std::fs::File::create(dir.join(format!("{name}-{map}.png"))).unwrap());
            let mut e = png::Encoder::new(file, size, size);
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            let rgb: Vec<u8> = data.iter().flat_map(|t| [t[0], t[1], t[2]]).collect();
            e.write_header().unwrap().write_image_data(&rgb).unwrap();
        }
        println!("{name}: {} tris, {size}² maps, {texels:.0} texels per metre, {:.1} s", mesh.triangles(), t.elapsed().as_secs_f64());
        (mesh, uv, height, size)
    }

    /// The colour map (sRGB), the normal map (world space, half of one plus a half) and the height map (in red), each
    /// texel outside every chart taking its nearest chart's.
    fn maps(&self, mesh: &Mesh, uv: &[[f32; 2]], size: u32) -> [Vec<[u8; 4]>; 3] {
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
        targets.map(|t| dilate(self.read(&t, size), size as usize))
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

/// A mesh, its place on its maps, and how far the height map at each vertex moves it along its normal.
struct Lifted {
    mesh: Mesh,
    uv: Vec<[f32; 2]>,
    moves: Vec<Vec3>,
}

impl Lifted {
    fn new(mesh: Mesh, uv: Vec<[f32; 2]>, height: &[[u8; 4]], size: usize) -> Self {
        let texel = |x: usize, y: usize| height[y.min(size - 1) * size + x.min(size - 1)][0] as f32 / 255.0;
        let moves = mesh.vertices.iter().zip(&uv).map(|(v, at)| {
            let q = (Vec2::from(*at) * size as f32 - 0.5).max(Vec2::ZERO);
            let (x, y, f) = (q.x as usize, q.y as usize, q.fract());
            let row = |y: usize| texel(x, y) + (texel(x + 1, y) - texel(x, y)) * f.x;
            RELIEF * (2.0 * (row(y) + (row(y + 1) - row(y)) * f.y) - 1.0) * Vec3::from(v.normal)
        });
        Lifted { moves: moves.collect(), mesh, uv }
    }
}

/// Moves the vertices, those in one place as one, by their mean, so no chart's, crease's or part's edge opens.
fn close(parts: &mut [Lifted]) {
    let mut sums: HashMap<[u32; 3], (Vec3, f32)> = HashMap::new();
    for p in parts.iter() {
        for (v, by) in p.mesh.vertices.iter().zip(&p.moves) {
            let sum = sums.entry(v.pos.map(f32::to_bits)).or_default();
            *sum = (sum.0 + *by, sum.1 + 1.0);
        }
    }
    for v in parts.iter_mut().flat_map(|p| &mut p.mesh.vertices) {
        let (sum, count) = sums[&v.pos.map(f32::to_bits)];
        v.pos = (Vec3::from(v.pos) + sum / count).into();
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_that_meet_at_a_crease_still_meet_once_lifted() {
        let part = |far: Vec3, normal: Vec3, height: u8| {
            let vertices = [Vec3::ZERO, Vec3::Z, far].map(|p| Vertex { pos: p.into(), normal: normal.into(), ..bytemuck::Zeroable::zeroed() });
            let mesh = Mesh { vertices: vertices.to_vec(), indices: vec![0, 1, 2] };
            Lifted::new(mesh, vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], &[[height; 4]; 4], 2)
        };
        let mut parts = [part(Vec3::X, Vec3::Y, 255), part(Vec3::Y, Vec3::X, 100)];
        close(&mut parts);
        let shared = |p: &Lifted| p.mesh.vertices.iter().map(|v| Vec3::from(v.pos)).filter(|p| p.x < 0.1 && p.y < 0.1).collect::<Vec<_>>();
        let (a, b) = (shared(&parts[0]), shared(&parts[1]));
        assert_eq!(a.len(), 2, "the ends of the shared edge");
        assert_eq!(a, b);
        assert!(a.iter().all(|p| p.y > 0.4 * RELIEF), "the relief moves the shared edge: {a:?}");
    }
}
