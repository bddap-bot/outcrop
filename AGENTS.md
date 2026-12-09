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

`test-map.json` maps touched paths to the suites they owe. Everything Rust owes
`cargo fmt --check`, `cargo clippy --all-targets -- --deny warnings` and `cargo test`, run inside
`nix-shell`. The tests need no GPU.

## Layout

- `src/lib.rs`: the field, the mesher and the vertex shading. No GPU dependency.
- `src/main.rs`: the viewer (`render`, `turntable`, `bench`, `gen`), behind the `viewer` feature.
- `docs/`: the pictures the README shows. Regenerate them when the look changes.

Same seed, same mesh: a change that alters what a seed produces says so in its commit message.
