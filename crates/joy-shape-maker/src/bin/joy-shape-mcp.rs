//! `joy-shape-mcp`: the Joy Shape maker as an MCP server for agents.
//!
//!     joy-shape-mcp --workspace <folder>
//!
//! Speaks MCP over stdio. Every file it keeps or writes is inside the
//! workspace folder; it opens no network connection and runs no program.

use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "joy-shape-mcp: the Joy Shape maker as an MCP server (stdio)

  joy-shape-mcp --workspace <folder>   serve, keeping things and files in <folder>
  joy-shape-mcp --help                 this

Tools: language, kits, make, change, inspect, look, compare, import,
print_check, split, export, list. See docs/AGENTS.md.";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut root: Option<PathBuf> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--workspace" | "-w" => root = args.next().map(PathBuf::from),
            "--help" | "-h" => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            "mcp" => {}
            other => {
                eprintln!("joy-shape-mcp: I don't know {other}.\n\n{HELP}");
                return ExitCode::from(2);
            }
        }
    }
    let Some(root) = root else {
        eprintln!("joy-shape-mcp: say which folder to work in: --workspace <folder>.\n\n{HELP}");
        return ExitCode::from(2);
    };
    match joy_shape_maker::mcp::serve_stdio(&root) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("joy-shape-mcp: {e}");
            ExitCode::from(1)
        }
    }
}
