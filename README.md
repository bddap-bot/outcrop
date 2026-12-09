# outcrop

Rock formations generated from a seed, at run time. One number in, one formation out: a mesh with
normals, colour and ambient occlusion, plus the parameters a shader needs to draw grain, laminae
(the thin layers within a bed) and hairline cracks finer than the mesh.

![columns, an arch, hoodoos and karst](docs/modes.jpg)

## Kinds

A seed picks one of eight kinds, or you name one with `--kind`. Each has its own way of forming, and each comes in
three forms (a dome, for example, as a whaleback, a half dome or a sugarloaf), five palettes and seven proportions
(see [Variety](#variety)).

### columns

Lava that cracked into polygonal columns as it cooled. Every column broke off at its own height.

![columns](docs/columns.jpg)

### arch

A fin (a thin standing wall) of sandstone with an opening worn through it. Smooth and rounded, with pockets eaten
into the softer beds.

![arch](docs/arch.jpg)

### hoodoos

Soft badland rock worn into spires. A cap of harder stone shelters most of them (one that lost its cap has worn
to a point), and the beds line up from spire to spire.

![hoodoos](docs/hoodoos.jpg)

### karst

Limestone dissolved by rain into fluted pinnacles and blades, split along its joints.

![karst](docs/karst.jpg)

### butte, cuesta, tor

Bedded rock cut into blocks by two families of joints. Left to right: a butte, flat-lying and
steep-sided; a cuesta, the same beds tilted; a tor, a stack of granite blocks.

![butte, cuesta and tor](docs/jointed.jpg)

### dome

Granite that swelled as the rock above it wore away and shed curved sheets parallel to its surface (exfoliation).
Where a sheet has fallen it leaves a ledge. Left to right: a whaleback, a half
dome whose sheer side is where a sheet as tall as the dome fell, and a sugarloaf.

![whaleback, half dome and sugarloaf](docs/dome.jpg)

## Variety

Without `--kind`, the kind is the seed modulo 8, so seeds of one kind come eight apart. The seed then chooses the
kind's form by the seed modulo 3, its palette modulo 5 and its proportion (how far its height is scaled) modulo 7,
rather than at random. As 8 shares no factor with 3, 5 or 7, a kind's seeds step through each list in turn: among
any five neighbouring seeds of a kind no two share a palette or a proportion, and two share a form only when they
are a multiple of 24 apart. Everything else (how many blocks, spires or blades, and where) is drawn from the seed's
random stream. These are seeds 0 to 35, eight to a row, so each column is one kind:

![seeds 0 to 35](docs/seeds.jpg)

## How it works

A formation is one signed distance field (a function giving any point's distance to the rock's
surface, negative inside), built up in four stages, in the order the rock itself
formed. What a stage does depends on the kind:

![the four stages of a group of hoodoos](docs/stages.jpg)

1. Mass. Simple shapes, blended and for some kinds warped by noise, give the bulk outline.
2. Strata. The bedded kinds (butte, cuesta, tor, arch, hoodoos) are sliced into beds along a tilted,
   gently folded axis; each bed has a hardness, and soft beds weather back further than hard ones.
   Karst gets only faint level ledges. Columns have no beds: this is where their cooling cracks
   appear. A dome's layers are the sheets it sheds.
3. Structure. What breaks the rock up: joints for butte, cuesta and tor, snapped-off heights for
   columns, fluting and gullies for hoodoos, blades and clefts for karst, cavities for an arch, joints
   cutting down through a dome.
4. Weathering. Grain, and for most kinds a talus apron (the fan of debris at the foot) and fallen
   pieces; pits where water stands on a dome. Then colour.

The field is sampled on a coarse grid, then at full resolution only near the surface. Dual
contouring, a meshing method, turns the samples into triangles (see [Crisp edges](#crisp-edges)). Normals come from the
field's gradient, ambient occlusion from the field itself, and colour from what the rock is made of at each vertex.
Pieces that end up touching nothing are removed: rock does not float.

## Crisp edges

Broken rock has flat faces that meet in sharp edges (arêtes). A mesh with one vertex per grid cell rounds those off if
it puts the vertex at the average of where the surface crosses the cell's edges. Instead, each crossing also takes the
field's gradient there, which gives the plane of the face it lies on, and the vertex goes to the point nearest all of
those planes: on the edge or the corner where they meet, or, in a cell with one face, in the middle of it. The faces
around a vertex are grouped by direction, a face joining the first group whose first face is within 37° of its own,
and each group gets a vertex of its own, so the edge shades hard instead of being smoothed across.

The grid can only show what is wider than a cell. A node whose two neighbours along one axis of the grid are both on
the other side of the surface is given to that side before meshing: a crack that narrow is closed, and rock that thin
across one axis (a sheet) or all three (a speck) is removed, so neither comes out as holes, flakes or specks. Rock
thin across two axes is a spire or the tip of a blade, and stays. The smallest bumps in the field itself are about
16 cm across, almost three cells at the default 6 cm; anything finer is per-pixel detail. In butte, cuesta and tor,
each block's face is cut only inside the block's own cell, so the step between two blocks lies on the joint instead
of wherever the grid happened to sample it; and joints and partings crack open
only from a face they run into, never along beneath one, so no block is cut loose to hover over the gap. A piece whose lowest point is more than 0.3 m up stays only if it is at least three cells across
and lies within one and a half cells of rock that reaches the ground.

Butte seed 4 from two places, cuesta seed 2 and tor seed 0 at `--voxel 0.06`, close up: left at commit `6171354`,
right at the commit that added this picture. The cracks and faces of the jointed kinds changed in the same commit, so
their blocks are laid out differently:

![the same close-ups before and after](docs/edges.jpg)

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

Generating runs on the CPU. `--seed 3` of each kind at `--voxel 0.15`, the best of three runs on 16 threads of
a 12-core desktop CPU while other work kept it beyond fully loaded (a load average near 40), so an idle
machine is faster than this:

| kind | triangles | field | meshing | shading | total |
|---|---|---|---|---|---|
| butte | 27k | 0.37 s | 0.13 s | 0.15 s | 0.65 s |
| cuesta | 35k | 0.55 s | 0.25 s | 0.22 s | 1.02 s |
| tor | 15k | 0.25 s | 0.12 s | 0.08 s | 0.45 s |
| columns | 47k | 0.74 s | 0.21 s | 0.16 s | 1.12 s |
| arch | 28k | 0.40 s | 0.24 s | 0.11 s | 0.75 s |
| hoodoos | 28k | 0.87 s | 0.30 s | 0.16 s | 1.33 s |
| karst | 46k | 1.08 s | 0.81 s | 0.26 s | 2.16 s |
| dome | 47k | 0.69 s | 0.55 s | 0.35 s | 1.60 s |

At `--voxel 0.08` the same seeds take:

| kind | triangles | total |
|---|---|---|
| butte | 108k | 3.2 s |
| cuesta | 148k | 2.9 s |
| tor | 56k | 1.0 s |
| columns | 179k | 5.8 s |
| arch | 104k | 3.1 s |
| hoodoos | 106k | 3.7 s |
| karst | 184k | 7.4 s |
| dome | 171k | 3.9 s |

Evaluating the field is the slow part: sampling it, then again for the normal at every edge crossing and for shading
each vertex, a few million evaluations of layered noise per formation.
It is a pure function of position, which is what a GPU compute pass is good at; moving it there
is the next step for speed.

Drawing the mesh is cheap: hoodoos `--seed 2 --voxel 0.08`, 203 thousand triangles, takes 0.7 ms
with its shadow pass at 1920×1080 on an RTX 2080. The per-pixel detail is not: it adds about 6 ms at that size, measured
while the GPU was shared, because every pixel evaluates the relief four times. That is fine on a
desktop and too much for a mobile headset, where the detail belongs in a baked normal map.

## Licence

MIT.
