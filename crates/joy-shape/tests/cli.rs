//! The joy-shape program as a script or an AI would use it.

use std::io::Write;
use std::process::{Command, Stdio};

fn run(args: &[&str], stdin: Option<&str>) -> (i32, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_joy-shape"));
    c.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn().unwrap();
    child.stdin.take().unwrap().write_all(stdin.unwrap_or("").as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into(), String::from_utf8_lossy(&out.stderr).into())
}

const CUBE: &str = "units mm\npart cube\n  block 20 chamfer edges 1\n";

#[test]
fn check_from_stdin() {
    let (code, out, _) = run(&["--check"], Some(CUBE));
    assert_eq!(code, 0);
    assert!(out.contains("cube:") && out.contains("closed solid"), "{out}");
}

#[test]
fn writes_every_file() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("cube.joyshape");
    std::fs::write(&f, CUBE).unwrap();
    let p = |n: &str| dir.path().join(n).to_string_lossy().into_owned();
    let (code, out, err) = run(&[&p("cube.joyshape"), "--glb", &p("c.glb"), "--stl", &p("c.stl"), "--png", &p("c.png"), "--view", "corner", "--size", "128", "--joy3d", &p("world-cube.glb"), "--detail", "light", "--json"], None);
    assert_eq!(code, 0, "{err}");
    let r: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(r["ok"], true);
    assert_eq!(r["wrote"].as_array().unwrap().len(), 5, "{out}");
    for n in ["c.glb", "c.stl", "c.png", "world-cube.glb", "world-cube.json"] {
        assert!(std::fs::metadata(p(n)).unwrap().len() > 50, "{n}");
    }
    let side: serde_json::Value = serde_json::from_slice(&std::fs::read(p("world-cube.json")).unwrap()).unwrap();
    assert_eq!(side["add"]["file"], "world-cube.glb");
}

#[test]
fn problems_exit_1_with_line_and_hint() {
    let (code, _, err) = run(&["--check"], Some("part a\n  cylinder radius 4\n"));
    assert_eq!(code, 1);
    assert!(err.contains("2:") && err.contains("[missing]"), "{err}");
    let (code, out, _) = run(&["--check", "--json"], Some("part a\n  blok 3\n"));
    assert_eq!(code, 1);
    let r: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(r["ok"], false);
    assert!(r["problems"][0]["hint"].as_str().is_some_and(|h| !h.is_empty()), "{out}");
}

#[test]
fn bad_command_line_exit_2_and_missing_file_exit_3() {
    assert_eq!(run(&["--detail", "huge"], Some(CUBE)).0, 2);
    assert_eq!(run(&["--frobnicate"], Some(CUBE)).0, 2);
    assert_eq!(run(&["--part", "lid", "--check"], Some(CUBE)).0, 2);
    let (code, _, err) = run(&["no-such-file.joyshape"], None);
    assert_eq!(code, 3, "{err}");
}

#[test]
fn help_and_language() {
    let (code, out, _) = run(&["--help"], None);
    assert!(code == 0 && out.contains("EXIT CODES"));
    let (code, out, _) = run(&["--language"], None);
    assert!(code == 0 && out.contains("JOY SHAPE"));
}

#[test]
fn split_for_a_printer_bed() {
    let long = "units mm\npart bar\n  block 500 60 40 move 0 0 20\n";
    let (code, out, err) = run(&["--check", "--split-for", "220x220x250"], Some(long));
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("bar 1:") && out.contains("bar 3:") && !out.contains("bar 4:"), "{out}");
    // What was done is said on stderr, with the other notes.
    assert!(err.contains("Cut the bar into 3 pieces") && err.contains("pegs"), "{err}");
    let (code, _, err) = run(&["--check", "--split-for", "220x220"], Some(long));
    assert_eq!(code, 2);
    assert!(err.contains("220x220x250"), "{err}");
}
