# Soft shapes

Hard parts in Joy Shape are made with exact booleans on flat faces (see
DESIGN.md). That suits furniture, brackets and boxes. It does not suit a
teddy bear: limbs that melt into a body, an egg-shaped head, a tail that
curls. Soft parts cover those.

## In the language

```text
part bear in fur
  ellipsoid 150 120 170 move 0 0 95
  add sphere radius 62 move 0 0 225 blend 25
  add capsule radius 24 from (55, 0, 140) to (95, -20, 80) blend 15
  add tube radius 16 to 9 path (-40, 0, 40) (-80, 0, 60) (-90, 0, 100) blend 10
```

* New shapes: `ellipsoid W D H`, `capsule radius R height H` or
  `capsule radius R from (x,y,z) to (x,y,z)`, `tube radius R [to R2] path ...`
  (a smooth curve through the points, thinning from R to R2) and
  `lathe (r,z) ...` (a smooth profile spun around z).
* `blend K` on a shape, `add`, `subtract` or `intersect` line melts the two
  together over a distance of about K.
* `soften R` rounds every edge and corner of the part so far.
* `bend A` bends the part along x through A degrees; `twist A` twists it
  around z from bottom to top.
* `mirror`, `move`, `turn`, `scale` and `hollow T [open top]` work on soft
  parts too.
* A part becomes soft at its first soft shape or soft step. A hard part
  before that point is carried along (block, cylinder, cone, sphere, torus,
  prism and revolve each have a soft twin), so `block 80 12 12` then
  `soften 3` works. Text, threads, lofts, sweeps and picked-edge `round`
  have no soft twin; they are refused with a problem that says so.
* Hard parts are untouched: same triangles, same flat shading.

## How it works

1. **A distance field.** Each soft part is a tree whose leaves are exact
   or close signed distance functions (negative inside), after Hart's
   sphere-tracing paper and Quilez's public notes on distance primitives.
   Booleans are min/max of distances; `blend` uses the quadratic smooth
   minimum, which melts two shapes over a band of width K and leaves them
   alone outside it. Moves are kept as an inverse transform and a
   Lipschitz factor so a scaled shape still gives safe distances.
   `bend` and `twist` warp the point before looking it up.
2. **Soften** samples the field on a grid and blurs it (a separable
   Gaussian of radius R). The blurred grid becomes a node of the tree, read
   with trilinear interpolation.
3. **Meshing** is marching tetrahedra (Doi and Koide): the box around the
   part is cut into cubes, each cube into six tetrahedra around its main
   diagonal (the Kuhn / Freudenthal split), so neighbouring cubes cut
   their shared faces the same way and the surface has no cracks. Points
   on the same grid edge are shared, so the result is closed by
   construction. The grid has 64 cells along the longest side at normal
   detail (more for thin features, at most 176).
4. **Thinning** uses quadric error edge collapse (Garland and Heckbert).
   Each collapse is checked so the mesh stays a closed two-manifold: the
   two points must share exactly two neighbours, no triangle may flip or
   become a sliver, and no point may drop below three neighbours. A part
   ends at about 2,500 triangles at normal detail (600 to 12,000 across
   detail settings).
5. **Smooth shading.** Soft parts get a normal per corner: the
   area-weighted average of the faces around that point that bend less
   than 60 degrees from it, in both the preview and the .glb.

Every soft part goes through the same strict closed-solid check as a hard
part.

## Limits

* Soft parts are approximate: sizes come out within about one grid cell
  (under 1% of the part at normal detail) and sharp corners round off a
  little even without `soften`.
* Features thinner than about two grid cells can vanish. Make tiny details
  (eyes, buttons) their own small parts, which get their own grid.
* A soft part costs more time than a hard one: about a tenth of a second
  to a second each at normal detail.
* Hollow soft parts can't be open at the bottom yet.

## Sources

* M. Garland and P. S. Heckbert, "Surface Simplification Using Quadric
  Error Metrics", SIGGRAPH 1997.
* A. Doi and A. Koide, "An Efficient Method of Triangulating
  Equi-Valued Surfaces by Using Tetrahedral Cells", IEICE Transactions,
  1991.
* J. C. Hart, "Sphere Tracing: A Geometric Method for the Antialiased Ray
  Tracing of Implicit Surfaces", The Visual Computer, 1996.
* I. Quilez, public articles on distance functions and smooth minimum
  (iquilezles.org).
* H. W. Kuhn, "Some Combinatorial Lemmas in Topology", 1960 (the cube
  split into six simplices around a diagonal; also called Freudenthal's).

All code here is written from these descriptions; none is copied.
