# The rock math

How each kind of rock is built, term by term, as the code has it. It assumes you know signed
distance fields, smooth blends and noise; the one paragraph of background is the notation below. Every slice and
build-up here is drawn from this repository by [`math/render.sh`](math/render.sh).

**Reading the pictures.** A slice is a plane through `Formation::eval`, the finished field the mesher sees: stone is
amber (darker deeper in), air is blue with a contour every 25 cm, and the surface is the mint line. A short mint line in open air is where the field
comes near zero without crossing it, or a sliver thinner than the mesher keeps. A build-up is the
viewer stopped after each of the four stages (`render --stage 1` to `4`) at a 15 cm cell (25 cm for columns), uncoloured
until the last; the last stands further back because the talus widens the formation. The pictures use butte seed 15, cuesta 0, tor 42,
hoodoos 77, arch 1, karst 89, dome 27 and columns 6.

**Notation.** $f < 0$ is rock. $\mathrm{smin}_k(a,b) = b + (a-b)h - k\,h(1-h)$ with $h = \mathrm{clamp}(\tfrac12 +
\tfrac{b-a}{2k}, 0, 1)$ is the polynomial smooth minimum, and $\mathrm{smax}_k(a,b) = -\mathrm{smin}_k(-a,-b)$.
$\mathrm{rect}$ and $\mathrm{rbox}$ are the exact rounded rectangle and box. $N(p)$ is gradient (Perlin) noise in
$[-1,1]$; $\mathrm{fbm}$ sums octaves at half amplitude and 2.03× frequency; $\mathrm{ridged}$ sums
$(1-|N|)^2$ at 2.1× frequency, so its maxima are sharp crests; $W(p)$ is the distance to the nearest of one random
point per unit cell (Worley); $V(q)$ is a 2D Voronoi cell on a jittered hexagonal lattice, with $e$, the distance to
its nearest edge. $S(a,b,x)$ is smoothstep. Every random choice is a uniform draw $U(a,b)$ from a SplitMix64 stream
seeded by the seed, or a hash of integer coordinates, so the same seed gives the same rock.

## What a seed decides

A kind's form, its palette and its proportion $\sigma \sim U(0.72, 1.3)$ (and the columns' bow) are each drawn from a
SplitMix64 stream of their own, seeded by $s$ mixed with a constant per kind and control, so each varies on its own
and the same $s$ of two kinds chooses apart. Most of the rest comes from the seed's main stream. The proportion $\sigma$ stretches only the height:

```math
f(p) = \min(\sigma, 1)\; f_{\text{kind}}\!\left(x, \tfrac{y}{\sigma}, z\right)
```

Joints and cliffs stay vertical. The factor $\min(\sigma,1)$ is there because squashing a field makes it change faster
than distance, and the mesher relies on it not doing that (see [the mesh pass](#the-mesh-pass)).

Last, every kind is buried: $f \leftarrow \max(f, -(y + 0.5))$, so the rock is closed half a metre under the floor.

## The four stages

Every kind answers `carve(p, stage)` and adds terms stage by stage, in the order rock forms: **mass** (the outline),
**strata** (beds, or what plays their part), **structure** (what breaks it) and **weathering** (grain, then talus).
Within a stage `render --terms n` keeps only its first $n$ terms, in the order each kind below adds them; the film's
build-ups step through them one at a time.
Each kind below shows its build-up and slices of the terms that make it.

## Shared layers

### Strata and hardness

The bedded kinds share one bed coordinate, a tilted plane with a fold and a little noise:

```math
b(p) = p\cdot\hat n + A\sin\!\big(\omega\, p\cdot\hat d\big) + 0.12\,N(0.35\,p)
```

$\hat n$ is tilted from vertical by the kind's dip at a random azimuth, $A = U(0, 0.5)$ m, $\omega = U(0.2, 0.5)$ rad/m
and $\hat d$ a random horizontal direction. Beds are laid from $b = -24$ to $16$ m, each $U(t_0, t_1)$ thick (per kind:
0.3–1.3 m for a butte, 0.5–1.2 m for a cuesta, 0.25–0.9 m for an arch, 0.4–1.1 m for hoodoos).
Hardness comes in runs: each bed flips from hard to soft with probability 0.55, a hard bed draws $U(0.65,1)$ and a soft
one $U(0, 0.4)$. Softness is $1 - \text{hardness}$.

A bed's softness moves the surface back into the rock by a recess, and the recess is eased across each parting with a smoothstep
over a band $w$ so the field has no step there (a step would mesh as a serrated wall):

```math
r(p) = \rho \cdot \mathrm{soft}\big(b(p)\big)^{1.5}
```

$\rho$ is 0.4 m for a butte, 0.35 m for a cuesta, 0.2 m for an arch. The power 1.5 keeps the hard beds, at most
0.35 soft, within a fifth of $\rho$ of flush, so only the soft ones pull back and the hard beds over them stand out. Hoodoos scale width instead (below). The bed colour is the
palette's first colour lerped 55% toward a random one of its three, scaled by $U(0.88,1.1)(0.85+0.3\,\text{hardness})$:
hard beds are lighter. Colour grades into the neighbour over the outer 20% of a bed, and the bed above stains the one
below in streaks, $S(0.1,0.6,N(2.2x,0.12y,2.2z))\,e^{-\Delta/\ell}$, where $\Delta$ is depth under the contact and the
stretched noise makes the streaks vertical. A hack tuned by eye: the 0.12 and 0.35 in $b$, the 0.55 run probability.

### Joints

Butte and cuesta are cut by two joint sets, square to the bedding as in rock bedded before it tilted, and near
square to each other: set normals at azimuths $a_0$ and $a_0 + 90° \pm 6°$, each projected off $\hat n$. Each set has a
spacing $U$ per kind (1.4–3.0 m butte, 1.4–2.8 m cuesta). The joint coordinate in bed $i$ is

```math
s_j(p) = \frac{p\cdot\hat n_j}{\lambda_j} + 0.35\,N(0.22\,p) + h_j(i)
```

where $h_j(i)\in[0,1)$ is a hash of the bed: each bed's joints are shifted, so the blocks are staggered like brickwork
and no joint runs straight through the cliff. A block is the triple $(i, \lfloor s_0\rfloor, \lfloor s_1\rfloor)$.

**Block faces.** Each block that reaches within 0.4 m of the surface gets a flat face: a plane whose normal is the
rock's outward gradient at the block's centre plus a hashed jitter of 0.15, placed to touch the outermost rock of the
block's own cell (found by sampling the cell on a 12×9×9 grid and bisecting outward), then pushed in by

```math
\text{inset} = 0.12 + (\delta - 0.12)\,u, \qquad \delta = \min\!\big(\delta_{\text{kind}}, \tfrac{\text{bed}}{3}\big), \quad u \sim \text{hash}
```

with $\delta_{\text{kind}}$ 0.25 m (butte), 0.3 m (cuesta). A block whose sampled rock spans less than 0.5 m along
its face's normal or either joint's, or that no sample finds, is a sliver left between a joint and the face or a flag of
a thin bed: cut back, it would leave a plate beside the cut block behind it or a skin on the bed below, so it falls
whole, with what it held up of the bed above ($\text{removed}_c = \text{outside}_c$), and its joints and partings
are the face. What is removed is the union over the block and
the neighbours within reach (8 to 24, more where joints are close) of "this cell, beyond its plane":

```math
\text{removed}(p) = \min_{c}\ \max\big(\text{outside}_c(p),\ -[(p - t_c)\cdot\hat g_c + \text{inset}_c]\big), \qquad f \leftarrow \max(f, -\text{removed})
```

Because each plane only acts inside its own cell, the step between two blocks lies exactly on the joint. A block's cut
runs on through the bed above it (a fracture does not stop at a parting), and the field below 1.2 m inside the rock is
clamped to −1.2, so a point needs to ask only the beds and blocks within 1.2 m. This is what gives flat faces and crisp
arêtes; nothing about it is rounded.

**Cracks.** A fraction $U(0.45, 0.8)$ of joint planes (hashed per bed and plane) open as cracks of half-width
$0.07 + 0.3\,g\,(0.5+u)$ with $g = U(0.05, 0.09)$:

```math
\text{open} = \min\Big(\text{gap} - |a|,\ f_{\text{solid}}(p - \hat n_j a) + 0.6\cdot S(0.3, 1.2, y)\cdot \gamma,\ \text{in-bed}\Big), \qquad f \leftarrow \max(f, \text{open})
```

$a$ is the signed distance to the joint plane. The floor is the rock's own field read on the plane plus a depth, so the
floor is square to the walls. $\gamma$ is 0 where the plane meets the surface at less than 60° and 1 where it is steep
(the surface's direction is the mass gradient averaged over a metre): a crack never runs along under a face and cuts
a skin of rock loose. The ground term shallows cracks near the floor so no block is cut off from it. The 0.14 m
minimum width is not geology: it is two cells of the default 6 cm grid, so a crack never closes at one sample and
opens at the next.

**Weathering on jointed rock.**

```math
f \mathrel{+}= \alpha\,\mathrm{ridged}(1.1x, 0.12y, 1.1z)\,S(0.3,1.5,y)\,\upsilon \;+\; 0.015(0.6+0.8\,\mathrm{soft})\,\mathrm{fbm}(3p) \;+\; 0.12\,\mathrm{soft}\,S(0.35,0.7,N(1.7p))
```

The first term is flutes: noise stretched tenfold in height makes vertical grooves; $\upsilon$ is 0 on faces within 32°
of level and 1 on walls, so ledges stay flat. $\alpha$ is 0.22 m (butte) and 0 for a cuesta, whose flutes
would notch every bed's lip. The second is grain, coarsest on soft beds; its finest octave spans a few cells, since
anything finer could only alias. The third pits soft beds where noise peaks. All three are tuned by eye.

### Talus

Every kind but karst sheds a slope of debris, built as its own field and joined by $\min$.

**Footprint.** On a 25 cm grid a node is rock if the mass is rock at any of four heights up the talus; a Euclidean
distance transform gives $\phi(q)$, the distance in plan to the rock's foot. The talus height is $H = \text{tallest}
\cdot U(h_0,h_1)$ and its slope $m = \tan U(\theta_0,\theta_1)$. The surface is a cone that eases into a gentler toe:

```math
z_{\text{cone}} = H\,w(q) - m\,\phi, \qquad z_{\text{toe}} = H\,w(q) - m\,(\phi - \ell(q)), \qquad z = \mathrm{smax}_{0.25H}\big(z_{\text{cone}},\ \min(0.35\,z_{\text{toe}},\ z_{\text{toe}} + 0.4)\big)
```

$w = 1 + 0.3\,N(0.18q) + c\,N(1.2q/h)$, with $h$ the formation's height, makes the height wander around the foot and
gather into cones about a height apart ($c$ is 0.35 under
cliffs, 0.3 in a swell and 0.6 under columns); $\ell = H\,(a\,(1 + 0.6\,N(0.15q))/m + 4.5\,\lambda\,N(0.035q))$ pushes the toe and the pieces out: $a$ (1 below
a butte's, cuesta's or hoodoos' cliff, 0 in a swell or under columns) by a cone's run on average, further in fans about 7 m apart and less between them, so from about half its
height the slope flattens to a third as steep and runs on into the plain instead of meeting it in a line; $\lambda$
(0.6 under columns, else 0) in lobes. The grit grades into the plain's sand
where $u - (0.8 + 2c)\,\tau\,\mathrm{fbm}(0.35p)$ runs from $1 - \tau$ to $1 + \tau\,(1 - a)/2$, so an apron's toe is the plain's sand,, $u = 1 - z/(H w)$ being how
far down the slope's own height a point lies and $\tau$ 0.35, or 0.1 under columns. The slab's field is $(y - z + 0.04\,\mathrm{fbm}(2p))/k$, with $k$ the steepest the cone and its lumps can get
($\sqrt{1 + (\sqrt2 m + \text{wander})^2} + 0.3$, since the interpolated distance transform can steepen to $\sqrt2$).

**Pieces.** Three or four sizes, each half the last. The coarsest cell is 2.6 joint spacings where the kind has joints
(the mean of a butte's or cuesta's two sets, a tor's median block width, a dome's slab spacing), otherwise 0.3× the
formation's height (clamped to 1.4–3 m; for drums, 4.4 column widths). Each
size has at most one piece per cell of its own size, jittered ±0.35 cell. A piece exists with a probability that falls
with $t = (\phi - \ell)/\max((1 + 0.6a)\,\text{spread}, 1.5\,\text{cell})$ (the biggest near the foot, the small ones further out)
times a drift $(0.2 + 1.3\,\mathrm{smoothstep}(-0.25, 0.3, N_c + 0.25 N_p))\,(1 - s + s\,\tfrac{1 + \hat q\cdot d}{2})$:
$\hat q$ is the unit direction from the axis to the piece, $N_c$ noise of that direction and of $\phi$, six times longer
down the slope than across, so pieces lie in runs under chutes; $N_p$ adds patches; $s$ (0.35 under cliffs, 0.4 in a
swell) gathers them toward a seeded direction $d$. Within the footprint a piece lodges on the rock instead, where the
rock's top, found on a 0.5 m grid by marching down the mass's field, is gentler than 37° and some rock within 0.45 of
the formation's height across stands at least 0.15 of its height higher; it takes $t = 0$ and the top's slope. A block is a box with edges rounded by 0.12 of its smallest half, turned square to the rock's joints where it has them (a butte's or cuesta's first set, a hoodoo fin's run) give or take 14°, a granite piece a flat slab (0.85), a basalt piece a
hexagonal prism; each is tilted to the slope's normal, then sunk by a hashed share of its height, and takes the colour
of a random point on the rock above the foot, darkened to about 0.61–0.83 of it. The field asks only the 3×3 cells around $p$ and floors the answer at
the least distance any further piece could be, so it does not step as $p$ crosses a cell. The talus field is
$\mathrm{smin}_{0.04}(\text{slab}, \text{pieces})$. Its terms follow the rock's own in the weathering stage, from the third: the plain cone ($w = 1$, no toe), the
wander and cones, the toe, the lumps, then the pieces a size at a time, biggest first.

| kind | height (share of the rock) | slope | pieces |
|---|---|---|---|
| butte | 22–32% (over the foot of its soft beds) | 32–38° | blocks, 4 sizes |
| cuesta | 38–50% | 32–38° | blocks, 4 sizes |
| hoodoos | 18–28% | 32–38° | blocks, 4 sizes |
| columns | 30–42% | 36–40° | drums, 4 sizes |
| tor, dome | 9–16% (a swell of bedrock) | 12–18° | slabs, 3 sizes |
| arch | 9–16% | 12–18° | blocks, 3 sizes |

### Cover

What lies on the rock is colour, not shape, and is decided per vertex from the field: its normal $n$, its occlusion
$\kappa$, its shelter (how much of three points 0.4, 1.2 and 2.5 m overhead is rock) and its lip (how far up the face,
walking inside the rock, until it leaves). The rind darkens long-exposed rock toward the stain's hue,
$c\,(\text{stain}/\overline{\text{stain}})^{1/4}\,0.85$, and roughens it: the per-pixel grain is $1 + 0.8\,\text{old}$
times the kind's. A fresh face (on a steep face, a spalled patch where $\mathrm{fbm}$ of a warped $1.8p$ passes 0.3, or
rock out of the rain; a newly bared dome sheet) shows the rock's own colour, brightened by up to 1.25.
Streaks are lerped toward the stain where the face, its normal $\bar n$ read over a metre, slopes more than about 23°
($S(0.93, 0.65, \bar n_y)$), is rained on and old. Across the fall line a streak is placed by
$q = (R\,\hat h_x,\ \hat h^\perp\!\cdot p_{xz},\ R\,\hat h_z)$, where $\hat h$ is the horizontal direction $\bar n$
faces and $R$ 0.3 of the widest horizontal span of the formation's padded bounds, at most 2.5 m: on a dome $\hat h^\perp\!\cdot p_{xz}$ is constant down each fall line and $\hat h$
turns around the dome, on a cliff $\hat h$ is constant and $\hat h^\perp\!\cdot p_{xz}$ slides along it, so $q$ does not
change down the fall line on either. A streak is fed either from its lip, within a run of 1.5–5.5 m set by
$N(0.9q)$, or from high on the face, starting at $(0.6 + 0.4N(0.5q))$ of the rock's height and running down
$(0.45 + 0.4N(0.7q))$ of it; $\delta \in [0, 1]$ is how far down it is, each source's fraction of its own run weighed by
how much it feeds the streak there. The stripe is
$S(0.06 + 0.25\delta, 0.2 + 0.25\delta, N(2.6q) + 0.5N(7q) + 0.15N(0.4q))$, times $(1 - 0.6\delta)$ and a strength
$0.45 + 0.55\,S(-0.4, 0.4, N(3.1q))$ of its own, so it is darkest and widest where it starts and thins and pales as it
falls; it breaks where a noise of $q$ and height falls low. Dust, lichen and moss are
thresholds the shader draws per pixel; each is a habitat times a noise:

```math
\begin{aligned}
\text{dust} &= D\cdot\text{ledge}\,(0.45 + 0.9(1-\text{open}) + 0.3\,\text{low}) \cdots - 0.42\\
\text{lichen} &= L\cdot\text{old}\cdot\text{open}\cdot S(-0.45, 0.35, n_y)\,S(0, 0.8, y)(1 - 0.7\,\text{shelter})\,(0.45 + 0.6N(0.45p)) + 0.35\,\text{crusts} - 0.6\\
\text{moss} &= M\cdot(1-\text{open})(1.2 + 0.8\,\text{low} + 0.3\,\text{ledge})\,(0.35\text{ on a fallen piece})\cdot\text{rained} \cdots - 0.6
\end{aligned}
```

Veins are $\mathrm{round}(V\,U(2,6))$ warped planes, $V$ per kind (none on hoodoos or arches, up to six on karst and domes, two on a tor), each pinching out where a noise falls and swelling between 0.3 and 1.7 of its width along its run, its fill 8% to 25% of the way from the rock's colour to milky white by a slow noise and the rock along its walls up to 12% darker; the vertex stores the signed
distance in half-widths so the shader can draw a vein a centimetre wide with sharp walls. The thresholds and weights
are all by eye, against photographs. [`materials.jpg`](materials.jpg) shows the layers added one at a time.

### The mesh pass

**Sampling.** The field is evaluated on a grid every 4 cells; a 4×4×4 block is sampled at full resolution only if one
of its corners has $|f| < L \cdot 2\sqrt3\,\text{cell}$, and elsewhere is interpolated. Every point of a block lies
within $2\sqrt3$ cells of a corner, so where $|\nabla f| \le L$ no surface lies in a block skipped. $L$ is the kind's
bound ([`bounds.tsv`](bounds.tsv)), the greater of its body's, its talus's and the ground's 1: proven where the
construction bounds it, measured where summing each term's steepest slope would give a far looser bound than sampling
finds. A skipped block whose corners differ in sign is still contoured, from its corners. Hoodoos multiply their field
by 0.35, a dome by 0.4, karst by $1/(1 + \text{steepest slope})$, and columns divide theirs by the sum of their terms'
slopes, which keeps $L$ at 1 for columns and at most 2.2 for these others; a lower $L$ meshes faster.

**Cleaning to the grid.** A node whose two neighbours along an axis are both on the other side is flipped (a crack or a
sheet thinner than a cell would mesh as holes or flakes). Rock tapering sharper than 55°, found by chords through the
rock along the 13 grid directions, ends in a flat break where it is two cells thick; a spire, thin in two directions
about a near-vertical axis, is kept.

**Dual contouring.** Each sign-changing edge's crossing is found by four steps of false position (a crease makes the
field non-linear along the edge), and its normal by a gradient 0.01 cells away, so it sees only its own face. The
cell's vertex minimises a quadratic error held to the mean $\bar c$ of its $m$ crossings,

```math
E_\lambda(x) = \sum_{i=1}^{m} (\hat n_i\cdot(x - q_i))^2 + \lambda\, m\, \lVert x - \bar c\rVert^2
```

so a flat cell keeps its vertex central. It is solved first with $\lambda = 0.01$ and no bounds: if every plane passes
within 0.04 cells of that point, and it lies at most half a cell outside, the vertex takes it. Otherwise the planes
disagree or meet too far off, and the vertex is the minimum of $E_{0.06}$ inside the cell: the stronger pull keeps rough
faces from throwing neighbouring vertices across each other. It is found by descending one
coordinate at a time, each clamped to the cell. Faces around
a vertex are grouped by normal (within 37°) and each group gets its own vertex: arêtes shade hard. Pieces that touch
neither the ground nor rock that does are dropped.

**Shading.** The normal is the field's gradient. Occlusion reads the field as distance along the normal:

```math
\kappa = \mathrm{clamp}\Big(1 - 1.4\sum_{k=1}^{3} 0.6^{\,k-1}\max\big(0,\ 0.2k - f(p + 0.2k\,\hat n)/\text{slope}\big),\ 0.15,\ 1\Big)
```

where "slope" undoes the kind's scale-down. [`edges.jpg`](edges.jpg) compares the mesher before and after the sharp
features.

### Per-pixel detail

Below the 6 cm cell, `detail.wgsl` builds a height $h$ in metres at each fragment and lights the perturbed normal:

```math
h = \sum_{i=0}^{7} 0.008\cdot 0.6^i\,\gamma\,\kappa_i\,(v(9\cdot 2.17^i p) - \tfrac12) + \lambda\sum_{f\in\{9,31,83\}} a_f\,\kappa_f\,(v_1(f\,\tilde b) - \tfrac12) - \text{pocks} - \text{cracks} + \text{grains} + \text{facets}
```

$v$ is value noise, $\gamma$ the vertex's grain and $\lambda$ its lamination, $\tilde b = b + 0.03(v(2.3p) - \tfrac12)$ the
bed coordinate wobbled by a few centimetres, so laminae follow the beds but are not ruled lines. Hairline cracks run
along the level set $v(q) = \tfrac12$ of a slow, warped noise, gated to some stretches. Each octave fades by
$\kappa_f = 1 - S(0.2, 0.5, f\cdot\text{pixel})$ before its wavelength reaches a pixel, so distant rock does not
shimmer. Rock breaks along planes, so facets are a mosaic of tilted planes: over the 27 cells around $x$, with jittered
sites $s_c$, tilts $\tau_c \in [-\tfrac12, \tfrac12]^3$ and offsets $o_c \in [-0.3, 0.3]$,
$F(x) = \sum_c w_c\,((x - s_c)\cdot\tau_c + o_c) / \sum_c w_c$, $w_c = e^{-12|x - s_c|}$, so creases between facets are
rounded. With $\phi = v(6p) - \tfrac12$ per axis, the flakes are $0.006\,\gamma\,\kappa_{32}\,F((p + 0.04\phi)\odot(14, 22,
14))$ and the chips $0.0018\,\gamma\,\kappa_{110}\,F((p + 0.01\phi)\odot(55, 75, 55) + 13)$. Mineral grains are the Voronoi
cells of $420p + 2\phi$, about 2.4 mm across, each with its value $\iota$: $\gamma\,\kappa_{420}(0.00022\,S(0, 0.3, F_2 -
F_1) + 0.00018(\iota - \tfrac12))$, grooved between neighbours. The gradient comes from four taps on a tetrahedron, and
the normal is $\mathrm{normalize}(n - 1.6(g - n(g\cdot n)))$. The hollows, $\bar h$ the mean height without the facets,
scale the albedo by $\mathrm{clamp}(1.04 + 30\bar h, 0.75, 1.2)$, and each grain scales it by $1 + \gamma\,\kappa_{420}\,\mu$,
$\mu = -0.55$ for $\iota < 0.08$ (a few dark), $0.3$ for $\iota > 0.85$ (a few pale), else $0.25(\iota - \tfrac12)$. [`detail.jpg`](detail.jpg) shows a cliff without and with it.

Where a pixel spans under 3 mm (fading in from 1.5 mm) lichen is colonies: Voronoi cells of $9p$ warped by $0.25v(30p) +
0.06v(140p)$, a colony started in a cell where a hash is under $1.1c - 0.05$, $c = S(-0.45, 0.35, \text{the vertex's lichen})$, reaching
$(0.1 + 0.5c)(0.55 + 0.9u)$ cell units from its site, so more and wider colonies where the vertex carries more lichen;
$r = (\text{reach} - F_1)/9 + 0.004$ is how far in from its edge, in metres. Its crust is areoles, cells of a pitch each colony draws between $185p$
and $420p$, scattered as islands at the rim, each standing 0.2 to 1 mm on a 0.25 mm base. A black under-layer shows between areoles, where two colonies meet ($F_2 - F_1 < 0.05$) and in fruiting
discs in 12% of the cells of $420p$, fading in from $r = 6$ to 14 mm. Each kind's colour is desaturated 25% toward its
luminance. Dust is $S(0, 0.12, \text{dust} + 0.3\,\text{lace} -
60\bar h)$ from afar and, blended in by $\kappa_{60}$, $S(0, 0.12, \text{dust} + 0.3\,\text{lace})\,S(0.003, 0.0045,
-\bar h)$ close up, $\text{lace}$ the edges' lacy noise: grit lodged only in pits, cracks and between grains.

## Butte

![butte build-up](math/butte-build.jpg)

![butte slices](math/butte.jpg)

A butte is not boxes: its mass is a 2D profile swept around a plan. In plan there is one pillar of cap rock, a rounded
rectangle turned at random (half sizes and cliff height by form: plain 2.2–3.4 × 1.6–2.6 m with a 4–5.5 m cliff, broad
4.5–6 × 3–4 m with 2.6–3.6 m, tall 1.4–2 × 1.2–1.7 m with 5–7 m), with 3–6 clefts (6–10 for broad) cut into its sides
by $h = \max(\mathrm{rect}_\text{pillar}, -\min_\text{slot}\mathrm{rect}_\text{slot})$, and with probability 0.55 (0.3
for broad) a free spire beside it, lower by 10–35% of the cliff. $h$ is the distance out from the plan.

The profile lives in the plane $(h, b)$, $b = p\cdot\hat n$ the bed coordinate without its noise (the cap's
beds are unfolded). From the cliff's foot it steps down, bed by bed:

```
contact ← the parting at or above the drawn contact; every bed above it is made hard and near one colour, and no bed folds
for each bed below, down to b = −2:
    if the bed above was soft and this one is hard:  bench out U(0.4, 1.5) m, dropping 10–25% of that
    if hard:  a lip U(0.25, 0.6) m tall at U(70°, 82°)
    then slope to the bed's bottom at U(26°, 36°) if soft, U(40°, 50°) if hard
```

The field is the distance in that plane to the polyline from the cap's corner down the steps, negative where
$b \le \text{top}$ and $h \le \text{out}(b)$, and the smallest over the pillars. A soft bed retreats behind a bench on
the hard one under it, so the skirt steps out by metres and reads as a profile even in silhouette (left slice). The
plan point is warped first by 2-octave noise of amplitude 0.5–1 m at 0.18–0.3 cycles/m. Soft beds of the skirt get no
block cuts (they are mantled by their own debris), the cap gets the joints and flutes of the shared layers (middle and
right), and the talus banks 22–32% up, over the skirt's foot. A seed changes the form, the plan's turn, the
clefts and spire, the bed sequence (and so every bench and lip), and the joints.

## Cuesta

![cuesta build-up](math/cuesta-build.jpg)

![cuesta slices](math/cuesta.jpg)

A cuesta is one box (half sizes by form; turned ±0.3 rad), with beds dipping at $U(0.35, 0.6)$ rad for the plain form,
$U(0.2, 0.32)$ for broad and $U(0.85, 1.05)$ for tall, cut by its dip slope:

```math
f = \max\Big(\mathrm{rbox}(p_w),\ \frac{b(p) - b^*}{|\nabla b|_{\max}}\Big)
```

$b^*$ is the middle of the bed at 60% of the box's half height. The cut follows a bed, through its middle, so the
slope is one bed surface and leaves no plate of bed thinner than a cell; dividing by $b$'s greatest slope keeps the
field from steepening. The escarpment is the box's other side, where the soft beds recess (left), the joints cut blocks
(middle) and the talus banks 38–50% up (right). Its beds are at least 0.5 m thick and it takes no flutes.

Its joints are spread: in each bed the $k$-th joint of a set lies at $k + 0.4\,(\mathrm{hash}(k) - 0.5)$ along the
even coordinate, so blocks run 0.6 to 1.4 spacings wide, and distances to joints are measured in the even coordinate,
which does not jump where it crosses one. For each joint set, half the blocks take a short fracture beside a joint: a plane at 35–65% of
the block across the set, running in from one edge 30–70% of the way across the other set and in from one parting
35–75% of the bed, and shallowing to nothing over its last 0.8 m. Seven draws in ten ask a block to chip the edge where its face
meets a joint or a parting not parallel to the face (the planes' nominal directions decide, so a block chips the same
edge wherever it is asked), and fewer than that show a chip: rock within $c = U(0.1, 0.4)$ of both is removed,
$\tfrac12(e + \delta - c) < 0$ with $e$ the distance in from the edge and $\delta$ the depth under the face. A seed
changes the form, the dip's direction and angle, the beds and the joints.

## Tor

![tor build-up](math/tor-build.jpg)

![tor slices](math/tor.jpg)

A tor is granite parted into slabs by near-level sheeting joints and into blocks by upright ones, each block weathered
round on its own. A stack starts 0.35 m into the ground; each slab is a rounded box of half height $U(0.3, 0.5)$
(40%) or $U(0.55, 1.0)$, half width $w$ shrinking by $U(0.75, 1.05)$ per slab (never under 1 m) and half depth
$\min(U(0.9, 1.6), 1.2w)$, turned within ±0.2 rad of its stack, resting 0.2 m into the slab below. The pair form is two
stacks of 4–6 and 3–5 side by side, the tall form one stack of 5–7, the broad form a low cluster of 5–7 stacks, three slabs in the middle one and one or two in each of the others.
A slab is split along its length into two (45%) or three (15%) blocks at cuts jittered ±0.3 of an even share, kept
whole if a block would be under 0.9 m wide; each block of a split shrinks back 3–9 cm from its neighbour, is tipped
±0.03 rad and turned ±0.06, and thins toward one end at $t = U(-0.08, 0.08)$ per metre:

```math
f_i = 0.8\,\min(\tau, 1)\,\mathrm{rbox}\big(q_x,\ q_y/\tau,\ q_z\big),\qquad \tau = 1 - t\,\mathrm{clamp}(q_x, \pm h_x)
```

with $q$ the point in the block's frame and the rounding $U(0.25, 0.5)$ of its least half size, at least 15 cm. The tor is
$\min_i f_i$ over the warped point, plus $0.09\,\mathrm{perlin}(0.7p)$ so no face is flat. At the mass stage the
upright joints are closed (each block reaches its 3–9 cm back); the strata stage opens them. The structure stage breaks
each block further: 1–5 chips, planes $n\cdot q = c$ through a corner or edge (normal of random signs, one component
dropped 40% of the time) set 15–60 cm in from the rounded corner, each met by $\mathrm{smax}_{0.06}$ so its arris is
rounded, and in 65% of blocks one or two short fractures, a
plane across a local axis bounded by a rounded rectangle that reaches in 30–70% and 40–90% of the block from one of its
edges, whose gap is widest at the face and closes inward and toward the tip. Where two blocks meet, a joint groove
5 cm wide at the surface reaches 8 cm in: with $d$ the nearest block's field and $d'$ the second-nearest's, $d \leftarrow
\max\big(d,\ \min(\tfrac12(0.05 - (d' - d)),\ d + 0.08)\big)$. Grain and pits come last. It is granite,
so its colour is one palette colour mottled, with no beds, and it stands in a swell of its own bedrock. A seed changes
the form, every slab's size, turn, split and the breaks of every block.

## Hoodoos

![hoodoos build-up](math/hoodoos-build.jpg)

![hoodoos along the fin](math/hoodoos.jpg)

![hoodoos across the fin and in plan](math/hoodoos-across.jpg)

Hoodoos are one fin cut into spires. The fin is a slab, $\mathrm{smax}_{0.6}(\mathrm{rect}(a, (L, W)),\ y - H(1 -
0.15\,e^2))$ with $e$ the position along it from $-1$ to $1$, so it is a little lower at its ends; its axis may bow by
up to a quarter of its half length. Its length is the sum of its spires' stretches, each $2W\,U(0.6, 1.5)$.

The fin's field at the structure stage is

```math
f = \mathrm{smax}_{0.15}\Big(\mathrm{smin}_{0.5}\big(\mathrm{smin}_{0.4}(\text{spires}),\ \text{wall}\big),\ -\text{opening}\Big)
```

**A spire** is a rounded rectangle whose half widths shrink with height and beds:

```math
w(y) = \underbrace{(1 - 0.2t)}_{\text{capped}}\ \text{or}\ \underbrace{(1 - 0.7t^2)}_{\text{before caps}}\ \cdot\ \big(1 - \chi\,\nu\,\mathrm{soft}(y)(1 - 0.5\,\text{cap})\big)\ \cdot\ \big(1 + (b - 1)\,\text{cap}\big)\ \cdot\ (1 + 0.14\,N),\qquad t = y/H_s
```

$\nu = U(0.38, 0.5)$ (up to 0.6 for a crown or tower) is the neck: a soft bed pulls every spire in at the same height, so they bulge and neck together
along the row (across slice), each by its own pinch $\chi \in [0.85, 1.1]$. $N$ is read around the spire's axis at
$0.45y$. The axis leans: the spire is centred at $(a_s, 0) + \vec\ell y$, $\vec\ell$ within $\pm0.04$ m per metre up along the fin and across it; $\chi$ and $\vec\ell$ are hashed from the spire's phase. A rounded rectangle, not an ellipse, because its distance grows no faster than its half
widths do. The top is $\mathrm{smax}$ with $y - H_s$ (k 0.35 under a cap, 0.8 before the caps form). Once the caps form, a spire that
lost its cap is a worn stub: its width is $\max(1 - 0.7t^2,\ 1 - 0.3t)\,\max\big(0.3,\ 1 - (1 + 0.4o)\,\chi\,\nu\,\mathrm{soft}(y) - 0.15\,o\,\pi\big)\,(1 + 0.14\,N)$,
where the parting $\pi$ is 1 on a contact between beds (where their colours meet) and fades out 0.2 m from it, and
$o = S(0.25H_s, 0.45H_s, y)$ is how far it stands in the open, about where its talus gives way, so above that it
stands as a stack of its beds; its top, $0.6N$ uneven, is rounded by $\mathrm{smax}$ with k $\max(0.3,\ 0.7\,h_{\min})$, $h_{\min}$ its
lesser half width in metres. 75% of spires keep a cap; a capped spire stands at 0.8–1 of the fin (0.88–1 in a crown), a worn one at 0.6–0.85.
Each cap's breadth $b$ is $U(1, 1.35)$ of its spire's width ($U(1, 1.3)$ in a crown).
Rills are $\mathrm{ridged}(1.1x, 0.05y, 1.1z)$, stretched twenty times in height so they run straight down, cutting in
by $0.6\,w\,\text{rills}$ except on the cap.

**The wall** below the spires is a slab whose top dips to each slot's floor and climbs at $U(0.8, 2.5)$ toward the
spires either side, no higher than their shoulders; under each slot a Gaussian gully draws its faces in by 15–35%. Its
soft beds retreat 1.4 times further than a spire's, since a broad face stands in the weather longer.

**The slots** between spires cut the fin through above a floor, $\mathrm{smax}_{0.3}(|a - a_s| - w_s,\ \text{floor} -
y)$. Most are notches: the floor is the lower spire's top less 5–45% of it. One per fin, and more toward the ends
($0.15 + 0.4e^4$), cuts down to 20–30% of the fin, and there the wall stands as separate posts.

The **crown** form is a short fin of stocky spires (stretch 0.7–1.45 of the fin's width, girth 1.0–1.15 of their stretch, so
they touch) with slots cut 30–58% down; below each slot's floor a join term widens each spire toward its neighbour over about two metres, and some of
the slots get a window worn through under them. The **tower** is a single spire. **Fins** are two fins, the back one
lower. The whole field is multiplied by 0.35, which is a blunt fix: bed relief and taper make it change faster than
distance, and 0.35 is the factor that keeps it under. A seed changes the form, the number and stretch of spires, which
keep caps and how broad each is, every spire's lean and pinch, every slot's depth and width, the neck, and the beds.

## Arch

![arch build-up](math/arch-build.jpg)

![arch slices](math/arch.jpg)

An arch is a fin with a hole. The fin is a rounded box (half sizes by form: span 4.6–6.6 × 2.8–4.2 × 0.9–1.5 m, tall
3.4–4.2 × 4.4–5.4 × 1–1.4 m, bridge 7–8.5 × 2.3–2.8 × 1.4–2 m) with up to two lower side lobes, joined by
$\mathrm{smin}_{1.1}$. Each lobe thins upward: its depth is divided by $\tau = 1 + 0.35\,S(-h_y, h_y, y)$ and the
distance divided by $\tau$, a cheap taper that stays a lower bound. The whole is warped by 0.9 m of noise at 0.22
cycles/m, which is what makes the fin wander.

The opening is an ellipse in the fin's plane, subtracted with a soft edge:

```math
f \leftarrow \mathrm{smax}_{0.45}\big(f,\ (1 - k)\,\min(r_x, r_y)\big), \qquad k = \Big\|\Big(\frac{x - c_x}{r_x}, \frac{y - c_y}{r_y}\Big)\Big\|
```

Its width is 42–60% of the fin (40–50% for the tall form), and its top leaves a span of at least 1.3 m, because the
cavities below can eat a third of a metre from each side. With probability 0.35 a smaller window goes through one leg, if the leg is wide enough.
Beds recess by $0.2\,\mathrm{soft}^{1.5}$ (middle). Then two kinds of hollow:

```math
f \mathrel{+}= 0.3\,c\,\mathrm{soft}\cdot S(-0.05, 0.3, N(0.35p))\cdot S\big(0.55, 0.15, W(1.5x, 2.3y, 1.5z)\big) + 0.28\,S(0.5, 0.1, W(0.42p))\,S(0.1, 0.4, N(0.2p))
```

The first is honeycomb pockets: near a Worley point the field rises (air), only in soft beds and only in patches. The
second is a few large scoops anywhere. Both are by eye. A seed changes the form, the lobes, the opening's place and
size, the window, the beds and where the pockets fall.

## Karst

![karst build-up](math/karst-build.jpg)

![karst slices](math/karst.jpg)

![karst in plan](math/karst-plan.jpg)

Karst is a height map, $f = (y - h(x,z))\cdot\mu$, with $\mu = 1/(1 + s_\text{max})$, $s_\text{max}$ the map's steepest slope, which
leaves out the flutes and the bedding grooves, where the field grows faster than distance; there are two factors, one for the low domes before the blades and one for the blades and clefts after. Peaks are laid by form: a forest of 20–35 in a disc, a ridge of 20–29 along a line, or 4–7 round
towers. Each peak is stretched along the grain direction and falls across it:

```math
h_\text{peak} = H\,\max\big(0,\ 1 - \alpha^2 - \beta\big), \quad \alpha = \frac{\text{along}}{R\,\text{stretch}}, \quad \beta = \frac{\max(0, |\text{across}| - 0.1)}{R - 0.1}\ \text{(a blade)}\ \text{or}\ \Big(\frac{\text{across}}{R}\Big)^2\ \text{(a tower)}
```

so a blade's flank is straight and its crest stands 0.1 m either side of its line, not a knife edge. At the mass stage
only a low dome under each peak shows (left). At the structure stage $h = \max(h, 0.3\,\text{dome})\cdot(0.7 +
0.6\,\mathrm{ridged}(0.45q))$, then two joint sets (one along the grain, one across it) open clefts on 70% of their
planes:

```math
h \leftarrow \min\big(h,\ 0.25h + 7\,\max(0, d_\text{cleft} - 0.04)\big)
```

A cleft drops the surface to a quarter of its height within a few centimetres of the joint, and the floor rises at
slope 7 away from it: walls nearly vertical. Flutes multiply $h$ by $0.72 + 0.28\,\mathrm{ridged}(3.4q)/0.75$, sharp
crests a third of a metre apart running down every blade (right; plan view below). Level grooves come from the strata
stage, $0.02\,\max\big(1 - S(0, 0.08, u),\ S(0.96, 1, u)\big)\,S(0.1, 0.5, y)$ with $u = \mathrm{frac}(1.3y + 0.2N)$, one every 0.77 m,
each floor rising over 3 cm out of the band above it so the field has no step where $u$ wraps: their even spacing is a
known weakness. They fade out over a band that starts 0.07 to 0.13 m and ends 0.36 to 0.65 m above the ground, by seed, where the rock flattens into it: a groove there would
cut the foot's edge into teeth standing on the sand.
Karst stands in its bedrock with no talus. A seed changes the form, the peaks' places, heights and widths, the grain,
the joint spacings and which joints open.

## Dome

![dome build-up](math/dome-build.jpg)

![dome slices](math/dome.jpg)

![a dome's flank close up](math/dome-sheets.jpg)

A dome is an ellipsoid (radii about 10 × 4.2 × 5.5 m for a whaleback, 7 × 4.6 × 6.5 m for a bornhardt, 5.5 × 5 × 5.3 m
for a knob, 5 × 6.6 × 4.7 m for a sugarloaf) sunk into the ground by a share of its height (25–45% for a whaleback,
10–25% for a bornhardt, 12–22% for a knob, 5–15% for a sugarloaf) and warped by 0.7 m at 0.12 cycles/m. The distance
is the usual bound $k_0(k_0 - 1)/k_1$ with $k_0 = \|q/r\|$, $k_1 = \|q/r^2\|$, exact on the surface. Up to two lesser
ellipsoids join it by a smooth minimum of reach 1.6 m, each 0.6–0.95 of the way out along its own direction, standing
0.4–0.8 of its height, 0.5–0.8 of its width and at least 3 m in every radius, curved gently enough to hold the
sheets that come off it.

Its skin is sixteen sheets of thickness $t = U(0.14, 0.2)$ m: sheet $k$'s outer face is $m(p) + kt$. How many have come
off is decided on the surface, at $s = p - \hat\nabla m\,m(p)$, the point's foot on the ellipsoid:

```math
e(s) = c + (F - c)\,S\Big(0.8, 0, \frac{s_y - c_y}{r_y}\Big) + 4N(0.09s) + 2N(0.25s)
```

$c = U(0, 1.5)$ sheets gone on the crown, $F = U(3.5, 6)$ on the flanks, held 1.5 under the most that may go: an outer sheet mostly ends upslope of the one
beneath it, its broken edge facing down like a slate's. Sheet $k$ ends where $e + \text{stray}_k(s) - k - \tfrac12$
crosses zero, $\text{stray}_k = 2\big(0.7N(0.4s) + 0.15(1 - 2|N(0.8s)|) + 0.15N(1.6s)\big)$ being its own noise of up
to two sheets, so the sheets break in separate arcs rather than contour lines, kinked where the second term creases and
notched by the third. With $\beta = e + \text{stray}_k - k - \tfrac12$ and its surface slope $|\nabla\beta|$, measured across
0.4 m so it turns slowly where $\text{stray}_k$ creases, each sheet contributes

```math
\text{shell}_k = \max\Big(m + kt,\ \frac{\mathrm{clamp}\big(0.6\,\beta/\mathrm{clamp}(|\nabla\beta|, 0.5, 4), -0.8, 0.8\big) + 0.5\max(m + kt, -t)}{\sqrt{1.25}}\Big)
```

and the rock is $\min_k \text{shell}_k$ over all sixteen. The first term is the sheet's face;
the second is its broken edge, carried inward along the normal so it stands across the sheet, and leaning back by
$\arctan(0.5/0.6) = 40°$, because a square edge leaves a crease at its foot that meshes as a row of teeth. The edge's
term is held within ±0.8 m: further off it is the stripping extrapolated, which changes faster than distance, and the
rock's shape never uses it there.

At the structure stage a thicker outer sheet lies on the crown, broken into slabs. Cross joints are the
walls of the Voronoi cells of $s/1.7$ in the dome's turned frame, so slabs run about 1.7 m across; with $a$ the cell of
$s$ and $j$ the distance in metres in from its nearest wall, slab $a$ of thickness $T_a$ over the sheeted rock $d$ is

```math
\text{slab}_a = \max\Big(d - T_a,\ \frac{0.04 - j + 0.2\,\mathrm{clamp}(d, 0, T_a)}{\sqrt{1.04}}\Big)
```

a block whose joint faces stand 4 cm off the wall at its foot and lean back toward its top, and the rock is
$\min(d, \text{slab}_a, \beta)$ with $\beta = \max\big((0.04 + j)/\sqrt{1.04},\ d - 1.4T\big)$, a bound on the
distance to every neighbour's slab that meets $a$'s at the wall, so the field stays whole across the joint. A
cell keeps its slab when $S(h_0 - 0.15, h_0 + 0.25, u)\,S(0.7, 0.92, n_y)(1 + 0.8N(0.12x)) > 0.3 + 0.6\,\mathrm{hash}$,
with $x$ its cell's centre, $u$ that centre's height as a share of the dome's, $n_y$ the upward part of the mass's
normal there and $h_0 = U(0.62, 0.78)$: the sheet holds on the crown and where the dome is gentle, thins in patches
down the shoulders and ends whole slabs at a time. A kept slab is $T_a = T(0.6 + 0.8\,\mathrm{hash})$
thick, $T = U(0.22, 0.38)$ m, so neighbours stand at different heights. A few slid slabs lie lower down: rounded
boxes 0.6–1.6 × 0.6–1.4 m and 70–120% of $T$ thick on the face bared below at heights $u = 0.35$ to $h_0 - 0.05$,
turned at random about its normal and tipped 0.02–0.1 rad. Then one to three
vertical joints groove it ($+0.22\,S(0.9, 0, |\text{distance to plane}|)$), weathering pits pock its upper half
($+0.16$ near Worley points above 55% of its height), and the whole is multiplied by 0.4 to keep it under distance. A
sheet bared deeper than the stripping around it is fresh and shows paler rock. A seed changes the form, how deep it is sunk, its lobes, the turn,
the sheet thickness, how much is stripped where, every sheet's edge, the slabs, and the joints.

## Columns

![columns build-up](math/columns-build.jpg)

![columns across the face](math/columns.jpg)

![columns in plan](math/columns-plan.jpg)

Columns are one cooled lava flow cut by a valley. In plan, a point is warped by the columns' lean and a slow bend and
divided by the column width $\omega = U(0.4, 1.3)$ m; the column is its Voronoi cell on a hexagonal lattice jittered
by 0.42 of a cell, which gives irregular polygons of uneven width, and $e$ is the distance to the cell's nearest edge:

```math
q' = \frac{(x,z) + \vec\ell\,y + 0.4\,(N_1, N_2)(0.11p)}{\omega}
```

The lean $\vec\ell$ is 0.03–0.3, along the face and back into it (columns leaning out over the valley would have
fallen). A column's shaft is

```math
f_\text{col} = \max\big(0.04 + \sigma - \tilde e,\ \ y - T_\text{tilted} - \text{crown}\big)
```

The gap 0.04 m opens the cracks between columns. $\tilde e = \mathrm{smin}_r(e\,\omega,\ e_2\,\omega)$ wears the
edges round: $e_2$ is the distance to the second nearest edge, and $r = \omega\,(0.08 + 0.37u)(0.75 + 0.5N(1.7p))$, $u$
hashed per column, so each edge is set back by up to $r/4$, unevenly up its length; in the pictures the edges read only
slightly softened, with dark slots between columns. Cross joints fall at uneven heights, $(k + 0.45(2u_k - 1))\lambda -
o$ with $\lambda$ hashed per column between the drum spacings, each tilted up to 0.14 off level so no joint lines up
with its neighbour's. Each drum $m$ is set back by $\iota_m$ (up to 0.12 m) and notched at its joints by
$\max(0, 0.09 - 0.6\,d_\text{joint})$; past its joints its set-back runs on falling 0.6 per metre, and
$\sigma = \max_m(\cdot)$ over the drum and two either side, so a drum set back further than the next meets it in a bevel
rather than a step. The top rises or sinks from the rim as a low pyramid on the cell (the
crown term: at the centre it sinks up to 2.4 cm or rises up to 3.6 cm), so the rim is the only crease.

The flow's top is one surface: $T = T_0 + \text{fall}\cdot u + \text{swell}(u) - 2\,\mathrm{ease}(\text{margin}, 4) +
0.15\,N(0.2q)$, with $\mathrm{ease}$ a parabola that runs on as its tangent, so the flow rolls over at its margins. The
face is the plane the valley cut: a point's distance behind it is its distance back from a line, bowed by form (out as
a spur, straight, or back into a bay), curled back into the hill near its ends, and broken by 0.45 m of noise. A column
whose site is within 1.2–1.8 widths of the face may have lost one to three drums, in runs where the face is most
broken: its top drops to the cross joint below. Inland the tops differ only by up to 0.12 m, a pavement.

The columns appear at the strata stage, which for this kind is where the cooling cracks open; the structure stage adds
the cross joints and the lost drums. Below the lower of two neighbouring tops the crack between them closes, $0.14 + 0.168\,\omega$ m down (21–36 cm),
so it shows only at the tops and where a column stands beside air: at the face (top slice) and where the flow's top
dips through the plane behind it (plan). Each crack's fill is reckoned alike from both its cells: it reaches as far
from its edge as a crack opens, and stops 4 cm short of every other edge, measured by half how much further than the
nearest site the next nearest lies, so the field agrees across every edge.

The flow is 6.5–13.5 m thick, and its upper 10–50% is the entablature, its top undulating by
$0.2N(0.15q) + 0.13N(0.43q) + 0.07N(1.1q)$, its face set back past every column that may have lost
drums, broken into thinner Voronoi columns (0.8 the width) that bend over a shorter run, with cross fractures every 1.5–3.5 of their
widths. A thin turf crowns it, deepening back from the edge. In the slice across the face the
entablature stands as a shell over closed slits; whether those enclosed gaps cost meshing time is not yet measured. The field is divided by the worst stretch of the warp,
lean, tilts and the edges' wandering rounding (at weathering, plus the slopes of the grain and roughness) so it stays
under distance; that division is what makes columns the slowest kind to mesh. The valley
side the face is cut in runs on past the picture as land rather than rock (`country_top`), and the talus is drums of
four sizes. A seed changes the face's direction and bow, the width, lean, drum spacing, which columns lost drums, the
flow's and the entablature's thickness, and the climate (dry or wet coats).
