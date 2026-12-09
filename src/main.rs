use glam::{Mat4, Vec3};
use outcrop::{generate, write_obj, Formation, Mesh, Stage, Vertex};
use std::time::Instant;
use wgpu::util::DeviceExt;

const SHADER: &str = r#"
struct U { view_proj: mat4x4<f32>, light_vp: mat4x4<f32>, sun: vec4<f32>, cam: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var shadow_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_samp: sampler_comparison;

struct VIn { @location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>, @location(2) col: vec4<f32> };
struct VOut { @builtin(position) clip: vec4<f32>, @location(0) wpos: vec3<f32>, @location(1) nrm: vec3<f32>, @location(2) col: vec4<f32> };

@vertex fn vs(v: VIn) -> VOut {
    var o: VOut;
    o.clip = u.view_proj * vec4<f32>(v.pos, 1.0);
    o.wpos = v.pos; o.nrm = v.nrm; o.col = v.col;
    return o;
}
@vertex fn vs_shadow(v: VIn) -> @builtin(position) vec4<f32> {
    return u.light_vp * vec4<f32>(v.pos, 1.0);
}

fn hash3(p: vec3<f32>) -> f32 {
    let q = fract(p * 0.1031);
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}
fn vnoise(p: vec3<f32>) -> f32 {
    let i = floor(p); let f = fract(p); let w = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash3(i), hash3(i + vec3(1.,0.,0.)), w.x), mix(hash3(i + vec3(0.,1.,0.)), hash3(i + vec3(1.,1.,0.)), w.x), w.y);
    let b = mix(mix(hash3(i + vec3(0.,0.,1.)), hash3(i + vec3(1.,0.,1.)), w.x), mix(hash3(i + vec3(0.,1.,1.)), hash3(i + vec3(1.,1.,1.)), w.x), w.y);
    return mix(a, b, w.z);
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
    for (var i = -1; i <= 1; i++) {
        for (var j = -1; j <= 1; j++) {
            s += textureSampleCompareLevel(shadow_tex, shadow_samp, uv + vec2<f32>(f32(i), f32(j)) * texel * 1.5, ndc.z - 0.0015);
        }
    }
    return s / 9.0;
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3(0.0), vec3(1.0));
}

@fragment fn fs(i: VOut) -> @location(0) vec4<f32> {
    let n = normalize(i.nrm);
    let grain = 0.88 + 0.16 * vnoise(i.wpos * 9.0) + 0.08 * vnoise(i.wpos * 31.0) - 0.04;
    let albedo = pow(i.col.rgb, vec3<f32>(2.2)) * grain;
    let l = normalize(u.sun.xyz);
    let sun = max(dot(n, l), 0.0) * shadow(i.wpos, n) * vec3<f32>(1.0, 0.82, 0.62) * 3.0;
    let sky = mix(vec3<f32>(0.32, 0.27, 0.22), vec3<f32>(0.42, 0.52, 0.70), n.y * 0.5 + 0.5) * 0.55 * i.col.a;
    var c = albedo * (sun + sky);
    let dist = length(i.wpos - u.cam.xyz);
    c = mix(c, vec3<f32>(0.55, 0.62, 0.72), 1.0 - exp(-dist * 0.004));
    return vec4<f32>(aces(c), 1.0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    light_vp: [[f32; 4]; 4],
    sun: [f32; 4],
    cam: [f32; 4],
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
const SHADOW: u32 = 2048;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

impl Renderer {
    fn new(w: u32, h: u32) -> Self {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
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
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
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
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let shadow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&shadow_bgl],
            push_constant_ranges: &[],
        });
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4];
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
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(depth_state(Default::default())),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            multiview: None,
            cache: None,
        });
        let shadow_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&shadow_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: &[vbl],
            },
            fragment: None,
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 2.0,
                clamp: 0.0,
            })),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let tex = |w, h, format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let shadow = tex(
            SHADOW,
            SHADOW,
            wgpu::TextureFormat::Depth32Float,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let shadow_view = shadow.create_view(&Default::default());
        let msaa_view = tex(
            w,
            h,
            FORMAT,
            SAMPLES,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        )
        .create_view(&Default::default());
        let depth_view = tex(
            w,
            h,
            wgpu::TextureFormat::Depth32Float,
            SAMPLES,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        )
        .create_view(&Default::default());
        let resolve = tex(
            w,
            h,
            FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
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
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&samp),
                },
            ],
        });
        let shadow_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &shadow_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: ubuf.as_entire_binding(),
            }],
        });
        let timestamps = features.contains(wgpu::Features::TIMESTAMP_QUERY).then(|| {
            let qs = device.create_query_set(&wgpu::QuerySetDescriptor {
                label: None,
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            });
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
        let vb = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(v),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let ib = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(i),
                usage: wgpu::BufferUsages::INDEX,
            });
        GpuMesh {
            vb,
            ib,
            count: i.len() as u32,
        }
    }

    /// Draws one frame (shadow pass + lit pass); returns GPU time in ms when timestamps are available.
    fn frame(&self, meshes: &[&GpuMesh], u: &Uniforms) -> Option<f64> {
        self.queue
            .write_buffer(&self.ubuf, 0, bytemuck::bytes_of(u));
        let mut enc = self.device.create_command_encoder(&Default::default());
        let ts = |i: Option<u32>, j: Option<u32>| {
            self.timestamps
                .as_ref()
                .map(|(qs, _, _)| wgpu::RenderPassTimestampWrites {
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
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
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
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.647,
                            g: 0.683,
                            b: 0.725,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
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

    fn save_png(&self, path: &str) {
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
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: self.w,
                height: self.h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([enc.finish()]);
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::Wait).unwrap();
        let data = slice.get_mapped_range();
        let mut px = Vec::with_capacity((self.w * self.h * 4) as usize);
        for y in 0..self.h {
            let s = (y * row) as usize;
            px.extend_from_slice(&data[s..s + (self.w * 4) as usize]);
        }
        let file = std::fs::File::create(path).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), self.w, self.h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
}

fn ground() -> (Vec<Vertex>, Vec<u32>) {
    let s = 3000.0;
    let c = [0.55, 0.47, 0.37, 1.0];
    let v = [[-s, 0.0, -s], [s, 0.0, -s], [s, 0.0, s], [-s, 0.0, s]]
        .map(|p| Vertex {
            pos: p,
            normal: [0.0, 1.0, 0.0],
            color: c,
        })
        .to_vec();
    (v, vec![0, 2, 1, 0, 3, 2])
}

fn uniforms(f: &Formation, az_deg: f32, w: u32, h: u32) -> Uniforms {
    let lo = f.bounds_min;
    let hi = f.bounds_max;
    let center = Vec3::new((lo.x + hi.x) * 0.5, hi.y * 0.42, (lo.z + hi.z) * 0.5);
    let radius = ((hi - lo) * Vec3::new(0.5, 0.5, 0.5)).length();
    let fov = 35f32.to_radians();
    let dist = radius / (fov * 0.5).sin() * 0.42;
    let az = az_deg.to_radians();
    let el = 11f32.to_radians();
    let eye = center + Vec3::new(az.cos() * el.cos(), el.sin(), az.sin() * el.cos()) * dist;
    let view = Mat4::look_at_rh(eye, center, Vec3::Y);
    let proj = Mat4::perspective_rh(fov, w as f32 / h as f32, 0.3, 6000.0);
    let sun = Vec3::new((az + 1.2).cos() * 0.85, 0.42, (az + 1.2).sin() * 0.85).normalize();
    let lview = Mat4::look_at_rh(center + sun * 40.0, center, Vec3::Y);
    let lproj = Mat4::orthographic_rh(
        -radius * 1.3,
        radius * 1.3,
        -radius * 1.3,
        radius * 1.3,
        1.0,
        90.0,
    );
    Uniforms {
        view_proj: (proj * view).to_cols_array_2d(),
        light_vp: (lproj * lview).to_cols_array_2d(),
        sun: [sun.x, sun.y, sun.z, 0.0],
        cam: [eye.x, eye.y, eye.z, 0.0],
    }
}

fn arg<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> T {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

fn stage_of(n: u32) -> Stage {
    match n {
        1 => Stage::Mass,
        2 => Stage::Strata,
        3 => Stage::Joints,
        _ => Stage::Weathering,
    }
}

fn build(seed: u64, voxel: f32, stage: Stage) -> (Formation, Mesh) {
    let t = Instant::now();
    let f = Formation::new(seed);
    let setup = t.elapsed().as_secs_f64() * 1e3;
    let (mesh, tm) = generate(&f, voxel, stage);
    let total = t.elapsed().as_secs_f64() * 1e3;
    if std::env::var("ROCK_CHECK").is_ok() {
        let mut flipped = 0;
        for tri in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(mesh.vertices[tri[k] as usize].pos));
            let n = Vec3::from(mesh.vertices[tri[0] as usize].normal);
            if (b - a).cross(c - a).dot(n) < 0.0 {
                flipped += 1;
            }
        }
        let mut edges = std::collections::HashMap::new();
        for tri in mesh.indices.chunks(3) {
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_insert(0u32) += 1;
            }
        }
        let open = edges.values().filter(|&&c| c == 1).count();
        println!("open (hole) edges: {open}");
        let bad = mesh
            .vertices
            .iter()
            .filter(|v| !v.color.iter().chain(v.normal.iter()).all(|x| x.is_finite()))
            .count();
        println!(
            "winding opposes SDF normal: {flipped} of {} tris; non-finite vertices {bad}",
            mesh.triangles()
        );
    }
    println!(
        "seed {seed} kind {:?} stage {:?} voxel {voxel} m: {} tris {} verts, {} field samples, {} specks dropped; setup {setup:.1} ms field {:.1} ms mesh {:.1} ms shade {:.1} ms total {total:.1} ms (threads {})",
        f.kind,
        stage,
        mesh.triangles(),
        mesh.vertices.len(),
        tm.samples,
        tm.specks_dropped,
        tm.field_ms,
        tm.mesh_ms,
        tm.shade_ms,
        rayon::current_num_threads()
    );
    (f, mesh)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("help");
    let seed: u64 = arg(&args, "--seed", 1);
    let voxel: f32 = arg(&args, "--voxel", 0.06);
    let stage = stage_of(arg(&args, "--stage", 4));
    let w: u32 = arg(&args, "--w", 1600);
    let h: u32 = arg(&args, "--h", 1000);
    let az: f32 = arg(&args, "--az", 35.0);
    match cmd {
        "gen" => {
            let reps: usize = arg(&args, "--reps", 1);
            for _ in 0..reps {
                let (_, mesh) = build(seed, voxel, stage);
                if let Some(i) = args.iter().position(|a| a == "--obj") {
                    write_obj(&mesh, std::path::Path::new(&args[i + 1])).unwrap();
                }
            }
        }
        "render" => {
            let out: String = arg(&args, "--out", format!("seed{seed}.png"));
            let (f, mesh) = build(seed, voxel, stage);
            let r = Renderer::new(w, h);
            let rock = r.upload(&mesh.vertices, &mesh.indices);
            let (gv, gi) = ground();
            let g = r.upload(&gv, &gi);
            r.frame(&[&rock, &g], &uniforms(&f, az, w, h));
            r.save_png(&out);
            println!("adapter {} wrote {out}", r.adapter_name);
        }
        "turntable" => {
            let dir: String = arg(&args, "--dir", "turntable".to_string());
            let frames: u32 = arg(&args, "--frames", 120);
            std::fs::create_dir_all(&dir).unwrap();
            let (f, mesh) = build(seed, voxel, stage);
            let r = Renderer::new(w, h);
            let rock = r.upload(&mesh.vertices, &mesh.indices);
            let (gv, gi) = ground();
            let g = r.upload(&gv, &gi);
            for i in 0..frames {
                r.frame(&[&rock, &g], &uniforms(&f, az + 360.0 * i as f32 / frames as f32, w, h));
                r.save_png(&format!("{dir}/{i:04}.png"));
            }
        }
        "bench" => {
            let frames: u32 = arg(&args, "--frames", 600);
            let (f, mesh) = build(seed, voxel, stage);
            let r = Renderer::new(w, h);
            let rock = r.upload(&mesh.vertices, &mesh.indices);
            let (gv, gi) = ground();
            let g = r.upload(&gv, &gi);
            let mut gpu = Vec::new();
            let mut wall = Vec::new();
            for i in 0..frames {
                let t = Instant::now();
                let ms = r.frame(&[&rock, &g], &uniforms(&f, az + i as f32 * 0.6, w, h));
                if r.timestamps.is_none() {
                    r.device.poll(wgpu::PollType::Wait).unwrap();
                }
                if i >= 30 {
                    wall.push(t.elapsed().as_secs_f64() * 1e3);
                    if let Some(ms) = ms {
                        gpu.push(ms);
                    }
                }
            }
            let stats = |v: &mut Vec<f64>| {
                v.sort_by(|a, b| a.partial_cmp(b).unwrap());
                (v.iter().sum::<f64>() / v.len().max(1) as f64, v.get(v.len() / 2).copied().unwrap_or(0.0), v.get(v.len() * 99 / 100).copied().unwrap_or(0.0))
            };
            let (gm, g50, g99) = stats(&mut gpu);
            let (wm, w50, w99) = stats(&mut wall);
            println!(
                "adapter {} {w}x{h} {SAMPLES}xMSAA + {SHADOW}^2 shadow map, {} tris drawn twice: GPU mean {gm:.3} ms p50 {g50:.3} p99 {g99:.3} ({} samples); submit-to-idle wall mean {wm:.3} ms p50 {w50:.3} p99 {w99:.3}",
                r.adapter_name,
                mesh.triangles(),
                gpu.len()
            );
        }
        _ => eprintln!("usage: outcrop <gen|render|turntable|bench> [--seed N] [--voxel m] [--stage 1-4] [--w px --h px] [--az deg] [--out png] [--dir d --frames n] [--obj path] [--reps n]"),
    }
}
