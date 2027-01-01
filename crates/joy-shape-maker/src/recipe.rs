//! A recipe: how a thing is made, kept so it can be made again and changed
//! by words. A kit with knobs, or Joy Shape text written by someone (an
//! agent, a model, a person), plus the changes since: lines added to parts,
//! colours, stretch, turn, a pattern, lying down, parts that move.

use anyhow::{anyhow, Result};
use joy_shape::kits;
use serde::{Deserialize, Serialize};
use crate::words::KitAsk;
use std::path::Path;

/// How a thing is made: the Joy Shape text and everything that went into it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    /// What the owner asked for, as they said it.
    pub words: String,
    /// What it is called.
    pub title: String,
    /// The kit it was filled from, or empty when it was written freely.
    pub kit: String,
    pub knobs: Vec<(String, f64)>,
    /// A sign's words.
    pub text: Option<String>,
    /// Joy Shape text written by a model (empty for a kit: the kit is filled again).
    pub written: String,
    /// Lines added to a part by a change: (part, line).
    pub extra: Vec<(String, String)>,
    /// Colours set by a change, by part ("" = the first part).
    pub paint: Vec<(String, String)>,
    /// Stretch along x, y and z (1 = as made).
    pub stretch: [f64; 3],
    /// Turned about the up axis, in degrees.
    pub turn: f64,
    /// A pattern on the main part: "spots", "stripes" or "patches", or empty.
    pub pattern: String,
    /// The pattern's colour word, or empty for a shade that suits the thing.
    pub pattern_colour: String,
    /// Lying down: a tall thing on its back, a long one on its side.
    pub lying: bool,
    /// "low" or "normal" (empty: the file's own), how finely round things are cut.
    pub detail: String,
    /// Who wrote it: "kit", a model's name, or "kit, picked by <model>".
    pub by: String,
    /// What the owner's taste added when it was made ("in oak"), or empty.
    pub taste: String,
    /// Parts that move: a lid on a hinge, a drawer that slides.
    pub moves: Vec<Move>,
    /// An action this thing starts when pressed (in Joy Create, a Joy Flow's id), or empty.
    pub flow: String,
    /// That action's name, as its owner knows it.
    pub flow_name: String,
    /// The model file it was brought in from (its name), or empty when it was
    /// made here. A thing brought in is marked so, and isn't offered for sale.
    pub imported: String,
    /// Where the files its Joy Shape names are kept (a model brought in).
    pub files_dir: String,
}

/// A part that moves: on a hinge or a slide, open or shut.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Move {
    pub part: String,
    /// "hinge" or "slide".
    pub kind: String,
    /// Where the hinge is or which way it slides: left, right, back (a lid), front (a flap), up.
    pub side: String,
    pub open: bool,
}

impl Move {
    /// The usual way a part moves, from its name: doors swing, lids lift, drawers slide.
    pub fn usual(part: &str) -> Move {
        let p = part.to_lowercase();
        let (kind, side) = if ["drawer", "tray", "shelf"].iter().any(|w| p.contains(w)) {
            ("slide", "front")
        } else if ["lid", "top", "cover", "cap", "roof"].iter().any(|w| p.contains(w)) {
            ("hinge", "back")
        } else if ["flap", "hatch"].iter().any(|w| p.contains(w)) {
            ("hinge", "front")
        } else {
            ("hinge", "left")
        };
        Move { part: part.to_string(), kind: kind.into(), side: side.into(), open: false }
    }

    /// Moves a part's points (Joy Shape's own axes: z up, front is -y) to where they are open.
    pub fn apply(&self, pos: &mut [[f64; 3]]) {
        if !self.open {
            return;
        }
        match self.motion(pos) {
            Some(Motion::Slide(by)) => {
                for v in pos.iter_mut() {
                    for a in 0..3 {
                        v[a] += by[a];
                    }
                }
            }
            Some(Motion::Hinge { axis, pivot, deg }) => {
                let (sn, cs) = f64::to_radians(deg).sin_cos();
                for v in pos.iter_mut() {
                    let (a, b) = if axis == 2 { (0, 1) } else { (1, 2) };
                    let (x, y) = (v[a] - pivot[a], v[b] - pivot[b]);
                    v[a] = pivot[a] + x * cs - y * sn;
                    v[b] = pivot[b] + x * sn + y * cs;
                }
            }
            None => {}
        }
    }

    /// How a part with these points (shut) moves to open, in Joy Shape's axes.
    pub fn motion(&self, pos: &[[f64; 3]]) -> Option<Motion> {
        // A part that keeps moving has no open place: it moves in the file (see `keep_anims`).
        if pos.is_empty() || crate::words::keeps_moving(&self.kind) {
            return None;
        }
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for v in pos.iter() {
            for a in 0..3 {
                lo[a] = lo[a].min(v[a]);
                hi[a] = hi[a].max(v[a]);
            }
        }
        let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        if self.kind == "slide" {
            let (axis, by) = match self.side.as_str() {
                "up" => (2, size[2] * 0.8),
                "left" => (0, -size[0] * 0.8),
                "right" => (0, size[0] * 0.8),
                "back" => (1, size[1] * 0.8),
                _ => (1, -size[1].max(size[0] * 0.3) * 0.8),
            };
            let mut v = [0.0; 3];
            v[axis] = by;
            return Some(Motion::Slide(v));
        }
        // A hinge: about an edge, swinging out towards the front (or up, for a lid).
        let (axis, pivot, deg) = match self.side.as_str() {
            "right" => (2, [hi[0], lo[1], 0.0], 100.0),
            "back" => (0, [0.0, hi[1], hi[2]], -100.0),
            "front" => (0, [0.0, lo[1], lo[2]], 90.0),
            _ => (2, [lo[0], lo[1], 0.0], -100.0),
        };
        Some(Motion::Hinge { axis, pivot, deg })
    }
}

/// How a moving part goes from shut to open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Motion {
    /// Along this, all of it.
    Slide([f64; 3]),
    /// Round axis 0 (x) or 2 (z) through `pivot`, `deg` the right-handed way.
    Hinge { axis: usize, pivot: [f64; 3], deg: f64 },
}

impl Recipe {
    pub fn stretched(&self) -> [f64; 3] {
        if self.stretch == [0.0; 3] {
            [1.0; 3]
        } else {
            self.stretch
        }
    }

    /// The Joy Shape text this recipe makes.
    /// The files the recipe's Joy Shape names, read from `files_dir`. Only
    /// plain names are read, never a path that leaves that folder.
    pub fn files(&self) -> joy_shape::Files {
        let mut f = joy_shape::Files::new();
        if self.files_dir.is_empty() {
            return f;
        }
        for name in self.source().map(|s| joy_shape::files_needed(&s)).unwrap_or_default() {
            if name.contains(['/', '\\']) || name.contains("..") {
                continue;
            }
            if let Ok(b) = std::fs::read(Path::new(&self.files_dir).join(&name)) {
                f.insert(name, b);
            }
        }
        f
    }

    /// What the recipe makes, with its files.
    pub fn make(&self, strict: bool) -> std::result::Result<joy_shape::Model, Vec<joy_shape::Problem>> {
        let src = self.source().map_err(|e| vec![joy_shape::Problem { line: 0, col: 0, code: "recipe", message: format!("{e:#}"), hint: String::new() }])?;
        joy_shape::make_files(&src, strict, None, &self.files())
    }

    pub fn source(&self) -> Result<String> {
        let mut src = if self.kit.is_empty() {
            self.written.clone()
        } else {
            let kit = kits::all().into_iter().find(|k| k.name == self.kit).ok_or_else(|| anyhow!("There is no kit called {}.", self.kit))?;
            let knobs: Vec<(&str, f64)> = self.knobs.iter().map(|(k, v)| (k.as_str(), *v)).collect();
            kits::fill(&kit, &knobs, self.text.as_deref()).map_err(|e| anyhow!(e))?.0
        };
        if !self.extra.is_empty() {
            src = add_lines(&src, &self.extra);
        }
        if !self.detail.is_empty() {
            src = with_detail(&src, &self.detail);
        }
        Ok(src)
    }
}
fn with_detail(src: &str, detail: &str) -> String {
    let mut lines: Vec<String> = src.lines().filter(|l| !l.trim_start().starts_with("detail ")).map(String::from).collect();
    let at = lines.iter().position(|l| l.trim_start().starts_with("units ")).map(|i| i + 1).unwrap_or(0);
    lines.insert(at, format!("detail {detail}"));
    lines.join("\n") + "\n"
}

/// Joy Shape text with lines added at the end of named parts ("" = the first part).
fn add_lines(src: &str, extra: &[(String, String)]) -> String {
    let lines: Vec<&str> = src.lines().collect();
    let mut parts: Vec<(String, usize)> = vec![];
    for (i, l) in lines.iter().enumerate() {
        if let Some(rest) = l.trim_start().strip_prefix("part ").filter(|_| !l.starts_with(' ')) {
            parts.push((rest.split_whitespace().next().unwrap_or("").to_string(), i));
        }
    }
    let first = parts.first().map(|p| p.0.clone()).unwrap_or_default();
    // Where each part ends: before the next unindented line.
    let end_of = |start: usize| -> usize {
        let mut e = start + 1;
        while e < lines.len() && (lines[e].starts_with(' ') || lines[e].starts_with('\t') || lines[e].trim().is_empty()) {
            e += 1;
        }
        while e > start + 1 && lines[e - 1].trim().is_empty() {
            e -= 1;
        }
        e
    };
    let mut adds: Vec<(usize, String)> = vec![];
    for (part, line) in extra {
        let name = if part.is_empty() { &first } else { part };
        if let Some((_, start)) = parts.iter().find(|p| &p.0 == name) {
            adds.push((end_of(*start), format!("  {line}")));
        }
    }
    let mut out: Vec<String> = vec![];
    for (i, l) in lines.iter().enumerate() {
        for (_, a) in adds.iter().filter(|a| a.0 == i) {
            out.push(a.clone());
        }
        out.push(l.to_string());
    }
    for (_, a) in adds.iter().filter(|a| a.0 >= lines.len()) {
        out.push(a.clone());
    }
    out.join("\n") + "\n"
}

/// What a recipe makes, checked as closed solids, at the most detail the
/// room can still show (`room_left` triangles).
pub fn plain(problems: &[joy_shape::Problem]) -> String {
    problems.iter().take(2).map(|p| p.message.clone()).collect::<Vec<_>>().join("; ")
}

/// Builds a recipe into shape `id` (made with `name`) and puts its look on
/// the room's card `item`. Returns the triangles and size.
pub fn size_words(mm: &[f64; 3]) -> String {
    let big = mm.iter().cloned().fold(0.0, f64::max) >= 1000.0;
    let f = |v: f64| if big { format!("{:.2}", v / 1000.0).trim_end_matches('0').trim_end_matches('.').to_string() } else { format!("{:.0}", v / 10.0) };
    format!("{} × {} × {} {}", f(mm[0]), f(mm[1]), f(mm[2]), if big { "m" } else { "cm" })
}

/// A recipe that fills `ask`'s kit.
pub fn kit_recipe(words: &str, ask: &KitAsk, by: &str) -> Recipe {
    let title = kits::all().into_iter().find(|k| k.name == ask.kit).map(|k| title_of(&k.name)).unwrap_or_else(|| title_of(&ask.kit));
    Recipe {
        words: words.into(),
        title: if let Some(t) = &ask.text { format!("{title}: {t}").chars().take(60).collect() } else { title },
        kit: ask.kit.clone(),
        knobs: ask.knobs.clone(),
        text: ask.text.clone(),
        paint: ask.paint.iter().map(|c| (String::new(), c.clone())).collect(),
        stretch: [1.0; 3],
        by: by.into(),
        pattern: ask.pattern.as_ref().map(|p| p.0.clone()).unwrap_or_default(),
        pattern_colour: ask.pattern.as_ref().and_then(|p| p.1.clone()).unwrap_or_default(),
        lying: ask.lying,
        ..Default::default()
    }
}

pub fn title_of(kit: &str) -> String {
    match kit {
        "doorframe" => "Door frame".into(),
        "frame" => "Picture frame".into(),
        k => {
            let mut c = k.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

pub fn a_or_an(word: &str) -> &'static str {
    if word.trim_start().to_lowercase().starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }
}

/// What a stretch did, in one word.
pub fn stretch_word(s: &[f64; 3]) -> &'static str {
    let up = |v: f64| v > 1.0 + 1e-9;
    let down = |v: f64| v < 1.0 - 1e-9;
    if s.iter().all(|v| up(*v)) {
        "bigger"
    } else if s.iter().all(|v| down(*v)) {
        "smaller"
    } else if up(s[2]) {
        "taller"
    } else if down(s[2]) {
        "shorter"
    } else if up(s[0]) {
        "wider"
    } else if down(s[0]) {
        "narrower"
    } else if up(s[1]) {
        "deeper"
    } else {
        "shallower"
    }
}
