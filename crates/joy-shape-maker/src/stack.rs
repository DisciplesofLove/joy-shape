//! Things standing on things, as many levels as asked: "a lamp on a crate on
//! a table", "a table with a crate on it and a lamp on top", "a stack of
//! three crates". Each kit stands centred on the top of the one below; the
//! whole stack is one recipe of plain Joy Shape, so it changes by words like
//! anything else.

use crate::recipe::{kit_recipe, Recipe};
use crate::words::{kit_ask, KitAsk};
use anyhow::{bail, Result};

/// The most levels in one stack.
pub const MOST: usize = 6;

/// The kits of a stack, bottom first, when the words ask for one (two levels or more).
pub fn stack_of(text: &str) -> Option<Vec<KitAsk>> {
    let low = text.to_lowercase();
    let low = low.trim().trim_end_matches(['.', '!']).to_string();
    // "a stack of three crates", "two crates stacked", "3 boxes on top of each other"
    for (count, word) in [(2, "two"), (3, "three"), (4, "four"), (5, "five"), (6, "six"), (2, "2"), (3, "3"), (4, "4"), (5, "5"), (6, "6")] {
        let one_of = low.strip_prefix(&format!("a stack of {word} ")).or_else(|| low.strip_prefix(&format!("{word} ")).filter(|r| r.contains("stacked") || r.contains("on top of each other") || r.contains("one on another")));
        if let Some(rest) = one_of {
            let thing = rest.replace("stacked up", "").replace("stacked", "").replace("on top of each other", "").replace("one on another", "");
            let ask = kit_ask(thing.trim())?;
            return Some(vec![ask; count]);
        }
    }
    // "X with a Y on it and a Z on top (of it / of that)": bottom first.
    let with: Vec<&str> = low.splitn(2, " with ").collect();
    if with.len() == 2 {
        let mut levels = vec![with[0].to_string()];
        let tails = [" on top of that", " on top of it", " on that", " on it", " on top"];
        for piece in with[1].split(" and ") {
            let p = piece.trim();
            let Some(thing) = tails.iter().find_map(|t| p.strip_suffix(t)) else { return None };
            levels.push(thing.trim().to_string());
        }
        return asks(&levels);
    }
    // "X on Y on Z": top first.
    let mut levels: Vec<String> = low.split(" on top of ").flat_map(|p| p.split(" on ")).map(|s| s.trim().to_string()).collect();
    if levels.len() < 2 {
        return None;
    }
    levels.reverse();
    asks(&levels)
}

fn asks(levels: &[String]) -> Option<Vec<KitAsk>> {
    if levels.len() < 2 || levels.len() > MOST {
        return None;
    }
    let got: Vec<KitAsk> = levels.iter().map(|l| kit_ask(l)).collect::<Option<_>>()?;
    Some(got)
}

/// One line of Joy Shape text with every name the text gives (values, parts,
/// materials) prefixed, so texts can be put together. Quoted words stay.
fn prefixed(src: &str, line: &str, pre: &str) -> String {
    let mut names: Vec<&str> = vec![];
    for l in src.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        if let ["let" | "part" | "material", n, ..] = w.as_slice() {
            names.push(n);
        }
    }
    let mut out = String::new();
    for (i, piece) in line.split('"').enumerate() {
        if i > 0 {
            out.push('"');
        }
        if i % 2 == 1 {
            out.push_str(piece);
            continue;
        }
        let mut word = String::new();
        let flush = |word: &mut String, out: &mut String| {
            if names.contains(&word.as_str()) {
                out.push_str(pre);
            }
            out.push_str(word);
            word.clear();
        };
        for c in piece.chars() {
            if c.is_alphanumeric() || c == '_' {
                word.push(c);
            } else {
                flush(&mut word, &mut out);
                out.push(c);
            }
        }
        flush(&mut word, &mut out);
    }
    out
}

fn bounds_of(src: &str) -> Option<([f64; 3], [f64; 3])> {
    let m = joy_shape::make(src, false).ok()?;
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &m.parts {
        for v in &p.mesh.pos {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
    }
    (lo[0] <= hi[0]).then_some((lo, hi))
}

/// One recipe of the stack, each level centred on the top of the one below.
pub fn stack_recipe(words: &str, levels: &[KitAsk]) -> Result<Recipe> {
    if levels.len() < 2 {
        bail!("A stack needs two things or more.");
    }
    let mut out: Vec<String> = vec!["units mm".into()];
    let mut titles = vec![];
    let mut paint: Vec<(String, String)> = vec![];
    // Where the top of the stack is so far, and the middle of the level below.
    let mut top: Option<(f64, [f64; 2])> = None;
    for (n, ask) in levels.iter().enumerate() {
        let r = kit_recipe(words, ask, "kit");
        titles.push(r.title.clone());
        let src = r.source()?;
        let Some((lo, hi)) = bounds_of(&src) else { bail!("The {} kit didn't build.", ask.kit) };
        let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let d = match top {
            None => [0.0, 0.0, -lo[2]],
            Some((z, m)) => [m[0] - mid[0], m[1] - mid[1], z - lo[2]],
        };
        top = Some((d[2] + hi[2], [mid[0] + d[0], mid[1] + d[1]]));
        let f = |v: f64| (v * 1000.0).round() / 1000.0;
        let nudge = format!("  move {} {} {}", f(d[0]), f(d[1]), f(d[2]));
        let pre = format!("s{n}_");
        // Each level keeps its own colours ("a red lamp on a table").
        let names: Vec<String> = src.lines().filter_map(|l| l.strip_prefix("part ")).filter_map(|l| l.split_whitespace().next()).map(String::from).collect();
        for (part, colour) in &r.paint {
            if part.is_empty() || part == "*" {
                paint.extend(names.iter().map(|p| (format!("{pre}{p}"), colour.clone())));
            } else {
                paint.push((format!("{pre}{part}"), colour.clone()));
            }
        }
        let mut in_part = false;
        // Units are millimetres in every kit; the first line says so once.
        let unit = src.lines().find_map(|l| l.trim().strip_prefix("units ")).unwrap_or("mm").trim().to_string();
        if unit != "mm" {
            bail!("The {} kit isn't in millimetres.", ask.kit);
        }
        for l in src.lines().filter(|l| !l.trim_start().starts_with("units ") && !l.trim_start().starts_with("detail ")) {
            if l.starts_with("part ") {
                if in_part {
                    out.push(nudge.clone());
                }
                in_part = true;
            }
            out.push(prefixed(&src, l, &pre));
        }
        if in_part {
            out.push(nudge);
        }
    }
    let title = match titles.as_slice() {
        [one, two] => format!("{two} on {}", one.to_lowercase()),
        [first, rest @ ..] => format!("{} on {}", rest.iter().rev().map(|t| t.to_lowercase()).collect::<Vec<_>>().join(" on "), first.to_lowercase()),
        [] => String::new(),
    };
    let mut title: String = title.chars().take(60).collect();
    if let Some(c) = title.get(..1) {
        title = c.to_uppercase() + &title[1..];
    }
    Ok(Recipe { words: words.into(), title, written: out.join("\n") + "\n", paint, stretch: [1.0; 3], by: "kits".into(), ..Default::default() })
}
