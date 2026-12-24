# How much is a hole worth?

Each heading marks a shot; each dissolves into the next. The quoted lines are the voice track, one picture per sentence. Amber follows stone, blue follows air and mint marks the boundary.

Every frame has three parts: the picture, at two thirds of the frame, top left; beside it the step's name and the math it adds; under both, the lines of this repository's code that add it, read from the source when the film is cut, with their file and line numbers. A step is a render from this repository with that term switched on (`render --stage s --terms n`, and `--layers` and `--detail` for the surface), a slice through the field (the [slice tool](../docs/math/slice)) or a diagram drawn by the cut. The construction and its numbers follow [the rock math](../docs/math.md).

**States** lists each shot's pictures in order, as `SHOTS` in `cut.py` names them; every arrow is a change from one state to the next, from the same camera, dissolving over the pause before its sentence.

## 01 / The hole

Push into the sandstone arch. Let the question sit over the sky.

States: the finished arch, pushing in.

> Sample the field at the centre of this arch's opening, and it gives back a positive number — one that grows the further you are from the stone. Every formation in this film is a single signed distance function of position; the mesh and its shading are both derived from it.

## 02 / Fields and operators

A circle's distance field with its zero contour; two discs joined by min, then by the smooth minimum; a hole cut by max against the negated cutter.

States: a disc's distance → min of two discs → smooth min of two discs → a wall minus an oval.

> In rock the field is negative, in air it's positive, and on the surface it's exactly zero; and in a true distance field its gradient is never longer than one. A union is just the minimum of two fields — and to subtract, you take the maximum against the cutter, negated. The polynomial smooth minimum blends the two over a radius k, and where they're equal it leaves a fillet k over four deep. The smooth maximum is the same thing with every sign flipped.

## 03 / What a seed decides

Eight arches, seeds 0 to 7, each labelled with its seed.

States: the eight seeds (the code beside them changes three times).

> The three controls you see first — the form, the palette and the proportion — each come from a SplitMix64 stream of their own, seeded by the seed mixed with the kind and the control, so each varies on its own. Everything else comes from one more stream, seeded by a different mix of the seed. The proportion, sigma, scales only the height: that keeps joints and cliffs vertical, but it steepens the field by up to one over sigma. So wherever sigma is under one, we multiply by it, and the rescaling can't steepen the field — because the mesher's sampling pays for every field that grows faster than distance.

## 04 / Beds

Slices through the arch: the bed coordinate drawn as stripes through its mass, then the soft beds recessed.

States: bed coordinate, soft beds dark → hardness as a two-state chain → the soft beds recessed.

> The bedded kinds all share one scalar field, the bed coordinate: height along a tilted normal, plus a sinusoidal fold, plus twelve centimetres of Perlin noise. Its level sets are the bedding planes. Beds are laid along it, and their hardness is a two-state Markov chain — it switches with probability fifty-five percent per bed. Softness moves the surface inward by rho times softness to the power one and a half; and across each parting it's eased with a smoothstep, so the field never steps. That exponent keeps hard beds within a fifth of rho of flush — so only the soft beds recess, and the hard beds above them stand out as ledges.

## 05 / The arch

The arch built up term by term from one camera.

States: a rounded box → lobes → domain warp → the opening → soft beds → tafoni → scoops → grain and colour.

> The arch's mass is an exact rounded box. Lower lobes join it under a smooth minimum with k of 1.1; each one is tapered by scaling its depth coordinate and dividing the distance by the same factor — a cheap taper that stays close to a bound. A domain warp, two octaves of fBm at 0.22 cycles per metre with 0.9 metres of displacement, makes the fin wander. The opening is an ellipse in the fin's plane, cut with a smooth maximum of k 0.45. The soft beds recess by up to twenty centimetres. Tafoni come from Worley noise: inside soft beds, and inside Perlin patches, the field rises wherever a feature point is near. The larger scoops use the same Worley test at 0.42 cycles per metre — in broad Perlin patches, whatever the bed. And grain adds the last two centimetres of relief.

## 06 / The butte

The butte's mass, then its profile in its own plane in a slice, then the profile swept around the plan, the clefts, the warp and the soft beds.

States: the plan's rectangle cut at the cap → the profile in the (h, b) plane → its steps → its signed distance → swept around the plan → clefts → domain warp → soft beds.

> A butte's mass is a two-dimensional profile, swept around a plan. In plan, the cap rock's pillar is a rounded rectangle, and h is the exact signed distance out from it. Below the cap, the profile steps down bed by bed: a soft bed slopes back at twenty-six to thirty-six degrees; a hard bed stands as a lip, at seventy to eighty-two degrees, over a forty to fifty degree slope; and a hard bed under a soft one carries a bench. The field is the exact distance, in that plane, to the polyline — negative under the cap and inside the profile. Evaluate it at the plan distance h, and it sweeps around the rectangle. Clefts are rectangles, subtracted from the plan before the sweep. The plan point is domain-warped first. And then the soft beds recess, by up to forty centimetres.

## 07 / Joints and blocks

Closer on the butte: the beds as they stand, then each block's face cut inside its own cell, then the cracks opening, then the weathered rock.

States: the beds → block faces, each in its own cell → cracks where joints meet the surface steeply → flutes and grain.

> Two sets of joints cut through the beds: square to the bedding, and nearly square to each other, with each coordinate wandering by a third of a spacing of Perlin noise. Every bed shifts its joints by a hash, so the blocks stagger like brickwork; and a block is just a triple — the bed index, and the two floored joint coordinates. Each block near the surface gets one plane, fitted to the outermost rock of its own cell, and pushed in by a hashed inset. What's removed is the union, over the block and its neighbours, of each cell's region beyond its own plane — so the step between two blocks lies exactly on the joint, and the arêtes come out sharp. Joints open as cracks only where their plane meets the surface steeply; and the crack's floor is the rock's own field, read on the plane. Then weathering: ridged noise, stretched tenfold in height, for flutes, gated off on ledges; and fBm grain, strongest on the soft beds.

## 08 / The tor

The tor built up term by term.

States: slabs of rounded blocks, joints shut → joints open → short fractures → chipped corners → grain, colour and its swell → the finished tor meshed at a 12, a 6 and a 3 cm cell.

> A tor is granite: slabs stacked on sheeting joints, each one whole, or split along its length into two or three rounded boxes. Each block thins toward one end; multiplying by 0.8 times the thinning keeps the divided field under distance. At the mass stage, every block reaches back the three to nine centimetres its joint will open — and the strata stage takes that reach away. Short fractures are planes across a local axis, bounded by a rounded rectangle reaching in from an edge, with a gap that closes inward. Corner chips are half-spaces through a corner or an edge, fifteen to sixty centimetres in. Perlin noise at 0.7 cycles per metre keeps every face from being flat; grain and pits come last. The mesher's cleaning pass fills any air gap a single cell wide — so whether a joint survives depends on the cell. Here's the finished tor at a twelve-centimetre cell. At six. And at three, little more opens.

## 09 / The cuesta

The cuesta built up term by term, seen along its dip.

States: a box with its beds tipped → cut along a bed → domain warp → soft beds → block faces on spread joints → chipped edges → cracks and short fractures → grain and talus.

> A cuesta is a single box, its beds tipped between 0.2 and 1.05 radians, depending on the form. Its dip slope is a cut along one bed's mid-plane — divided by the bed coordinate's steepest slope, so the field stays under distance. Because the cut follows a bed, it never leaves a plate of bed thinner than a cell. The domain warp comes next. The escarpment's soft beds recess by up to 0.35 metres. Its joints are spread: the k-th joint of a set sits up to a fifth of a spacing off its even place, so the blocks run 0.6 to 1.4 spacings wide. Seven blocks in ten chamfer the edge where their face meets a joint or a parting — ten to forty centimetres back along each. Then the joints and short fractures open as cracks. Last come grain and the talus; and no flutes, since they'd notch every bed's lip.

## 10 / The hoodoos

The hoodoos built up term by term.

States: a fin → drawn in at the soft beds → spires narrowing upward → necks at every soft bed → rills → the wall and its slots → caps → the field scaled by 0.35, coloured.

> Hoodoos start as a fin: a stadium in plan, under a smooth-maximum top that drops fifteen percent toward its ends. The strata stage scales its width by one minus nu times softness. The structure stage cuts it into spires — each a rounded rectangle whose half-widths shrink with height: linearly under a cap, quadratically before the caps form. A rounded rectangle, not an ellipse — because its distance grows no faster than its half-widths do. Each spire's width is multiplied by one minus nu times softness, so the whole row necks at the same heights. Rills are ridged noise, stretched twenty times in height, cutting in by 0.6 of the spire's half-width. Below the spires, a wall joins them under a smooth minimum; and slots, cut by a smooth maximum, dip to their floors — a few of them nearly to the ground. Capped spires keep a hard top under a tight smooth maximum, and the cap itself takes no rills; a spire that lost its cap wears to a blunt stub, its soft beds pulled in further and every bedding plane notched. Finally the whole field is multiplied by 0.35, which brings the bed relief and the taper back under the Lipschitz bound.

## 11 / The karst

The finished karst, then built: the low domes, the level grooves, the blades, the clefts, the flutes.

States: the finished karst → low domes → level grooves → blades → clefts → flutes and colour.

> Karst is a height field: y minus h of x and z, divided by one plus the map's steepest slope before its grooves and flutes, so only those outgrow distance. Its peaks are laid out as a forest, a ridge, or a few towers. At the mass stage, only a low dome shows under each peak. The strata stage cuts level grooves from the fractional part of the height — one every 0.77 metres, fading out near the ground. At the structure stage, every peak but a tower's becomes a blade, stretched along the grain, with straight flanks and a crest ten centimetres either side of its line. Two joint sets open clefts on seven planes in ten: the height drops to a quarter at the joint, then climbs back at a slope of seven. And a slope of seven stands at eighty-two degrees. Flutes multiply the height by sharp ridged noise, their crests a third of a metre apart.

## 12 / The dome

The dome built up term by term, with a slice through its flank.

States: an ellipsoid → sixteen sheets, stripped → the flank in a slice: sheet edges → the bevelled edge → the crown's sheet broken into slabs → slabs that slid → long joints → pits, grain and colour.

> The dome starts as an ellipsoid, under the first-order bound: k nought, times k nought minus one, over k one; never more than the distance, and exactly zero on the surface. Its exfoliation skin is sixteen sheets, each fourteen to twenty centimetres thick; and how many have peeled away depends on where the point's foot lands on the ellipsoid. Sheet k ends where that stripping, plus the sheet's own stray noise, crosses k plus a half — so the sheets break in separate arcs. Each broken edge is carried inward along the normal, and leans back forty degrees, so no crease narrower than a cell can form at its foot. The rock is the minimum over all sixteen sheets. On the crown, a thicker sheet lies broken into slabs along the walls of a three-dimensional Voronoi diagram, their joint faces leaning back toward the top. A few slabs have slid down onto the bared face below. One to three vertical joints groove it. Worley pits pock its upper half; and the whole field is multiplied by 0.4.

## 13 / The columns

The finished columns; the flow's plan as a Voronoi diagram in a slice; then built: the flow as one block, the columns rising, the cross joints, the lost drums, the entablature.

States: the finished columns → the plan at 4 m, a Voronoi diagram → the flow as one block → a column on every cell → tilted cross joints → lost drums → the entablature → finished.

> Columnar basalt is one cooled lava flow, cut by a valley. In plan, each column is a cell of a Voronoi diagram, on a hexagonal lattice jittered by 0.42 of a cell — after the point is warped by the columns' lean and a slow bend. The mass stage is the flow as one block: behind the face, and under the flow's top. Then each cell becomes a shaft, four centimetres in from the cell's edge, its edges worn by a smooth minimum of the two nearest edge distances, standing to the flow's one top. Cross joints fall at hashed heights, each tilted up to 0.14 off level, and they notch the column. Near the face, some columns have lost one to three drums; their tops have dropped to a lower cross joint. Over them lies the entablature: thinner, bent columns, from a second Voronoi field. The field is divided by the warp's worst stretch — and that's why columns are the slowest kind to mesh.

## 14 / The talus

Under the butte: the bare rock, the plain cone, the cones gathering, the toe, the lumps, then the pieces, biggest first; last, the tor in its swell.

States: the bare rock, coloured → a cone at the angle of repose → its height wanders and gathers into cones → a gentler toe → lumps → the biggest pieces → two more sizes → the smallest, partly buried → a tor in its swell.

> Every kind but karst stands on talus, built as its own field and joined to the rock by a minimum. A Euclidean distance transform of the rock's footprint gives phi: the distance, in plan, to its foot. The slope is a cone at the angle of repose; its height is H, minus phi times the tangent of that angle. That height wanders with Perlin noise, and gathers into cones about one formation height apart. A smooth maximum eases it into a gentler toe. Two octaves of fBm add lumps. Then the pieces: at most one per grid cell of their own size, jittered, and likelier near the foot and in runs down the slope. Each size is half the last. The field only asks the three by three cells around a point, starting from the least distance any piece outside them could be — so it never steps between cells. The tor, the dome and the arch sit in a low swell of bedrock instead, at twelve to eighteen degrees.

## 15 / The mesh

A grid swept across a block's corner; one vertex lands on the corner. Then a cell that holds two corners of a step, and the arch's mesh as triangles and as normals beside the shaded rock.

States: the grid and its samples → the bounds each kind divides by → the tangent planes → the vertex on the corner → a step's two corners in one cell, its vertex between them, the step a slope → the arch's triangles, then its normals, sliding in over the shaded rock.

> The mesher samples the field on a grid; and it evaluates a block of four cubed cells exactly only where some coarse corner's field, divided by its family's bound L, is under half the block's diagonal — elsewhere, it interpolates. That skip is sound because no family's field grows faster than L times distance: L is proven for columns, talus and ground; for the rest it is measured, set above the steepest the tests found. Each kind divides its field by a bound on its own terms — or multiplies it by a factor found by trial. The caption gives each family's bound, whether it's proven or measured, and the steepest gradient measured near its surface. Dual contouring then takes the Hermite data — each edge crossing, and its normal — and puts the cell's vertex at the minimum of the quadratic error function: the least-squares point of those tangent planes. The solve is regularised toward the mass point: where every plane passes through one point, the vertex goes there, so it lands on the corner; where they disagree, it takes the least error inside its own cell, so rough rock can't throw it out as a spike, and a flat cell keeps its vertex at the mass point. But a cell has one vertex: where a step smaller than a cell puts both its corners in one cell, every crossing faces up, so the vertex sits between the two — and the step becomes a slope. Here's the arch as the mesher leaves it, at a twelve-centimetre cell: its triangles, their normals as colour, and the shaded rock.

## 16 / The surface

The arch from a quarter of the default distance, its surface built from the mesh to the finished rock: the vertex colour, then each layer the fragment shader adds; the coats on a granite tor, where they are strongest.

States: the mesh, uncoloured → bed colour and rind → streaks → per-pixel relief → veins → a granite tor with dust → lichen → moss.

> Colour isn't painted on either: each vertex asks the formation for its colour, and each pixel adds what the mesh is too coarse to hold. A bedded rock takes its base colour from its bed — graded into its neighbours over the outer fifth of each bed, and stained in vertical streaks by the bed above. Long exposure darkens it to a rind, tinted by the kind's stain; while spalled scars, overhangs and fresh breaks keep the rock's own colour. Streaks run down the fall line: their coordinate across the slope comes from the face's horizontal direction, so it stays constant down every fall line — on a dome, or on a cliff. Below the mesh cell, the fragment shader sums eight octaves of value noise into a height, plus laminae along the bed coordinate, and hairline cracks along a noise level set. Each octave is clamped out before its wavelength reaches the pixel's footprint; and the normal comes from tetrahedral finite differences — four taps. Veins are warped planes: each vertex stores its signed distance to the nearest one, in half-widths, so the shader can draw a centimetre-wide vein with sharp walls, antialiased analytically from fwidth. Dust, lichen and moss — here on a granite tor, where they're strongest — are thresholds: each vertex carries a habitat times a noise, minus a constant, and the shader draws the coat wherever that's positive. Lichen's habitat is old, open rock that faces up and out of shelter. Moss's is damp shade: under overhangs, and at the foot.

## 17 / Through the hole

Return to the arch; cut it level with its opening on a plane of the mesher's own grid, through both legs, and show the blocks the mesher skips and samples; then ease through the hole.

States: the finished arch → the grid plane through both legs, the largest sample between them and the ball it rules out → the block grid; a block in the opening whose corners' balls cover it, skipped, then every block the mesher skips → a block at the rock's edge where a corner's ball falls short, split into its cells and sampled at every node, then every node the mesher sampled exactly → the arch's field samples with and without the skip, as the viewer counts them when the film is built → the finished arch, pushing in through the opening; after the last word, the picture grows to fill the frame and the second half dissolves out of it, the music already playing under the last sentence.

> So — what about that number in the middle of the hole? Wherever the field grows no faster than L times distance, a sample that reads d metres proves there's no surface within d over L metres of it. A block's corners each rule out a ball; where every ball reaches half the block's diagonal, together they cover it, and only its corners are sampled. At the rock's edge some corner's ball falls short, and the block is sampled at every node. For this arch at a six-centimetre cell, the viewer counts the samples both ways. And that's what a hole is worth: the mesher never builds anything there at all.

The second half carries no labels: only the rocks and the music.
