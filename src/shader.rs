#[cfg(target_arch = "spirv")]
use crate::kinds::jointed::FACE_WORDS;
#[cfg(target_arch = "spirv")]
use crate::words::Words;
#[cfg(target_arch = "spirv")]
use crate::{
    kinds::{arch::Arch, columns::Columns, dome::Dome, hoodoos::Hoodoos, jointed::Jointed, karst::Karst, tor::Tor},
    Carve, Field, Stage,
};
#[cfg(target_arch = "spirv")]
use glam::{UVec3, Vec3};
#[cfg(target_arch = "spirv")]
use spirv_std::spirv;

/// What one pass of the field shader evaluates: `count` points, given as grid nodes (`mode` 0: an index into the grid
/// of `n` nodes from `lo`, `voxel` apart) or as positions (`mode` 1: three words each); the formation's field, or with
/// `rock_only` 1 its body's alone, without its talus or the ground.
#[repr(C)]
#[derive(Clone, Copy)]
#[cfg_attr(not(target_arch = "spirv"), derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct Job {
    pub count: u32,
    pub mode: u32,
    pub stage: u32,
    pub nx: u32,
    pub ny: u32,
    pub lo_x: f32,
    pub lo_y: f32,
    pub lo_z: f32,
    pub voxel: f32,
    pub rock_only: u32,
}

/// Invocations per workgroup, and the most workgroups a dispatch runs along x; a dispatch past that adds rows along y.
pub const GROUP: u32 = 64;
pub const ROW: u32 = 65535;

// `entry!` declares its workgroup as a literal.
const _: () = assert!(GROUP == 64);

#[cfg(target_arch = "spirv")]
fn run<B: Carve + Words>(id: UVec3, job: &Job, words: &[u32], input: &[u32], out: &mut [f32]) {
    let i = (id.x + id.y * ROW * GROUP) as usize;
    if i >= job.count as usize {
        return;
    }
    let p = if job.mode == 0 {
        let n = input[i];
        let (nx, ny) = (job.nx, job.ny);
        let g = Vec3::new((n % nx) as f32, ((n / nx) % ny) as f32, (n / (nx * ny)) as f32);
        Vec3::new(job.lo_x, job.lo_y, job.lo_z) + g * job.voxel
    } else {
        Vec3::new(f32::from_bits(input[3 * i]), f32::from_bits(input[3 * i + 1]), f32::from_bits(input[3 * i + 2]))
    };
    let stage = Stage(job.stage);
    let body = B::read(words, words[0] as usize);
    let field = Field::read(words, words[1] as usize);
    out[i] = field.eval(&body, words, p, stage, job.rock_only == 1);
}

macro_rules! entry {
    ($name:ident, $body:ty, $feature:literal) => {
        #[cfg(all(target_arch = "spirv", feature = $feature))]
        #[spirv(compute(threads(64)))]
        pub fn $name(
            #[spirv(global_invocation_id)] id: UVec3,
            #[spirv(uniform, descriptor_set = 0, binding = 0)] job: &Job,
            #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] words: &[u32],
            #[spirv(storage_buffer, descriptor_set = 0, binding = 2)] input: &[u32],
            #[spirv(storage_buffer, descriptor_set = 0, binding = 3)] out: &mut [f32],
        ) {
            run::<$body>(id, job, words, input, out)
        }
    };
}

entry!(jointed, Jointed, "entry-jointed");
entry!(tor, Tor, "entry-tor");
entry!(hoodoos, Hoodoos, "entry-hoodoos");
entry!(arch, Arch, "entry-arch");
entry!(karst, Karst, "entry-karst");
entry!(dome, Dome, "entry-dome");
entry!(columns, Columns, "entry-columns");

/// The face of each jointed block `input` names, by bed and by cell across either joint set.
#[cfg(all(target_arch = "spirv", feature = "entry-jointed_faces"))]
#[spirv(compute(threads(64)))]
pub fn jointed_faces(
    #[spirv(global_invocation_id)] id: UVec3,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] job: &Job,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] words: &[u32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 2)] input: &[u32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 3)] out: &mut [u32],
) {
    let i = (id.x + id.y * ROW * GROUP) as usize;
    if i >= job.count as usize {
        return;
    }
    let body = Jointed::read(words, words[0] as usize);
    body.store_face(words, [input[3 * i] as i32, input[3 * i + 1] as i32, input[3 * i + 2] as i32], out, FACE_WORDS * i);
}

/// The entry point that evaluates a kind's field.
#[cfg(not(target_arch = "spirv"))]
pub fn entry(kind: crate::Kind) -> &'static str {
    use crate::Kind;
    match kind {
        Kind::Butte | Kind::Cuesta => "shader::jointed",
        Kind::Tor => "shader::tor",
        Kind::Columns => "shader::columns",
        Kind::Arch => "shader::arch",
        Kind::Hoodoos => "shader::hoodoos",
        Kind::Karst => "shader::karst",
        Kind::Dome => "shader::dome",
    }
}
