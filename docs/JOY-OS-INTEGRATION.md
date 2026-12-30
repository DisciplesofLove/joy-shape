# Joy Shape in Joy OS: a proposal

This is a proposal. The Joy OS project decides and does its side.

**Decision (2026-12-26):** there is one source of truth for Joy Shape, and it
is this repo. Joy OS and Joy Create both use the same tagged version, and
neither keeps a second copy that drifts.

## What Joy OS gets

- **The `joy-shape` program.** It is a plain std Rust program with five
  permissive dependencies (see DEPENDENCIES.md). It needs no network, no
  GPU and no threads, so it should build for a static musl target as it is.
  It has not been built for musl yet; see the follow-up tests.
- **The library,** for calling it in-process instead:
  `joy_shape::make_with(text, strict, detail)` and
  `joy_shape::export::joy3d(...)`.

## Pinning the tag

1. Depend on the tag from whichever crate needs it, either the 3D program
   itself or a small wrapper crate that only builds the `joy-shape` program:

   ```toml
   joy-shape = { git = "https://github.com/DisciplesofLove/joy-shape", tag = "v0.1.0" }
   ```

   Builds that run offline can run `cargo fetch` or `cargo vendor` first.
   That keeps the pinned source in the build tree: a cached copy at one
   tag, not a fork.
2. Build the program for the OS:

       cargo build --release -p joy-shape --target x86_64-unknown-linux-musl

   and install it as `/bin/joy-shape`.
3. To update, move the tag (for example `v0.1.0` to `v0.2.0`). CHANGELOG.md
   says what changed.

## A "make" command in Joy 3D

Joy 3D already adds objects from a .glb file. A `make` command would let an
agent or a workflow create new objects from words:

```json
{"cmd": "make", "name": "cabin", "shape": "<Joy Shape text>", "position": [4, 0, -2], "detail": "light"}
```

It would work like this:

1. Write the text to `<world folder>/shapes/cabin.joyshape`.
2. Run `joy-shape <that file> --joy3d <world folder>/shapes/cabin.glb --detail light --json`,
   or call the library.
3. If the exit code is 1, send back `problems` from the JSON as it is. Each
   problem has a line, a code and a hint, so the agent can fix the text and
   try again.
4. If the exit code is 0, read `cabin.json` and send its `add` command with
   `position` set to the requested place. The .glb stands on its base, so
   `position` is where it stands. Pass on any `warnings`.

The .glb is in metres, y up, with linear colours, which is what Joy 3D's
glTF loader expects. Use .glb rather than .stl for worlds, because .stl is in
millimetres.

## Follow-up tests

1. **Render a Joy Shape object in Joy 3D:** export
   `crates/joy-shape/samples/mug.joyshape` with `--joy3d mug.glb` and render
   it. You should see one part of 768 triangles, blue (#3f74d6), about
   0.09 m tall, standing on y = 0.
2. **A world test:** add `mug.glb` at position 0,0,0. Check that it stands on
   the floor and that a loose ball bounces off it.
3. **musl build:** build `joy-shape` for `x86_64-unknown-linux-musl`, run it
   inside Joy OS, and check that the same text gives the same .glb bytes as
   it does on Linux.

## Matching Joy Create's maker (proposal, 2026-12-30)

Since 0.1.0 the engine learned soft shapes, surfaces, bringing in model
files and splitting for a printer. Joy Create also gained four ways of
working with a made thing in its 3D space. This section lists what a Joy OS
3D viewer would need for each. Nothing here changes Joy OS; its project
decides and does its side.

### Free with the new tag

These need no viewer work beyond moving the pinned tag:

- **Soft shapes** (`ellipsoid`, `capsule`, `tube`, `lathe`, `blend`, `soften`): the program
  makes them, and the .glb carries smooth normals. See SOFT.md.
- **Surfaces** (patterns, pictures on faces, glass): the .glb carries
  texture coordinates, a base colour texture and alpha for glass. A viewer
  that already reads glTF base colour textures and `alphaMode: BLEND`
  shows them. Pictures come only from files beside the shape. See
  SURFACES.md.
- **Bringing in** .stl, .obj and .glb files: `mesh "file.stl"` in a part, with the
  part marked as brought in. See IMPORT.md.
- **Split for a printer:** `joy-shape thing.joyshape --split-for 220x220x250 --stl out/`
  writes the pieces with pegs, and `--no-pegs` leaves them out. See
  SPLIT.md.

### Pointing at a part

Joy Create lights up the part under the pointer, so "make this part red"
changes only that part.

- The .glb already has one node and one mesh per part, named as the shape
  names it, so a viewer can find which part a ray hits.
- The viewer then sends the part's name along with the words, for example
  `{"cmd": "change", "name": "cabin", "part": "roof", "words": "make it red"}`.
- The agent then remakes the shape with only that part changed.

### Moving parts that glide

Joy Create's doors, lids and drawers swing or slide open over about a
second.

**Proposal for the engine:** the moving-part rules (which way a door swings,
how far a drawer slides) live in Joy Create today, not in the engine. To
share them, they would move into the engine as a `moves` list in the
.glb's `asset.extras`:

```json
{"part": "lid", "kind": "hinge", "pivot": [0, 0.4, -0.2], "way": [1, 0, 0], "amount": 1.75, "open": false}
```

Here `pivot` and `way` are in metres in the .glb's own axes. `amount` is in
radians for a hinge and is 1 for a slide, where `way` is the whole move.

**Viewer side:** ease the node between shut and open with a smoothstep over
about 1.1 seconds. A viewer that ignores `moves` still draws the part where
it is.

### Size lines

Joy Create shows width, height and depth lines with a dot at each end.
Pulling a dot changes that size.

- **Data needed:** the real size in millimetres. The JSON beside the .glb
  could carry `size_mm: [w, h, d]`. This is a proposal.
- **The pull:**
  - The size follows the pointer at half speed, measured along the line as
    it stood when the pull started.
  - It stops on round sizes: 5 mm steps under 20 cm, 10 mm under a metre,
    50 mm above.
- **Letting go:** sends a stretch, which is one undo step.

### Clips

Joy Create records a few seconds of a thing turning or opening, as a WebM
in the owner's Pictures folder.

- A Joy OS viewer could record its own frames the same way and keep the
  file in the owner's own files.
- Nothing is uploaded unless the owner shares it.

### Follow-up tests

1. **Surfaces:** export `docs/surfaces/*.joyshape` with `--joy3d` and check
   that the pictures and glass show in Joy 3D.
2. **Part nodes:** check that the .glb's part nodes can be hit by a ray in
   Joy 3D.
3. **Split:** run `--split-for` inside Joy OS on `docs/split/shelf.joyshape`
   and check that the pieces match a Linux run byte for byte.
