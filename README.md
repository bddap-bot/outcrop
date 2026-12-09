# outcrop

Rock formations generated from a seed, at run time. One number in, one formation out: a mesh with
normals, colour and ambient occlusion, plus the parameters a shader needs to draw grain, laminae
(the thin layers within a bed) and hairline cracks finer than the mesh.

![columns, an arch, hoodoos and karst](docs/modes.jpg)

## Kinds

A seed picks one of seven kinds, or you name one with `--kind`. Each has its own way of forming.

### columns

Lava that cracked into polygonal columns as it cooled. Every column broke off at its own height.

![columns](docs/columns.jpg)

### arch

A fin (a thin standing wall) of sandstone with an opening worn through it. Smooth and rounded, with pockets eaten
into the softer beds.

![arch](docs/arch.jpg)

### hoodoos

Soft badland rock worn into spires. A cap of harder stone shelters each one, and the beds line up
from spire to spire.

![hoodoos](docs/hoodoos.jpg)

### karst

Limestone dissolved by rain into fluted blades, split by clefts along its joints.

![karst](docs/karst.jpg)

### butte, cuesta, tor

Bedded rock cut into blocks by two families of joints. Left to right: a butte, flat-lying and
steep-sided; a cuesta, the same beds tilted; a tor, a stack of rounded blocks.

![butte, cuesta and tor](docs/jointed.jpg)

## How it works

A formation is one signed distance field (a function giving any point's distance to the rock's
surface, negative inside), built up in four stages, in the order the rock itself
formed. What a stage does depends on the kind:

![the four stages of a group of hoodoos](docs/stages.jpg)

1. Mass. Simple shapes, blended and for some kinds warped by noise, give the bulk outline.
2. Strata. The bedded kinds (butte, cuesta, tor, arch, hoodoos) are sliced into beds along a tilted,
   gently folded axis; each bed has a hardness, and soft beds weather back further than hard ones.
   Karst gets only faint level ledges. Columns have no beds: this is where their cooling cracks
   appear.
3. Structure. What breaks the rock up: joints for butte, cuesta and tor, snapped-off heights for
   columns, fluting and gullies for hoodoos, blades and clefts for karst, cavities for an arch.
4. Weathering. Grain, and for most kinds a talus apron (the fan of debris at the foot) and fallen
   pieces. Then colour.

The field is sampled on a coarse grid, then at full resolution only near the surface. Surface
nets, a meshing method, turn the samples into triangles. Normals come from the field's gradient, ambient occlusion from the
field itself, and colour from what the rock is made of at each vertex. Pieces that end up
touching nothing are removed: rock does not float.

## Fine detail

The mesh stops at its cell size, 6 cm in these pictures. Below that the detail is computed per
pixel, in the fragment shader, from noise in the same world space: grain down to a couple of
millimetres, laminae that follow the bedding, pock marks and hairline cracks. It shades as relief
(a perturbed normal and darkened hollows), costs no triangles, and each octave fades out before it
gets smaller than a pixel, so distant rock does not shimmer. Left is the mesh alone, right is the
same view with the detail on, from about three metres:

![the same close-up without and with per-pixel detail](docs/detail.jpg)

## Run it

Needs Rust; `nix-shell` provides the toolchain. `render`, `turntable` and `bench` draw with
Vulkan and need a driver for it. `gen` only generates and reports timings.

```
cargo run --release -- render --kind hoodoos --seed 4 --out rock.png
cargo run --release -- render --seed 7 --eye 4.3,4,1.8 --look 0,3.6,0
cargo run --release -- gen --seed 7 --voxel 0.15 --obj rock.obj
cargo run --release -- bench --seed 7 --voxel 0.15
```

`--voxel` is the cell size in metres: 0.06 for close-up detail, 0.15 for a light mesh.
`--stage 1` to `--stage 3` stop the build-up early, as in the picture of the stages. Running it with no
arguments lists every option. `docs/render.sh` regenerates the pictures on this page.

As a library, without the viewer:

```
outcrop = { git = "https://github.com/bddap-bot/outcrop", default-features = false }
```

`outcrop::DETAIL_WGSL` is the fine-detail shader code, for your own renderer to include.

## Speed

Generating runs on the CPU. `--seed 3` of each kind at `--voxel 0.15`, the best of three runs on
a 12-core desktop CPU that was also doing other work:

| kind | triangles | field | meshing | shading | total |
|---|---|---|---|---|---|
| butte | 40k | 0.09 s | 0.01 s | 0.07 s | 0.17 s |
| cuesta | 58k | 0.12 s | 0.02 s | 0.08 s | 0.22 s |
| tor | 21k | 0.05 s | 0.00 s | 0.03 s | 0.09 s |
| columns | 49k | 0.29 s | 0.02 s | 0.06 s | 0.37 s |
| arch | 37k | 0.14 s | 0.02 s | 0.06 s | 0.22 s |
| hoodoos | 57k | 0.16 s | 0.01 s | 0.08 s | 0.26 s |
| karst | 93k | 0.37 s | 0.04 s | 0.11 s | 0.52 s |

At `--voxel 0.08` the same seeds take:

| kind | triangles | total |
|---|---|---|
| butte | 146k | 0.6 s |
| cuesta | 215k | 0.9 s |
| tor | 82k | 0.3 s |
| columns | 179k | 1.5 s |
| arch | 133k | 0.7 s |
| hoodoos | 194k | 1.2 s |
| karst | 340k | 1.5 s |

Sampling the field is the slow part: a few million evaluations of layered noise per formation.
It is a pure function of position, which is what a GPU compute pass is good at; moving it there
is the next step for speed.

Drawing the mesh is cheap: hoodoos `--seed 2 --voxel 0.08`, 290 thousand triangles, takes 0.6 ms
with its shadow pass at 1920×1080 on an RTX 2080. The per-pixel detail is not: it adds about 5 ms at that size, measured
while the GPU was shared, because every pixel evaluates the relief four times. That is fine on a
desktop and too much for a mobile headset, where the detail belongs in a baked normal map.

## Licence

MIT.
