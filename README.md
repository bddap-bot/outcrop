# outcrop

Rock formations generated from a seed, at run time. One number in, one formation out: a mesh with
normals, colour and ambient occlusion, ready to draw.

![four seeds](docs/seeds.jpg)

## How it works

A formation is one signed distance field, built up the way the rock itself was:

![the four stages](docs/stages.png)

1. Mass. A few rounded blocks, blended and warped by noise, give the bulk outline.
2. Strata. The mass is sliced into beds along a tilted, gently folded axis. Each bed has a hardness;
   soft beds weather back further than hard ones, and the partings between them are notched.
3. Joints. Two near-vertical families of cracks cut the beds into blocks. Each block weathers to its
   own flat face, and some cracks open into wedges.
4. Weathering. Vertical fluting, grain, pits in the soft beds, a talus apron and fallen blocks.

The field is sampled on a coarse grid, then at full resolution only near the surface. Surface nets
turn the samples into triangles. Normals come from the field's gradient, ambient occlusion from the
field itself, and colour from the bed each vertex sits in.

## Run it

Needs Rust and a Vulkan driver. `nix-shell` provides the toolchain.

```
cargo run --release -- render --seed 7 --out rock.png
cargo run --release -- gen --seed 7 --voxel 0.15 --obj rock.obj
cargo run --release -- bench --seed 7 --voxel 0.15
```

`--voxel` is the cell size in metres: 0.06 for close-up detail, 0.15 for a light mesh.
`--stage 1` to `--stage 4` stops the build-up early, as in the picture above.

As a library, without the viewer: `outcrop = { version = "0.1", default-features = false }`.

## Speed

On a 12-core desktop CPU a formation takes about 1 s at `--voxel 0.15` (around 50 thousand
triangles) and about 5 s at `--voxel 0.08` (around 190 thousand). Nearly all of it is sampling the
field. Drawing one costs well under a millisecond on a mid-range desktop GPU.

## Licence

MIT.
