//! Twenty requests timed with a real local model as the designer (Ollama's
//! /api/chat on this computer). Ignored: it needs a model running.
//!
//!     JOY_MADE_MODEL=qwen2.5:14b cargo test --release -p joy-shape-maker --test timing -- --ignored --nocapture
//!
//! JOY_FAST=0 times the old way for the same requests: anything without a
//! kit, and any change to one part, waits for the designer, and nothing is
//! kept. Prints, for each request, seconds until the owner sees something
//! and seconds until the final answer.

use joy_shape_maker::*;
use std::io::{Read, Write};
use std::time::Instant;

fn chat(model: &str, turns: Vec<serde_json::Value>) -> anyhow::Result<String> {
    let host = std::env::var("JOY_MADE_BASE").unwrap_or_else(|_| "127.0.0.1:11434".into());
    let body = serde_json::json!({ "model": model, "messages": turns, "stream": false, "keep_alive": "30m", "options": { "temperature": 0.2, "num_ctx": 8192 } }).to_string();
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
    Ok(v["message"]["content"].as_str().unwrap_or("").to_string())
}

#[test]
#[ignore]
fn twenty_requests_timed() {
    let model = std::env::var("JOY_MADE_MODEL").unwrap_or_else(|_| "qwen2.5:14b".into());
    let fast = std::env::var("JOY_FAST").map(|v| v != "0").unwrap_or(true);
    let cache = tempfile::tempdir().unwrap();
    let mut designer = |turns: Vec<serde_json::Value>| chat(&model, turns);
    // Warm the model once, as Joy Create does when the studio opens, so both runs start alike.
    let _ = chat(&model, vec![serde_json::json!({ "role": "user", "content": "Say ok." })]);
    let makes = ["a bookcase with 4 shelves", "a red chair", "a teddy bear with white spots", "a table 1.2 m wide in oak", "a lamp", "a snowman",
        "a brown owl", "a wolf", "a red truck", "a polar bear", "a tulip in a pot", "an armchair",
        "a brown owl", "a wolf", "a red truck"];
    let edits = [("a lamp", "bigger"), ("a lamp", "move it up"), ("a red chair", "longer"), ("a teddy bear with white spots", "turn it"), ("a snowman", "smaller")];
    let mut rows = vec![];
    let total = Instant::now();
    for w in makes {
        let t = Instant::now();
        let mut first: Option<f64> = None;
        let got = if fast {
            make_quick(w, Some(&mut designer), 3, Some(cache.path()), &mut |_: &Made| first = Some(t.elapsed().as_secs_f64()))
        } else {
            make(w, Some(&mut designer), 3)
        };
        let done = t.elapsed().as_secs_f64();
        let how = got.as_ref().map(|m| m.how.clone()).unwrap_or_else(|e| format!("FAILED: {e}"));
        rows.push((w.to_string(), first.unwrap_or(done), done, how));
    }
    for (w, said) in edits {
        let r = from_words(w).unwrap();
        let m = finish(&r, true).unwrap();
        let part = m.part_names().last().unwrap().clone();
        let t = Instant::now();
        let how = if fast {
            change(&r, said, Some(&part)).map(|x| x.1).unwrap_or_else(|e| format!("FAILED: {e}"))
        } else {
            // The old way: the designer writes the thing again with that part changed.
            let ask = format!("{said} (only the part named \"{part}\": leave every other part as it is). The thing now, in Joy Shape:\n{}", r.source().unwrap_or_default());
            make(&ask, Some(&mut designer), 3).map(|m| m.how).unwrap_or_else(|e| format!("FAILED: {e}"))
        };
        let done = t.elapsed().as_secs_f64();
        rows.push((format!("{w}: {said} ({part})"), done, done, how));
    }
    println!("\n{} run, model {model}", if fast { "NEW" } else { "OLD" });
    for (w, first, done, how) in &rows {
        println!("{first:>7.2} s first  {done:>7.2} s done  {w}  [{how}]");
    }
    let first: f64 = rows.iter().map(|r| r.1).sum();
    let done: f64 = rows.iter().map(|r| r.2).sum();
    println!("TOTAL {} requests: {first:.1} s until something shows, {done:.1} s until done ({:.1} s wall)", rows.len(), total.elapsed().as_secs_f64());
}
