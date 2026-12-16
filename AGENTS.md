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
`cargo test`, run inside `nix-shell`. The tests need no GPU.

## Layout

- `src/lib.rs`: `Formation`, `Kind`, `Stage`, and the `Body` trait every kind implements. A formation owns what every kind shares: its talus, its bounds, its proportion (how far its height is scaled), burial in the ground.
- `src/kinds/`: one file per way of forming rock. A new kind is a new file with its `mod` line, a `Kind` variant (in `Kind::ALL` too, which the compiler does not check) and a section in the README; a bedded kind answers `Body::strata`, which is `None` unless it does.
- `src/shape.rs`: what kinds share: the random stream, choosing by seed (`by_seed`, for forms, palettes and proportions), distance-field operators, strata.
- `src/talus.rs`: the debris banked against a formation's foot: the footprint's distance from the rock, the slope at the angle of repose (or the low swell of bedrock kinds), and the half-buried pieces. A kind says what it sheds (`Body::debris`).
- `src/setting.rs`: the land a formation stands in: the valley floor, the hills of its country rock past where the viewer stands, and loose stones of its rock.
- `src/noise.rs`: hashing, gradient noise, Voronoi cells.
- `src/cover.rs`: the layers on bare rock (dust, lichen, moss, streaks, veins), each placed per vertex from its slope, its occlusion, the rock overhead, the lip above it, its height and how fresh the face is (`Surface::fresh`, a scar where the rind flaked off, rock out of the rain), and each switched by `Layers`. A kind says how much of each it carries (`Body::coats`).
- `src/mesh.rs`: sampling near the surface, closing what is thinner than a cell, dual contouring, dropping pieces that float, per-vertex shading, splitting vertices on arêtes. No GPU dependency.
- `src/detail.wgsl`: the per-pixel relief and the layers drawn per pixel, exported as `DETAIL_WGSL` so any renderer can use it. It reads `Vertex::detail` and `Vertex::cover`.
- `src/main.rs`, `src/shader.wgsl`: the viewer (`render`, `turntable`, `gen`), behind the `viewer` feature: soft shadows from a map over the formation and one over the land, sky and bounce light, haze, clouds.
- `docs/`: the pictures the README shows. `docs/render.sh` regenerates all of them but `camera.jpg` (left to right, `render --kind tor --seed 0 --ss 2` built at commit `7939401` and at today's default camera, then `tor-photo.jpg` (a hand crop of the photograph the README credits), joined and scaled to 2400 wide) and `edges.jpg`, which compares commit `637d536` with the one that added it (the README caption names its rocks; the cameras are `--eye -2.5,4.4,2.5 --look 0,3.4,0.5`, `2.2,4.4,2.6`/`0,3.4,0`, `-5,4,5`/`0,2.5,0`, `3.5,5.5,4`/`0,4.5,0`, `4,6,4`/`0,4.5,0`, and `--zoom 0.4` from that commit's default camera, at 1200×800). `talus.jpg` sets two renders beside `butte-photo.jpg` and `tor-ground-photo.jpg`, `lips.jpg` two beside `lip-photo.jpg`, `sheets.jpg` one beside `dome-photo.jpg` and `spires.jpg` one beside `hoodoos-photo.jpg`; `CREDITS.md` lists every photograph's source, author and licence. Run it when the look changes and look at every picture before landing.
- `docs/math.md`: each kind's construction, term by term, as the code has it. `docs/math/render.sh` draws its pictures: slices through `Formation::eval` with the tool in `docs/math/slice`, and build-ups with the viewer's `--stage`. A change to a construction updates the page and its pictures.

A field must not change faster than distance does: the mesher skips blocks whose corners are far from the surface, so a steeper field loses rock. A kind built on a height map scales its field down to stay inside that bound. Slower than distance is safe; the mesher's occlusion pass rescales by the local slope.

Same seed, same mesh: a change that alters what a seed produces says so in its commit message.
