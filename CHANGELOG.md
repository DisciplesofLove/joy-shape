# Changelog

## Unreleased

- **Picking edges in plain words:** `round` and `chamfer` take edges in plain
  words, for any edge of the body so far:
  - `round the vertical edges 6`
  - `chamfer the top edges 2`
  - `round all edges 1`
  - `round the edges of the front face 3`
  - `round the top front edge 2`
- Inside corners stay sharp. A size too big for a face is refused with
  the largest size that fits.
- **New sample:** `case`. 45 unit tests.

## 0.1.0 (2026-12-26)

This is the first release as its own repo. Before this, Joy Shape was the
`crates/joy-shape` crate inside Joy Create.

- **Language:** plain-words parts with units, `let`, materials, `detail`,
  and problems that give a line, a code and a hint.
- **Shapes:** block (with round or chamfered vertical edges and chamfered
  edges), cylinder, cone, sphere, torus, prism, revolve, thread (with
  `chamfer`), loft, sweep and text (Inter, OFL-1.1).
- **Steps:** add, subtract, intersect, hollow (`open top|bottom`), move,
  turn, scale, mirror (`copy`), color, material. Copies with `around`,
  `grid` and `at`.
- **Engine:** our own BSP booleans (output polygons are split only by the
  other solid's planes), mesh welding with T-junction repair, a flat-face
  merge, and strict closed-solid checks.
- **Output:**
  - .glb (metres, y up);
  - .stl (millimetres, z up);
  - a Joy 3D world object (a .glb standing on its base, plus its add
    command);
  - a four-view software preview PNG.
- **Program:** `joy-shape` checks or makes shapes from a file or stdin. Exit
  codes: 0 made, 1 shape problems, 2 bad command line, 3 file error.
- **Detail:** `light|normal|heavy` can be set from outside the file.
- **Tests:** 41 unit tests and 5 command-line tests.
