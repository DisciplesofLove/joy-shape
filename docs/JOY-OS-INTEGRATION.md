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
