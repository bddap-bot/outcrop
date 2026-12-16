# How much is a hole worth?

Each heading marks a cut. The quoted lines are the voice track. Hold each last pose for a breath. Amber follows stone, blue follows air and mint marks the boundary.

Every rock the narration describes is on screen while it is described, built up one term at a time: the rock so far, then the same rock with the next term added, in the same camera. Each build-up step is a render from this repository at that point in the construction, beside a slice through the field where the term acts below the surface. The construction, its numbers and its pictures follow [the rock math](../docs/math.md).

## 01 / The hole

Push into the sandstone arch. Let the question sit over the sky.

> How much rock is there in the middle of this hole? None. But ask the function that made this arch, and it gives a positive number, bigger the further I get from the stone. Every rock here is one function like that. Let's build each of them, one term at a time.

## 02 / One line of background

Two circles merge under a smooth minimum; the formula sits beside them. Cut a hole with the smooth maximum.

> The function gives a distance: negative inside stone, positive in air. Take the smaller of two, and shapes join. Round that minimum, and they melt together. Take the larger against a flipped shape, and you cut a hole. That's all the general machinery. Everything else is geology.

## 03 / What a seed decides

Eight formations of one kind step through their forms, palettes and heights in turn. Stretch one in height; the joints stay vertical.

> One number makes a rock. Its remainder after dividing by three, or four for hoodoos, picks the form, by five the colours, by seven how tall it stands. Stretching only the height keeps every joint and cliff vertical. But a stretched field changes faster than distance does, so we scale it back down. Hold on to that rule. It comes back.

## 04 / Beds

The arch's mass, then the bed coordinate drawn as stripes through it, then the soft stripes worn back. Show the formula with the fold and the noise as they are added.

> Sedimentary rock is laid down in beds. So give every point a bed number: its height along a tilted direction, plus a slow fold, plus a little noise. Beds come in runs of hard and soft. A soft bed moves the surface back by its softness to the power one and a half. Mid-hard beds barely move; the soft ones become shelves.

## 05 / The arch

Build the arch: one rounded box, the side lobes melting in, the warp, the oval cut, the soft beds, then pockets and scoops.

> An arch starts as a wall: a rounded box, thinner at the top, with lower lobes blended in. Warp it with noise and it wanders like a real fin. Subtract an oval, softly. Then let the soft beds hollow out where a cellular noise says so, in patches. Honeycomb weathering, tuned by eye against photographs.

## 06 / The butte

Draw the profile in its own plane, step by step down the beds; then sweep it around the plan; then cut the clefts.

> A butte is not a box. It's a profile, drawn in a plane: distance out from the cliff, against bed number. Walk down the beds from the cliff's foot. A soft bed slopes at about thirty degrees. A hard one stands as a short cliff, with a bench on top where the soft bed above has retreated. The field is the distance to that broken line, swept around a rounded rectangle with clefts cut in.

## 07 / Joints and blocks

On a tor: corestones blending, then the two joint sets as staggered grids, then one block's plane cutting only inside its own cell, then the cracks opening.

> Rock breaks along joints: two sets of parallel planes, square to the beds. Shift each bed's joints by a random amount, and the blocks stagger like brickwork. Each block gets one flat face, cut only inside its own cell. So the step between two blocks lands exactly on the joint, and the edges come out sharp. Some joints open into cracks, but only where they meet the surface steeply. A crack along the surface would cut a skin of rock loose.

## 08 / The cuesta

Tip the beds of one box, then cut it along the middle of a bed; the dip slope appears, then the escarpment's blocks.

> Tip the beds, and cut the box along one of them, right through its middle. That cut is the long gentle slope of a cuesta, and it never leaves a sliver of bed thinner than the grid can hold. The other side is the escarpment, where joints and soft beds do the work.

## 09 / The hoodoos

Build the fin, then the spires as rounded rectangles, the necks at the soft beds, the rills, the wall with its slots, the caps.

> Hoodoos are a single fin, cut into spires. Each spire is a rounded rectangle whose width shrinks with height and pulls in at every soft bed, so the whole row necks at the same heights. Rain gets noise stretched twenty times taller than it is wide: vertical rills. Between spires, slots dip to a floor; a few cut nearly to the ground. Then the whole field is multiplied by a third, because the necks make it change faster than distance.

## 10 / The karst

A height map rises as low domes, then blades, then the clefts drop it, then the flutes.

> Limestone dissolves. Here the rock is a height map. Each peak is a blade, stretched along the grain, with straight flanks and a crest ten centimetres wide. Two sets of joints become clefts: near a joint the height drops to a quarter, and climbs back seven times faster than it falls. Then ridged noise flutes every blade.

## 11 / The dome

Peel sheets from the ellipsoid one by one: the stripping decided on the surface, the edges stepping in arcs, the 27° bevel.

> Granite domes shed sheets, like an onion. Here are sixteen, each about twelve centimetres thick. How many have come off is decided on the surface: few on the crown, more down the flanks, plus noise, so the sheets end in arcs. Every broken edge leans back twenty seven degrees. Square, it would leave a crease the mesh turns into teeth.

## 12 / The columns

The flow's plan becomes a Voronoi diagram; the cells rise as columns; the cross joints notch them; drums fall from the edge; the entablature and turf go on top.

> Cooling lava cracks into columns. In plan, that's a Voronoi diagram on a jittered hexagonal grid: uneven polygons. Each column ends at the flow's one top, leans a few degrees, and breaks across at uneven, tilted joints. Near the valley's cut, some columns have lost a drum or three. Over them lies the entablature: faster-cooled rock in thinner, crooked columns.

## 13 / The talus

Measure each point's distance to the rock's foot; raise the cone; ease the toe; drop the pieces, biggest first.

> Rock stands on what has fallen from it. Measure how far each point of the ground is from the rock's foot, and the slope is a cone at the angle of repose, easing into a gentler toe. Then the pieces: a few sizes, each half the last, at most one per cell, the biggest against the cliff, half buried, in the colours of the rock above.

## 14 / Through the hole

Sweep the grid across a block's corner; one vertex lands on the corner. Wipe to the per-pixel grain. Return to the arch and ease through the hole.

> To draw all this, sample the function on a grid and put one vertex per cell where the faces' planes meet, so the corners stay sharp. Anything finer than the grid is drawn per pixel. And that number in the middle of the hole? Because no field ever changes faster than distance, a big enough number rules out a whole block of space. We never build anything there at all.
