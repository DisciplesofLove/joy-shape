# Joy Shape: Joy's own 3D modelling engine

Crate: `crates/joy-shape` · License: Apache-2.0, all our own code · An independent engine

## Why

Agents in Joy need to make ordinary 3D objects from words: a shelf, a sign,
a bracket to print, a part for a listing, a prop for Joy Space. Joy already
builds A.T.O.M's body (`joy-body`) and lets a person draft by hand (CADCraft),
but nothing lets an agent describe a solid object in text, check that it is
sound, and hand over a file.

Joy Shape is an independent, clean-room engine. Other 3D modelling tools,
including the GPL-licensed Forma (now Sculta), were looked at only as
products: their published features and how their programs behave. No
source code from any of them was read for Joy Shape or copied into it,
and none of their files are in this repository.

## Goals

1. **Agent first.** Plain words, few rules, and every problem names a line,
   a short code, what's wrong and what to do (`Problem { line, col, code,
   message, hint }`).
2. **Sound solids.** Every part is checked: closed (no open edges), clean
   edges (each joins exactly two faces), facing out, how many pieces and
   how many holes go through it. `strict` (the default) refuses anything
   that isn't a closed solid, so files are ready to print.
3. **Fits Joy.** Shapes are kept in the data folder as `joy://shape/<id>`,
   their .glb opens in Joy Space like A.T.O.M's bodies do, and A.T.O.M uses
   them through the normal tool pack with the owner's per-call approval.
4. **Light.** Pure Rust, no GPU, no geometry dependencies. It builds in
   seconds and runs on any PC Joy runs on.

## The language

It's our own design, written as lines of plain words. It doesn't follow
any other tool's syntax or keyword names.

```text
// A pipe flange
units mm
let bore = 10
material steel color steel metal 0.9 rough 0.35

part flange in steel
  cylinder radius 40 height 8
  add cylinder radius 18 height 24
  subtract cylinder radius bore height 30
  subtract cylinder radius 4 height 12 around 8 radius 28
```

* **Top lines:** `units`, `let`, `material`, and `part NAME [in MATERIAL]`.
* **Parts are named.** The lines indented under a part build it: the first
  shape makes the body, `add`, `subtract` and `intersect` change it, and
  `move`, `turn`, `scale` and `mirror [copy]` move the whole part. `color` and
  `material` dress it.
* **Shapes:** `block`, `cylinder`, `cone`, `sphere`, `torus`, `prism` (an
  outline pushed up) and `revolve` (a profile spun round z).
* **Edges in plain words:** `round vertical edges 3`, `chamfer vertical edges 2`,
  `chamfer edges 1`.
* **Placing a shape:** `turn`, `move`, then copies with
  `around 8 radius 28`, `grid 4 3 step 20 15` or `at (x,y,z) ...`.
* **Real units:** `12mm`, `4cm`, `1.5in`, `2ft`. Bare numbers are in the
  file's units. `.stl` files are always written in millimetres and `.glb`
  files in metres, so slicers and viewers get true sizes.
* **One spacing rule:** a space starts the next value, so sums are written
  `r*2` or `(r * 2)`. Writing `r * 2` gives a `spaced_sum` problem with that
  hint.

The whole language fits on one page (`joy_shape::GUIDE`), and agents read
it through `shape_language`.

## Geometry core: our own BSP engine

We checked the permissively licensed Rust options on crates.io
(2026-12-25):

| crate | version | license | verdict |
|---|---|---|---|
| csgrs | 0.20.1 | MIT | BSP booleans like ours, but its output isn't welded (we'd still need our own mending), it pulls in nalgebra, geo and parry, and it hasn't had a release since 2025-07. |
| truck-shapeops | 0.4.0 | Apache-2.0 | B-rep NURBS booleans: heavy, slow, and fragile on everyday parts. No release since 2024-09. |
| parry3d | 0.31.1 | Apache-2.0 | Excellent and well kept, but it has no general mesh booleans. Worth adding later for distance and print checks. |
| boolmesh | 0.2.3 | **MPL-2.0** | Robust pure-Rust booleans, but MPL isn't on our allowed list (MIT/Apache/BSD/Zlib). |
| manifold3d / manifold-rs | 0.5.1 / 0.7.0 | Apache-2.0 / MIT-or-Apache | The best boolean correctness, but it wraps the C++ Manifold library: needs a C++ toolchain and cmake, so the build is heavy. It's the fallback if our core falls short. |
| meshopt | 0.7.0 | MIT or Apache-2.0 | FFI to C++ meshoptimizer. Not needed for v1. |

**Choice: our own core** (`csg.rs`, `mesh.rs`, `flat.rs`). It's small and
we can read all of it:

* Solids are convex planar polygons, and booleans run on a BSP tree. The
  tree lives in an arena and is walked with explicit stacks, so a deep tree
  can't overflow the stack. Split pieces keep their parent's exact plane,
  so planes never drift.
* `mesh::weld` merges points closer than the tolerance and mends
  T-junctions by putting every point that lies on an edge into that edge.
  Polygons with extra edge points are filled as fans from their middle, so
  no flat slivers appear. The result is a closed indexed mesh.
* `flat::merge` puts flat faces that booleans cut into pieces back
  together: it traces each flat region's outline (holes too), bridges the
  holes in and re-fills the region by ear clipping, using only points on
  the outline. A region it can't redo cleanly keeps its old triangles. The
  merged mesh is used only if it is still closed and has the same volume.
* Booleans output each solid's own polygons split only by the *other*
  solid's planes (a tree's own splitting stays inside the tree, which only
  answers "inside or outside?"), and polygons clear of the other solid's
  box skip clipping. Same solid as the classic sequence, far fewer pieces:
  the screw's head + thread union went from 49,456 triangles to 3,176.
* Dependencies are `serde`, `serde_json`, `anyhow`, `png` and `ttf-parser`
  (MIT OR Apache-2.0, for 3D text), all already in Joy's lockfile. The whole tree (checked with `cargo tree` and `cargo
  metadata`) is MIT, Apache-2.0, Zlib, 0BSD or Unlicense-or-MIT, plus the
  permissive Unicode-3.0 data license in unicode-ident. Nothing GPL, LGPL,
  AGPL or MPL.

## What it reuses in Joy

* **glTF layout:** the same layout as Avatar Studio's `atom3d::glb` (a root
  node, one node, mesh and material per part, linear colours), so Joy Space
  and outside tools open both alike. `atom3d::glb` builds from a
  `joy_body::Look`, so it can't take a mesh. Joy Shape has its own small
  writer, and the two could later share one.
* **A.T.O.M tools:** these live in Joy Create (crate `joy-shape-atom`), not
  in this repo, so the engine depends on nothing of Joy Create's. They are
  a `joy_cns::ext::ActionPack` like NLP Studio and Neural Builder have, plus an `ExtArea` so A.T.O.M finds it from words like
  "3d print", "stl" or "bracket". `shape_language` and `shape_inspect` are
  Read actions. `shape_make` and `shape_export` write files, so they are
  Change actions and get the owner's usual per-call approval.
* **Data folder:** `<data>/shapes/<id>/` holds `shape.joyshape`,
  `shape.glb`, `preview.png`, `report.json`, `shape.json` and `exports/`.
  The link is `joy://shape/<id>`.
* **Preview:** Joy Space's renderer (`render/joy-space-render`) is wgpu
  compiled to WebAssembly and draws inside the window, so it can't make
  pictures headless. Joy Shape draws its own four-view preview (front,
  right, top, three-quarter) in software. No GPU is needed, and it takes
  milliseconds.

## Tools for agents

| tool | access | what it does |
|---|---|---|
| `shape_language` | Read | The one-page guide. |
| `shape_inspect` | Read | Checks text or a saved shape without saving it: per-part size, volume, holes, pieces, closedness, problems with hints. Can also draw a preview PNG. |
| `shape_make` | Change | Makes the shape and saves it as `joy://shape/<id>`, with its .glb, preview and report. The same name replaces it. |
| `shape_export` | Change | Writes `.stl` (mm) or `.glb` (m) for all parts or some of them, into the shape's exports folder or a folder you name. |

The loop for an agent: read `shape_language`, run `shape_inspect` with a
preview until every part is watertight and looks right, then
`shape_make`, then `shape_export` if a file is wanted.

## The first five samples

Previews: `docs/samples/*.png`. Sources: `crates/joy-shape/samples/*.joyshape`.

| sample | Joy Shape |
|---|---|
| flange | watertight, 9 holes, 880 triangles, ~24 ms |
| shelf | watertight, 3 holes, 72 triangles, ~6 ms |
| sign | plate + brass frame, both watertight (v1 had no lettering; `nameplate` shows text) |
| bolt | hex head, shank, chamfered tip, watertight (threads came in v2: see `screw`) |
| lamp | turned base, stem, hollow cone shade, all watertight |

Times come from release-build test runs and include meshing, the checks and
the flat merge.

## Roadmap

* **v1:** primitives (block, cylinder, cone, sphere, torus, prism,
  revolve), transforms, union/subtract/intersect, round and chamfer
  edges on blocks, copies (around, grid, at), materials, .glb/.stl, a
  preview PNG, strict validity checks, A.T.O.M tools, and joy:// links.
* **v2:**
  * Fewer triangles: round things get sides by their real size, plus a
    `detail low|normal|high` line. The flat merge also drops points that
    booleans left mid-edge. Flange: 4,508 → 880 triangles.
  * `hollow T [open top|bottom]`: walls made without booleans. The
    surface is copied with each corner moved in so every face moves in by
    T (exact on flat faces and sharp edges; gently curved faces follow
    their average direction), then turned inside out and joined by a rim.
  * `loft` through circle/rect/ngon/outline sections. Every section's
    corners are kept.
  * `sweep` an outline along a path, with mitred bends.
  * `thread diameter D length L [pitch P]`: the grid follows the helix,
    so two rows per turn draw the V exactly, and the ends are cut by flat
    planes (no booleans). Metric pitches M2 to M36 are built in.
  * `text "…" size S height H`: Inter (OFL-1.1, already shipped by Joy
    Create) read with ttf-parser.
  * Repeating patterns were already in v1 (`around`, `grid`, `at`).
  * New samples with previews: screw, mug, vase, nameplate.
* **Since v2:**
  * a `joy-shape` command-line program;
  * a Joy 3D world export (`joy3d`);
  * `detail light|normal|heavy` from outside the file (CLI and `shape_export`);
  * `thread ... chamfer`.

* **Picking and rounding (0.2, branch claude/pick-and-round):**
  * `round EDGES R` and `chamfer EDGES C` work on any edge of the body
    so far.
  * EDGES is plain words: `all edges`, `the vertical edges`,
    `the horizontal edges`, `the top edges`, `the edges of the front face`,
    or `the top front edge` (the edge between two faces).
  * Faces are flat regions of the welded solid. "Top" means the outermost
    faces facing that way, and the front faces -y, like the preview's F view.
  * An edge is where two flat faces meet at more than 25°. So a cylinder's
    side facets are not edges, but its rims are.
  * Each edge gets a cutter: the corner region outside a circle that touches
    both faces.
  * Refusals:
    * inside corners stay sharp, and if all the picked edges are inside
      corners, that is a problem;
    * a size that needs half a face or more is refused and gives the largest
      size that would fit;
    * words that don't name edges give a problem with the line and a hint.
  * Limits:
    * corners where three rounded edges meet are pinched, not spherical;
    * a curved rim (made of many short edges) gets one cutter per edge, so
      it is closed but heavy: a mug's lip goes from 768 to about 7,700
      triangles. Joining a rim's cutters into one mitred sweep is the next
      step.
* **Soft shapes (0.3, branch claude/soft-shapes):** distance-field parts
  for living and soft things: `ellipsoid`, `capsule`, `tube`, `lathe`,
  `blend K`, `soften R`, `bend A`, `twist A`, meshed by marching tetrahedra
  and thinned by quadric edge collapse, drawn smooth. 13 soft kits (teddy,
  dog, cat, bird, fish, bush, flower, cushion, beanbag, mushroom, cloud,
  figure, leafy tree; the old tree is now `pine`). Method, limits and
  sources: [SOFT.md](SOFT.md).
* **Surfaces (0.3, branch claude/surfaces):** ten built-in patterns, the
  owner's own pictures and glass on materials, with texture coordinates in
  the .glb and in the preview. See [SURFACES.md](SURFACES.md).
* **Bringing in models (0.3, branch claude/import-models):** .stl, .obj and
  .glb read, repaired and changed by words; `simplify N`; parts marked
  imported. See [IMPORT.md](IMPORT.md).
* **Cut to fit a printer (branch claude/split-to-fit):** fewest flat cuts,
  pegs placed by testing the solid around each spot. See [SPLIT.md](SPLIT.md).
* **Still to do:** rounding inside corners, and picking holes ("the holes")
  and curved faces.
* **v3:** `.3mf` (colours and units for printers) and `.step` export, print
  checks (thin walls, overhangs, a flat base, fits for a chosen printer,
  maybe with parry3d), a Joy Space card that shows a shape, and marketplace
  listings made from a shape.
* **Later:** a Joy Shape page (text on the left, the live preview on the
  right), importing .stl/.obj as shapes, and a manifold3d backend behind a
  feature if the BSP core ever proves too weak.

## Limits to know

* BSP booleans can still leave cracks where faces exactly coincide at odd
  angles. `strict` catches them, and the hint says to lengthen cutters or
  overlap added shapes.
* Curved faces of hard parts are flat facets (`sides` and `detail` control
  how many), and hard parts are flat-shaded. Soft parts are smooth-shaded
  but approximate (see SOFT.md).
* `hollow` works on the whole body so far. On sharply concave shapes
  (thin fins, deep notches) a thick wall can fold. That is refused with
  a problem, not saved. An open top keeps flat faces only.
* Loft sections must be seen whole from their centre (circles,
  rectangles, regular polygons and most hand-drawn outlines are).
* Text uses Latin, Greek and Cyrillic letters from Inter Bold or Regular.
  There are no other fonts yet.
* Rounding every edge (`round edges`) isn't in v1. Use `chamfer edges` or
  `round vertical edges`.
