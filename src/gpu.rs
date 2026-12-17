use crate::shader::{entry, Job, GROUP, ROW};
use crate::{Formation, Stage};
use glam::Vec3;
use std::collections::HashMap;
use std::sync::Mutex;
use wgpu::util::DeviceExt;

/// The field evaluated on the GPU, from the same source the CPU evaluates it from, compiled by rust-gpu.
pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::PipelineLayout,
    cache: Option<(std::path::PathBuf, String)>,
    pipelines: Mutex<HashMap<&'static str, wgpu::ComputePipeline>>,
    pub adapter_name: String,
}

/// The points to evaluate the field at.
pub enum Points<'a> {
    /// Nodes of the grid of `n` nodes from `lo`, `voxel` apart, by index.
    Nodes {
        lo: Vec3,
        voxel: f32,
        n: [usize; 3],
        nodes: &'a [u32],
    },
    At(&'a [Vec3]),
}

impl Points<'_> {
    fn len(&self) -> usize {
        match self {
            Points::Nodes { nodes, .. } => nodes.len(),
            Points::At(p) => p.len(),
        }
    }
}

/// Each entry point's SPIR-V, from `build.rs`, which builds a module per entry point.
const MODULES: &[(&str, &[u8])] = &include!(concat!(env!("OUT_DIR"), "/modules.rs"));

// Points evaluated per dispatch: their input and output fit the smallest storage binding every adapter allows.
const CHUNK: usize = 1 << 22;

impl Gpu {
    /// A GPU that takes SPIR-V as rust-gpu writes it, or none. The SPIR-V goes to the driver as it is: translated to
    /// WGSL's model and back first, it is refused. A software adapter does not count: the CPU path is faster, and one
    /// (llvmpipe) returns nothing for the jointed kinds' field.
    pub fn new() -> Option<Gpu> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(
            instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() }),
        )
        .ok()
        .filter(|a| a.features().contains(wgpu::Features::SPIRV_SHADER_PASSTHROUGH) && a.get_info().device_type != wgpu::DeviceType::Cpu)?;
        let cached = wgpu::Features::PIPELINE_CACHE & adapter.features();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("field"),
            required_features: wgpu::Features::SPIRV_SHADER_PASSTHROUGH | cached,
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .ok()?;
        let buffer = |binding: u32, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let storage = |read_only| wgpu::BufferBindingType::Storage { read_only };
        let group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("field"),
            entries: &[buffer(0, wgpu::BufferBindingType::Uniform), buffer(1, storage(true)), buffer(2, storage(true)), buffer(3, storage(false))],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("field"),
            bind_group_layouts: &[&group],
            push_constant_ranges: &[],
        });
        // The driver takes most of a minute to compile the jointed kinds' field, so what it compiled is kept between runs,
        // under a name that changes with the driver and the entry point's module.
        let cache = wgpu::util::pipeline_cache_key(&adapter.get_info()).filter(|_| !cached.is_empty()).and_then(|key| {
            let dir = std::env::var_os("XDG_CACHE_HOME")
                .map(std::path::PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".cache")))?
                .join("outcrop");
            Some((dir, key))
        });
        Some(Gpu { device, queue, layout, cache, pipelines: Mutex::default(), adapter_name: adapter.get_info().name })
    }

    fn pipeline(&self, name: &'static str) -> wgpu::ComputePipeline {
        self.pipelines
            .lock()
            .unwrap()
            .entry(name)
            .or_insert_with(|| {
                let spirv = MODULES.iter().find(|m| m.0 == name).unwrap_or_else(|| panic!("no module holds the entry point {name}")).1;
                let source = wgpu::util::make_spirv_raw(spirv);
                // SAFETY: the module is rust-gpu's output for this crate, validated by spirv-val when it was built.
                let module = unsafe {
                    self.device.create_shader_module_passthrough(wgpu::ShaderModuleDescriptorPassthrough::SpirV(wgpu::ShaderModuleDescriptorSpirV {
                        label: Some(name),
                        source,
                    }))
                };
                let cache = self.cache.as_ref().map(|(dir, key)| {
                    let shader = spirv.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
                    let path = dir.join(format!("{key}-{shader:016x}"));
                    let data = std::fs::read(&path).ok();
                    // SAFETY: the data is what this cache wrote for this driver; with `fallback` the driver checks it and
                    // starts empty when it does not match.
                    let cache = unsafe {
                        self.device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor { label: Some(name), data: data.as_deref(), fallback: true })
                    };
                    (cache, path)
                });
                let pipeline = self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(name),
                    layout: Some(&self.layout),
                    module: &module,
                    entry_point: Some(name),
                    compilation_options: Default::default(),
                    cache: cache.as_ref().map(|c| &c.0),
                });
                if let Some((data, path)) = cache.as_ref().and_then(|(c, path)| Some((c.get_data()?, path))) {
                    // Written aside and renamed into place, so a run reading it never sees half of another's.
                    let aside = path.with_extension(format!("{}", std::process::id()));
                    let written = path
                        .parent()
                        .map_or(Ok(()), std::fs::create_dir_all)
                        .and_then(|()| std::fs::write(&aside, data))
                        .and_then(|()| std::fs::rename(&aside, path));
                    if let Err(e) = written {
                        eprintln!("could not keep the compiled field at {}: {e}", path.display());
                    }
                }
                pipeline
            })
            .clone()
    }

    /// The field of `f` at `points`, as `Formation::eval` gives it to within the GPU's rounding.
    pub fn eval(&self, f: &Formation, stage: Stage, points: Points) -> Vec<f32> {
        self.run(f, stage, points, false)
    }

    /// The field of `f`'s body alone at `points`.
    pub(crate) fn carve(&self, f: &Formation, stage: Stage, points: Points) -> Vec<f32> {
        self.run(f, stage, points, true)
    }

    fn run(&self, f: &Formation, stage: Stage, points: Points, body: bool) -> Vec<f32> {
        let mut job = Job { count: 0, mode: 1, stage: stage.0, nx: 0, ny: 0, lo_x: 0.0, lo_y: 0.0, lo_z: 0.0, voxel: 0.0, rock_only: body as u32 };
        if let Points::Nodes { lo, voxel, n, .. } = &points {
            (job.mode, job.nx, job.ny) = (0, n[0] as u32, n[1] as u32);
            (job.lo_x, job.lo_y, job.lo_z, job.voxel) = (lo.x, lo.y, lo.z, *voxel);
        }
        self.dispatch(entry(f.kind), f.words(), job, points.len(), 1, |start, end| match &points {
            Points::Nodes { nodes, .. } => nodes[start..end].to_vec(),
            Points::At(p) => p[start..end].iter().flat_map(|v| v.to_array().map(f32::to_bits)).collect(),
        })
    }

    /// The `per` words `entry` works out for each item of `input`, `stride` words each, reading `words`.
    pub(crate) fn batch(&self, entry: &'static str, words: &[u32], input: &[u32], stride: usize, per: usize) -> Vec<u32> {
        assert!(input.len().is_multiple_of(stride), "the input is whole items");
        let job = Job { count: 0, mode: 0, stage: 0, nx: 0, ny: 0, lo_x: 0.0, lo_y: 0.0, lo_z: 0.0, voxel: 0.0, rock_only: 0 };
        self.dispatch(entry, words, job, input.len() / stride, per, |start, end| input[start * stride..end * stride].to_vec())
    }

    fn dispatch<T: bytemuck::Pod>(
        &self,
        entry: &'static str,
        words: &[u32],
        mut job: Job,
        total: usize,
        per: usize,
        input: impl Fn(usize, usize) -> Vec<u32>,
    ) -> Vec<T> {
        let pipeline = self.pipeline(entry);
        let storage = wgpu::BufferUsages::STORAGE;
        let words = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("words"),
            contents: bytemuck::cast_slice(words),
            usage: storage,
        });
        let mut out = Vec::with_capacity(total * per);
        let mut start = 0;
        while start < total {
            let end = (start + CHUNK).min(total);
            job.count = (end - start) as u32;
            let input = input(start, end);
            let uniform = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("job"),
                contents: bytemuck::bytes_of(&job),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let input = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("input"),
                contents: bytemuck::cast_slice(&input),
                usage: storage,
            });
            let size = ((end - start) * per) as u64 * 4;
            let result = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("out"),
                size,
                usage: storage | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("readback"),
                size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[&uniform, &words, &input, &result]
                    .into_iter()
                    .enumerate()
                    .map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() })
                    .collect::<Vec<_>>(),
            });
            let groups = job.count.div_ceil(GROUP);
            let mut encoder = self.device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bind, &[]);
                pass.dispatch_workgroups(groups.min(ROW), groups.div_ceil(ROW), 1);
            }
            encoder.copy_buffer_to_buffer(&result, 0, &readback, 0, size);
            self.queue.submit([encoder.finish()]);
            readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("the GPU's results map"));
            self.device.poll(wgpu::PollType::Wait).expect("the GPU finishes");
            out.extend_from_slice(bytemuck::cast_slice(&readback.slice(..).get_mapped_range()));
            start = end;
        }
        out
    }
}
