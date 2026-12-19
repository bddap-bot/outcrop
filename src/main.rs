use glam::{Mat4, Vec2, Vec3};
use outcrop::{
    generate, grid_plane, levels, samples_both_ways, setting, unburied, write_glb, write_obj, Formation, Gpu, Kind, Layer, Layers, Level, Maps, Mesh,
    Sampled, Sampler, Stage, Vertex, EXTENT, FRONT, GROUND_COLOR,
};
use rayon::prelude::*;
use std::io::Write;
use std::time::Instant;
use wgpu::util::DeviceExt;

mod scene;

const SHADER: &str = include_str!("shader.wgsl");

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    sky_ray: [[f32; 4]; 4],
    light_vp: [[[f32; 4]; 4]; CASCADES],
    cascade: [Cascade; CASCADES],
    sun: [f32; 4],
    /// The sunlight's colour, and how low the sun stands, 0 to 1.
    light: [f32; 4],
    ground: [f32; 4],
    cam: [f32; 4],
    bed: [f32; 4],
    opt: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Cascade {
    texel_metres: f32,
    depth_metres: f32,
    pad: [f32; 2],
}

struct GpuMesh {
    vb: wgpu::Buffer,
    /// Each vertex's place on the normal map and its tangent, zero where there is no map.
    mapped: wgpu::Buffer,
    map: wgpu::BindGroup,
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
    sky_pipe: wgpu::RenderPipeline,
    shadow_pipe: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    bind: wgpu::BindGroup,
    shadow_bind: wgpu::BindGroup,
    map_bgl: wgpu::BindGroupLayout,
    map_samp: wgpu::Sampler,
    shadow_layers: [wgpu::TextureView; CASCADES],
    msaa_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    resolve: wgpu::Texture,
    resolve_view: wgpu::TextureView,
}

const SAMPLES: u32 = 4;
const SHADOW: u32 = 4096;
/// One shadow map over the formation, one over the land around it.
const CASCADES: usize = 2;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

fn device() -> (wgpu::Device, wgpu::Queue, String) {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..Default::default() });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("no Vulkan adapter");
    let adapter_name = adapter.get_info().name;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: None,
        required_features: wgpu::Features::empty(),
        required_limits: adapter.limits(),
        memory_hints: wgpu::MemoryHints::Performance,
        trace: wgpu::Trace::Off,
    }))
    .expect("device");
    (device, queue, adapter_name)
}

impl Renderer {
    fn new(w: u32, h: u32) -> Self {
        let (device, queue, adapter_name) = device();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(format!("const CASCADES = {CASCADES};\n{}{SHADER}", outcrop::DETAIL_WGSL).into()),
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
                        view_dimension: wgpu::TextureViewDimension::D2Array,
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
        let map_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&bgl, &map_bgl],
            push_constant_ranges: &[],
        });
        // The shadow pass writes the map the main group samples, so it binds the uniforms alone.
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
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 7 => Float32x2];
        let vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attrs,
        };
        let mapped_attrs = wgpu::vertex_attr_array![5 => Float32x2, 6 => Float32x4];
        let mapped_vbl = wgpu::VertexBufferLayout { array_stride: 24, step_mode: wgpu::VertexStepMode::Vertex, attributes: &mapped_attrs };
        let position = wgpu::vertex_attr_array![0 => Float32x3];
        let shadow_vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &position,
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
                buffers: &[vbl, mapped_vbl],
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
        let sky_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_sky"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_sky"),
                compilation_options: Default::default(),
                targets: &[Some(FORMAT.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: SAMPLES, ..Default::default() },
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
                buffers: &[shadow_vbl],
            },
            fragment: None,
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_state(wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 })),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let tex = |w, h, layers, format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: layers },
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
            CASCADES as u32,
            wgpu::TextureFormat::Depth32Float,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let shadow_view =
            shadow.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let shadow_layers = std::array::from_fn(|i| {
            shadow.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: i as u32,
                array_layer_count: Some(1),
                ..Default::default()
            })
        });
        let msaa_view = tex(w, h, 1, FORMAT, SAMPLES, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
        let depth_view =
            tex(w, h, 1, wgpu::TextureFormat::Depth32Float, SAMPLES, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
        let resolve = tex(w, h, 1, FORMAT, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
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
        let map_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        Renderer {
            device,
            queue,
            adapter_name,
            w,
            h,
            pipe,
            sky_pipe,
            shadow_pipe,
            ubuf,
            bind,
            shadow_bind,
            map_bgl,
            map_samp,
            shadow_layers,
            msaa_view,
            depth_view,
            resolve,
            resolve_view,
        }
    }

    fn upload(&self, v: &[Vertex], i: &[u32], maps: Option<&Maps>) -> GpuMesh {
        let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(v),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let flat = flat_maps(Vec::new());
        let (per_vertex, maps): (Vec<[f32; 6]>, &Maps) = match maps {
            Some(m) => (m.uv.iter().zip(&m.tangent).map(|(u, t)| [u[0], u[1], t[0], t[1], t[2], t[3]]).collect(), m),
            None => (vec![[0.0; 6]; v.len()], &flat),
        };
        let mapped = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&per_vertex),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let normal: Vec<[f32; 4]> = maps.normal.iter().map(|t| [t[0], t[1], t[2], 255].map(|c| c as f32 / 255.0)).collect();
        let colour: Vec<[f32; 4]> = maps.colour.iter().map(|t| t.map(|c| c as f32 / 255.0)).collect();
        let texture = |texels: &[[f32; 4]], unit: bool| {
            let levels = mips(maps.size, texels, unit);
            self.device
                .create_texture_with_data(
                    &self.queue,
                    &wgpu::TextureDescriptor {
                        label: None,
                        size: wgpu::Extent3d { width: maps.size, height: maps.size, depth_or_array_layers: 1 },
                        mip_level_count: levels.len() as u32,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    },
                    wgpu::util::TextureDataOrder::MipMajor,
                    &levels.concat(),
                )
                .create_view(&Default::default())
        };
        let (normal, colour) = (texture(&normal, true), texture(&colour, false));
        let map = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.map_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&normal) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.map_samp) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&colour) },
            ],
        });
        let ib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(i),
            usage: wgpu::BufferUsages::INDEX,
        });
        GpuMesh { vb, mapped, map, ib, count: i.len() as u32 }
    }

    fn frame(&self, meshes: &[&GpuMesh], u: &Uniforms) {
        self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(u));
        let mut enc = self.device.create_command_encoder(&Default::default());
        for c in 0..CASCADES {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_layers[c],
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rp.set_pipeline(&self.shadow_pipe);
            rp.set_bind_group(0, &self.shadow_bind, &[]);
            let cascade = c as u32..c as u32 + 1;
            for m in meshes {
                rp.set_vertex_buffer(0, m.vb.slice(..));
                rp.set_index_buffer(m.ib.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..m.count, 0, cascade.clone());
            }
        }
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.msaa_view,
                    resolve_target: Some(&self.resolve_view),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Discard },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rp.set_pipeline(&self.pipe);
            rp.set_bind_group(0, &self.bind, &[]);
            for m in meshes {
                rp.set_bind_group(1, &m.map, &[]);
                rp.set_vertex_buffer(0, m.vb.slice(..));
                rp.set_vertex_buffer(1, m.mapped.slice(..));
                rp.set_index_buffer(m.ib.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..m.count, 0, 0..1);
            }
            rp.set_pipeline(&self.sky_pipe);
            rp.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
    }

    /// The frame as RGB rows, each pixel the mean of its `ss`×`ss` samples in linear light.
    fn pixels(&self, ss: u32) -> Vec<u8> {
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
        let mut px = vec![0u8; (ow * oh * 3) as usize];
        px.par_chunks_mut((ow * 3) as usize).enumerate().for_each(|(y, out)| {
            for x in 0..ow as usize {
                let mut sum = [0.0f32; 3];
                for sy in 0..ss as usize {
                    for sx in 0..ss as usize {
                        let at = (y * ss as usize + sy) * row as usize + (x * ss as usize + sx) * 4;
                        for (c, s) in sum.iter_mut().enumerate() {
                            *s += linear[data[at + c] as usize];
                        }
                    }
                }
                for (c, s) in sum.iter().enumerate() {
                    out[x * 3 + c] = ((s / (ss * ss) as f32).powf(1.0 / 2.2) * 255.0).round() as u8;
                }
            }
        });
        px
    }

    fn save_png(&self, path: &str, ss: u32) {
        let (ow, oh) = (self.w / ss, self.h / ss);
        let px = self.pixels(ss);
        let file = std::fs::File::create(path).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), ow, oh);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
}

/// A map and its mipmaps as RGBA, each level the mean of four texels of the one before; with `unit` the texels are
/// normals, stored as half of one plus a half, and each mean is normalised.
fn mips(size: u32, texels: &[[f32; 4]], unit: bool) -> Vec<Vec<u8>> {
    let mut size = size as usize;
    let mut level: Vec<glam::Vec4> = texels.iter().map(|&t| glam::Vec4::from(t)).collect();
    let mut out = Vec::new();
    loop {
        out.push(level.iter().flat_map(|t| t.to_array().map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)).collect());
        if size == 1 {
            return out;
        }
        let half = size / 2;
        level = (0..half * half)
            .map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                let mean = (level[y * size + x] + level[y * size + x + 1] + level[(y + 1) * size + x] + level[(y + 1) * size + x + 1]) * 0.25;
                if unit {
                    ((mean.truncate() * 2.0 - 1.0).normalize_or(Vec3::Z) * 0.5 + 0.5).extend(1.0)
                } else {
                    mean
                }
            })
            .collect();
        size = half;
    }
}

#[derive(Clone, Copy)]
struct Shot {
    zoom: f32,
    /// Metres off the formation's axis, in place of the standing distance.
    from: Option<f32>,
    sun_az: f32,
    sun_el: f32,
    eye: Option<Vec3>,
    look: Option<Vec3>,
    detail: bool,
    /// The vertical field of view, in radians.
    fov: f32,
    /// Haze per metre at the ground.
    haze: f32,
    /// The share of the sky under cloud, 0 to 1.
    cloud: f32,
    pass: Pass,
}

/// What the rock is drawn as: lit, its mesh's normals as colour, or lit with its triangles' edges drawn. The shader
/// reads the value from `Uniforms::cam`'s fourth.
#[derive(Clone, Copy, PartialEq)]
#[repr(u8)]
enum Pass {
    Shaded = 0,
    Normals = 1,
    Wire = 2,
}

impl std::str::FromStr for Pass {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "shaded" => Ok(Pass::Shaded),
            "normals" => Ok(Pass::Normals),
            "wire" => Ok(Pass::Wire),
            _ => Err(format!("--pass is shaded, normals or wire, not {s}")),
        }
    }
}

/// Each triangle with vertices of its own, and maps that carry nothing but its corners' barycentric coordinates as
/// tangents, for the wire pass to find its edges by; a tangent's `w` of 0 leaves the vertex colour and normal in use.
fn unwelded(m: &Mesh) -> (Vec<Vertex>, Maps) {
    let corners = m.indices.chunks(3).flat_map(|t| t.iter().enumerate().map(|(k, &i)| (k, m.vertices[i as usize])));
    let (vertices, tangent) = corners.map(|(k, v)| (v, [0, 1, 2, 3].map(|c| if c == k { 1.0 } else { 0.0 }))).unzip();
    (vertices, flat_maps(tangent))
}

/// Maps of one texel that leave the vertex colour and normal in use, with `tangent` per vertex.
fn flat_maps(tangent: Vec<[f32; 4]>) -> Maps {
    Maps { uv: vec![[0.0; 2]; tangent.len()], tangent, size: 1, normal: vec![[128, 128, 255]], colour: vec![[0; 4]] }
}

/// How far out from the formation the land's shadows are drawn; past it the haze has most of the light.
const LAND_SHADOW: f32 = 1500.0;
const EYE_HEIGHT: f32 = 1.7;
/// What one air mass (the air straight overhead) takes from the sun's red, green and blue.
const EXTINCTION: Vec3 = Vec3::new(0.02, 0.07, 0.19);

fn center(f: &Formation) -> Vec3 {
    let (lo, hi) = f.bounds();
    Vec3::new((lo.x + hi.x) * 0.5, f.top() * 0.45, (lo.z + hi.z) * 0.5)
}

fn eye_at(f: &Formation, az: f32, out: f32, height: f32) -> Vec3 {
    let c = center(f);
    Vec3::new(c.x + az.cos() * out, height, c.z + az.sin() * out)
}

fn view_proj(eye: Vec3, look: Vec3, fov: f32, aspect: f32) -> Mat4 {
    Mat4::perspective_rh(fov, aspect, 0.1, 2.0 * EXTENT) * Mat4::look_at_rh(eye, look, Vec3::Y)
}

/// How far out from the formation's axis a person stands to see it from each of `azimuths` (radians): 1.2
/// formation heights past the near side of the rock a picture frames (`Formation::shown`), or further back where that
/// rock would leave the frame. One distance for them all, so a move keeps its radius.
fn standoff(f: &Formation, mesh: &Mesh, shot: &Shot, azimuths: impl Iterator<Item = f32>, aspect: f32) -> f32 {
    if let Some(from) = shot.from {
        return from;
    }
    let look = shot.look.unwrap_or_else(|| center(f));
    let points: Vec<Vec3> = mesh
        .vertices
        .iter()
        .step_by((mesh.vertices.len() / 4000).max(1))
        .map(|v| Vec3::from(v.pos))
        .filter(|p| p.y > f.apron_top() && f.shown(*p))
        .collect();
    azimuths
        .map(|az| {
            let dir = Vec3::new(az.cos(), 0.0, az.sin());
            let near = points.iter().map(|p| (*p - look).dot(dir)).fold(0.0, f32::max);
            let fits = |out: f32| {
                let vp = view_proj(eye_at(f, az, out, EYE_HEIGHT), look, shot.fov, aspect);
                points.iter().all(|p| {
                    let c = vp * p.extend(1.0);
                    c.w > 0.0 && c.x.abs() < 0.9 * c.w && c.y.abs() < 0.9 * c.w
                })
            };
            let start = near + 1.2 * f.top();
            let out = (0..4000).map(|i| start + i as f32 * 0.25).find(|&d| fits(d)).unwrap_or(start + 1000.0);
            near + (out - near) * shot.zoom
        })
        .fold(0.0, f32::max)
}

/// A person's view from `out` metres off the formation's axis: the eye 1.7 m above the ground, looking at 45% of its height.
fn uniforms(f: &Formation, shot: &Shot, out: f32, az_deg: f32, w: u32, h: u32) -> Uniforms {
    let (lo, hi) = f.bounds();
    let center = center(f);
    let radius = ((hi - lo) * 0.5).length();
    let az = az_deg.to_radians();
    let eye = shot.eye.unwrap_or_else(|| eye_at(f, az, out, EYE_HEIGHT));
    let view_proj = view_proj(eye, shot.look.unwrap_or(center), shot.fov, w as f32 / h as f32);
    let (sa, se) = (az + shot.sun_az.to_radians(), shot.sun_el.to_radians());
    let sun = Vec3::new(sa.cos() * se.cos(), se.sin(), sa.sin() * se.cos());
    // Each map reaches back toward the sun past every hill that could shade what it covers.
    let cascade = |at: Vec3, half: f32| {
        let back = LAND_SHADOW + half;
        let depth = back + half;
        let vp = Mat4::orthographic_rh(-half, half, -half, half, 0.0, depth) * Mat4::look_at_rh(at + sun * back, at, Vec3::Y);
        (vp, Cascade { texel_metres: 2.0 * half / SHADOW as f32, depth_metres: depth, pad: [0.0; 2] })
    };
    let (near, near_par) = cascade(center, radius * 1.3);
    let (land, land_par) = cascade(Vec3::new(center.x, 0.0, center.z), LAND_SHADOW);
    let bed = f.bed_normal();
    // A low sun reaches the land through more air, which takes more of its blue than its red.
    let air_mass = 1.0 / (sun.y + 0.03);
    let tint = Vec3::new(1.0, 0.94, 0.86) * (-EXTINCTION * air_mass).exp();
    let high = ((sun.y - 0.05) / 0.45).clamp(0.0, 1.0);
    let low = 1.0 - high * high * (3.0 - 2.0 * high);
    Uniforms {
        view_proj: view_proj.to_cols_array_2d(),
        sky_ray: view_proj.inverse().to_cols_array_2d(),
        light_vp: [near.to_cols_array_2d(), land.to_cols_array_2d()],
        cascade: [near_par, land_par],
        sun: [sun.x, sun.y, sun.z, 0.0],
        light: [tint.x, tint.y, tint.z, low],
        ground: [GROUND_COLOR[0], GROUND_COLOR[1], GROUND_COLOR[2], 0.0],
        cam: [eye.x, eye.y, eye.z, shot.pass as u8 as f32],
        bed: [bed.x, bed.y, bed.z, 0.0],
        opt: [shot.fov / h as f32, if shot.detail { 1.0 } else { 0.0 }, shot.haze, shot.cloud],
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

/// The formation the arguments name, the GPU it samples on unless `--cpu`, and its stage and cell.
fn formation(args: &[String]) -> (Option<Gpu>, Formation, Stage, f32) {
    let seed: u64 = arg(args, "--seed", 1);
    let voxel: f32 = arg(args, "--voxel", 0.06);
    let stage = Stage::numbered(arg(args, "--stage", 4)).expect("--stage is 1 to 4").up_to(arg(args, "--terms", u32::MAX));
    let kind: String = arg(args, "--kind", String::new());
    let on_cpu = args.iter().any(|a| a == "--cpu");
    let (kind, seed) = match Kind::named(&kind) {
        Some(k) => (k, seed),
        None if kind.is_empty() => Formation::seeded(seed),
        None => panic!("unknown kind {kind}; one of {:?}", Kind::ALL.map(Kind::name)),
    };
    // The GPU opens while the formation is set up, which waits for it only if its setup runs there.
    let (gpu, f) = std::thread::scope(|s| {
        let open = s.spawn(|| if on_cpu { None } else { opening(Gpu::new) });
        let mut gpu = std::cell::LazyCell::new(|| open.join().unwrap());
        let f = Formation::of_kind_on(kind, seed, &|| gpu.as_ref()).with_layers(layers(args));
        (std::mem::take(&mut *gpu), f)
    });
    (gpu, f, stage, voxel)
}

fn build(args: &[String], count: u32) -> (Formation, Vec<Level>, Sampled) {
    let map: u32 = arg(args, "--map", 2048);
    let t = Instant::now();
    let (gpu, f, stage, voxel) = formation(args);
    let setup = t.elapsed().as_secs_f64() * 1e3;
    let sampler = gpu.as_ref().map_or(Sampler::Cpu, Sampler::Gpu);
    let (levels, sampled, tm) = levels(&f, voxel, count, map, stage, sampler);
    let total = t.elapsed().as_secs_f64() * 1e3;
    let mesh = &levels[0].mesh;
    println!(
        "seed {} kind {} stage {:?} voxel {voxel} m: {} tris {} verts, {} field samples on {}, {} floating pieces dropped; setup {setup:.1} ms field {:.1} ms mesh {:.1} ms shade {:.1} ms levels {:.1} ms total {total:.1} ms (threads {})",
        f.seed,
        f.kind.name(),
        stage,
        mesh.triangles(),
        mesh.vertices.len(),
        tm.samples,
        gpu.as_ref().map_or("the CPU", |g| g.adapter_name.as_str()),
        tm.floating_dropped,
        tm.field_ms,
        tm.mesh_ms,
        tm.shade_ms,
        tm.levels_ms,
        rayon::current_num_threads()
    );
    (f, levels, sampled)
}

/// Opens one GPU device at a time: the Vulkan loader crashes when two threads create devices at once.
fn opening<T>(open: impl FnOnce() -> T) -> T {
    static OPENING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = OPENING.lock().unwrap();
    open()
}

/// Opens the GPU while `work` runs.
fn with_renderer<T>(w: u32, h: u32, work: impl FnOnce() -> T) -> (Renderer, T) {
    std::thread::scope(|s| {
        let r = s.spawn(|| opening(|| Renderer::new(w, h)));
        let t = work();
        (r.join().unwrap(), t)
    })
}

fn usage() -> String {
    format!(
        "usage: outcrop <gen|samples|plane|render|fly|scene> [--seed N] [--kind {}]
  [--voxel metres] [--stage 1-4 [--terms n]] [--obj path] [--lods n --glb path] [--lod k --map px]
  [--w px --h px --ss n] [--az deg --zoom x --from metres] [--eye x,y,z --look x,y,z] [--sun-az deg --sun-el deg]
  [--fov deg --haze per-metre --cloud 0-1] [--pass shaded|normals|wire]
  plane: [--axis x|y|z --at metres] [--out json] the grid's plane on that block face, as the mesher samples it
  [--cpu] [--detail 0|1] [--layers all|none|dust,lichen,moss,streaks,veins] [--out png]
  scene: --out dir [--patch x0,z0,x1,z1,top,voxel ...] [--map px ({})] meshes and baked maps for an offline
    renderer, the rock meshed again at the patch's cell in each patch
  fly: --out raw-rgb-path [--frames n (120)] [--to-az deg (a full turn) --to-zoom x --eye-height m --to-eye-height m]",
        Kind::ALL.map(Kind::name).join("|"),
        scene::MAP
    )
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("help");
    let ss = arg(&args, "--ss", 1u32).clamp(1, 4);
    let w: u32 = arg(&args, "--w", 1600) * ss;
    let h: u32 = arg(&args, "--h", 1000) * ss;
    let az: f32 = arg(&args, "--az", FRONT);
    let aspect = w as f32 / h as f32;
    let shot = Shot {
        zoom: arg(&args, "--zoom", 1.0),
        from: Some(arg(&args, "--from", 0.0f32)).filter(|&d| d > 0.0),
        sun_az: arg(&args, "--sun-az", 55.0),
        sun_el: arg(&args, "--sun-el", 16.0f32).clamp(1.0, 89.0),
        eye: point(&args, "--eye"),
        look: point(&args, "--look"),
        detail: arg(&args, "--detail", 1) != 0,
        fov: arg(&args, "--fov", 35.0f32).clamp(5.0, 120.0).to_radians(),
        haze: arg(&args, "--haze", 0.0008f32).max(0.0),
        cloud: arg(&args, "--cloud", 0.7f32).clamp(0.0, 1.0),
        pass: arg(&args, "--pass", Pass::Shaded),
    };
    let lod: u32 = arg(&args, "--lod", 0);
    let scene = |r: &Renderer, f: &Formation, l: &Level, rock: &Sampled, out: f32| {
        let land = setting(f, rock, shot.eye.map_or(out, |e| Vec2::new(e.x, e.z).length()) * 1.25);
        if shot.pass != Pass::Wire {
            return [r.upload(&l.mesh.vertices, &l.mesh.indices, l.maps.as_ref()), r.upload(&land.vertices, &land.indices, None)];
        }
        assert!(l.maps.is_none(), "the wire pass draws the full mesh, --lod 0");
        let (rock, maps) = unwelded(&l.mesh);
        let order: Vec<u32> = (0..rock.len() as u32).collect();
        // The land's barycentric coordinates are all 1, so no edge is drawn on it.
        let open = flat_maps(vec![[1.0, 1.0, 1.0, 0.0]; land.vertices.len()]);
        [r.upload(&rock, &order, Some(&maps)), r.upload(&land.vertices, &land.indices, Some(&open))]
    };
    match cmd {
        "gen" => {
            let glb: String = arg(&args, "--glb", String::new());
            let (f, levels, _) = build(&args, arg(&args, "--lods", 1u32).max(1));
            let obj: String = arg(&args, "--obj", String::new());
            if !obj.is_empty() {
                write_obj(&levels[0].mesh, std::path::Path::new(&obj)).unwrap();
            }
            if !glb.is_empty() {
                let bytes = write_glb(&levels, &format!("{}-{}", f.kind.name(), f.seed), std::path::Path::new(&glb)).unwrap();
                for (k, (l, b)) in levels.iter().zip(bytes).enumerate() {
                    let map = l.maps.as_ref().map_or(String::new(), |m| format!(", {0}×{0} maps", m.size));
                    println!("level {k}: {} m cell, {} tris, {b} bytes{map}", l.cell, l.mesh.triangles());
                }
            }
        }
        "samples" => {
            let (gpu, f, stage, voxel) = formation(&args);
            let ([skipping, every], same) = samples_both_ways(&f, voxel, stage, gpu.as_ref().map_or(Sampler::Cpu, Sampler::Gpu));
            println!(
                "{} seed {} voxel {voxel} m, bound {} per metre: {skipping} field samples skipping blocks, {every} sampling every node; {}",
                f.kind.name(),
                f.seed,
                f.steepest().per_metre(),
                if same { "the same mesh" } else { "the meshes differ" }
            );
        }
        "plane" => {
            let (gpu, f, stage, voxel) = formation(&args);
            let axis = match arg(&args, "--axis", "y".to_string()).as_str() {
                "x" => 0,
                "y" => 1,
                "z" => 2,
                a => panic!("--axis is x, y or z, not {a}"),
            };
            let p = grid_plane(&f, voxel, stage, gpu.as_ref().map_or(Sampler::Cpu, Sampler::Gpu), axis, arg(&args, "--at", 0.0));
            let list = |v: &mut dyn Iterator<Item = String>| v.collect::<Vec<_>>().join(",");
            let json = format!(
                r#"{{"origin":[{}],"dirs":[{},{}],"voxel":{},"block":{},"nodes":[{},{}],"reach":{},"bound":{},"field":[{}],"exact":[{}],"least":[{}]}}"#,
                list(&mut p.origin.to_array().iter().map(f32::to_string)),
                p.dirs[0],
                p.dirs[1],
                p.voxel,
                p.block,
                p.nodes[0],
                p.nodes[1],
                p.reach,
                p.bound,
                list(&mut p.field.iter().map(f32::to_string)),
                list(&mut p.exact.iter().map(|&e| u8::from(e).to_string())),
                list(&mut p.least.iter().map(f32::to_string)),
            );
            std::fs::write(arg(&args, "--out", "plane.json".to_string()), json).unwrap();
        }
        "render" => {
            let (r, (f, levels, sampled)) = with_renderer(w, h, || build(&args, lod + 1));
            let l = &levels[lod as usize];
            let mesh = &l.mesh;
            let out: String = arg(&args, "--out", format!("{}-{}.png", f.kind.name(), f.seed));
            let standing = standoff(&f, mesh, &shot, [az.to_radians()].into_iter(), aspect);
            let [rock, g] = scene(&r, &f, l, &sampled, standing);
            let u = uniforms(&f, &shot, standing, az, w, h);
            r.frame(&[&rock, &g], &u);
            r.save_png(&out, ss);
            println!("adapter {} wrote {out}; eye at {:.2},{:.2},{:.2}", r.adapter_name, u.cam[0], u.cam[1], u.cam[2]);
        }
        "scene" => {
            let (gpu, f, stage, voxel) = formation(&args);
            let sampler = gpu.as_ref().map_or(Sampler::Cpu, Sampler::Gpu);
            let (mesh, sampled, _) = generate(&f, voxel, stage, sampler, None);
            let mesh = &unburied(&mesh, f.bounds().0.y + voxel);
            let out = standoff(&f, mesh, &shot, [az.to_radians()].into_iter(), aspect);
            let standing = shot.eye.map_or(out, |e| Vec2::new(e.x, e.z).length()) * 1.25;
            let patches: Vec<scene::Patch> = args
                .windows(2)
                .filter(|w| w[0] == "--patch")
                .map(|w| {
                    let v: Vec<f32> =
                        w[1].split(',').map(|x| x.parse().unwrap_or_else(|_| panic!("--patch wants x0,z0,x1,z1,top,voxel, not {}", w[1]))).collect();
                    assert!(v.len() == 6, "--patch wants x0,z0,x1,z1,top,voxel, not {}", w[1]);
                    scene::Patch { lo: Vec2::new(v[0], v[1]), hi: Vec2::new(v[2], v[3]), top: v[4], voxel: v[5] }
                })
                .collect();
            let dir: String = arg(&args, "--out", format!("{}-{}", f.kind.name(), f.seed));
            let map: u32 = arg(&args, "--map", scene::MAP);
            scene::export(std::path::Path::new(&dir), map, &f, mesh, voxel, &sampled, standing, &patches, stage, sampler);
            println!("wrote {dir}/scene.json");
        }
        "fly" => {
            assert!(shot.eye.is_none(), "fly moves the eye itself; --look aims it");
            assert!(shot.from.is_none() || !args.iter().any(|a| a == "--to-zoom"), "--from fixes the distance --to-zoom would move");
            let frames: u32 = arg(&args, "--frames", 120);
            let to_az: f32 = arg(&args, "--to-az", az + 360.0);
            let to = Shot { zoom: arg(&args, "--to-zoom", shot.zoom), ..shot };
            let height: f32 = arg(&args, "--eye-height", EYE_HEIGHT);
            let to_height: f32 = arg(&args, "--to-eye-height", height);
            let path: String = arg(&args, "--out", String::new());
            assert!(!path.is_empty(), "fly writes raw RGB frames to --out");
            let (r, (f, levels, sampled)) = with_renderer(w, h, || build(&args, lod + 1));
            let l = &levels[lod as usize];
            // Frame i is at i / frames of the way, so a full turn loops without repeating its first frame.
            let t = |i: u32| i as f32 / frames as f32;
            let arc = || (0..=frames).map(|i| (az + (to_az - az) * t(i)).to_radians());
            let (start, end) = (standoff(&f, &l.mesh, &shot, arc(), aspect), standoff(&f, &l.mesh, &to, arc(), aspect));
            let [rock, g] = scene(&r, &f, l, &sampled, start.max(end));
            let mut file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
            for i in 0..frames {
                let out = start + (end - start) * t(i);
                let eye = eye_at(&f, (az + (to_az - az) * t(i)).to_radians(), out, height + (to_height - height) * t(i));
                // The sun keeps its place in the sky while the camera moves under it.
                r.frame(&[&rock, &g], &uniforms(&f, &Shot { eye: Some(eye), ..shot }, out, az, w, h));
                file.write_all(&r.pixels(ss)).unwrap();
            }
            file.flush().unwrap();
        }
        _ => eprintln!("{}", usage()),
    }
}
