use glam::{Mat4, Vec3};
use outcrop::{
    generate, narrow_patches, squeeze, thin_patches, write_obj, Formation, Kind, Layer, Layers, Mesh, Stage, Vertex, GROUND_COLOR, NO_VEIN,
};
use std::time::Instant;
use wgpu::util::DeviceExt;

const SHADER: &str = include_str!("shader.wgsl");

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    light_vp: [[f32; 4]; 4],
    sun: [f32; 4],
    cam: [f32; 4],
    bed: [f32; 4],
    opt: [f32; 4],
}

struct GpuMesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    count: u32,
}

struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_name: String,
    w: u32,
    h: u32,
    pipe: wgpu::RenderPipeline,
    shadow_pipe: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    bind: wgpu::BindGroup,
    shadow_bind: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    msaa_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    resolve: wgpu::Texture,
    resolve_view: wgpu::TextureView,
    timestamps: Option<(wgpu::QuerySet, wgpu::Buffer, wgpu::Buffer)>,
}

const SAMPLES: u32 = 4;
const SHADOW: u32 = 4096;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

impl Renderer {
    fn new(w: u32, h: u32) -> Self {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..Default::default() });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .expect("no Vulkan adapter");
        let adapter_name = adapter.get_info().name;
        let want = wgpu::Features::TIMESTAMP_QUERY;
        let features = adapter.features() & want;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: None,
            required_features: features,
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .expect("device");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(format!("{}{SHADER}", outcrop::DETAIL_WGSL).into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&bgl], push_constant_ranges: &[] });
        let shadow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&shadow_bgl],
            push_constant_ranges: &[],
        });
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4];
        let vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attrs,
        };
        let depth_state = |bias: wgpu::DepthBiasState| wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: Default::default(),
            bias,
        };
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: std::slice::from_ref(&vbl),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(FORMAT.into())],
            }),
            primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
            depth_stencil: Some(depth_state(Default::default())),
            multisample: wgpu::MultisampleState { count: SAMPLES, ..Default::default() },
            multiview: None,
            cache: None,
        });
        let shadow_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&shadow_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_shadow"), compilation_options: Default::default(), buffers: &[vbl] },
            fragment: None,
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 })),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let tex = |w, h, format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let shadow =
            tex(SHADOW, SHADOW, wgpu::TextureFormat::Depth32Float, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let shadow_view = shadow.create_view(&Default::default());
        let msaa_view = tex(w, h, FORMAT, SAMPLES, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
        let depth_view =
            tex(w, h, wgpu::TextureFormat::Depth32Float, SAMPLES, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
        let resolve = tex(w, h, FORMAT, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let resolve_view = resolve.create_view(&Default::default());
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let samp = device.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&shadow_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&samp) },
            ],
        });
        let shadow_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &shadow_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
        });
        let timestamps = features.contains(wgpu::Features::TIMESTAMP_QUERY).then(|| {
            let qs = device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 2 });
            let rb = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let mb = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            (qs, rb, mb)
        });
        Renderer {
            device,
            queue,
            adapter_name,
            w,
            h,
            pipe,
            shadow_pipe,
            ubuf,
            bind,
            shadow_bind,
            shadow_view,
            msaa_view,
            depth_view,
            resolve,
            resolve_view,
            timestamps,
        }
    }

    fn upload(&self, v: &[Vertex], i: &[u32]) -> GpuMesh {
        let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(v),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(i),
            usage: wgpu::BufferUsages::INDEX,
        });
        GpuMesh { vb, ib, count: i.len() as u32 }
    }

    fn frame(&self, meshes: &[&GpuMesh], u: &Uniforms) -> Option<f64> {
        self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(u));
        let mut enc = self.device.create_command_encoder(&Default::default());
        let ts = |i: Option<u32>, j: Option<u32>| {
            self.timestamps.as_ref().map(|(qs, _, _)| wgpu::RenderPassTimestampWrites {
                query_set: qs,
                beginning_of_pass_write_index: i,
                end_of_pass_write_index: j,
            })
        };
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: ts(Some(0), None),
                occlusion_query_set: None,
            });
            rp.set_pipeline(&self.shadow_pipe);
            rp.set_bind_group(0, &self.shadow_bind, &[]);
            for m in meshes {
                rp.set_vertex_buffer(0, m.vb.slice(..));
                rp.set_index_buffer(m.ib.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..m.count, 0, 0..1);
            }
        }
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.msaa_view,
                    resolve_target: Some(&self.resolve_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.647, g: 0.683, b: 0.725, a: 1.0 }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: ts(None, Some(1)),
                occlusion_query_set: None,
            });
            rp.set_pipeline(&self.pipe);
            rp.set_bind_group(0, &self.bind, &[]);
            for m in meshes {
                rp.set_vertex_buffer(0, m.vb.slice(..));
                rp.set_index_buffer(m.ib.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..m.count, 0, 0..1);
            }
        }
        if let Some((qs, rb, mb)) = &self.timestamps {
            enc.resolve_query_set(qs, 0..2, rb, 0);
            enc.copy_buffer_to_buffer(rb, 0, mb, 0, 16);
        }
        self.queue.submit([enc.finish()]);
        let (_, _, mb) = self.timestamps.as_ref()?;
        let slice = mb.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::Wait).unwrap();
        let t: [u64; 2] = *bytemuck::from_bytes(&slice.get_mapped_range()[..16]);
        mb.unmap();
        Some(t[1].wrapping_sub(t[0]) as f64 * self.queue.get_timestamp_period() as f64 / 1e6)
    }

    fn save_png(&self, path: &str, ss: u32) {
        let row = (self.w * 4).div_ceil(256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * self.h) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            self.resolve.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            wgpu::Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::Wait).unwrap();
        let data = slice.get_mapped_range();
        let (ow, oh) = (self.w / ss, self.h / ss);
        let linear: Vec<f32> = (0..256).map(|v| (v as f32 / 255.0).powf(2.2)).collect();
        let mut px = Vec::with_capacity((ow * oh * 4) as usize);
        for y in 0..oh {
            for x in 0..ow {
                let mut sum = [0.0f32; 3];
                for sy in 0..ss {
                    for sx in 0..ss {
                        let at = ((y * ss + sy) * row + (x * ss + sx) * 4) as usize;
                        for (c, s) in sum.iter_mut().enumerate() {
                            *s += linear[data[at + c] as usize];
                        }
                    }
                }
                px.extend(sum.map(|s| ((s / (ss * ss) as f32).powf(1.0 / 2.2) * 255.0).round() as u8));
                px.push(255);
            }
        }
        let file = std::fs::File::create(path).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), ow, oh);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
}

fn ground() -> (Vec<Vertex>, Vec<u32>) {
    let s = 3000.0;
    let v = [[-s, 0.0, -s], [s, 0.0, -s], [s, 0.0, s], [-s, 0.0, s]]
        .map(|p| Vertex {
            pos: p,
            normal: [0.0, 1.0, 0.0],
            color: [GROUND_COLOR[0], GROUND_COLOR[1], GROUND_COLOR[2], 1.0],
            detail: [0.0, 0.0, 0.5, 0.0],
            cover: [-1.0, -1.0, -1.0, NO_VEIN],
        })
        .to_vec();
    (v, vec![0, 2, 1, 0, 3, 2])
}

struct Shot {
    el: f32,
    zoom: f32,
    sun_az: f32,
    sun_el: f32,
    eye: Option<Vec3>,
    look: Option<Vec3>,
    detail: bool,
}

const FOV: f32 = 0.61;

fn uniforms(f: &Formation, shot: &Shot, az_deg: f32, w: u32, h: u32) -> Uniforms {
    let (lo, hi) = f.bounds();
    let top = f.top();
    let center = Vec3::new((lo.x + hi.x) * 0.5, top * 0.42, (lo.z + hi.z) * 0.5);
    let radius = ((hi - lo) * 0.5).length();
    let half_fov = (FOV * 0.5).tan();
    let tall = top * 0.6 / half_fov;
    let wide = (hi.x - lo.x).max(hi.z - lo.z) * 0.46 / (half_fov * w as f32 / h as f32);
    // The near side of a broad rock stands well in front of the point the camera looks at.
    let dist = (tall.max(wide) + (hi.x - lo.x).max(hi.z - lo.z) * 0.3) * shot.zoom;
    let az = az_deg.to_radians();
    let el = shot.el.to_radians();
    let look = shot.look.unwrap_or(center);
    let eye = shot.eye.unwrap_or(center + Vec3::new(az.cos() * el.cos(), el.sin(), az.sin() * el.cos()) * dist);
    let view = Mat4::look_at_rh(eye, look, Vec3::Y);
    let proj = Mat4::perspective_rh(FOV, w as f32 / h as f32, 0.1, 6000.0);
    let (sa, se) = (az + shot.sun_az.to_radians(), shot.sun_el.to_radians());
    let sun = Vec3::new(sa.cos() * se.cos(), se.sin(), sa.sin() * se.cos());
    let lview = Mat4::look_at_rh(center + sun * 40.0, center, Vec3::Y);
    let lproj = Mat4::orthographic_rh(-radius * 1.3, radius * 1.3, -radius * 1.3, radius * 1.3, 1.0, 90.0);
    let bed = f.bed_normal();
    Uniforms {
        view_proj: (proj * view).to_cols_array_2d(),
        light_vp: (lproj * lview).to_cols_array_2d(),
        sun: [sun.x, sun.y, sun.z, 0.0],
        cam: [eye.x, eye.y, eye.z, 0.0],
        bed: [bed.x, bed.y, bed.z, 0.0],
        opt: [FOV / h as f32, if shot.detail { 1.0 } else { 0.0 }, 0.0, 0.0],
    }
}

fn arg<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> T {
    let Some(i) = args.iter().position(|a| a == name) else { return default };
    let value = args.get(i + 1).unwrap_or_else(|| panic!("{name} needs a value"));
    value.parse().unwrap_or_else(|_| panic!("{name} cannot be {value}"))
}

fn point(args: &[String], name: &str) -> Option<Vec3> {
    let s: String = arg(args, name, String::new());
    if s.is_empty() {
        return None;
    }
    let v: Vec<f32> = s.split(',').map(|x| x.parse().unwrap_or_else(|_| panic!("{name} wants x,y,z, not {s}"))).collect();
    assert!(v.len() == 3, "{name} wants x,y,z, not {s}");
    Some(Vec3::new(v[0], v[1], v[2]))
}

fn layers(args: &[String]) -> Layers {
    let names: String = arg(args, "--layers", "all".to_string());
    match names.as_str() {
        "all" => Layers::ALL,
        "none" => Layers::NONE,
        _ => names.split(',').map(str::trim).fold(Layers::NONE, |set, name| {
            set.with(Layer::named(name).unwrap_or_else(|| panic!("unknown layer {name}; all, none, or some of {:?}", Layer::ALL.map(Layer::name))))
        }),
    }
}

fn build(args: &[String]) -> (Formation, Mesh) {
    let seed: u64 = arg(args, "--seed", 1);
    let voxel: f32 = arg(args, "--voxel", 0.06);
    let stage = Stage::numbered(arg(args, "--stage", 4)).expect("--stage is 1 to 4");
    let kind: String = arg(args, "--kind", String::new());
    let t = Instant::now();
    let f = match Kind::named(&kind) {
        Some(k) => Formation::of_kind(k, seed),
        None if kind.is_empty() => Formation::new(seed),
        None => panic!("unknown kind {kind}; one of {:?}", Kind::ALL.map(Kind::name)),
    };
    let f = f.with_layers(layers(args));
    let setup = t.elapsed().as_secs_f64() * 1e3;
    let (mesh, tm) = generate(&f, voxel, stage);
    let total = t.elapsed().as_secs_f64() * 1e3;
    println!(
        "seed {seed} kind {} stage {:?} voxel {voxel} m: {} tris {} verts, {} field samples, {} floating pieces dropped; setup {setup:.1} ms field {:.1} ms mesh {:.1} ms shade {:.1} ms total {total:.1} ms (threads {})",
        f.kind.name(),
        stage,
        mesh.triangles(),
        mesh.vertices.len(),
        tm.samples,
        tm.floating_dropped,
        tm.field_ms,
        tm.mesh_ms,
        tm.shade_ms,
        rayon::current_num_threads()
    );
    (f, mesh)
}

fn survey(args: &[String]) -> (f32, Vec<Kind>, Vec<u64>, Stage) {
    let voxel: f32 = arg(args, "--voxel", 0.06);
    let kind: String = arg(args, "--kind", String::new());
    let kinds = match Kind::named(&kind) {
        Some(k) => vec![k],
        None if kind.is_empty() => Kind::FRACTURED.to_vec(),
        None => panic!("unknown kind {kind}; one of {:?}", Kind::ALL.map(Kind::name)),
    };
    let seeds: Vec<u64> = if args.iter().any(|a| a == "--seed") { vec![arg(args, "--seed", 0)] } else { (0..5).collect() };
    let stage = Stage::numbered(arg(args, "--stage", 4)).expect("--stage is 1 to 4");
    (voxel, kinds, seeds, stage)
}

fn usage() -> String {
    format!(
        "usage: outcrop <gen|render|turntable|bench|thin|squeeze> [--seed N] [--kind {}]
  [--voxel metres] [--stage 1-4] [--obj path] [--reps n]
  [--w px --h px --ss n] [--az deg --el deg --zoom x] [--eye x,y,z --look x,y,z] [--sun-az deg --sun-el deg]
  [--detail 0|1] [--layers all|none|dust,lichen,moss,streaks,veins] [--out png] [--dir d --frames n]",
        Kind::ALL.map(Kind::name).join("|")
    )
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("help");
    let ss = arg(&args, "--ss", 1u32).clamp(1, 4);
    let w: u32 = arg(&args, "--w", 1600) * ss;
    let h: u32 = arg(&args, "--h", 1000) * ss;
    let az: f32 = arg(&args, "--az", 35.0);
    let shot = Shot {
        el: arg(&args, "--el", 11.0f32).clamp(-89.0, 89.0),
        zoom: arg(&args, "--zoom", 1.0),
        sun_az: arg(&args, "--sun-az", 69.0),
        sun_el: arg(&args, "--sun-el", 25.0f32).clamp(1.0, 89.0),
        eye: point(&args, "--eye"),
        look: point(&args, "--look"),
        detail: arg(&args, "--detail", 1) != 0,
    };
    let scene = |r: &Renderer, mesh: &Mesh| {
        let (gv, gi) = ground();
        [r.upload(&mesh.vertices, &mesh.indices), r.upload(&gv, &gi)]
    };
    match cmd {
        "gen" => {
            for _ in 0..arg(&args, "--reps", 1usize) {
                let (_, mesh) = build(&args);
                let obj: String = arg(&args, "--obj", String::new());
                if !obj.is_empty() {
                    write_obj(&mesh, std::path::Path::new(&obj)).unwrap();
                }
            }
        }
        "thin" => {
            let (voxel, kinds, seeds, stage) = survey(&args);
            for kind in kinds {
                let mut total = [0; 3];
                for &seed in &seeds {
                    let (mesh, t) = generate(&Formation::of_kind(kind, seed), voxel, stage);
                    let (thin, narrow) = (thin_patches(&mesh, voxel), narrow_patches(&mesh, voxel));
                    println!(
                        "{} seed {seed}: {} patches thinner than a cell ({:.3} m²), {} narrower than two cells ({:.3} m²), {} nodes broken",
                        kind.name(),
                        thin.len(),
                        thin.iter().sum::<f32>().max(0.0),
                        narrow.len(),
                        narrow.iter().sum::<f32>().max(0.0),
                        t.broken
                    );
                    for (sum, n) in total.iter_mut().zip([thin.len(), narrow.len(), t.broken]) {
                        *sum += n;
                    }
                }
                println!("{}: {} thin, {} narrow, {} broken over seeds {seeds:?}", kind.name(), total[0], total[1], total[2]);
            }
        }
        "squeeze" => {
            let (voxel, kinds, seeds, stage) = survey(&args);
            for kind in kinds {
                let mut total = [0; 3];
                for &seed in &seeds {
                    let s = squeeze(&Formation::of_kind(kind, seed), voxel, stage);
                    println!(
                        "{} seed {seed}: {} of {} nodes the wedge break removes lie next to air too narrow to hold ({} such air nodes)",
                        kind.name(),
                        s.beside,
                        s.removed,
                        s.narrow
                    );
                    for (sum, n) in total.iter_mut().zip([s.beside, s.removed, s.narrow]) {
                        *sum += n;
                    }
                }
                println!("{}: {} of {} beside narrow air ({} narrow) over seeds {seeds:?}", kind.name(), total[0], total[1], total[2]);
            }
        }
        "render" => {
            let (f, mesh) = build(&args);
            let out: String = arg(&args, "--out", format!("{}-{}.png", f.kind.name(), f.seed));
            let r = Renderer::new(w, h);
            let [rock, g] = scene(&r, &mesh);
            let u = uniforms(&f, &shot, az, w, h);
            r.frame(&[&rock, &g], &u);
            r.save_png(&out, ss);
            let eye = Vec3::new(u.cam[0], u.cam[1], u.cam[2]);
            println!("adapter {} wrote {out}; camera at least {:.1} m from the rock", r.adapter_name, f.eval(eye, Stage::Weathering));
        }
        "turntable" => {
            let dir: String = arg(&args, "--dir", "turntable".to_string());
            let frames: u32 = arg(&args, "--frames", 120);
            std::fs::create_dir_all(&dir).unwrap();
            let (f, mesh) = build(&args);
            let r = Renderer::new(w, h);
            let [rock, g] = scene(&r, &mesh);
            for i in 0..frames {
                r.frame(&[&rock, &g], &uniforms(&f, &shot, az + 360.0 * i as f32 / frames as f32, w, h));
                r.save_png(&format!("{dir}/{i:04}.png"), ss);
            }
        }
        "bench" => {
            let frames: u32 = arg(&args, "--frames", 600);
            let (f, mesh) = build(&args);
            let r = Renderer::new(w, h);
            let [rock, g] = scene(&r, &mesh);
            let mut gpu = Vec::new();
            for i in 0..frames {
                let ms = r.frame(&[&rock, &g], &uniforms(&f, &shot, az + i as f32 * 0.6, w, h));
                if i >= 30 {
                    gpu.extend(ms);
                }
            }
            if gpu.is_empty() {
                println!("adapter {} gave no timings: it has no timestamp queries, or --frames is under the 30 of warm-up", r.adapter_name);
                return;
            }
            gpu.sort_by(|a, b| a.partial_cmp(b).unwrap());
            println!(
                "adapter {} {w}x{h} {SAMPLES}xMSAA + {SHADOW}^2 shadow map, {} tris drawn twice: GPU mean {:.3} ms p50 {:.3} p99 {:.3} ({} frames)",
                r.adapter_name,
                mesh.triangles(),
                gpu.iter().sum::<f64>() / gpu.len() as f64,
                gpu[gpu.len() / 2],
                gpu[gpu.len() * 99 / 100],
                gpu.len()
            );
        }
        _ => eprintln!("{}", usage()),
    }
}
