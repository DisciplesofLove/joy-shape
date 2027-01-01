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
        let tails = [" on top of that", " on top of it", " on that", " on it", " on top", " inside it", " in it", " inside"];
        for piece in with[1].split(" and ") {
            let p = piece.trim();
            let Some(thing) = tails.iter().find_map(|t| p.strip_suffix(t)) else { return None };
            levels.push(thing.trim().to_string());
        }
        return asks(&levels);
    }
    // "X on Y on Z": top first.
    let mut levels: Vec<String> = split_levels(&low).into_iter().map(|(s, _)| s).collect();
    if levels.len() < 2 {
        return None;
    }
    levels.reverse();
    asks(&levels)
}

/// "X on Y in Z" as its pieces, top first, each with whether it is in
/// (rather than on) the next one.
fn split_levels(low: &str) -> Vec<(String, bool)> {
    let mut out = vec![];
    let mut rest = low.to_string();
    let joins: [(&str, bool); 6] = [(" on top of ", false), (" on ", false), (" inside of ", true), (" inside ", true), (" in a ", true), (" in the ", true)];
    loop {
        let next = joins.iter().filter_map(|(j, inside)| rest.find(j).map(|at| (at, *j, *inside))).min_by_key(|(at, j, _)| (*at, usize::MAX - j.len()));
        let Some((at, j, inside)) = next else { break };
        out.push((rest[..at].trim().to_string(), inside));
        // " in a crate" keeps its "a".
        let keep = if j.starts_with(" in ") { " in ".len() } else { j.len() };
        rest = rest[at + keep..].trim().to_string();
    }
    out.push((rest.trim().to_string(), false));
    out
}

/// For each level of a stack, bottom first, whether it goes in the level
/// below ("a ball in a crate") rather than on it. Only "X in Y" and "Y
/// with an X in it" say so; anything else stands on.
pub fn insides(text: &str) -> Vec<bool> {
    let low = text.to_lowercase();
    let low = low.trim().trim_end_matches(['.', '!']);
    let with: Vec<&str> = low.splitn(2, " with ").collect();
    if with.len() == 2 {
        let mut out = vec![false];
        for piece in with[1].split(" and ") {
            let p = piece.trim();
            out.push(p.ends_with(" in it") || p.ends_with(" inside it") || p.ends_with(" inside"));
        }
        return out;
    }
    let pieces = split_levels(low);
    // Top first: piece k is in piece k+1. Bottom first: level n is in level n-1.
    let mut out: Vec<bool> = pieces.iter().map(|(_, inside)| *inside).collect();
    out.reverse();
    // out[0] is the bottom's own flag (always false); shift so out[n] says level n is in n-1.
    let n = out.len();
    let mut shifted = vec![false; n];
    for i in 1..n {
        shifted[i] = out[i];
    }
    shifted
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

/// The box around what a Joy Shape text makes, and its triangles.
fn built(src: &str) -> Option<([f64; 3], [f64; 3], Vec<[[f64; 3]; 3]>)> {
    let m = joy_shape::make(src, false).ok()?;
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    let mut tris = vec![];
    for p in &m.parts {
        for v in &p.mesh.pos {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        tris.extend(p.mesh.tri.iter().map(|t| t.map(|i| p.mesh.pos[i as usize])));
    }
    (lo[0] <= hi[0]).then_some((lo, hi, tris))
}

/// How high something standing on `tris` rests when its footprint is
/// `foot` (x and y ranges): the highest surface under any of 7 × 7 points
/// across it. A teddy on a chair rests on the seat, not the top of the
/// back; a crate on a crate rests on the rims; a small thing on an open
/// crate stands on its floor. None when nothing is under it.
fn rest_height(tris: &[[[f64; 3]; 3]], foot: [(f64, f64); 2]) -> Option<f64> {
    const N: usize = 7;
    let mut best: Option<f64> = None;
    for i in 0..N {
        for j in 0..N {
            let x = foot[0].0 + (foot[0].1 - foot[0].0) * i as f64 / (N - 1) as f64;
            let y = foot[1].0 + (foot[1].1 - foot[1].0) * j as f64 / (N - 1) as f64;
            for t in tris {
                let [a, b, c] = *t;
                let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
                if d.abs() < 1e-12 {
                    continue;
                }
                let u = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / d;
                let v = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / d;
                let w = 1.0 - u - v;
                if u >= -1e-9 && v >= -1e-9 && w >= -1e-9 {
                    let z = u * a[2] + v * b[2] + w * c[2];
                    best = Some(best.map_or(z, |m: f64| m.max(z)));
                }
            }
        }
    }
    best
}

/// The rim height when the footprint sits in something walled on all four
/// sides (an open crate, a box, a bowl) well above `floor`; None when it's
/// open on a side (a chair seat with a back on one side only).
fn rim(tris: &[[[f64; 3]; 3]], foot: [(f64, f64); 2], floor: f64) -> Option<f64> {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for t in tris {
        for p in t {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let (cx, cy) = ((foot[0].0 + foot[0].1) / 2.0, (foot[1].0 + foot[1].1) / 2.0);
    // Each side: the highest point on a line from the footprint's edge out
    // to the outside edge (a wall's top), or None when the footprint already
    // reaches past that side.
    let side = |from: [f64; 2], to: [f64; 2]| -> Option<f64> {
        let mut best: Option<f64> = None;
        for i in 1..=24 {
            let t = i as f64 / 24.0;
            let (x, y) = (from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t);
            if let Some(h) = rest_height(tris, [(x, x), (y, y)]) {
                best = Some(best.map_or(h, |b: f64| b.max(h)));
            }
        }
        best
    };
    if foot[0].1 >= hi[0] || foot[0].0 <= lo[0] || foot[1].1 >= hi[1] || foot[1].0 <= lo[1] {
        return None;
    }
    let mut least = f64::MAX;
    for (from, to) in [
        ([foot[0].1, cy], [hi[0] - 1e-6, cy]),
        ([foot[0].0, cy], [lo[0] + 1e-6, cy]),
        ([cx, foot[1].1], [cx, hi[1] - 1e-6]),
        ([cx, foot[1].0], [cx, lo[1] + 1e-6]),
    ] {
        least = least.min(side(from, to)?);
    }
    (least > floor + 30.0).then_some(least)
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
    // The level below, where it stands: its triangles and its middle.
    let mut below: Option<(Vec<[[f64; 3]; 3]>, f64, [f64; 2])> = None;
    let inside = insides(words);
    for (n, ask) in levels.iter().enumerate() {
        let goes_in = inside.len() == levels.len() && inside[n];
        let r = kit_recipe(words, ask, "kit");
        titles.push(r.title.clone());
        let src = r.source()?;
        let Some((lo, hi, tris)) = built(&src) else { bail!("The {} kit didn't build.", ask.kit) };
        let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let d = match &below {
            None => [0.0, 0.0, -lo[2]],
            Some((under, top, m)) => {
                let (dx, dy) = (m[0] - mid[0], m[1] - mid[1]);
                let foot = [(lo[0] + dx, hi[0] + dx), (lo[1] + dy, hi[1] + dy)];
                let floor = rest_height(under, foot).unwrap_or(*top);
                // "On" an open box rests on its rim; "in" it stands on its floor.
                let z = match (goes_in, rim(under, foot, floor)) {
                    (false, Some(rim)) => rim,
                    _ => floor,
                };
                [dx, dy, z - lo[2]]
            }
        };
        let placed: Vec<[[f64; 3]; 3]> = tris.iter().map(|t| t.map(|p| [p[0] + d[0], p[1] + d[1], p[2] + d[2]])).collect();
        below = Some((placed, d[2] + hi[2], [mid[0] + d[0], mid[1] + d[1]]));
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
    // Top first: "lamp in crate on table".
    let mut title = String::new();
    for n in (0..titles.len()).rev() {
        title.push_str(&titles[n].to_lowercase());
        if n > 0 {
            title.push_str(if inside.len() == titles.len() && inside[n] { " in " } else { " on " });
        }
    }
    let mut title: String = title.chars().take(60).collect();
    if let Some(c) = title.get(..1) {
        title = c.to_uppercase() + &title[1..];
    }
    Ok(Recipe { words: words.into(), title, written: out.join("\n") + "\n", paint, stretch: [1.0; 3], by: "kits".into(), ..Default::default() })
}
