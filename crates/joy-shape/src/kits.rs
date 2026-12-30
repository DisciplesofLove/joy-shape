//! Kits: ready-made objects written in Joy Shape with named knobs.
//!
//! A kit is an ordinary `.joyshape` file (see `kits/`). Its header says what
//! it is, and each knob is a `let` line with a range:
//!
//! ```text
//! // kit: table
//! // about: a table with a top and four square legs
//! // words: table desk dining
//! let wide = 1200       // knob 400..3000 how wide
//! // text words "WELCOME"      (a kit may have one text knob)
//! ```
//!
//! [`fill`] sets knobs (kept inside their ranges) and gives back plain Joy
//! Shape text, so a filled kit is checked and made like any other shape, and
//! it can be edited afterwards like any other shape.

use serde::Serialize;

const FILES: &[&str] = &[
    include_str!("../kits/table.joyshape"),
    include_str!("../kits/chair.joyshape"),
    include_str!("../kits/bookcase.joyshape"),
    include_str!("../kits/sign.joyshape"),
    include_str!("../kits/frame.joyshape"),
    include_str!("../kits/counter.joyshape"),
    include_str!("../kits/plinth.joyshape"),
    include_str!("../kits/doorframe.joyshape"),
    include_str!("../kits/lamp.joyshape"),
    include_str!("../kits/planter.joyshape"),
    include_str!("../kits/crate.joyshape"),
    include_str!("../kits/cup.joyshape"),
    include_str!("../kits/bench.joyshape"),
    include_str!("../kits/sofa.joyshape"),
    include_str!("../kits/bed.joyshape"),
    include_str!("../kits/desk.joyshape"),
    include_str!("../kits/stool.joyshape"),
    include_str!("../kits/cabinet.joyshape"),
    include_str!("../kits/fence.joyshape"),
    include_str!("../kits/gate.joyshape"),
    include_str!("../kits/stairs.joyshape"),
    include_str!("../kits/arch.joyshape"),
    include_str!("../kits/column.joyshape"),
    include_str!("../kits/window.joyshape"),
    include_str!("../kits/bottle.joyshape"),
    include_str!("../kits/vase.joyshape"),
    include_str!("../kits/bowl.joyshape"),
    include_str!("../kits/tray.joyshape"),
    include_str!("../kits/clock.joyshape"),
    include_str!("../kits/signpost.joyshape"),
    include_str!("../kits/trophy.joyshape"),
    include_str!("../kits/tree.joyshape"),
    include_str!("../kits/rock.joyshape"),
    include_str!("../kits/house.joyshape"),
    include_str!("../kits/car.joyshape"),
    include_str!("../kits/pine.joyshape"),
    include_str!("../kits/teddy.joyshape"),
    include_str!("../kits/dog.joyshape"),
    include_str!("../kits/cat.joyshape"),
    include_str!("../kits/bird.joyshape"),
    include_str!("../kits/fish.joyshape"),
    include_str!("../kits/bush.joyshape"),
    include_str!("../kits/flower.joyshape"),
    include_str!("../kits/cushion.joyshape"),
    include_str!("../kits/beanbag.joyshape"),
    include_str!("../kits/mushroom.joyshape"),
    include_str!("../kits/cloud.joyshape"),
    include_str!("../kits/figure.joyshape"),
    include_str!("../kits/rabbit.joyshape"),
    include_str!("../kits/horse.joyshape"),
    include_str!("../kits/elephant.joyshape"),
    include_str!("../kits/dinosaur.joyshape"),
    include_str!("../kits/dragon.joyshape"),
    include_str!("../kits/flyingbird.joyshape"),
    include_str!("../kits/butterfly.joyshape"),
    include_str!("../kits/cactus.joyshape"),
    include_str!("../kits/palm.joyshape"),
    include_str!("../kits/rose.joyshape"),
    include_str!("../kits/snowman.joyshape"),
    include_str!("../kits/robot.joyshape"),
    include_str!("../kits/boat.joyshape"),
    include_str!("../kits/plane.joyshape"),
    include_str!("../kits/guitar.joyshape"),
    include_str!("../kits/snail.joyshape"),
];

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Knob {
    pub name: String,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    /// What the knob means, in words ("how wide").
    pub about: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Kit {
    pub name: String,
    pub about: String,
    /// Words people use for it ("bookcase", "shelf", "shelves").
    pub words: Vec<String>,
    /// The file's units (mm unless it says otherwise).
    pub units: String,
    pub knobs: Vec<Knob>,
    /// The text knob's default, when the kit has one (a sign's words).
    pub text: Option<String>,
    #[serde(skip)]
    pub source: &'static str,
}

/// A knob set by [`fill`]: the asked value and the value used.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Set {
    pub knob: String,
    pub asked: f64,
    pub used: f64,
}

fn parse(src: &'static str) -> Kit {
    let mut kit = Kit { name: String::new(), about: String::new(), words: vec![], units: "mm".into(), knobs: vec![], text: None, source: src };
    for line in src.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("// kit:") {
            kit.name = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("// about:") {
            kit.about = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("// words:") {
            kit.words = v.split_whitespace().map(str::to_string).collect();
        } else if let Some(v) = l.strip_prefix("// text words ") {
            kit.text = Some(v.trim().trim_matches('"').to_string());
        } else if let Some(v) = l.strip_prefix("units ") {
            kit.units = v.trim().to_string();
        } else if let Some(rest) = l.strip_prefix("let ") {
            let Some((head, note)) = rest.split_once("// knob ") else { continue };
            let Some((name, value)) = head.split_once('=') else { continue };
            let mut it = note.splitn(2, ' ');
            let range = it.next().unwrap_or("");
            let about = it.next().unwrap_or("").trim().to_string();
            let Some((lo, hi)) = range.split_once("..") else { continue };
            let (Ok(value), Ok(min), Ok(max)) = (value.trim().parse::<f64>(), lo.parse::<f64>(), hi.parse::<f64>()) else { continue };
            kit.knobs.push(Knob { name: name.trim().to_string(), value, min, max, about });
        }
    }
    kit
}

/// Every kit.
pub fn all() -> Vec<Kit> {
    FILES.iter().map(|s| parse(s)).collect()
}

/// A kit by its name or one of its words.
pub fn find(word: &str) -> Option<Kit> {
    let w = word.trim().to_lowercase();
    let w = w.trim_end_matches('s');
    all().into_iter().find(|k| k.name == w || k.words.iter().any(|x| x.trim_end_matches('s') == w))
}

/// Fills a kit: knobs are set (each kept inside its range) and the text knob,
/// if given, replaces the kit's words. Returns the Joy Shape text and what
/// each asked knob became. Unknown knob names are a problem, not ignored.
pub fn fill(kit: &Kit, knobs: &[(&str, f64)], text: Option<&str>) -> Result<(String, Vec<Set>), String> {
    let mut values: Vec<(String, f64)> = kit.knobs.iter().map(|k| (k.name.clone(), k.value)).collect();
    let mut sets = vec![];
    for (name, asked) in knobs {
        let Some(k) = kit.knobs.iter().find(|k| k.name == *name) else {
            let names: Vec<&str> = kit.knobs.iter().map(|k| k.name.as_str()).collect();
            return Err(format!("the {} kit has no knob '{name}' (it has {})", kit.name, names.join(", ")));
        };
        if !asked.is_finite() {
            return Err(format!("{name} needs a number"));
        }
        let used = asked.clamp(k.min, k.max);
        // Counts are whole numbers.
        let used = if matches!(k.name.as_str(), "shelves" | "posts") { used.round() } else { used };
        values.iter_mut().find(|(n, _)| n == name).unwrap().1 = used;
        sets.push(Set { knob: name.to_string(), asked: *asked, used });
    }
    let words = text.map(str::trim).filter(|t| !t.is_empty());
    if let (Some(t), None) = (words, &kit.text) {
        return Err(format!("the {} kit takes no words (\"{t}\")", kit.name));
    }
    if let Some(t) = words {
        if t.contains('"') || t.contains('\n') {
            return Err("the words can't hold quote marks or new lines".into());
        }
    }
    // A sign grows to fit its words unless its width was asked for.
    if let Some(t) = words.or(kit.text.as_deref()) {
        let letter = values.iter().find(|(n, _)| n == "letter").map(|v| v.1);
        let asked_wide = knobs.iter().any(|(n, _)| *n == "wide");
        if let (Some(letter), false) = (letter, asked_wide) {
            let need = t.chars().count() as f64 * letter * 0.72 + letter;
            if let Some(w) = values.iter_mut().find(|(n, _)| n == "wide") {
                let max = kit.knobs.iter().find(|k| k.name == "wide").map_or(f64::MAX, |k| k.max);
                w.1 = w.1.max(need).min(max);
            }
        }
    }
    let mut out = String::with_capacity(kit.source.len() + 64);
    for line in kit.source.lines() {
        let l = line.trim_start();
        let replaced = l.strip_prefix("let ").and_then(|rest| {
            let (head, note) = rest.split_once("//")?;
            let (name, _) = head.split_once('=')?;
            let v = values.iter().find(|(n, _)| n == name.trim())?.1;
            Some(format!("let {} = {}       //{}", name.trim(), num(v), note))
        });
        match replaced {
            Some(r) => out.push_str(&r),
            None => match (&kit.text, words) {
                (Some(old), Some(new)) if line.contains(&format!("\"{old}\"")) && !l.starts_with("//") => {
                    out.push_str(&line.replace(&format!("\"{old}\""), &format!("\"{new}\"")))
                }
                _ => out.push_str(line),
            },
        }
        out.push('\n');
    }
    Ok((out, sets))
}

fn num(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if r.fract() == 0.0 { format!("{}", r as i64) } else { format!("{r}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kit_reads() {
        let kits = all();
        assert_eq!(kits.len(), 64);
        // Each word names one kit.
        let mut seen = std::collections::HashMap::new();
        for k in &kits {
            for w in k.words.iter().chain(std::iter::once(&k.name)) {
                if let Some(other) = seen.insert(w.clone(), k.name.clone()) {
                    assert_eq!(other, k.name, "'{w}' names both {other} and {}", k.name);
                }
            }
        }
        for k in &kits {
            assert!(!k.name.is_empty() && !k.about.is_empty() && !k.words.is_empty(), "{k:?}");
            assert!(!k.knobs.is_empty(), "{} has no knobs", k.name);
            for n in &k.knobs {
                assert!(n.min <= n.value && n.value <= n.max, "{} {n:?}", k.name);
            }
        }
        assert_eq!(find("shelves").unwrap().name, "bookcase");
        assert_eq!(find("Desk").unwrap().name, "desk");
        assert_eq!(find("couch").unwrap().name, "sofa");
        assert_eq!(find("bunny").unwrap().name, "rabbit");
        assert_eq!(find("seagull").unwrap().name, "flyingbird");
        assert_eq!(find("sailboat").unwrap().name, "boat");
        assert!(find("spaceship").is_none());
    }

    /// Every kit at its smallest, default, largest and mixed knob settings
    /// makes closed solids under the strict check.
    #[test]
    fn every_kit_makes_closed_solids_at_many_settings() {
        for k in all() {
            let lows: Vec<(&str, f64)> = k.knobs.iter().map(|n| (n.name.as_str(), n.min)).collect();
            let highs: Vec<(&str, f64)> = k.knobs.iter().map(|n| (n.name.as_str(), n.max)).collect();
            let mixed: Vec<(&str, f64)> = k.knobs.iter().enumerate().map(|(i, n)| (n.name.as_str(), if i % 2 == 0 { n.min } else { n.max })).collect();
            let mixed2: Vec<(&str, f64)> = k.knobs.iter().enumerate().map(|(i, n)| (n.name.as_str(), if i % 2 == 1 { n.min } else { n.max })).collect();
            let middle: Vec<(&str, f64)> = k.knobs.iter().map(|n| (n.name.as_str(), (n.min + n.max) / 2.0)).collect();
            for (label, knobs) in [("default", vec![]), ("low", lows), ("high", highs), ("mixed", mixed), ("mixed2", mixed2), ("middle", middle)] {
                let (src, _) = fill(&k, &knobs, None).unwrap();
                let m = crate::make(&src, true).unwrap_or_else(|e| panic!("{} at {label}: {e:?}\n{src}", k.name));
                assert!(m.parts.iter().all(|p| p.check.watertight), "{} at {label}", k.name);
            }
        }
    }

    #[test]
    fn filling_knobs_and_words() {
        let shelf = find("bookcase").unwrap();
        let (src, sets) = fill(&shelf, &[("wide", 2000.0), ("shelves", 5.4), ("tall", 99999.0)], None).unwrap();
        assert!(src.contains("let wide = 2000 ") && src.contains("let shelves = 5 ") && src.contains("let tall = 2600 "), "{src}");
        assert_eq!(sets[2], Set { knob: "tall".into(), asked: 99999.0, used: 2600.0 });
        let m = crate::make(&src, true).unwrap();
        assert!((m.parts[0].check.size[0] - 2000.0).abs() < 1e-6);
        assert!(fill(&shelf, &[("colour", 1.0)], None).unwrap_err().contains("no knob 'colour'"));
        assert!(fill(&shelf, &[], Some("HI")).is_err());

        let sign = find("sign").unwrap();
        let (src, _) = fill(&sign, &[], Some("Joy Bakery Open Daily")).unwrap();
        assert!(src.contains("\"Joy Bakery Open Daily\"") && !src.contains("\"WELCOME\" size"), "{src}");
        let m = crate::make(&src, true).unwrap();
        let (board, words) = (&m.parts[0].check, &m.parts[1].check);
        assert!(words.size[0] < board.size[0], "the board fits the words: {} vs {}", words.size[0], board.size[0]);
        assert!(fill(&sign, &[], Some("say \"hi\"")).is_err());
    }
}
