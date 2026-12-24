# For agents

Edit by subtraction: resolve a problem by deleting code; a tactical patch over a symptom is not accepted. One implementation per thing, never two alive.

The history of a codebase should not be encoded in or inferrable from the codebase itself. Systems at rest should look as if they were designed this way from the start. Exceptions exist, including git history and changelogs. Implications include immediate refactors to simplify and remove old patterns, and immediate sweeps and cleanups of code and documentation included with each modification.

Delete code comments; keep only a why the code cannot show.

## Boundaries

Keep this project independent. Reference other projects only as declared, versioned
dependencies. Describe techniques from the open literature and from this repository's own work;
name no commercial product. Exclude deployment-specific paths, addresses, service or queue names
and credentials. Before landing, inspect the diff for undeclared project references and
deployment details.

## Landing

`test-map.json` maps touched paths to the suites they owe. Everything Rust owes `cargo fmt --check`,
`cargo clippy -- --deny warnings` with all targets and again for the library without the viewer, and
`cargo test`, run inside `nix-shell`. `tests/gpu.rs`, which compares the field on the GPU with the CPU's, and
`the_gpu_finds_the_same_faces_as_the_cpu` in `src/kinds/jointed.rs` need a GPU; the other tests need none.

## Layout

- `build.rs`: compiles the library again with rust-gpu, for the GPU, where only the field is built (everything else is
  `#[cfg(not(target_arch = "spirv"))]`), once per entry point (each `entry-<name>` feature in `Cargo.toml`), in parallel.
  Every function the field reaches is inlined into each place it is called from, so a function called from two places
  is compiled twice, with all it calls, and the build and the driver's compile grow with it. A large one (a kind's
  `carve`, called once from `Field::eval`; a fold's visitor) is called from one place, with what differs between the
  calls passed in as a value or a loop index. Code the field reaches compiles for both, so it keeps to what rust-gpu takes:
  index loops (`for i in a..b`, `while`), no iterators or array `map`; no `Option` or enum carrying a large struct (use
  `Maybe`); no `Ordering` (`cmp`, `total_cmp`, derived `PartialOrd`); no dynamic index into a glam vector (go through
  `to_array`); no `dyn`, recursion, allocation or `std`; float methods through `spirv_std::num_traits::Float` on the GPU.
  Keep floating-point operations in their order, so a seed's mesh on the CPU does not change. The GPU build reads past
  no bounds check (a panic there would inline every function into the entry point), so an index that would panic on the
  CPU is undefined on the GPU: `tests/gpu.rs` is what catches it. A new kind needs its arm in `Formation::built` and,
  naming the same type, its `entry!` line and `entry` arm in `src/shader.rs` and its `entry-<name>` feature.
- `src/words.rs`: `Words`, a value as 32-bit words read the same way on both sides, the `words!` macro that declares a
  struct with its layout, `List` (a run of values in a formation's words), `Maybe`, and the CPU's `Heap` that
  constructors lay lists out in. A kind's data the field reads is `words!` structs and `List`s, never `Vec`.
- `src/shader.rs`: a GPU entry point for each type a kind is built from (`entry!`), and the `Job` a pass runs.
  `src/gpu.rs`: `Gpu`, which runs them through wgpu, passing each entry point's SPIR-V to the driver as it is, and
  keeps what the driver compiled between runs.
- `src/lib.rs`: `Formation`, `Kind`, `Stage`, the `Carve` trait (a kind's field, on both sides) and the `Body` trait (the
  rest of a kind, on the CPU) every kind implements. A formation owns what every kind shares: its talus, its bounds, its proportion (how far its height is scaled), burial in the ground.
- `src/kinds/`: one file per way of forming rock. A new kind is a new file with its `mod` line, a `Kind` variant (in `Kind::ALL` too, which the compiler does not check) and a section in the README; a bedded kind answers `Body::strata`, which is `None` unless it does.
- `src/shape.rs`: what kinds share: the random stream, `control`, a stream of its own per kind and per choice a seed makes outright (form, palette, proportion, the columns' bow), so draws added elsewhere leave them unchanged, distance-field operators, strata.
- `src/talus.rs`: the debris banked against a formation's foot: the footprint's distance from the rock, the slope at the angle of repose (or the low swell of bedrock kinds), and the half-buried pieces. A kind says what it sheds (`Body::debris`).
- `src/setting.rs`: the land a formation stands in: the valley floor, the hills of its country rock past where the viewer stands, and loose stones of its rock.
- `src/noise.rs`: hashing, gradient noise, Voronoi cells.
- `src/cover.rs`: the layers on bare rock (dust, lichen, moss, streaks, veins), each placed per vertex from its slope, its occlusion, the rock overhead, the lip above it, its height and how fresh the face is (`Surface::fresh`, a scar where the rind flaked off, rock out of the rain), and each switched by `Layers`. A kind says how much of each it carries (`Body::coats`).
- `src/mesh.rs`: sampling near the surface, closing what is thinner than a cell, dual contouring, dropping pieces that float, per-vertex shading, splitting vertices on arêtes. Its `Sampler` asks the field in batches, on the GPU or the CPU.
- `src/lod.rs`: levels of detail: cutting the full mesh down by quadric error, unwrapping a level into charts, baking its colour, occlusion and normal maps from the field, and writing the levels as glTF.
- `src/detail.wgsl`: the per-pixel relief and the layers drawn per pixel, exported as `DETAIL_WGSL` so any renderer can use it. It reads `Vertex::detail`, `Vertex::cover` and `Vertex::weather`.
- `src/view.rs`: `View`, a camera whose pixels say how fine rock has to be, and the rock and land cut for one: meshed
  again box by box where its picture shows them, and split into parts that fill a map at two texels to a pixel.
- `src/scene.rs`, `src/bake.wgsl`: `outcrop scene`, which writes a formation and its land as a `View` needs them, as
  PLY meshes with colour and world-space normal maps that a UV-space pass bakes from `DETAIL_WGSL`'s `material` and,
  where the picture shows them, its relief moving their vertices, for an offline renderer. `stills/`: the path-traced
  stills built from that export (`stills/render.sh`, the scenes and cameras in `stills/shots.py`, the shrubs
  `stills/assets.json` lists with page and licence).
- `src/main.rs`, `src/shader.wgsl`: the viewer (`render`, `fly`, `gen`), behind the `viewer` feature: soft shadows from a map over the formation and one over the land, sky and bounce light, haze, clouds.
- `docs/`: the pictures the README shows. `docs/render.sh` regenerates all of them but `stills/path-traced.jpg` (the four stills, two by two), `camera.jpg` (left to right, `render --kind tor --seed 0 --ss 2` built at commit `7939401` and at today's default camera, then `tor-photo.jpg` (a hand crop of the photograph the README credits), joined and scaled to 2400 wide), `lod.jpg` and `lod.log`, which `docs/lod.sh` makes, and `edges.jpg`, which compares commit `637d536` with `27ece9b` (the README caption names its rocks; the cameras are `--eye -2.5,4.4,2.5 --look 0,3.4,0.5`, `2.2,4.4,2.6`/`0,3.4,0`, `-5,4,5`/`0,2.5,0`, `3.5,5.5,4`/`0,4.5,0`, `4,6,4`/`0,4.5,0`, and `--zoom 0.4` from that commit's default camera, at 1200×800). `talus.jpg` sets two renders beside `butte-photo.jpg` and `tor-ground-photo.jpg`, `lips.jpg` two beside `lip-photo.jpg`, `sheets.jpg` one beside `dome-photo.jpg` and `spires.jpg` one beside `hoodoos-photo.jpg`; `CREDITS.md` lists every photograph's source, author and licence. Run it when the look changes and look at every picture before landing.
- `docs/math.md`: each kind's construction, term by term, as the code has it. `docs/math/render.sh` draws its pictures: slices through `Formation::eval` with the tool in `docs/math/slice`, and build-ups with the viewer's `--stage`. A change to a construction updates the page and its pictures.

Every kind states the most its field changes per metre (`Body::steepest`, a `Bound` marked proven or measured) beside its `carve`, and `Formation::steepest` combines it with the talus's and the ground's. The mesher skips a block only where its corners' values rule out a crossing at that bound, so a field steeper than its bound loses rock (a skipped block whose corners differ in sign is still contoured, from its corners): `every_field_keeps_its_bound` samples each kind against it and writes `docs/bounds.tsv`, and `skipping_blocks_by_the_bound_loses_no_surface` compares the meshes with and without skipping. A change that steepens a field raises its bound, measured again; a lower bound meshes faster. The mesher's occlusion pass rescales a field slower than distance by its local slope.

Same seed, same mesh: a change that alters what a seed produces on the CPU says so in its commit message. The GPU's
rounding moves the field by under a fifth of a millimetre, which can move a vertex or flip a triangle's split.
