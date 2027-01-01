# Joy Shape for agents

`joy-shape-mcp` is the Joy Shape maker as an MCP server: any agent that
speaks the Model Context Protocol can make 3D things the way a person does
in Joy Create. Say what it is, look at it, change it in words, check it for
printing, and save it.

    cargo build --release -p joy-shape-maker
    target/release/joy-shape-mcp --workspace ./shapes-work

It speaks MCP over stdio (one JSON-RPC message per line). Everything it
keeps or writes is inside the workspace folder you give it:

- `things/<name>.json`: each thing's recipe and its earlier recipes (for undo);
- `things/<name>.joyshape`: its Joy Shape text, readable and runnable with `joy-shape`;
- `exports/`: the files you ask for.

It opens no network connection and runs no other program. Models to bring
in are read only from inside the workspace.

## Set it up

Claude Code (`.mcp.json` in a project, or `claude mcp add`):

```json
{
  "mcpServers": {
    "joy-shape": {
      "command": "/path/to/joy-shape-mcp",
      "args": ["--workspace", "/path/to/shapes-work"]
    }
  }
}
```

    claude mcp add joy-shape -- /path/to/joy-shape-mcp --workspace /path/to/shapes-work

Claude Desktop (`claude_desktop_config.json`), Cursor (`.cursor/mcp.json`)
and most other MCP clients take the same `command` and `args`. On Windows
use the `.exe` path, with forward slashes or doubled backslashes in JSON.

### Over local HTTP

For an agent that connects to an address instead of starting a program:

    joy-shape-mcp --workspace ~/joy-shapes --http 8765 --token <at least 16 characters>

It serves `http://127.0.0.1:8765/mcp` (MCP over HTTP, plain JSON answers).
Without `--token` (or `JOY_SHAPE_MCP_TOKEN`) it makes a token and prints it.

- Only this computer can connect: it listens on 127.0.0.1 alone.
- Every request needs `Authorization: Bearer <token>`; without it, 401.
- A request whose `Host` isn't this address, or that comes from a web page on
  another site (`Origin`), gets 403, so no web page can reach it through your
  browser.
- One request at a time, `POST /mcp`; notifications get 202; there are no
  event streams (GET gets 405).

A client config entry:

```json
{ "mcpServers": { "joy-shape": { "type": "http", "url": "http://127.0.0.1:8765/mcp", "headers": { "Authorization": "Bearer <token>" } } } }
```

## The tools

| tool | what it does |
| --- | --- |
| `language` | The Joy Shape language guide. Read it before writing `source`. |
| `kits` | Ready-made recipes with named knobs; `find` narrows the list. |
| `make` | A new thing from `words` (a kit fills from them: sizes, counts, colour, pattern, pose) or from Joy Shape `source` you write. |
| `change` | By `words` ("taller", "25% smaller", "paint the legs black", "give it spots", "lay it down", "round the corners", "make the lid open"), on one `part`, by kit `knobs`, by new `source`, or `undo`. |
| `inspect` | Size in mm, each part's size, volume, closedness, holes, triangles, what looks wrong, the recipe and the source. |
| `look` | PNG pictures: front, right, top and corner views on one sheet, and the corner view large; or one `view`. `style: "lit"` gives one finished picture (sun, sky, soft shadows, a floor) from `angle` (corner, front, right, back, left, top, low, or `"TURN,TILT"`). |
| `compare` | Two things side by side: sizes, volumes, parts, a picture of each. |
| `import` | Bring in an .stl, .obj or .glb from inside the workspace, repaired where it can be, to change and export. |
| `print_check` | Closed parts, overhangs past 45°, thin walls, fits the bed; what to do about each. |
| `split` | Cut parts too big for the bed into pieces with pegs and holes; writes one .stl of the pieces. |
| `export` | `glb` (colours and patterns), `stl`, `3mf` (a colour per part), `joy3d` (.glb + .json for a Joy 3D world), or `joyshape`. |
| `list` | The things in this workspace. |

## How to work with it

1. Try `make` with plain words first. If a kit fits, the thing is made at
   once and is already a checked solid.
   Something no kit has but one is close to (an owl, a truck) is made from
   the closest kit at once, with a `note` saying so: keep it, change it,
   or write your own.
2. When no kit fits, the error says so and lists the kits. Read `language`,
   then write the thing as `source`: one `part` per piece or material, named
   by what it is (seat, leg, lid). `kits` and `inspect` on a kit thing show
   working Joy Shape you can start from.
3. `look` at it. Do the proportions match what was asked? Do parts touch?
   `inspect` gives the numbers, and `looks_wrong` lists what seems off
   (floating parts, sizes far from usual for that kind of thing, lopsided),
   each with a fix.
4. Fix by `change`: words for simple changes (one part too: "make the
   seat bigger", "move the lamp up", "turn the head" need no model), `knobs` for a kit, new
   `source` for anything else. Each change is one `undo` step.
5. `print_check` before printing, `split` when it is too big for the bed,
   then `export`.

### Pictures

An agent that can see a picture should say what is in it in words and
`make` those ("a round oak table with one thick leg"), and call the result
inspired by the picture: it is a new model in that spirit, not a copy or a
scan. Use only pictures the owner gave you. The library's
`picture::from_picture` does the same with any seeing model the caller
passes in.

## Errors

A tool that fails says what failed, where, and how to fix it, and changes
nothing. For Joy Shape problems each line gives the line number and its
text, a short code, what is wrong and the fix:

    It didn't make closed solids (2 problems):
    - line 2:14 `part seat in walnut_dark` [unknown_material] there is no material 'walnut_dark'. Fix: Add a line above the part: material walnut_dark color #9aa0a6

Apply the fix and call again. `tests/agent.rs` in `crates/joy-shape-maker`
is a scripted agent that does exactly that, and `docs/agent-transcript.md`
is one of its sessions.

## What it can't do yet

Joy Shape builds solids from named parts, kits and booleans, so it is good
at furniture, household things, toys, simple characters, signs and parts
to print. Compared with a full 3D suite such as Blender it has no:

- sculpting (pushing and pulling a surface by brush);
- rigging or bones: parts can open on a hinge or slide, and keep moving in
  the .glb (spin, wag, flap, bob), but nothing bends;
- material node graphs (a part has one colour, metal, roughness, glow,
  clearness, a pattern or a picture);
- rendered pictures with real light: `look` is a fast software preview
  meant for judging shape, not a renderer;
- UV unwrapping, retopology, modifiers stacks, simulation (cloth, fluids)
  or scenes with lights and cameras.

The library behind it (`joy-shape-maker`) is the same maker Joy Create uses,
so a thing made here changes by the same words there.

## The library

```rust
let made = joy_shape_maker::make("a huge brown teddy bear with white spots, waving", None, 1)?;
let (taller, said) = joy_shape_maker::change(&made.recipe, "make it taller", None)?;
let model = joy_shape_maker::finish(&taller, true)?;
let glb = joy_shape::export::glb(&joy_shape_maker::dressed(&model, &taller), &[]);
```

`make` takes an optional designer: any function that takes chat turns and
gives back an answer. With one, words no kit fits are designed by it,
checked, and asked again from the problems found. The library never opens
the network itself.
