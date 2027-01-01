//! Writes the synthetic examples dataset: words → recipe → Joy Shape, and
//! changes in words → the recipe after. Everything comes from the kits and
//! the maker's own rules; nothing is read from anyone's data. Ignored: run
//! it when a new dataset is wanted.
//!
//!     JOY_DATASET_OUT=D:/joy-shape-dataset/v2 cargo test --release -p joy-shape-maker --test dataset -- --ignored --nocapture

use joy_shape_maker::*;
use serde_json::json;
use std::io::Write;

/// Words people add to a kit's own word, each a kind of ask the maker reads.
const SAYS: [&str; 14] = [
    "a {}",
    "a big {}",
    "a small {}",
    "a red {}",
    "a blue {} with white spots",
    "a {} in oak",
    "a black {} with stripes",
    "a tall {}",
    "a wide {}",
    "a green {} lying down",
    "a tiny {}",
    "a {} made of marble",
    "a huge {}",
    "a yellow {} with patches",
];

/// Changes in words, said to a thing already made.
const CHANGES: [&str; 14] = [
    "taller",
    "make it wider",
    "smaller",
    "paint it navy",
    "give it spots",
    "give it stripes",
    "turn it around",
    "lay it down",
    "make it 20% bigger",
    "round the corners",
    "make it sit",
    "make it wave",
    "make the wheels spin",
    "make the wings flap",
];

/// Whole asks: stacks, close matches, poses.
const ASKS: [&str; 16] = [
    "a lamp on a crate on a table",
    "a table with a crate on it and a lamp on top",
    "a stack of three crates",
    "a teddy bear on a chair",
    "a vase on a plinth",
    "a sitting dog",
    "a person sitting on the floor",
    "a waving teddy bear",
    "a brown owl",
    "a wolf",
    "a red truck",
    "a polar bear",
    "a tulip",
    "an armchair",
    "a castle",
    "a dolphin",
];

#[test]
#[ignore]
fn write_the_examples_dataset() {
    let out = std::path::PathBuf::from(std::env::var("JOY_DATASET_OUT").expect("set JOY_DATASET_OUT to a folder"));
    std::fs::create_dir_all(&out).unwrap();
    let mut examples = std::fs::File::create(out.join("examples.jsonl")).unwrap();
    let mut changes = std::fs::File::create(out.join("changes.jsonl")).unwrap();
    let (mut n_ex, mut n_ch, mut n_bad) = (0, 0, 0);
    let mut asks: Vec<(String, String)> = vec![];
    for kit in joy_shape::kits::all() {
        let word = kit.words.first().cloned().unwrap_or(kit.name.clone()).replace('-', " ");
        for s in SAYS {
            asks.push((kit.name.clone(), s.replace("{}", &word)));
        }
    }
    for a in ASKS {
        asks.push((String::new(), a.to_string()));
    }
    // Each ask is made and changed on its own, so they run side by side; the
    // lines are written in the same order every time.
    let one = |kit: &str, words: &str| -> Option<(String, Vec<String>)> {
        let made = from_words(words).map(|r| (r, "kit".to_string())).or_else(|| close(words));
        let (r, how) = made?;
        let m = finish(&r, true).ok()?;
        let source = r.source().unwrap_or_default();
        let size = size_mm(&m, &[1.0; 3]).map(|v| (v * 10.0).round() / 10.0);
        let row = json!({
            "words": words, "kit": r.kit, "asked_kit": kit, "how": how, "title": r.title,
            "recipe": r, "source": source, "size_mm": size,
            "parts": m.part_names(), "closed": m.parts.iter().all(|p| p.check.watertight),
            "looks_wrong": look(words, &m),
        });
        let mut ch = vec![];
        for c in CHANGES {
            if let Ok((next, did)) = change(&r, c, None) {
                let after = next.source().unwrap_or_default();
                let closed = finish(&next, true).map(|m| m.parts.iter().all(|p| p.check.watertight)).unwrap_or(false);
                ch.push(json!({ "words": words, "change": c, "did": did, "before": source, "after": after, "recipe_after": next, "closed": closed }).to_string());
            }
        }
        Some((row.to_string(), ch))
    };
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
    let results: Vec<Option<(String, Vec<String>)>> = std::thread::scope(|s| {
        let chunks: Vec<_> = asks.chunks(asks.len().div_ceil(threads)).map(|c| s.spawn(move || c.iter().map(|(k, w)| one(k, w)).collect::<Vec<_>>())).collect();
        chunks.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    for r in results {
        let Some((row, ch)) = r else {
            n_bad += 1;
            continue;
        };
        writeln!(examples, "{row}").unwrap();
        n_ex += 1;
        for c in ch {
            writeln!(changes, "{c}").unwrap();
            n_ch += 1;
        }
    }
    let note = format!("{n_ex} examples, {n_ch} changes in words, {n_bad} that didn't build, from {} kits", joy_shape::kits::all().len());
    std::fs::write(out.join("SIZES.txt"), &note).unwrap();
    println!("{note}");
    assert!(n_ex > 500, "{note}");
}
