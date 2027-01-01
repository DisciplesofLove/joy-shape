//! Changes made to a recipe: the same words a person says in Joy Create
//! ("taller", "paint the legs black", "give it spots", "round the corners"),
//! applied to the recipe alone. Changes about where a thing stands in a
//! place (move it, copies, delete, the floor, turning) are not the thing's
//! own and are refused here; an app with places handles them itself.

use crate::recipe::{plain, stretch_word, Move, Recipe};
use crate::words::Change;
use anyhow::{anyhow, bail, Result};
use joy_shape::kits;

/// The part a word names: the part itself, or one whose name starts with it
/// ("leg" for "legs", "door" for "door_left").
pub fn part_named(parts: &[String], word: &str) -> Option<String> {
    let w = word.trim().to_lowercase();
    if w.is_empty() {
        return None;
    }
    parts.iter().find(|p| p.to_lowercase() == w).or_else(|| parts.iter().find(|p| {
        let p = p.to_lowercase();
        p.starts_with(&w) || w.starts_with(&p) || p.trim_end_matches('s') == w.trim_end_matches('s')
    })).cloned()
}

/// The recipe after a change, and what was done in words, with "{}" where
/// the thing's name goes ("Made {} taller"). The recipe is unchanged on an
/// error. `Undo` is the caller's: keep the recipes before and go back.
pub fn apply(now: &Recipe, c: &Change) -> Result<(Recipe, String)> {
    let mut next = now.clone();
    let parts = || -> Result<Vec<String>> { Ok(now.make(false).map_err(|p| anyhow!(plain(&p)))?.part_names()) };
    let said = match c {
        Change::Undo => bail!("Undo goes back to the recipe before; keep the recipes and use the last one."),
        Change::Move(_) | Change::Copies(_) | Change::Delete | Change::Floor(_) | Change::Turning(_) => {
            bail!("That is about where the thing stands in a place, not the thing itself. Move, copy or delete it in the app that shows it.")
        }
        Change::Stretch(s) => {
            let kit = (!now.kit.is_empty()).then(|| kits::all().into_iter().find(|x| x.name == now.kit)).flatten();
            // A kit grows by its knobs, so a taller bookcase keeps its board thickness.
            let mut rest = *s;
            if let Some(kit) = kit {
                for (axis, names) in [(0usize, &["wide"][..]), (1, &["deep"][..]), (2, &["tall", "seat"][..])] {
                    if (rest[axis] - 1.0).abs() < 1e-9 {
                        continue;
                    }
                    let mut moved = false;
                    for name in names {
                        if let Some(knob) = kit.knobs.iter().find(|x| x.name == *name) {
                            let at = next.knobs.iter().find(|x| x.0 == *name).map(|x| x.1).unwrap_or(knob.value);
                            let got = (at * rest[axis]).clamp(knob.min, knob.max);
                            next.knobs.retain(|x| x.0 != *name);
                            next.knobs.push((name.to_string(), got));
                            moved = true;
                            if *name == "tall" {
                                break;
                            }
                        }
                    }
                    if moved {
                        rest[axis] = 1.0;
                    }
                }
            }
            let st = next.stretched();
            next.stretch = [st[0] * rest[0], st[1] * rest[1], st[2] * rest[2]];
            if next.stretch.iter().any(|v| !(0.05..=20.0).contains(v)) {
                bail!("That's as far as it stretches (each way 0.05 to 20 times as made).");
            }
            format!("Made {{}} {}", stretch_word(s))
        }
        Change::Turn(a) => {
            next.turn = (next.turn + a).rem_euclid(360.0);
            if (a.abs() - 180.0).abs() < 1e-9 { "Turned {} around".to_string() } else { format!("Turned {{}} {:.0}° {}", a.abs(), if *a > 0.0 { "left" } else { "right" }) }
        }
        Change::Pose(knob, value) => {
            let kit = (!now.kit.is_empty()).then(|| kits::all().into_iter().find(|x| x.name == now.kit)).flatten();
            let Some(k) = kit.as_ref().and_then(|k| k.knobs.iter().find(|x| x.name == *knob)) else {
                let can: Vec<String> = kits::all().into_iter().filter(|k| k.knobs.iter().any(|x| x.name == *knob)).map(|k| k.name).collect();
                bail!("{} can't {knob}: that pose is on the {} kit{}. Write it again in Joy Shape for another pose.", if now.title.is_empty() { "It".to_string() } else { format!("The {}", now.title.to_lowercase()) }, can.join(", "), if can.len() == 1 { "" } else { "s" });
            };
            next.knobs.retain(|x| x.0 != *knob);
            next.knobs.push((knob.clone(), value.clamp(k.min, k.max)));
            match (knob.as_str(), *value > 0.5) {
                ("sit", true) => "Sat {} down".to_string(),
                ("sit", false) => "Stood {} up".to_string(),
                ("wave", true) => "{} waves now".to_string(),
                ("wave", false) => "{} stopped waving".to_string(),
                _ => format!("Set {{}}'s {knob} to {value}"),
            }
        }
        Change::Pattern(kind, colour) => {
            next.pattern = kind.clone();
            next.pattern_colour = colour.clone();
            if kind.is_empty() { "Took the pattern off {}".to_string() } else { format!("Gave {{}} {}{kind}", if colour.is_empty() { String::new() } else { format!("{colour} ") }) }
        }
        Change::Lie(down) => {
            // "Stand up" for a sitting dog or person stands it up; for a thing lying down, it stands back up.
            if !*down && !now.lying && now.knobs.iter().any(|k| k.0 == "sit" && k.1 > 0.0) {
                next.knobs.retain(|k| k.0 != "sit");
                next.knobs.push(("sit".into(), 0.0));
                "Stood {} up".to_string()
            } else {
                next.lying = *down;
                if *down { "Laid {} down".to_string() } else { "Stood {} back up".to_string() }
            }
        }
        Change::Paint(part, colour) => {
            let part = if part.is_empty() || part == "*" {
                part.clone()
            } else {
                let ps = parts()?;
                part_named(&ps, part).ok_or_else(|| anyhow!("It has no part called {part}. Its parts are {}.", ps.join(", ")))?
            };
            next.paint.retain(|p| p.0 != part && part != "*");
            next.paint.push((part.clone(), colour.clone()));
            let on = if part.is_empty() || part == "*" { String::new() } else { format!("'s {part}") };
            format!("Painted {{}}{on} {colour}")
        }
        Change::RoundCorners => {
            let m = now.make(false).map_err(|p| anyhow!(plain(&p)))?;
            let unit_mm = m.unit.mm();
            let size = crate::size_mm(&m, &now.stretched());
            let small = size.iter().cloned().fold(f64::MAX, f64::min).max(1.0);
            // The biggest rounding that works: thin boards only take a small one.
            let mut radii: Vec<f64> = [small * 0.06, 20.0, 10.0, 5.0, 2.0].into_iter().filter(|r| *r <= small * 0.08).collect();
            radii.dedup();
            let mut done = false;
            for (edges, r) in radii.iter().flat_map(|r| ["all edges", "the top edges", "the vertical edges"].map(|e| (e, *r))) {
                let mut tryit = next.clone();
                tryit.extra.push((String::new(), format!("round {edges} {:.2}", r / unit_mm)));
                if tryit.make(true).is_ok() {
                    next = tryit;
                    done = true;
                    break;
                }
            }
            if !done {
                bail!("I couldn't round its corners: its shape has no edges that round cleanly (soft, curved parts have none).");
            }
            "Rounded the corners of {}".to_string()
        }
        Change::HoleInMiddle => {
            let m = next.make(false).map_err(|p| anyhow!(plain(&p)))?;
            let unit_mm = m.unit.mm();
            let main = m.parts.first().ok_or_else(|| anyhow!("It has no parts."))?;
            let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
            for v in &main.mesh.pos {
                for a in 0..3 {
                    lo[a] = lo[a].min(v[a]);
                    hi[a] = hi[a].max(v[a]);
                }
            }
            let r = (hi[0] - lo[0]).min(hi[1] - lo[1]) * 0.15;
            let h = (hi[2] - lo[2]) + 4.0 / unit_mm;
            let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
            next.extra.push((String::new(), format!("subtract cylinder radius {r:.2} height {h:.2} move {:.2} {:.2} {:.2}", c[0], c[1], c[2])));
            "Cut a hole in the middle of {}".to_string()
        }
        Change::Moving(part, kind, _) if crate::words::keeps_moving(kind) || kind == "still" => {
            let ps = parts()?;
            // Every part the word names: "the wheels" are all four.
            let w = part.trim().to_lowercase();
            let w1 = w.trim_end_matches('s').to_string();
            let mut hit: Vec<String> = ps.iter().filter(|p| {
                let p = p.to_lowercase();
                p == w || p.trim_end_matches('s') == w1 || p.starts_with(&w1) || p.split(['_', '-', ' ']).any(|bit| bit.trim_end_matches('s') == w1)
            }).cloned().collect();
            if hit.is_empty() {
                hit.extend(part_named(&ps, part));
            }
            if hit.is_empty() {
                bail!("It has no part called {part}. Its parts are {}.", ps.join(", "));
            }
            next.moves.retain(|m| !hit.contains(&m.part));
            if kind != "still" {
                for h in &hit {
                    next.moves.push(Move { part: h.clone(), kind: kind.clone(), side: String::new(), open: true });
                }
            }
            let names = if hit.len() == 1 { format!("the {}", hit[0]) } else { format!("the {} ({} parts)", part.trim(), hit.len()) };
            match kind.as_str() {
                "still" => format!("Stopped {names} of {{}}"),
                "spin" => format!("Now {names} of {{}} keep spinning"),
                "wag" => format!("Now {names} of {{}} keep wagging"),
                "wave" => format!("Now {names} of {{}} keep waving"),
                _ => format!("Now {names} of {{}} keep bobbing"),
            }
        }
        Change::Moving(part, kind, side) => {
            let ps = parts()?;
            let part = part_named(&ps, part).ok_or_else(|| anyhow!("It has no part called {part}. Its parts are {}.", ps.join(", ")))?;
            let mut mv = Move::usual(&part);
            if !kind.is_empty() {
                mv.kind = kind.clone();
                if side.is_empty() {
                    mv.side = if kind == "slide" { "front".into() } else if mv.side == "front" && kind == "hinge" { "left".into() } else { mv.side.clone() };
                }
            }
            if !side.is_empty() {
                mv.side = side.clone();
            }
            mv.open = true;
            let how = if mv.kind == "slide" { format!("slides {}", if mv.side == "front" { "out".to_string() } else { mv.side.clone() }) } else { format!("swings open on a hinge at the {}", mv.side) };
            next.moves.retain(|m| m.part != part);
            next.moves.push(mv);
            format!("Now the {part} of {{}} {how}")
        }
        Change::Open(part, open) => {
            if next.moves.is_empty() {
                let ps = parts()?;
                let p = if part.is_empty() { None } else { part_named(&ps, part) };
                let p = p.or_else(|| ps.into_iter().find(|x| ["door", "lid", "drawer", "flap", "hatch", "cover"].iter().any(|w| x.to_lowercase().contains(w))));
                let Some(p) = p else { bail!("Nothing on it moves yet. Say which part, like \"make the lid open\".") };
                next.moves.push(Move::usual(&p));
            }
            let mut hit = Vec::new();
            for m in next.moves.iter_mut().filter(|m| part.is_empty() || m.part == *part || m.part.starts_with(part.as_str()) || part.starts_with(m.part.as_str())) {
                m.open = *open;
                hit.push(m.part.clone());
            }
            if hit.is_empty() {
                bail!("It has no moving {part}. What moves is: {}.", next.moves.iter().map(|m| m.part.clone()).collect::<Vec<_>>().join(", "));
            }
            format!("{} the {} of {{}}", if *open { "Opened" } else { "Closed" }, hit.join(" and "))
        }
        Change::Ask(w) => bail!("\"{w}\" needs a designer: rewrite the recipe's Joy Shape yourself, or let a model change it."),
    };
    Ok((next, said))
}

/// A change to one part that needs no designer: bigger or smaller, longer,
/// taller, moved ("move it up") or turned, about the part's own middle. The
/// part gets plain lines at its end (move, scale, turn), so the recipe stays
/// readable and undo works as for any change. None for other changes.
pub fn on_part(now: &Recipe, part: &str, c: &Change) -> Option<Result<(Recipe, String)>> {
    if !matches!(c, Change::Stretch(_) | Change::Move(_) | Change::Turn(_)) {
        return None;
    }
    Some((|| {
        let m = now.make(false).map_err(|p| anyhow!(plain(&p)))?;
        let names = m.part_names();
        let name = part_named(&names, part).ok_or_else(|| anyhow!("It has no part called {part}. Its parts are {}.", names.join(", ")))?;
        let p = m.parts.iter().find(|p| p.name == name).ok_or_else(|| anyhow!("It has no part called {part}."))?;
        let (lo, hi) = (p.check.min, p.check.max);
        let c0 = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
        // How big the whole thing is, for how far "a bit" goes.
        let (mut wlo, mut whi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for q in &m.parts {
            for a in 0..3 {
                wlo[a] = wlo[a].min(q.check.min[a]);
                whi[a] = whi[a].max(q.check.max[a]);
            }
        }
        let whole = (0..3).map(|a| whi[a] - wlo[a]).fold(0.0f64, f64::max).max(1e-9);
        let f = |v: f64| {
            let r = (v * 1000.0).round() / 1000.0;
            if r == 0.0 { "0".to_string() } else { format!("{r}") }
        };
        let around = |line: String| -> Vec<String> { vec![format!("move {} {} {}", f(-c0[0]), f(-c0[1]), f(-c0[2])), line, format!("move {} {} {}", f(c0[0]), f(c0[1]), f(c0[2]))] };
        let (lines, did) = match c {
            Change::Stretch(s) => {
                // "Longer" means along the part's own longest side, not the thing's width.
                let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
                let mut s = *s;
                let mut word = stretch_word(&s);
                let one_way = (0..3).filter(|&a| (s[a] - 1.0).abs() > 1e-9).count() == 1 && (s[0] - 1.0).abs() > 1e-9;
                if one_way {
                    let longest = if size[0] >= size[1] && size[0] >= size[2] { 0 } else if size[1] >= size[2] { 1 } else { 2 };
                    let k = s[0];
                    if k > 1.0 {
                        // Longer along its own length.
                        s = [1.0; 3];
                        s[longest] = k;
                        word = "longer";
                    } else {
                        // Thinner across its length.
                        s = [k; 3];
                        s[longest] = 1.0;
                        word = "thinner";
                    }
                }
                (around(format!("scale {} {} {}", f(s[0]), f(s[1]), f(s[2]))), format!("Made the {name} {word}"))
            }
            Change::Move(d) => {
                // Room steps (0.6 a move) become a tenth of the thing's size: right, up, towards you.
                let by = whole * 0.1 / 0.6;
                let v = [d[0] as f64 * by, -(d[2] as f64) * by, d[1] as f64 * by];
                let way = if d[1] > 0.0 { "up" } else if d[1] < 0.0 { "down" } else if d[0] > 0.0 { "right" } else if d[0] < 0.0 { "left" } else if d[2] > 0.0 { "forward" } else { "back" };
                (vec![format!("move {} {} {}", f(v[0]), f(v[1]), f(v[2]))], format!("Moved the {name} {way}"))
            }
            Change::Turn(a) => (around(format!("turn 0 0 {}", f(*a))), format!("Turned the {name} {:.0}°", a.abs())),
            _ => unreachable!(),
        };
        let mut next = now.clone();
        for l in lines {
            next.extra.push((name.clone(), l));
        }
        Ok((next, did))
    })())
}
