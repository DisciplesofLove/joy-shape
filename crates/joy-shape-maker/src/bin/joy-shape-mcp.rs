//! `joy-shape-mcp`: the Joy Shape maker as an MCP server for agents.
//!
//!     joy-shape-mcp --workspace <folder>
//!
//! Speaks MCP over stdio, or with --http over local HTTP (127.0.0.1 only,
//! with a token). Every file it keeps or writes is inside the workspace
//! folder; it runs no program and connects to nothing.

use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "joy-shape-mcp: the Joy Shape maker as an MCP server

  joy-shape-mcp --workspace <folder>   serve over stdio, keeping things and files in <folder>
  joy-shape-mcp --workspace <folder> --http [PORT]
                                       serve at http://127.0.0.1:PORT/mcp instead (default 8765;
                                       0 picks a free port). Only this computer can connect,
                                       and every request needs Authorization: Bearer <token>.
  --token <token>                      the token (at least 16 characters); or set
                                       JOY_SHAPE_MCP_TOKEN; or one is made and printed
  joy-shape-mcp --help                 this

Tools: language, kits, make, change, inspect, look, compare, import,
print_check, split, export, list. See docs/AGENTS.md.";

fn main() -> ExitCode {
    let args = std::env::args().skip(1);
    let mut root: Option<PathBuf> = None;
    let mut http: Option<u16> = None;
    let mut token = std::env::var("JOY_SHAPE_MCP_TOKEN").ok().filter(|t| !t.is_empty());
    let mut args = args.peekable();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--workspace" | "-w" => root = args.next().map(PathBuf::from),
            "--http" => {
                let port = match args.peek() {
                    Some(p) if !p.starts_with('-') => {
                        let p = args.next().unwrap();
                        match p.parse() {
                            Ok(n) => n,
                            Err(_) => {
                                eprintln!("joy-shape-mcp: --http takes a port number, not {p}.");
                                return ExitCode::from(2);
                            }
                        }
                    }
                    _ => 8765,
                };
                http = Some(port);
            }
            "--token" => token = args.next(),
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
    let served = match http {
        Some(port) => {
            let token = token.unwrap_or_else(|| {
                let t = joy_shape_maker::http::new_token();
                eprintln!("token: {t}");
                t
            });
            joy_shape_maker::http::serve_http(&root, port, &token)
        }
        None => joy_shape_maker::mcp::serve_stdio(&root),
    };
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("joy-shape-mcp: {e}");
            ExitCode::from(1)
        }
    }
}
