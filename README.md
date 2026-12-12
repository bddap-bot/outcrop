# outcrop

Rock formations generated from a seed, at run time. One number in, one formation out: a mesh with
normals, colour and ambient occlusion, plus the parameters a shader needs to draw grain, laminae
(the thin layers within a bed), hairline cracks, lichen and veins finer than the mesh.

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
4. Weathering. Grain, and for every kind but karst the debris banked against its foot (see [Talus](#talus)); pits
   where water stands on a dome. Then colour, and what lies on the rock (see [Materials](#materials)).

The field is sampled on a coarse grid, then at full resolution only near the surface. Dual
contouring, a meshing method, turns the samples into triangles (see [Crisp edges](#crisp-edges)). Normals come from the
field's gradient, ambient occlusion from the field itself, and colour from what the rock is made of at each vertex.
Pieces that end up touching nothing are removed: rock does not float.

## Talus

Rock that stands above a plain stands on what has fallen from it. Every kind but karst has a slope of debris banked
against its foot, as part of its own field. Under butte, cuesta and columns it is talus at the angle of repose (32° to
38°), banked 38% to 50% of the way up the rock, the share drawn from the seed; under hoodoos 30% to 42%. Tor, dome and
arch stand in their own bedrock, so they rise from a low swell of weathered ground instead: 10% to 18% of their
height, at 12° to 18°, with what broke off them strewn past it. The slope falls away from the rock by how far each point of the ground lies from the rock's
outline, the outline being where the rock stands at any height the slope reaches. Its height rises and falls by up to
30% around the foot, and where it meets the plain its fall flattens to a third as steep.

The slope is fine debris of the cliff's colours that grades into the plain's sand over its lowest third,
studded with fallen pieces in two or three sizes, each half the one before: the biggest lie against the foot, and
further out there are fewer pieces and only the smaller ones, in drifts rather than evenly. Each piece settles into the
slope, a block or a column more than half buried and a slab lying flat with its top showing, takes the colour of a point on the rock it fell from, and has the shape that
rock breaks into: angular blocks from bedded rock, slabs from granite, lengths of column lying on their sides. Karst
stands in its bedrock with nothing fallen.

![a butte on its talus beside a real one, and a tor in its swell of ground beside a real one](docs/talus.jpg)

Left, butte seed 1 and tor seed 1 from the default camera. Right,
[West Mitten Butte, Monument Valley](https://commons.wikimedia.org/wiki/File:West_Mitten_Butte,_Monument_Valley,_Arizona.jpg)
by Christian David, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), and
[Haytor, Dartmoor](https://commons.wikimedia.org/wiki/File:Haytor,_May_2011_2.jpg) by Nilfanion,
[CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/), each cropped to the renders' shape
(`docs/butte-photo.jpg`, `docs/tor-ground-photo.jpg`; every photograph here is listed in `docs/CREDITS.md`).

## Crisp edges

Broken rock has flat faces that meet in sharp edges (arêtes). A mesh with one vertex per grid cell rounds those off if
it puts the vertex at the average of where the surface crosses the cell's edges. Instead, each crossing also takes the
field's gradient there, which gives the plane of the face it lies on, and the vertex goes to the point nearest all of
those planes: on the edge or the corner where they meet, or, in a cell with one face, in the middle of it. That point
is only as good as the crossings. Where an arête passes between the two ends of a cell's edge the field is not linear
along it, so each crossing is found by a few steps of false position instead of by interpolating, and its gradient is
taken within a hundredth of a cell of it, where it sees only its own face. A cell can hold both faces of an arête whose
apex lies just past it; its vertex goes to the apex anyway, up to half a cell out, if the field is zero there. The
faces around a vertex are grouped by direction, a face joining the first group whose first face is within 37° of its
own, and each group gets a vertex of its own, so the edge shades hard instead of being smoothed across. Two planes
meeting at 60°, 90° or 120°, meshed at a 30 cm cell, come out less than 0.15 cells below their crease (0.05 at
90°).

The grid can only show what is wider than a cell. A node whose two neighbours along one axis of the grid are both on
the other side of the surface is given to that side before meshing: a crack that narrow is closed, and rock that thin
across one axis (a sheet) or all three (a speck) is removed, so neither comes out as holes, flakes or specks. Rock
thin across two axes is a spire or the tip of a blade, and stays, unless it hangs with air below its tip, a drip,
which goes from the tip up. Rock thin across one axis with thick rock on one side and air on the other, the apex of
an arête that runs along the grid, stays too. A crossing next to a node the cleanup
changed is interpolated, not refined, or it would reopen what was closed. The smallest bumps in the field itself are
about 16 cm across, almost three cells at the default 6 cm; anything finer is per-pixel detail. So that the grid can show it, a
crack is at least 14 cm, two cells and more, wide (7 cm either side of its plane) all the way down to its floor. A piece
whose lowest point is more than 0.3 m up stays only if it is at least three cells thick along every axis and lies
within one and a half cells of rock that reaches the ground.

Rock that tapers to an edge sharper than 55°, or stands as a plate, is thinner than the grid can hold near its end, so
it ends where it is two cells thick, in a flat break square to the wedge's bisector. Each surface node looks for short
chords through the rock along the 13 grid directions (a chord runs both ways, so 13 of the 26 neighbours cover them all),
takes the faces' normals where each chord leaves, and measures the rock's width square to their bisector. Where faces
closing sharper than 55° are less than two cells apart, the node turns to air, and the crossings on the break lie on its
plane, so it meshes with crisp edges. A spire, thin in two directions square to each other about an upright axis,
stays, and a break that would cut a block loose from the ground (a block on a thin stem) is undone. A cell whose faces
close sharper than 55° would otherwise mesh as a spike narrower than a cell; its vertex goes to the middle of its
crossings instead. At a 15 cm cell the break makes meshing 1.2 to 2.4 times slower (best of five runs each way; butte and
tor are the worst); the butte, cuesta and tor timings under Speed include it, the others predate it.

In butte, cuesta and tor, each block's face is cut only inside the block's own cell between its joints, so the step between two blocks
lies on the joint instead of wherever the grid happened to sample it. Joints run square to the bedding, and a joint cracks
open only where its plane meets the surface at more than 60°, so no crack runs along beneath a face and cuts a block
loose to hover over the gap. Its floor is square to its walls. Partings
do not crack: a soft bed's recess shows them. Where rock broke, the
field rounds nothing: block faces, crack walls, a cuesta's dip slope, the rims of columns and the edges of a dome's
sheets meet in true creases, and the masses of bedded rock are cut square. What stays round is weathering: a soft bed
worn back under a hard one, a tor's blocks (corestones, rounded underground before they were bared), the rim of a
half dome's sheer face, and the blends between masses, which only fill the corners between them. A column's top rises
or sinks from its rim in flat facets. A cuesta's beds are at least 50 cm thick; its dip slope runs along the beds through the middle of one, so it leaves no
plate of a bed thinner than a cell; and its faces carry no flutes, which would notch the lip of every bed they cross.
Where a dome's sheet broke away is decided on its surface and carried inward along the normal, so each broken edge is a wall
square to its sheet rather than a wedge thinner than a cell.
A straight-flanked karst blade stands at its full height for 0.1 m either side of its line, and its flanks fall more
steeply to keep its footprint, so its crest is not a knife edge the break above would take off.

The field of butte, cuesta and tor is built not to jump, since a jump shows as a serrated wall or crack floor wherever
the grid happened to sample it. Each bed's cut ends at the top of the bed above it, and every bed near a point is
asked, so the field does not jump where a point crosses into another bed. A bed's softness is eased across its
partings, flutes follow the mass rather than each block, and a crack's depth follows the surface's direction averaged
over a metre, which turns too slowly to jump within a cell. Below 1.2 m inside the rock the field is held at that
depth, so it asks only for the beds, blocks and crack walls within 1.2 m of a point: a crack's floor reads the rock
below it, and one left out that could still matter would make the floor jump. The test
`jointed_fields_ignore_what_lies_past_their_hold` checks that asking out to 4 m instead gives the same field, to the
bit, at points drawn through the rock and just outside it (where the field is at most 0.5), seeds 0 to 4, with at
least 5,000 per kind and stage above the hold. It guards butte and cuesta: none of the tor points it draws lies deep
enough for the hold to act (the lowest is at -0.86). The talus's pieces of each size lie one at most to a cell of a grid as wide as that size. A point asks only the nine
cells around it, and where no piece in them is nearer than the least distance a piece in any other cell could lie at,
the field takes that distance instead, so the field does not step as the point moves into the next cell.

The test `jointed_fields_have_no_steps` draws, for seeds 0 to 4 at the structure and finished (weathering) stages, at
least 200,000 points per kind and stage within 15 cm of the exposed surface (above the ground, talus included), and
finds none whose field differs by more than 2 cm from a point 2 mm away, or by more than 6 cm from one 12 mm (a fifth
of a cell) away. Being a sample, it bounds how often a step can occur rather than proving there is none.

What is still thinner than a cell is counted by `outcrop thin`
per kind, as patches of at least four cells² where the inward normal comes out of the mesh again within a cell,
for seeds 0 to 4 at the default cell (`--kind`, `--seed`, `--stage` and `--voxel` narrow it). It also counts air
narrower than two cells (patches where the outward normal meets the mesh again within two cells: a crack or a contact
between blocks that narrows, or a re-entrant corner sharper than about 60°) and the nodes the wedge break turned to air.
The test `fractured_rock_gains_no_rock_thinner_than_a_cell` holds each kind to the count it names.

`outcrop squeeze` counts the nodes the wedge break removes that lie next to (among their 26 neighbours) air the
break's own rule would close: air narrower than two cells between faces closing sharper than 55° (a slot's faces close
at 0°), judged on the field as sampled. There the grid holds neither the rock nor the air. `--kind`, `--seed`,
`--stage` and `--voxel` narrow it, as for `outcrop thin`.

Butte seed 4 from two places, cuesta seed 2, tor seed 0, columns seed 6 and dome seed 0 at `--voxel 0.06`: left at
commit `637d536`, right at the commit that added this picture. The fields of the jointed kinds, columns and dome changed
since, so their blocks and cracks are laid out differently:

![the same close-ups before and after](docs/edges.jpg)

## Fine detail

The mesh stops at its cell size, 6 cm in these pictures. Below that the detail is computed per
pixel, in the fragment shader, from noise in the same world space: grain down to a couple of
millimetres, laminae that follow the bedding, pock marks and hairline cracks. It shades as relief
(a perturbed normal and darkened hollows), costs no triangles, and each octave fades out before it
gets smaller than a pixel, so distant rock does not shimmer. Left is the mesh alone, right is the
same view with the detail on, from about three metres:

![the same close-up without and with per-pixel detail](docs/detail.jpg)

## Materials

Bare rock is only the start. Five layers lie on it, each placed by what the field says about every vertex: which way
it faces, how open it is to the sky (its ambient occlusion), whether rock overhangs it and keeps the rain off, how far
below the lip that sheds water down it, and how high it stands. Under them, rock long exposed wears a rind, darker than
the rock and tinted by what stains it, while a fresh face shows the rock's own colour: a scar where the rind flaked
off a steep face, rock under an overhang that the rain never reaches, a dome's sheet bared when the one above it fell,
a fallen block. A fresh face carries no lichen or streaks and less moss.

- Dust and sand lie on ledges, thickest in hollows and low down.
- Lichen crusts open rock that faces the sky, less where an overhang keeps the rain off, in colonies of grey,
  pale green, sage and orange.
- Moss grows in damp shade: low on the rock, in hollows and cracks, where the rain reaches.
- Streaks start at the lip above a steep face and run straight down it with sharp sides, each fading out at a length
  of its own: desert varnish on dry rock, grey water stains on wet.
- Veins of quartz or calcite are warped sheets through the rock that pinch out, so a vein runs on from one face of
  the rock to the next. Fallen blocks carry none.

How much of each a formation carries depends on its kind: sandstone in a desert carries sand and varnish, granite
carries lichen, moss and veins, limestone moss and dark water streaks. A tor is granite, so it shows no beds. Streaks are in the vertex colour. The other
four are drawn per pixel by `coat` in `DETAIL_WGSL`, from values each vertex carries (`Vertex::cover`), so a lichen's
lacy edge or a vein a centimetre wide is sharp below the mesh cell; an OBJ export carries the vertex colour only.
`--layers` names the layers to draw (`all`, `none`, or a list such as `dust,veins`), and `Formation::with_layers`
does the same in the library. A whaleback dome, bare and then with each layer added in turn, left to right and top to
bottom:

![a dome bare, then with dust, lichen, moss, streaks and veins added](docs/materials.jpg)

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
arguments lists every option. `docs/render.sh` regenerates the pictures on this page but `camera.jpg` and `edges.jpg`.

The default shot is a person's: the eye 1.7 m above the ground, 1.2 formation heights out from the near side
of the rock and its talus (further when the formation would not fit the frame), looking at 45% of its height.
`--az` walks around it, `--zoom` scales the default camera's distance from that near side, and `--eye` with
`--look` place the camera anywhere. The sky deepens overhead and pales toward the horizon, and far ground is hazed
toward the sky's colour.

![a tor from slightly above and further back, the same tor from standing height, and a real tor](docs/camera.jpg)

Left, the earlier default camera: 11° up, aimed at 42% of the formation's height, set back by a formula on its bounding box.
Middle, the default camera now.
Right, [Bowerman's Nose, Dartmoor](https://commons.wikimedia.org/wiki/File:Bowerman%27s_Nose_-_panoramio.jpg)
by Mark A Coleman, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/), cropped; the crop alone is `docs/tor-photo.jpg`.

As a library, without the viewer:

```
outcrop = { git = "https://github.com/bddap-bot/outcrop", default-features = false }
```

`outcrop::DETAIL_WGSL` is the shader code for the fine detail and the layers drawn per pixel, for your own renderer
to include.

## Speed

Generating runs on the CPU. `--seed 3` of each kind at `--voxel 0.15` (15 cm cells; the default is 6 cm), the best of three runs on 16 threads of
a 12-core desktop CPU while other work kept it beyond fully loaded (a load average of 62 to 69 through the run), so an
idle machine is faster than this. Every row here was measured in the same run:

| kind | triangles | field | meshing | shading | total |
|---|---|---|---|---|---|
| butte | 23k | 1.46 s | 2.09 s | 0.81 s | 4.36 s |
| cuesta | 41k | 3.64 s | 3.10 s | 1.72 s | 8.47 s |
| tor | 15k | 1.37 s | 1.13 s | 0.48 s | 2.97 s |
| columns | 49k | 0.97 s | 0.67 s | 0.31 s | 1.95 s |
| arch | 29k | 0.25 s | 0.48 s | 0.19 s | 0.92 s |
| hoodoos | 28k | 0.91 s | 0.42 s | 0.40 s | 1.73 s |
| karst | 49k | 1.46 s | 0.62 s | 0.36 s | 2.44 s |
| dome | 48k | 1.89 s | 0.34 s | 0.34 s | 2.57 s |

At `--voxel 0.08` the same seeds take:

| kind | triangles | total |
|---|---|---|
| butte | 87k | 10.29 s |
| cuesta | 162k | 17.85 s |
| tor | 55k | 5.49 s |
| columns | 184k | 7.81 s |
| arch | 105k | 2.40 s |
| hoodoos | 108k | 4.53 s |
| karst | 208k | 8.12 s |
| dome | 175k | 7.12 s |

Evaluating the field is the slow part: sampling it, then again for the normal at every edge crossing and for shading
each vertex (its normal, its occlusion and the rock above it), a few million evaluations of layered noise per formation.
It is a pure function of position, which is what a GPU compute pass is good at; moving it there
is the next step for speed.

Drawing the mesh is cheap: hoodoos `--seed 2 --voxel 0.08`, 203 thousand triangles, takes 1.2 ms
with its shadow pass and the layers drawn per pixel at 1920×1080 on an RTX 2080. The per-pixel detail is not: it adds
about 5 ms at that size, measured
while the GPU was shared, because every pixel evaluates the relief four times. That is fine on a
desktop and too much for a mobile headset, where the detail belongs in a baked normal map.

## Licence

MIT.
