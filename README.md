# outcrop

Rock formations generated from a seed, at run time. One number in, one formation out: a mesh with
normals, colour and ambient occlusion, plus the parameters a shader needs to draw grain, laminae
(the thin layers within a bed), hairline cracks, lichen and veins finer than the mesh.

![columns, an arch, hoodoos and karst](docs/modes.jpg)

## Kinds

A seed picks one of eight kinds, or you name one with `--kind`. Each has its own way of forming, and each comes in
three forms (hoodoos and domes four; columns bow out, run straight or bow back), five palettes and a height scaled by 0.72 to 1.3 (see [Variety](#variety)).

### columns

One lava flow that cracked into long polygonal columns of uneven width as it cooled, 0.4 to 1.3 m across by seed, all leaning
the same way, from a couple of degrees to over fifteen, and all ending at the flow's one top. A valley has cut the flow, and the colonnade is the face of the
cut: a ragged plane through the columns. Cross joints at uneven spacing, each tilted a little off level and notched
into the column, break every column into drums set back from each other, so no joint runs on into the next column. A
few columns at the edge have lost one to three drums, in runs, and the drums lie in the rubble at the foot. Over the
colonnade lies the flow's entablature, a tenth to half of the flow's 6.5 to 13.5 m, which cooled faster into thin columns broken
across; its face is set back a few metres from the colonnade's edge, and a thin turf of the plateau's soil crowns it at
the edge, however far the face wanders, deepening back from it.

The face is one valley side. A picture frames 16 to 32 m of it, and the same face of the same columns runs on 18 to 24
m past that each way, out of the picture, bending as the valley does, its rim rising and falling by metres. Its talus
of drums runs along the whole foot as one apron of dark rock grit down to the sand; drums of four sizes, from long
prisms to chips, lie across it and scatter past its toe onto the sand. Far along, the valley side's own slope of rubble
buries the face's ends, and past them the land is a rim of the flow over that slope.

From standing height the pictures show a cliff of jointed columns under one top running out of the picture on both
sides, with the entablature and an even ribbon of turf above and an apron of talus along its foot.

![columns](docs/columns.jpg)

![columns beside a real cliff of them](docs/valley.jpg)

Left, columns seed 6 from the default standing-height camera. Right,
[columnar-jointed trachybasalt at Devils Postpile, California](https://commons.wikimedia.org/wiki/File:Columnar-jointed_trachybasalt_(Postpile_Flow,_Upper_Pleistocene,_82_ka;_Devils_Postpile_National_Monument,_eastern_California,_USA)_16.jpg)
by James St. John, [CC BY 2.0](https://creativecommons.org/licenses/by/2.0/), cropped (`docs/valley-photo.jpg`).

![columns beside a real cliff of them](docs/colonnade.jpg)

Left, columns seed 88 from standing height, close to the foot of its talus. Right,
[Sheepeater Cliff, Yellowstone](https://commons.wikimedia.org/wiki/File:Sheepeater_Cliff,_Yellowstone,_June_21,_2010.jpg)
by A Softer Answer, [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/), cropped
(`docs/columns-photo.jpg`).

### arch

A fin (a thin standing wall) of sandstone with an opening worn through it. Smooth and rounded, with pockets eaten
into the softer beds.

![arch](docs/arch.jpg)

### hoodoos

Soft bedded rock left standing as a fin, then cut down through by widened joints into spires. Most slots between them
are shallow notches over which the fin stays one wall. A few cut down to between a fifth and three tenths of the fin's
height, and there the wall stands as separate posts. Rain runs straight down every face in rills, so the wall and the spires are fluted from top to foot by
vertical gullies; the beds' colours show only faintly under them. Spires differ in width, from squat to thin, and in
height; where they stand free they bulge at the hard beds and narrow at the soft ones. A cap of harder stone shelters
most spires; a spire that lost its cap has worn lower, to a blunt, knobbed stub stacked bed on bed. Some seeds give two fins side by side, some a
single stepped tower under its cap, and some a crown (seed 11 below): a short fin of stocky spires, unevenly spaced and of uneven heights, under caps of
different breadths wider than their necks, some fallen, shoulder to shoulder and grown together below slots cut a third to three fifths of the way down, bulging
and necking with the beds all along the row. Under some slots a window is worn through the row.

![hoodoos](docs/hoodoos.jpg)

![a crown of hoodoos](docs/crown.jpg)

![hoodoos beside real ones](docs/spires.jpg)

Left, hoodoos seed 77 from standing height. Right,
[backlit hoodoos in Bryce Canyon, Utah](https://commons.wikimedia.org/wiki/File:Backlit_hoodoos_-_Bryce_Canyon,_Utah_(26270818442).jpg)
by Jon Gudorf Photography, [CC BY-SA 2.0](https://creativecommons.org/licenses/by-sa/2.0/), cropped
(`docs/hoodoos-photo.jpg`).

### karst

Limestone dissolved by rain into fluted pinnacles and blades, split along its joints.

![karst](docs/karst.jpg)

### butte, cuesta, tor

Rock cut into blocks by joints. Left to right: a butte, steep-sided; a cuesta, tilted rock broken by joints; a tor, a stack of
granite slabs.

![butte, cuesta and tor](docs/jointed.jpg)

A butte is a cliff of hard cap rock standing on the softer beds below it, which have weathered back from under it into a
broad sloping skirt. Down the skirt each hard bed stands as a short cliff at its lip, steeper than the soft beds, with a
bench on it 0.4 to 1.5 m wide where the soft bed above has retreated, so the skirt steps out by metres from the cliff's
foot to the ground. Clefts cut down through the cap along its joints and leave buttresses between them. Seeds give a broad cap, a mesa wider still, or a narrow tower. A bed's colour grades into its neighbours' across a
contact that wanders, and the bed above stains the one below in streaks that fade downward; the beds of the cap are near
one colour.

![a butte beside a real one](docs/butte.jpg)

Left, butte seed 15 from standing height. Right, the photograph credited under [Talus](#talus).

A cuesta's joints do not fall at even spacing: each lies up to a fifth of a spacing off its place, differently in each
bed. Beside them, short fractures run into a block from one of its edges and one of its partings and stop inside it,
shallowing toward their tips, and a block's edge where its face meets a joint or a parting is chipped off 10 to 40 cm
deep.

A tor is granite parted by sheeting joints into slabs, some thin and some thick, stacked in
one pile or two, or spread in a low cluster. Upright joints split some slabs into two blocks and a few into three at uneven places,
each turned and tipped a little off the slab, and the joints between them stand open. Weathering rounded every block on
its own, so the joints show as dark gaps. Each block also thins toward one end, takes short fractures that run in from
its edges and stop inside it, and loses some corners, though from standing height none of that shows.

### dome

Granite that swelled as the rock above it wore away and shed curved sheets parallel to its surface (exfoliation).
A dome is a long whaleback, a round bornhardt, a rounded knob or a sugarloaf taller than it is wide; sunk deep, it
meets the sand at a shallow angle, and sunk little its flanks stand steep from it. Up to two lesser domes grow out of
its flanks, joined to it by saddles. Its skin is sixteen sheets, each 14 to 20 cm thick. How many have come off
follows broad lobes, fewer on the crown than down the flanks, so an outer sheet mostly ends upslope of the one beneath
it, its broken edge facing down the slope like a slate's; where each sheet ends wanders on its own, so they break into
separate pieces whose edges step in low arcs over the dome. Along the crest lies a thicker outer sheet,
broken by cross joints into slabs about 1.7 m across and 13 to 53 cm thick, each its own thickness; the joints
between them stand open, and where the sheet has gone whole slabs are missing, so its edge steps
along the joints. Left to right, seeds 18, 26 and 28: a
whaleback, a dome with a lesser one grown from its flank, and a sugarloaf.

![a whaleback, a dome with a lesser one on its flank, and a sugarloaf](docs/dome.jpg)

![a dome of sheets beside a real one](docs/sheets.jpg)

Left, dome seed 18 from standing height. Right,
[Enchanted Rock, Texas](https://commons.wikimedia.org/wiki/File:Enchanted_Rock_(50753440137).jpg) by G. Lamar,
[CC BY 2.0](https://creativecommons.org/licenses/by/2.0/), cropped (`docs/dome-photo.jpg`). The test
`a_dome_bares_many_thin_sheets_lapped_like_slates` casts rays over seeds 0 to 4 and measures how many separate sheets
each bares, how thin they are beside the dome, where on it their broken edges fall (the low flanks included, where the
dome rises from its swell) and which way the edges face.

## Variety

Without `--kind`, seeds take the kinds in turn: seed 17 is the second kind's seed 2 (17 is 2 × 8 + 1), the same rock
as `--kind cuesta --seed 2`. A kind's form, palette and proportion (how far its height is scaled), and the columns'
bow, are each drawn from a random stream of their own for that kind, independent of each other, of the same seed of
another kind and of everything else. Everything else (how many blocks, spires or blades, and where) is drawn from the
seed's main stream. These are seeds 0 to 35, eight to a row, so each column is one kind:

![seeds 0 to 35](docs/seeds.jpg)

## How it works

Each kind's construction, term by term with its equations and pictures, is in [the rock math](docs/math.md).

A formation is one signed distance field (a function giving any point's distance to the rock's
surface, negative inside), built up in four stages, in the order the rock itself
formed. What a stage does depends on the kind:

![the four stages of a group of hoodoos](docs/stages.jpg)

1. Mass. Simple shapes, blended and for some kinds warped by noise, give the bulk outline.
2. Strata. The bedded kinds (butte, cuesta, arch, hoodoos) are sliced into beds along a tilted,
   gently folded axis; each bed has a hardness, and soft beds weather back further than hard ones.
   A tor's upright joints open between the blocks of a slab.
   Karst gets only faint level ledges. Columns have no beds: this is where their cooling cracks
   appear. A dome's layers are the sheets it sheds.
3. Structure. What breaks the rock up: joints for butte and cuesta, short fractures and broken corners for cuesta and tor, cross joints for columns and the drums lost
   off their tops at the cliff's edge, slots cut down through the fin and rills for hoodoos, blades and clefts for karst, cavities for an arch, joints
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
38°, and 36° to 40° for the columns' drums), banked 38% to 50% of the way up the rock under a cuesta, the share
drawn from the seed; 30% to 42% under columns, whose cliff stands bare above it; under hoodoos 18% to 28%; and under a
butte, whose own soft beds are its slope, 22% to 32%, banked over the foot of the skirt. Tor, dome and
arch stand in their own bedrock, so they rise from a low swell of weathered ground instead: 9% to 16% of their
height, at 12° to 18°, with what broke off them strewn past it. The slope falls away from the rock by how far each point of the ground lies from the rock's
outline, the outline being where the rock stands at any height the slope reaches. Its height rises and falls by up to
30% around the foot and gathers into cones of rubble about one of the rock's heights apart along the
foot. Below a cliff it does not stop at the plain: low on the slope its fall flattens to a third as steep and runs on
about as far again, pieces and all, before it gives out in the sand, so the toe wanders with the cones instead of
meeting the plain on a level line. Loose stones carry on from where it gives out.

The slope is fine debris of the cliff's colours that grades into the plain's sand over the lowest third of its own
height there (under columns, whose grit is dark basalt, over the lowest tenth), further out in spills of grit. In the
standing-height pictures of columns the grit gives out higher on the cones and lower between them. The slope is
studded with fallen pieces in three or four sizes, each half the one before. The biggest are about as big as the
rock's own joint blocks where it has joints (a butte's or cuesta's spacing, a tor's blocks, a dome's slabs) and lie
against the foot; further out there are fewer pieces and only the smaller ones. Their numbers are seeded to gather in
runs down the slope under the chutes that feed them and toward one side of the rock, though in the pictures the spread
still reads fairly even.
Pieces also lodge on the rock itself, on ledges and slopes gentler than 37° with rock rising above them, so a butte's
skirt is strewn with blocks from its cap. Each piece settles into what it landed on, sunk to its own depth, takes the
darkened colour of a point on the rock it fell from, without the pale patches where the cliff's weathered skin
flaked off, and has the shape that
rock breaks into: angular blocks from bedded rock, squared to its joints where it has them, slabs from granite, drums of column on their sides or on end. Karst
stands in its bedrock with nothing fallen.

![a butte on its talus beside a real one, and a tor beside a real one in its ground](docs/talus.jpg)

Left, butte seed 15 and tor seed 75 from the default camera. Right,
[West Mitten Butte, Monument Valley](https://commons.wikimedia.org/wiki/File:West_Mitten_Butte,_Monument_Valley,_Arizona.jpg)
by Christian David, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), and
[Haytor, Dartmoor](https://commons.wikimedia.org/wiki/File:Haytor,_May_2011_2.jpg) by Nilfanion,
[CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/), each cropped to the renders' shape
(`docs/butte-photo.jpg`, `docs/tor-ground-photo.jpg`; every photograph here is listed in `docs/CREDITS.md`).

## Setting

Every render stands the formation in a landscape (`src/setting.rs`, `outcrop::setting`). The floor is sand. Against
the rock's foot it is drifted, deepest at the rock and thinning outward, furthest downwind, so the rock and its talus
go into the ground on a line that wanders up and down the debris rather than stopping on a level one. Below a
butte's, cuesta's or hoodoos' cliff there is no drift: the talus runs out over the sand itself in fans, its small
pieces thinning onto it, and the sand's ridges and hummocks rise only past where they give out. Past the drifts
the sand is cut by the wind into low ridges a few metres apart, over low swells; between the rock and where the
viewer stands lie hummocks a tenth to a quarter of a metre high, which the butte, dome and hoodoos stills do not show. Past where the viewer stands it rises
into hills of the formation's own country rock: soil holds on gentle ground, and slopes and high ground take the
rock's colour, banded where the rock is bedded. Kilometres out, ridges close the view. Loose stones that rolled off the
talus, of many sizes, lie about the floor, broken and weathered as its pieces are (square blocks under a bedded cliff), thickest near the foot and on the same side as the talus's pieces, shifted along
its runs rather than in them, and thinning with distance. Columns are the edge of a larger flow, so their valley side
runs on past them (see [columns](#columns)), and small stones lie thick on its rubble slopes.

The sun stands low by default, 16° up and off to one side of the viewer, so its light rakes the rock and models it.
Sunlight crosses more air the lower the sun is and arrives warmer and dimmer for it. It casts shadows from two maps,
one over the formation and one 3 km across over the land, filtered with a penumbra meant to widen with the distance
from the blocker to the surface it shades, but in the stills the shadows read as mostly hard-edged. Shade is lit by
the sky, blue and from above, and from below by the sunlit sand; the ground near the formation sees less sky where the rock hides
it, which darkens the sand at the foot. Haze thins with height and is blue against the land, so the near
hills separate from the far ones and the far ones from the sky. `--sun-az` and `--sun-el` place the sun, `--fov`
sets the lens, `--haze` the haze and `--cloud` how much of the sky is under cloud.

One still of each kind at 3840×2160, each with its own camera, lens, time of day and weather (`docs/render.sh` lists
them):

![butte, cuesta, tor, columns, arch, hoodoos, karst and dome in their settings](docs/setting.jpg)

[butte](docs/stills/butte.jpg), [cuesta](docs/stills/cuesta.jpg), [tor](docs/stills/tor.jpg),
[columns](docs/stills/columns.jpg), [arch](docs/stills/arch.jpg), [hoodoos](docs/stills/hoodoos.jpg),
[karst](docs/stills/karst.jpg), [dome](docs/stills/dome.jpg).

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
crossings instead.

In butte and cuesta, each block's face is cut only inside the block's own cell between its joints, so the step between two blocks
lies on the joint instead of wherever the grid happened to sample it. A block whose rock is thin across its face or
either joint, a sliver left between a joint and the face or a flag of a thin bed, falls whole with what it held up of
the bed above, so the face steps back to the joint instead of leaving a plate standing proud of the cut
block behind it. Joints run square to the bedding, and a joint cracks
open only where its plane meets the surface at more than 60°, so no crack runs along beneath a face and cuts a block
loose to hover over the gap. Its floor is square to its walls. Partings
do not crack: a soft bed's recess shows them. Where rock broke, the
field rounds nothing: block faces, crack walls, a cuesta's dip slope, the rims of columns and the edges of a dome's
sheets meet in true creases, and the masses of bedded rock are cut square. What stays round is weathering: a soft bed
worn back under a hard one, a tor's blocks (corestones, rounded underground before they were bared) and the arrises of their broken corners, and the blends between masses, which only fill the corners between them. A column's top rises
or sinks from its rim in flat facets. A cuesta's beds are at least 50 cm thick; its dip slope runs along the beds through the middle of one, so it leaves no
plate of a bed thinner than a cell; and its faces carry no flutes, which would notch the lip of every bed they cross.
Where a dome's sheet broke away is decided on its surface and carried inward along the normal, so each broken edge stands
across its sheet rather than as a wedge thinner than a cell. The edge leans 27° back from square to its sheet; a square
edge leaves a crease at its foot that meshes as a row of teeth.
A straight-flanked karst blade stands at its full height for 0.1 m either side of its line, and its flanks fall more
steeply to keep its footprint, so its crest is not a knife edge the break above would take off.

![a butte's cap rim and a cuesta's upper edge, beside a real overhang](docs/lips.jpg)

From standing height: butte seed 15 under its cap rim, cuesta seed 9 at its upper edge, and a sandstone overhang
(`docs/lip-photo.jpg`, credited in [`docs/CREDITS.md`](docs/CREDITS.md)).

The field of butte, cuesta and tor is built not to jump, since a jump shows as a serrated wall or crack floor wherever
the grid happened to sample it. Each bed's cut ends at the top of the bed above it, and every bed near a point is
asked, so the field does not jump where a point crosses into another bed. A bed's softness is eased across its
partings, flutes follow the mass rather than each block, and a crack's depth follows the surface's direction averaged
over a metre, which turns too slowly to jump within a cell. Below 1.2 m inside the rock the field is held at that
depth, so it asks only for the beds, blocks and crack walls within 1.2 m of a point: a crack's floor reads the rock
below it, and one left out that could still matter would make the floor jump. The test
`jointed_fields_ignore_what_lies_past_their_hold` checks that asking out to 4 m instead gives the same field, to the
bit, at points drawn through the rock and just outside it (where the field is at most 0.5), seeds 0 to 4, with at
least 5,000 per kind and stage above the hold. It guards butte and cuesta: a tor's field is its blocks alone and asks
for nothing further off. The talus's pieces of each size lie at most one to a cell of a grid as wide as that size. A point asks only the nine
cells around it, and where no piece in them is nearer than the least distance a piece in any other cell could lie at,
the field takes that distance instead, so the field does not step as the point moves into the next cell. The test below
checks this only for the pieces around butte, cuesta and tor.

Every kind's field states the most it changes per metre, proven from its construction or measured, and the mesher
skips space by that bound: a block of cells whose corner values are all too large, at that bound, for the field to reach
zero inside it is filled in from its corners without asking the field. The bounds and the steepest a dense sampling
found are in [`docs/bounds.tsv`](docs/bounds.tsv). The test `every_field_keeps_its_bound` draws 30,000 points where
the field's value is under 3 for each kind, seed 0 to 2 and stage, and finds none where the field changes faster than
its bound, by central differences over 2 mm or to points 2 mm and 12 mm away, so a step between samples shows too. The
test `skipping_blocks_by_the_bound_loses_no_surface` meshes the same rocks at 15 cm cells (30 cm for columns) with
blocks skipped and with the field asked at every node, and finds the two meshes the same to the bit. Being a sample, a
measured bound bounds how often a steeper place can occur rather than proving there is none; a skipped block whose
corners differ in sign is still contoured, from its corners.

Butte seed 4 from two places, cuesta seed 2, tor seed 0, columns seed 6 and dome seed 0 at `--voxel 0.06`: left at
commit `637d536`, right at the commit that added this picture. The fields of the jointed kinds, columns and dome changed
since, so their blocks and cracks are laid out differently:

![the same close-ups before and after](docs/edges.jpg)

## Fine detail

The mesh stops at its cell size, 6 cm in these pictures. Below that the detail is computed per
pixel, in the fragment shader, from noise in the same world space: grain down to a fraction of a
millimetre, laminae that follow the bedding, pock marks and hairline cracks. It shades as relief
(a perturbed normal and darkened hollows), costs no triangles, and each octave fades out before it
gets smaller than a pixel, so distant rock does not shimmer. A crack opens and closes along its run, deepest where it
is widest, with finer cracks branching off between. A butte's cliff face from about two metres, left the mesh
alone, right with the detail on:

![the same close-up without and with per-pixel detail](docs/detail.jpg)

## Materials

Bare rock is only the start. Five layers lie on it, each placed by what the field says about every vertex: which way
it faces, how open it is to the sky (its ambient occlusion), whether rock overhangs it and keeps the rain off, how far
below the lip that sheds water down it, and how high it stands. Under them, rock long exposed wears a rind, darker than
the rock and tinted by what stains it, while a fresh face shows the rock's own colour: a scar where the rind flaked
off a steep face, a hand to an arm across, rock under an overhang that the rain never reaches, a dome's sheet bared
when the one above it fell, a fallen block. The rind is rougher than a fresh break, and a fresh face carries no lichen
or streaks and less moss.

- Dust and sand lie on ledges, thickest in hollows and low down.
- Lichen crusts open rock that faces the sky, less where an overhang keeps the rain off, grey, pale green, sage and
  orange from afar.
- Moss grows in damp shade: low on the rock, in hollows and cracks, where the rain reaches, as a thin dull olive
  felt the rock shows through; fallen pieces, lying in the open, carry little.
- Streaks start at a lip, or high on a face, and run down its fall line, fading and breaking off at lengths of
  their own: desert varnish on dry rock, grey water stains on wet. A streak keeps its place across the fall line
  however the face curves, so on a dome it follows the fall line instead of crossing it as dashes; in the pictures
  the dome's streaks are still faint, short and broken.
- Veins of quartz or calcite are warped sheets through the rock that pinch out, so a vein runs on from one face of
  the rock to the next, swelling and thinning along its run, its fill milky in places and stained with the rock in
  others. Fallen blocks carry none.

How much of each a formation carries depends on its kind: sandstone in a desert carries sand and varnish, granite
carries lichen, moss and veins, limestone moss and dark water streaks. A tor is granite, so it shows no beds. Streaks are in the vertex colour. The other
four are drawn per pixel by `coat` in `DETAIL_WGSL`, from values each vertex carries (`Vertex::cover`), so a lichen's
lacy edge or a vein a centimetre wide is sharp below the mesh cell; an OBJ export carries the vertex colour only.
Closer than a few metres the layers gain what a hand lens would show (`skin`): a lichen crust stands a millimetre
proud in round colonies, more and wider where there is more lichen, split into areoles over a black under-layer that
shows between them and where colonies meet, with black fruiting discs; colonies of yellow-green,
grey-green, sooty grey, orange and chalky white share a face; dust lodges only in pits, cracks and between grains; a scar where the rind
flaked off steps down by the rind's thickness into shallow dishes of fresh rock; varnish is mottled, thin over grains
and dark where it pooled. Where a scar lies and how much a streak stains come per vertex too (`Vertex::weather`).
`--layers` names the layers to draw (`all`, `none`, or a list such as `dust,veins`), and `Formation::with_layers`
does the same in the library. A whaleback dome, bare and then with each layer added in turn, left to right and top to
bottom:

![a dome bare, then with dust, lichen, moss, streaks and veins added](docs/materials.jpg)

## Run it

Needs Rust nightly with rust-gpu's backend, which `nix-shell` provides. `render` and `fly` draw with
Vulkan and need a driver for it. `gen` only generates and reports timings. Where there is a GPU the field is sampled
on it; `--cpu` samples it on the CPU instead.

```
cargo run --release -- render --kind hoodoos --seed 77 --out rock.png
cargo run --release -- render --kind dome --seed 27 --eye 10,3,4 --look 0,2.5,0
cargo run --release -- gen --kind dome --seed 7 --voxel 0.15 --obj rock.obj
cargo run --release -- gen --kind butte --seed 3 --lods 4 --glb butte.glb
```

`--voxel` is the cell size in metres: 0.06 for close-up detail, 0.15 for a light mesh.
`--stage 1` to `--stage 3` stop the build-up early, as in the picture of the stages. `--pass normals` draws the mesh's
normals as colour and `--pass wire` its triangles' edges over the lit rock. `samples` counts the field samples the
mesher takes skipping blocks and at every node, and says whether the two meshes are the same; `plane` writes one plane
of the mesher's grid as JSON: the field as sampled, which nodes were evaluated exactly, and each block's test. Running it with no
arguments lists every option. `docs/render.sh` regenerates the pictures on this page but `camera.jpg` and `edges.jpg`.

The default shot is a person's: the eye 1.7 m above the ground, 1.2 formation heights out from the near side
of the rock and its talus (further when the formation would not fit the frame), looking at 45% of its height.
`--az` walks around it, `--zoom` scales the default camera's distance from that near side, and `--eye` with
`--look` place the camera anywhere.

![a tor from slightly above and further back, the same tor from standing height, and a real tor](docs/camera.jpg)

Left, the earlier default camera: 11° up, aimed at 42% of the formation's height, set back by a formula on its bounding box.
Middle, the default camera now.
Right, [Bowerman's Nose, Dartmoor](https://commons.wikimedia.org/wiki/File:Bowerman%27s_Nose_-_panoramio.jpg)
by Mark A Coleman, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/), cropped; the crop alone is `docs/tor-photo.jpg`.

As a library, without the viewer, on stable Rust and the CPU alone:

```
outcrop = { git = "https://github.com/bddap-bot/outcrop", default-features = false }
```

The `gpu` feature adds `Gpu`, which `generate` takes as its `Sampler`.

`outcrop::DETAIL_WGSL` is the shader code for the fine detail and the layers drawn per pixel, for your own renderer
to include.

## Speed

The field has one definition, in Rust: rust-gpu compiles the source the CPU runs into the SPIR-V the GPU runs, so a
change to the rock is made once and both evaluate it. A shader written by hand, or generated from a description of the
field, would be a second copy to keep in step or a second language to change the look in.

On the GPU the mesher samples the field on its grid, finds where the surface crosses the grid's edges and the normal
there, measures rock too thin for the grid to hold, and reads the normal and the rock's own field at every vertex, each
step as one batch. Both paths give the same field to within the GPU's rounding: `tests/gpu.rs` compares them at points
through and around every kind, where they agree to a fifth of a millimetre.

Each formation, `--seed 3` at the default 6 cm cell (columns at 10 cm, the cell their pictures use), on 8 threads of an
AMD Ryzen 9 3900X held for the runs and an NVIDIA GeForce RTX 2080, before and after butte and cuesta found the faces of
their joint blocks on the GPU; seconds, from the run whose total is the median of three. `docs/speed.sh` takes the runs
and keeps them, under the command and the commit, in `docs/speed-before.log` and `docs/speed.log`. It fails if a run
sampled the field on the CPU, which happens without a word when the Vulkan loader is not on the library path, or if a
kind's three runs made different numbers of triangles:

| kind | triangles | setup | field | meshing | shading | total |
|---|---|---|---|---|---|---|
| butte | 912k | 2.4 → 0.7 | 2.0 → 2.2 | 1.6 → 1.7 | 0.8 → 0.8 | 6.8 → 5.6 |
| cuesta | 559k | 2.4 → 0.4 | 1.3 → 1.4 | 1.1 → 1.1 | 0.7 → 0.7 | 5.6 → 3.6 |
| tor | 455k | 0.6 → 0.7 | 0.6 → 0.6 | 0.7 → 0.7 | 0.3 → 0.3 | 2.1 → 2.3 |
| columns | 2867k | 0.7 → 0.7 | 6.2 → 7.0 | 8.2 → 8.9 | 3.3 → 3.4 | 18.8 → 20.4 |
| arch | 620k | 0.3 → 0.3 | 1.0 → 1.0 | 0.9 → 0.9 | 0.4 → 0.4 | 2.6 → 2.7 |
| hoodoos | 471k | 0.5 → 0.4 | 0.6 → 0.7 | 0.8 → 0.8 | 0.3 → 0.4 | 2.3 → 2.4 |
| karst | 478k | 0.3 → 0.3 | 0.6 → 0.7 | 1.0 → 1.2 | 0.3 → 0.3 | 2.3 → 2.5 |
| dome | 732k | 0.4 → 0.3 | 0.8 → 0.9 | 1.0 → 1.1 | 1.2 → 1.2 | 3.3 → 3.5 |

Setup includes opening the GPU, and varies by a few tenths of a second from run to run; the total also counts the work
between the steps. The first butte run in each log spent 18 and 13 s in setup, which the medians leave out. The six
kinds this change does not touch run the same code in both logs and are up to 9.4% slower in the second (karst 2.3 to 2.5 s, tor 8.8%, columns 18.8 to
20.4 s): the machine's drift between sessions, which only butte's and cuesta's setup exceeds. Each kind makes the same
number of triangles in the second log as in the first. Butte and cuesta find the face of every joint block before the
field can be sampled; that search is now one pass over each block's samples, which the GPU runs from the same source as
the CPU (a test compares every face of six seeds of each).

A formation takes 2.3 to 5.6 s at the default cell, and columns 20.4 s at 10 cm. The field and meshing steps are most of
every total. The field step samples exactly every node within a block of four cells of where a coarser grid says the
surface may be, 31.2 million samples for a butte whose mesh has 512 thousand vertices, and fills the rest of a grid as
large as the formation's bounds by interpolating. A thinner band, sampled exactly only within blocks of two cells the
surface may cross, was tried and not kept (`docs/band.log`, two runs of each of four kinds). It cut butte's samples to
9.8 million and its field and meshing steps by 0.8 to 1.2 s, but the extra passes it made over the grid cost columns 0.4
to 0.6 s and tor and hoodoos 0.1 to 0.16 s in the same two steps. A net gain of about 1% over those four kinds did not
pay for a second lattice in the mesher's hottest code.

The first run after a build waits while the driver compiles the field. What it compiled is kept in `~/.cache/outcrop/`
for each entry point, so later runs, and every kind a change leaves as it was, start at once.

A one-line change to the field rebuilds in under a minute. `build.rs` compiles the field for the GPU once per entry
point, side by side, each module holding one entry point, which calls its kind's field from one place. From the edit to the first picture
(`cargo build --release`, then one `render` of the kind changed, the same 8 threads held for the runs), before and
after that change; seconds:

| field edited | build | render | total |
|---|---|---|---|
| tor, `src/kinds/tor.rs` | 289 → 38 | 18.0 → 3.7 | 307 → 41 |
| butte, `src/kinds/jointed.rs` | 280 → 38 | 25.0 → 9.6 | 305 → 48 |

The per-pixel detail evaluates the relief four times at every pixel, which a mobile headset cannot spare; the lighter
levels of detail below carry the mesh's own detail in a normal map, but not this relief.

## Levels of detail

`gen --lods 4 --glb rock.glb` writes one glTF binary holding the full mesh and three lighter levels, each with about a
quarter of the triangles of the one before, linked by `MSFT_lod`. Each lighter level is the full mesh cut down by collapsing the
edges whose loss moves the surface least (Garland and Heckbert's quadric error), rather than meshed again on a coarser
grid, because a coarser grid breaks off rock thinner than two of its cells, which took the spire beside this butte's
tower and the notches of its top; and its colour, occlusion and normal
maps are baked from the field itself, each texel moved onto the surface the field defines and shaded there as a vertex
of the full mesh would be. The maps are 2048 texels square for the first lighter level, halved for each after it. The
floor that closes the full mesh under the ground is left out of the lighter levels.

Level k stands in for a grid 2^k times as coarse as the full mesh's, and is meant for where a cell of that grid is four
pixels or fewer across. Butte seed 3 on the full mesh's 6 cm cell, from `docs/lod.sh` (its output
in `docs/lod.log`):

| level | stands in for a cell of | triangles | bytes in the file | maps |
|---|---|---|---|---|
| 0 | 6 cm | 1,883,460 | 108.8 MB | none |
| 1 | 12 cm | 470,864 | 44.8 MB | 2048² |
| 2 | 24 cm | 117,716 | 12.9 MB | 1024² |
| 3 | 48 cm | 29,428 | 3.6 MB | 512² |

The full mesh and the lightest level from 190 m off the formation's axis, the distance the lightest level is meant for in a frame 1000 pixels
tall, each pixel drawn four times as wide:

![the full mesh and the lightest level from 190 m off its axis](docs/lod.jpg)

`render --lod k` draws level k with its maps, and `--from` stands the camera that many metres off the formation's axis.
`--map` sets the first lighter level's map size; too small a map for a level's charts stops the run.

## Path-traced stills

![eight stills, path traced](docs/stills/path-traced.jpg)

Left to right, top to bottom: butte seed 15 lit through a break in a storm over standing rain, columns seed 6 in low
sun over desert shrubs, hoodoos seed 77 against the sun through dust, arch seed 1 over a puddle at sunrise, tor seed 42 under
the moon and the Milky Way beside a lit tent; then close views of lichen colonies on tor seed 42, varnish and cracks on
the butte's cliff, and the sheets near a dome's crest (dome seed 12).

The [stills release](https://github.com/bddap-bot/outcrop/releases/tag/stills) holds them at 3840×2160, path traced:
sunlight and sky light from a physical sky model (or the moon and a night sky of stars and the Milky Way's band),
global illumination, air that thins with height and scatters forward around a low sun, dust or fog lying low, a deck of
cloud that throws its shadows and can break where the sun comes through, sand darkened and glossy after rain and combed
by the wind into ripples, standing water, and depth of field. Three are close views of fine detail; the others stand
people, a tent or plants beside the rock for scale.

`outcrop scene` writes what an offline renderer needs and nothing it must work out again: the formation's mesh, cut
into strips that each get maps of their own, so the rock carries about 160 texels per metre; the land in three rings
around the formation's axis, finest near it; and for a close view a patch, a box of ground in which the rock is meshed
again at a centimetre or so, cut into strips like the rock, and mapped at about 0.6 mm, about a pixel's width at
full size in the close views. Each piece is a PLY mesh with a colour map and a normal
map in world space, both baked from `DETAIL_WGSL`'s `material` (the same function the viewer shades each pixel with)
by drawing the mesh into its own unwrapped charts on the GPU, so grain, laminae, cracks, lichen, moss and veins reach
the path tracer from the one definition. Each chart is projected onto the plane of the triangle it grows from and takes
in only triangles within 40° of it, so no texel is stretched by more than a third. A patch's normal map carries in its
alpha the height `material` gives the surface, a few centimetres either way, and the renderer dices the part of the
patch in frame to a couple of pixels and moves it by that height, so crusts, scars and cracks cast their own shadows.

`stills/render.sh` renders them all, or the ones it is given by name, with the pinned environment in
`stills/shell.nix`: it exports each scene, fetches the plants and people (`stills/assets.json` lists each with its
page, author and licence, all CC0), and builds each still's scene (`stills/shots.py`: the formation, camera and lens,
sun, sky, air, cloud, water, and what stands about: walkers bent out of a base mesh's rest pose, a dome tent on its
poles and guy lines) in an open-source path tracer on the CPU. Each still is rendered in
batches of samples with seeds of their own, and every batch is kept as it finishes, so a run stopped part way goes on
from where it stopped; the batches' mean is denoised with its albedo and normals and written through a filmic view
transform. A still takes about half an hour on 16 cores. `SCALE=0.25 MAP=2048 BATCHES=1 stills/render.sh` makes quick
previews to settle light and framing.

## Licence

MIT.
