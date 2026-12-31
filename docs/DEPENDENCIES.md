# Dependencies

These are every crate `joy-shape` (the library and the `joy-shape` program)
builds with, on every platform, as `Cargo.lock` resolves them. The list was
made from `cargo metadata` on 2026-12-26.

**Rule:** only permissive licences: MIT, Apache-2.0, BSD, Zlib, 0BSD,
Unlicense, and the Unicode data licence. Nothing GPL, LGPL, AGPL or MPL.

`joy-shape-maker` (the maker library and the `joy-shape-mcp` program) adds
no crate of its own: it uses `joy-shape`, `anyhow`, `serde` and
`serde_json`, all listed below. Its zip writer (for .3mf), CRC-32, base64
and JSON-RPC are written here.

## Built into the library and the program (24)

The direct dependencies are `anyhow`, `serde`, `serde_json`, `png` and
`ttf-parser`. Everything else below comes in through them.

| crate | version | licence |
|---|---|---|
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| anyhow | 1.0.104 | MIT OR Apache-2.0 |
| bitflags | 1.3.2 | MIT/Apache-2.0 |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| crc32fast | 1.5.4 | MIT OR Apache-2.0 |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 |
| flate2 | 1.1.11 | MIT OR Apache-2.0 |
| itoa | 1.0.19 | MIT OR Apache-2.0 |
| memchr | 2.8.3 | Unlicense OR MIT |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| png | 0.17.16 | MIT OR Apache-2.0 |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| serde | 1.0.229 | MIT OR Apache-2.0 |
| serde_core | 1.0.229 | MIT OR Apache-2.0 |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 |
| serde_json | 1.0.154 | MIT OR Apache-2.0 |
| simd-adler32 | 0.3.10 | MIT |
| syn | 3.0.10 | MIT OR Apache-2.0 |
| ttf-parser | 0.25.1 | MIT OR Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| zlib-rs | 0.6.8 | Zlib |
| zmij | 1.0.23 | MIT |

Every one of them is permissive. `unicode-ident` adds the permissive
Unicode-3.0 data licence for its tables.

## Only for the tests (12)

`tempfile`, and what it needs on each platform:

| crate | version | licence |
|---|---|---|
| bitflags | 2.13.2 | MIT OR Apache-2.0 |
| errno | 0.3.14 | MIT OR Apache-2.0 |
| fastrand | 2.5.0 | Apache-2.0 OR MIT |
| getrandom | 0.4.3 | MIT OR Apache-2.0 |
| libc | 0.2.191 | MIT OR Apache-2.0 |
| linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| once_cell | 1.21.4 | MIT OR Apache-2.0 |
| r-efi | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |
| rustix | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| tempfile | 3.27.0 | MIT OR Apache-2.0 |
| windows-link | 0.2.1 | MIT OR Apache-2.0 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |

`r-efi` (only for UEFI targets) is offered under MIT, Apache-2.0 or LGPL.
We take it under MIT or Apache-2.0. It is a test-only dependency and isn't
in the library or the program.

## Bundled files

| file | licence |
|---|---|
| `crates/joy-shape/fonts/Inter-Bold.otf`, `Inter-Regular.otf` | SIL Open Font License 1.1 (`fonts/OFL.txt`). Bundling with software is allowed. |

## Checking again

    cargo metadata --format-version 1 | python -c "import json,sys; [print(p['name'], p['version'], p['license']) for p in json.load(sys.stdin)['packages']]"
