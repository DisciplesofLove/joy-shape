# Changelog

## Unreleased

- **Tails that wag:** the dog and cat kits have their tail as its own part,
  so "make the tail wag" swings it about where it joins the body.
- **On or in:** "a lamp on a crate" rests on the crate's rim; "a lamp in a
  crate" stands on its floor inside. Anything walled on all four sides
  counts; a chair seat (a back on one side only) doesn't, so a teddy on a
  chair still sits on the seat. "X with a Y in it" works too.
- **Lit pictures:** `render` draws a finished picture on the CPU: a sun and an
  open sky, soft shadows, less light in corners, smooth shading, shine on
  metal and glossy parts, glass, and the parts' surfaces, on a floor that
  fades into a backdrop. Any camera angle, up to 1600 px, about 3 s for
  800 px on 8 cores; the same picture each time. `joy-shape --render OUT.png
  --angle corner`, and the maker's `look` tool with `style: "lit"`.
- **The maker on its own, for any agent:** a new crate, `joy-shape-maker`,
  holds the maker that was inside Joy Create: plain words fill a kit (sizes,
  counts, colours, patterns, poses), recipes change by words ("taller",
  "paint the legs black", "give it spots"), looks are checked with fixes,
  print checks, .stl and colour .3mf files. An optional designer function
  writes what no kit fits; it works without one.
- **`joy-shape-mcp`:** an MCP server (stdio) over the maker, with tools
  language, kits, make, change, inspect, look (PNG pictures), compare,
  import, print_check, split, export and list. It works only inside a
  workspace folder, opens no network and runs no program. See
  `docs/AGENTS.md`.
- **Colour 3MF:** each part keeps its colour as a 3MF base material.
- **16 more kits, 64 in all:** rabbit, horse, elephant, dinosaur, dragon,
  flyingbird (a bird in flight), butterfly, cactus, palm, rose, snowman,
  robot, boat, plane, guitar and snail. Animals have simple friendly faces
  (eyes, nose, ears as parts). Each passes the strict check at six knob
  settings. Previews: `docs/kits/character-kits.png`.
- **Waving:** the teddy and figure kits have a `wave` knob (0 to 1) that
  raises the right paw or hand.

- **Cut to fit a printer** ([docs/SPLIT.md](docs/SPLIT.md)): `split::split_to_fit`
  and the CLI's `--split-for WxDxH` (`--no-pegs` for plain cuts) cut parts
  bigger than a bed into the fewest pieces that fit, with pegs and holes
  (0.2 mm clearance) on the cut faces where the solid is thick enough;
  hairline cracks from cutting curved parts are closed. `Split::model`
  gives an exploded view for the exporters.

- **Bring in a model** ([docs/IMPORT.md](docs/IMPORT.md)):
  `mesh "file.stl" [height H | width W | depth D | size S | scale K]` for
  .stl, .obj and .glb. Files are repaired (points joined, bad triangles
  dropped, faces turned to agree and face out, holes filled), centred and
  sized, then changed by words like any shape. `simplify N` thins a part.
  Parts made this way are marked `imported`. `files_needed` and
  `make_files` hand files in; the engine never opens them. Repairs come
  back as `Model::notes`.
- New reserved words: mesh, simplify.

- **Surfaces** ([docs/SURFACES.md](docs/SURFACES.md)):
  - `pattern P [scale S]` on a material: wood, planks, brick, tiles,
    marble, stone, grass, fabric, checker, stripes, in its colour, at real
    sizes, repeating with no seam;
  - `image "file.png" [fit | scale S]`: the owner's own PNG or JPEG laid on
    a part. The engine never opens files; callers pass the bytes
    (`Model::picture_files`, `export::glb_with`, `export::joy3d_with`,
    `preview::png_with`). The command-line program reads them next to the
    shape file. Web addresses are refused;
  - `clear T` for glass: `KHR_materials_transmission` and
    `KHR_materials_ior` in the .glb, see-through in the preview;
  - texture coordinates, images and a sampler in the .glb; patterns and
    pictures in the preview.
- New reserved words: pattern, image, clear, fit.

- **Soft shapes** for animals, people, plants and soft things
  ([docs/SOFT.md](docs/SOFT.md)):
  - new shapes `ellipsoid`, `capsule`, `tube` (smooth, tapering, along a
    path) and `lathe` (a smooth profile spun around z);
  - `blend K` on any shape, add, subtract or intersect line melts shapes
    together;
  - `soften R`, `bend A` and `twist A` for the part so far;
  - soft parts are always closed and drawn with smooth shading in the
    preview and the .glb; hard parts are unchanged.
- **13 soft kits, 48 in all:** teddy, dog, cat, bird, fish, bush, flower,
  cushion, beanbag, mushroom, cloud, figure and a leafy tree. The old
  pine-shaped tree kit is now `pine`.
- The language guide has a soft-shapes section and a teddy bear example.
- New reserved words: blend, ellipsoid, capsule, lathe, soften, bend,
  twist, from, to.
- 57 unit tests.

- **Picking edges in plain words:** `round` and `chamfer` take edges in plain
  words, for any edge of the body so far:
  - `round the vertical edges 6`
  - `chamfer the top edges 2`
  - `round all edges 1`
  - `round the edges of the front face 3`
  - `round the top front edge 2`
- Inside corners stay sharp. A size too big for a face is refused with
  the largest size that fits.
- **New sample:** `case`.
- **Kits** (`joy_shape::kits`, files in `crates/joy-shape/kits/`): twelve
  ready-made objects with named knobs (table, chair, bookcase, sign, frame,
  counter, plinth, door frame, lamp, planter, crate, cup). `kits::fill`
  sets knobs inside their ranges and gives plain Joy Shape text. Every kit
  passes the strict check at six knob settings. Previews: `docs/kits/`.
- **23 more kits, 35 in all:** bench, sofa, bed, desk, stool, cabinet,
  fence, gate, stairs, arch, column, window, bottle, vase, bowl, tray,
  clock, signpost, trophy, tree, rock, house and car. Each word now names
  one kit only (`desk` is its own kit, `stool` no longer means a chair).
- **3D text fix:** some letters (Inter's M, and C at some sizes) weren't
  closed solids. Overlapping outlines are now joined, nearly straight runs
  are simplified, and a letter that doesn't close is retried with its
  curves cut a little differently. Every capital and digit is tested in
  both fonts at every curve setting.
- 49 unit tests.
- **Faster making:** things no kit has get the closest kit at once (an owl
  starts from the bird, a truck from the car, a wolf from the dog), said
  plainly as a first look. One part grows, shrinks, moves or turns by words
  with no model ("make the seat bigger", "move the lamp up", "turn the
  head"). `make_quick` shows that first look while a designer works, and
  keeps designer answers in a cache folder, so asking again is instant.
- **Parts that keep moving:** "make the wheels spin", "make the fan turn",
  "make the wings flap", "make the tail wag", "make it bob"; "stop the
  wheels" stops them. The .glb file carries a looping animation: each
  moving part turns about its own middle or joint (a part of many pieces,
  like four wheels, moves piece by piece). Kits whose tail is part of the
  body (dog, cat) can't wag it yet.
- **Sitting:** the dog and the person figure have a `sit` knob. "A sitting
  dog", "make the dog sit", "sit down" and "stand up" work by words; "make
  it wave" / "stop waving" for the teddy and figure.
- **Things on things, many levels:** "a lamp on a crate on a table", "a
  table with a crate on it and a lamp on top", "a stack of three crates".
  Each thing stands centred on the one below, resting on the surface under
  it (a teddy on a chair sits on the seat), and keeps its own colour; the
  stack is one recipe and changes by words like anything else.
- **From a picture:** `picture::from_picture` makes a thing inspired by the
  owner's own photo or sketch. A model that can see (the caller's, such as
  a local one) says in words what the thing is, and those words are made as
  usual. The title says "inspired by your picture". The library sends the
  picture nowhere itself. With a local qwen3.5:27b, lit pictures of six
  kits came back as the same kind of thing 6 times out of 6, in 3–6 s each
  (`tests/picture_live.rs`).
- **Examples dataset:** `tests/dataset.rs` writes a synthetic examples set
  (asks, recipes, Joy Shape, and changes in words), all from the kits and the
  maker's rules. `docs/DATASET.md` has it, and a plan for a small Joy Shape
  model (not trained).
- **Cleaner cuts for printing:** `split` cuts by clipping triangles against
  flat planes and capping the cut (new `slice` module), with pegs and holes
  cut into the cap, instead of solid booleans per piece. The cloud kit
  split for a 220 × 220 × 250 mm bed used to leave 5 of its 51 pieces open
  and took 73 s; now all 51 are closed, in 11 s. Other kits come out the
  same, and faster (teddy 7.9 → 2.4 s, dog 14.7 → 6.9 s on a 120 mm bed).
- **Local HTTP for agents:** `joy-shape-mcp --http [PORT] --token T` serves the
  maker at `http://127.0.0.1:PORT/mcp`: this computer only, a token on every
  request, requests from other sites' web pages refused. No new dependencies.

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
