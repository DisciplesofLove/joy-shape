# Joy Shape

A 3D modelling engine for agents. You write objects as plain lines of
named parts, and Joy Shape turns them into closed solids:

- it checks them, with problems that name the line and say how to fix them;
- it draws a four-view preview picture without a GPU;
- it writes .glb (metres, y up), .stl (millimetres, z up) or a Joy 3D world object.

Joy Create uses it for A.T.O.M's 3D tools, and Joy OS can run the
`joy-shape` program. Licence: Apache-2.0 (see `LICENSE`). The bundled Inter
fonts are under the SIL Open Font License 1.1 (`crates/joy-shape/fonts/OFL.txt`).

Joy Shape is an independent engine: our own design and code. Other CAD tools were looked at as
products only, and no code was taken from any of them. The design is in
`docs/DESIGN.md`, and every dependency and its licence is in
`docs/DEPENDENCIES.md`.

```
units mm
material glaze color #3f74d6 rough 0.25

part mug in glaze
  cylinder radius 40 height 90 move 0 0 45
  hollow 4 open top
  add sweep circle 5 path (38, 0, 72) (60, 0, 72) (68, 0, 45) (60, 0, 18) (38, 0, 18)
```

![mug](docs/samples/mug.png)

## For agents (MCP)

`joy-shape-mcp` (in `crates/joy-shape-maker`) is the maker as an MCP server:
make things from plain words or Joy Shape, look at them as pictures, change
them in words, check them for printing, split them to fit a printer, and
export .glb, .stl, colour .3mf or Joy 3D objects. It works in one workspace
folder, with no network. See `docs/AGENTS.md`.

    cargo build --release -p joy-shape-maker
    joy-shape-mcp --workspace ./shapes-work

## Build and run

    cargo build --release
    cargo test

    joy-shape mug.joyshape --check                    is every part a closed solid?
    joy-shape mug.joyshape --glb mug.glb --png mug.png
    joy-shape mug.joyshape --render mug-lit.png --angle corner --size 1200
    joy-shape mug.joyshape --stl mug.stl              for slicers
    joy-shape mug.joyshape --joy3d world/mug.glb --detail light
    cat mug.joyshape | joy-shape - --json             report (or problems) as JSON
    joy-shape --language                              the language on one page
    joy-shape --help

Exit codes: 0 made, 1 problems in the shape (each printed as
`LINE:COL [code] message. hint`), 2 a bad command line, 3 a file that could
not be read or written.

## As a library

```toml
[dependencies]
joy-shape = { git = "https://github.com/DisciplesofLove/joy-shape", tag = "v0.1.0" }
```

```rust
let model = joy_shape::make(&text, true)?;        // strict: refuse open solids
let glb = joy_shape::export::glb(&model, &[]);
let png = joy_shape::preview::png(&model, 512, None);
```

The library depends on `serde`, `serde_json`, `anyhow`, `png` and
`ttf-parser` only.

## Samples

`crates/joy-shape/samples/` has nine objects: flange, shelf, sign, bolt,
lamp, screw, mug, vase and nameplate. Their previews are in
`docs/samples/`.
