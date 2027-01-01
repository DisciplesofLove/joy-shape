//! Things from pictures with a real local model that can see (Ollama's
//! /api/chat on this computer). Ignored: it needs a seeing model running.
//! The pictures are made here (lit pictures of the maker's own kits), so no
//! one's photos are used.
//!
//!     JOY_SEE_MODEL=qwen3.5:27b cargo test --release -p joy-shape-maker --test picture_live -- --ignored --nocapture

use joy_shape_maker::*;
use std::io::{Read, Write};
use std::time::Instant;

fn chat(model: &str, turns: Vec<serde_json::Value>) -> anyhow::Result<String> {
    let host = std::env::var("JOY_MADE_BASE").unwrap_or_else(|_| "127.0.0.1:11434".into());
    // Ollama reads `images` on the message; the OpenAI-style `parts` are dropped.
    let turns: Vec<serde_json::Value> = turns
        .into_iter()
        .map(|mut t| {
            if let Some(o) = t.as_object_mut() {
                o.remove("parts");
            }
            t
        })
        .collect();
    let body = serde_json::json!({ "model": model, "messages": turns, "stream": false, "think": false, "keep_alive": "30m", "options": { "temperature": 0.1, "num_ctx": 8192 } }).to_string();
    let mut c = std::net::TcpStream::connect(&host)?;
    write!(c, "POST /api/chat HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
    let mut raw = vec![];
    c.read_to_end(&mut raw)?;
    let text = String::from_utf8_lossy(&raw);
    let (head, rest) = text.split_once("\r\n\r\n").ok_or_else(|| anyhow::anyhow!("no answer"))?;
    let body = if head.to_lowercase().contains("transfer-encoding: chunked") {
        let mut out = String::new();
        let mut r = rest;
        while let Some((n, after)) = r.split_once("\r\n") {
            let n = usize::from_str_radix(n.trim(), 16).unwrap_or(0);
            if n == 0 || after.len() < n {
                break;
            }
            out.push_str(&after[..n]);
            r = after[n..].trim_start_matches("\r\n");
        }
        out
    } else {
        rest.to_string()
    };
    let v: serde_json::Value = serde_json::from_str(&body)?;
    if let Some(e) = v["error"].as_str() {
        anyhow::bail!("{e}");
    }
    Ok(v["message"]["content"].as_str().unwrap_or("").to_string())
}

#[test]
#[ignore]
fn things_from_pictures_with_a_local_seeing_model() {
    let model = std::env::var("JOY_SEE_MODEL").unwrap_or_else(|_| "qwen3.5:27b".into());
    let out = std::env::var("JOY_PICTURE_OUT").ok().map(std::path::PathBuf::from);
    let mut right = 0;
    let asks = [("a red chair", "chair"), ("a lamp", "lamp"), ("a teddy bear", "teddy"), ("a mushroom", "mushroom"), ("a blue car", "car"), ("a snowman", "snowman")];
    for (words, kit) in asks {
        let r = from_words(words).unwrap();
        let m = dressed(&finish(&r, true).unwrap(), &r);
        let shot = joy_shape::render::Shot { size: 512, rays: 4, ..Default::default() };
        let png = joy_shape::render::png(&m, &shot);
        if let Some(dir) = &out {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(format!("{kit}-picture.png")), &png).unwrap();
        }
        let t = Instant::now();
        let mut see = |turns: Vec<serde_json::Value>| chat(&model, turns);
        match picture::from_picture(&png, "", &mut see, None, 1) {
            Ok(made) => {
                let ok = made.recipe.kit == kit;
                right += ok as usize;
                println!("{:6.1} s  {words:14} -> {:10} {}  [{}]", t.elapsed().as_secs_f64(), made.recipe.kit, if ok { "same kit" } else { "OTHER" }, made.how);
                assert!(made.recipe.title.ends_with("inspired by your picture"));
            }
            Err(e) => println!("{:6.1} s  {words:14} -> no thing: {e}", t.elapsed().as_secs_f64()),
        }
    }
    println!("{right} of {} pictures came back as the same kind of thing", asks.len());
}

/// Lit pictures of stacks and poses, for the docs.
#[test]
#[ignore]
fn pictures_of_stacks_and_poses() {
    let dir = std::path::PathBuf::from(std::env::var("JOY_PICTURE_OUT").expect("set JOY_PICTURE_OUT"));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, words, angle) in [
        ("stack-lamp-crate-table", "a lamp on a crate on a table", "corner"),
        ("stack-lamp-in-crate", "a lamp in a crate on a table", "corner"),
        ("stack-three-crates", "a stack of three red crates", "corner"),
        ("teddy-on-chair", "a teddy bear on a chair", "corner"),
        ("dog-sitting", "a sitting dog", "front"),
        ("person-sitting", "a person sitting on the floor", "corner"),
    ] {
        let r = from_words(words).unwrap_or_else(|| panic!("{words}"));
        let m = dressed(&finish(&r, true).unwrap(), &r);
        let (turn, tilt) = joy_shape::render::Shot::angle(angle).unwrap();
        let shot = joy_shape::render::Shot { size: 640, turn, tilt, ..Default::default() };
        std::fs::write(dir.join(format!("{name}.png")), joy_shape::render::png(&m, &shot)).unwrap();
        println!("{name}: {}", r.title);
    }
}
