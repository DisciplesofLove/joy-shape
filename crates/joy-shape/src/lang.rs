//! The Joy Shape language: lines of plain words.
//!
//! ```text
//! // A flange with a ring of bolt holes
//! units mm
//! let bore = 10
//! material steel color #9aa0a6 metal 0.9 rough 0.35
//!
//! part flange in steel
//!   cylinder radius 40 height 8
//!   add cylinder radius 18 height 24
//!   subtract cylinder radius bore height 60
//!   subtract cylinder radius 4 height 30 around 8 radius 28
//! ```
//!
//! A file is `units`, `let`, `material` and `part` lines. A part's lines
//! are indented under it: the first makes the body, `add`, `subtract` and
//! `intersect` change it, `move`, `turn`, `scale` and `mirror` move all of
//! it. Numbers may carry a unit (`4cm`, `1.5in`); bare numbers are in the
//! file's units. Inside a line, write sums without spaces (`r*2`) or in
//! brackets (`(r * 2)`): a space starts the next value.

use crate::Problem;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    Mm,
    Cm,
    M,
    In,
    Ft,
    Deg,
}

impl Unit {
    pub fn parse(s: &str) -> Option<Unit> {
        Some(match s {
            "mm" => Unit::Mm,
            "cm" => Unit::Cm,
            "m" => Unit::M,
            "in" | "inch" | "inches" => Unit::In,
            "ft" | "foot" | "feet" => Unit::Ft,
            "deg" | "degrees" => Unit::Deg,
            _ => return None,
        })
    }

    /// Millimetres in one of this unit (degrees: 1).
    pub fn mm(self) -> f64 {
        match self {
            Unit::Mm => 1.0,
            Unit::Cm => 10.0,
            Unit::M => 1000.0,
            Unit::In => 25.4,
            Unit::Ft => 304.8,
            Unit::Deg => 1.0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Unit::Mm => "mm",
            Unit::Cm => "cm",
            Unit::M => "m",
            Unit::In => "in",
            Unit::Ft => "ft",
            Unit::Deg => "deg",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64, Option<Unit>),
    Word(String),
    Str(String),
    Color(String),
    Open,
    Close,
    Comma,
    Op(char),
    Eq,
    Colon,
}

#[derive(Clone, Debug)]
struct T {
    tok: Tok,
    pos: Pos,
    /// Whitespace came just before it.
    gap: bool,
}

/// Words with a meaning of their own; they can't name a value.
pub const WORDS: &[&str] = &[
    "units", "let", "material", "part", "in", "add", "subtract", "intersect", "move", "turn", "scale", "mirror", "copy", "color", "colour", "metal", "rough", "glow", "block", "cylinder", "cone", "sphere", "torus", "prism", "revolve", "radius", "diameter", "height", "width", "depth", "top", "bottom", "sides", "detail", "tube", "at", "around", "grid", "step", "start", "round", "chamfer", "vertical", "all", "edges", "x", "y", "z", "thread", "pitch", "length", "loft", "sweep", "path", "circle", "rect", "ngon", "outline", "text", "size", "font", "left", "right", "hollow", "open", "the", "of", "face", "faces", "edge", "front", "back", "horizontal", "blend", "ellipsoid", "capsule", "lathe", "soften", "bend", "twist", "from", "to", "pattern", "image", "clear", "fit", "mesh", "simplify",
];

fn lex_line(text: &str, line: usize) -> Result<Vec<T>, Problem> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    let mut gap = true;
    while i < chars.len() {
        let c = chars[i];
        let pos = Pos { line, col: i + 1 };
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            break;
        }
        if c.is_whitespace() {
            gap = true;
            i += 1;
            continue;
        }
        let tok = if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let s = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let num: String = chars[s..i].iter().collect();
            let v: f64 = num.parse().map_err(|_| Problem::at(pos, "bad_number", format!("'{num}' is not a number"), "Write numbers like 12, 0.5 or 4.25."))?;
            let us = i;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            let unit: String = chars[us..i].iter().collect();
            let unit = if unit.is_empty() {
                None
            } else {
                Some(Unit::parse(&unit).ok_or_else(|| Problem::at(pos, "bad_unit", format!("'{unit}' after {num} is not a unit"), "Units are mm, cm, m, in, ft for lengths and deg for angles, written straight after the number: 12mm."))?)
            };
            out.push(T { tok: Tok::Num(v, unit), pos, gap });
            gap = false;
            continue;
        } else if c.is_alphabetic() || c == '_' {
            let s = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '-') {
                i += 1;
            }
            // A trailing '-' belongs to a sum, not the word.
            while i > s + 1 && chars[i - 1] == '-' {
                i -= 1;
            }
            out.push(T { tok: Tok::Word(chars[s..i].iter().collect::<String>().to_lowercase()), pos, gap });
            gap = false;
            continue;
        } else if c == '#' {
            let s = i + 1;
            i += 1;
            while i < chars.len() && chars[i].is_ascii_hexdigit() {
                i += 1;
            }
            let hex: String = chars[s..i].iter().collect();
            if hex.len() != 6 {
                return Err(Problem::at(pos, "bad_color", format!("'#{hex}' is not a colour"), "Write colours as #rrggbb, like #9aa0a6, or a name like steel, oak, white."));
            }
            out.push(T { tok: Tok::Color(hex.to_lowercase()), pos, gap });
            gap = false;
            continue;
        } else if c == '"' {
            let s = i + 1;
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += 1;
            }
            if i >= chars.len() {
                return Err(Problem::at(pos, "open_quote", "this text has no closing quote".into(), "End the text with \"."));
            }
            let t: String = chars[s..i].iter().collect();
            i += 1;
            out.push(T { tok: Tok::Str(t), pos, gap });
            gap = false;
            continue;
        } else {
            match c {
                '(' => Tok::Open,
                ')' => Tok::Close,
                ',' => Tok::Comma,
                '=' => Tok::Eq,
                ':' => Tok::Colon,
                '+' | '-' | '*' | '/' => Tok::Op(c),
                _ => return Err(Problem::at(pos, "bad_character", format!("'{c}' has no meaning here"), "Lines are words, numbers, (x, y, z) points, #rrggbb colours and + - * / sums.")),
            }
        };
        out.push(T { tok, pos, gap });
        gap = false;
        i += 1;
    }
    Ok(out)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f64, Option<Unit>),
    Var(String, Pos),
    Neg(Box<Expr>),
    Bin(char, Box<Expr>, Box<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Word(String, Pos),
    Value(Expr, Pos),
    Point(Vec<Expr>, Pos),
    Text(String, Pos),
    Color(String, Pos),
}

impl Item {
    pub fn pos(&self) -> Pos {
        match self {
            Item::Word(_, p) | Item::Value(_, p) | Item::Point(_, p) | Item::Text(_, p) | Item::Color(_, p) => *p,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Join {
    First,
    Add,
    Subtract,
    Intersect,
}

/// One line inside a part: a verb and what follows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub verb: String,
    pub items: Vec<Item>,
    pub pos: Pos,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Units(Unit, Pos),
    /// How finely round things are cut: low 0.6, normal 1, high 1.6.
    Detail(f64, Pos),
    Let(String, Expr, Pos),
    Material(String, Vec<Item>, Pos),
    Part { name: String, material: Option<String>, steps: Vec<Step>, pos: Pos },
}

struct P {
    toks: Vec<T>,
    i: usize,
}

impl P {
    fn peek(&self) -> Option<&T> {
        self.toks.get(self.i)
    }

    fn end_pos(&self) -> Pos {
        self.toks.last().map(|t| Pos { line: t.pos.line, col: t.pos.col + 1 }).unwrap_or(Pos { line: 0, col: 0 })
    }

    fn expr(&mut self, loose: bool) -> Result<Expr, Problem> {
        let mut e = self.term(loose)?;
        while let Some(t) = self.peek() {
            match t.tok {
                Tok::Op(c @ ('+' | '-')) if loose || !t.gap => {
                    self.i += 1;
                    let r = self.term(loose)?;
                    e = Expr::Bin(c, Box::new(e), Box::new(r));
                }
                _ => break,
            }
        }
        Ok(e)
    }

    fn term(&mut self, loose: bool) -> Result<Expr, Problem> {
        let mut e = self.atom(loose)?;
        while let Some(t) = self.peek() {
            match t.tok {
                Tok::Op(c @ ('*' | '/')) if loose || !t.gap => {
                    self.i += 1;
                    let r = self.atom(loose)?;
                    e = Expr::Bin(c, Box::new(e), Box::new(r));
                }
                _ => break,
            }
        }
        Ok(e)
    }

    fn atom(&mut self, loose: bool) -> Result<Expr, Problem> {
        let Some(t) = self.peek().cloned() else {
            return Err(Problem::at(self.end_pos(), "missing_value", "a value is missing at the end of the line".into(), "Finish the line with a number or a name from a let line."));
        };
        self.i += 1;
        match t.tok {
            Tok::Num(v, u) => Ok(Expr::Num(v, u)),
            Tok::Word(w) if !WORDS.contains(&w.as_str()) => Ok(Expr::Var(w, t.pos)),
            Tok::Op('-') => Ok(Expr::Neg(Box::new(self.atom(loose)?))),
            Tok::Open => {
                let e = self.expr(true)?;
                match self.peek().map(|t| &t.tok) {
                    Some(Tok::Close) => {
                        self.i += 1;
                        Ok(e)
                    }
                    _ => Err(Problem::at(t.pos, "open_bracket", "this bracket is never closed".into(), "Close it with )")),
                }
            }
            Tok::Op(c) if !loose => Err(Problem::at(t.pos, "spaced_sum", format!("'{c}' with spaces around it starts a new value"), "Write the sum without spaces (r*2) or in brackets ((r * 2)).")),
            _ => Err(Problem::at(t.pos, "expected_value", format!("expected a number here, found {}", say(&t.tok)), "Put a number, a unit number like 4mm, or a name from a let line here.")),
        }
    }

    /// The rest of the line as words, values, points, texts and colours.
    fn items(&mut self) -> Result<Vec<Item>, Problem> {
        let mut out = vec![];
        while let Some(t) = self.peek().cloned() {
            match &t.tok {
                Tok::Comma | Tok::Colon => {
                    self.i += 1;
                }
                Tok::Word(w) if WORDS.contains(&w.as_str()) => {
                    self.i += 1;
                    out.push(Item::Word(w.clone(), t.pos));
                }
                Tok::Str(s) => {
                    self.i += 1;
                    out.push(Item::Text(s.clone(), t.pos));
                }
                Tok::Color(c) => {
                    self.i += 1;
                    out.push(Item::Color(c.clone(), t.pos));
                }
                Tok::Open if self.is_point() => {
                    self.i += 1;
                    let mut parts = vec![self.expr(true)?];
                    loop {
                        match self.peek().map(|t| t.tok.clone()) {
                            Some(Tok::Comma) => {
                                self.i += 1;
                                parts.push(self.expr(true)?);
                            }
                            Some(Tok::Close) => {
                                self.i += 1;
                                break;
                            }
                            _ => return Err(Problem::at(t.pos, "open_bracket", "this point is never closed".into(), "Write points as (x, y) or (x, y, z).")),
                        }
                    }
                    out.push(Item::Point(parts, t.pos));
                }
                _ => {
                    let e = self.expr(false)?;
                    out.push(Item::Value(e, t.pos));
                }
            }
        }
        Ok(out)
    }

    /// An opening bracket starts a point when a comma comes before its close.
    fn is_point(&self) -> bool {
        let mut depth = 0;
        for t in &self.toks[self.i..] {
            match t.tok {
                Tok::Open => depth += 1,
                Tok::Close => {
                    depth -= 1;
                    if depth == 0 {
                        return false;
                    }
                }
                Tok::Comma if depth == 1 => return true,
                _ => {}
            }
        }
        false
    }
}

fn say(t: &Tok) -> String {
    match t {
        Tok::Num(v, _) => format!("the number {v}"),
        Tok::Word(w) => format!("the word '{w}'"),
        Tok::Str(s) => format!("the text \"{s}\""),
        Tok::Color(c) => format!("the colour #{c}"),
        Tok::Open => "'('".into(),
        Tok::Close => "')'".into(),
        Tok::Comma => "','".into(),
        Tok::Op(c) => format!("'{c}'"),
        Tok::Eq => "'='".into(),
        Tok::Colon => "':'".into(),
    }
}

fn word(t: Option<&T>) -> Option<(String, Pos)> {
    match t {
        Some(T { tok: Tok::Word(w), pos, .. }) => Some((w.clone(), *pos)),
        _ => None,
    }
}

/// Reads a whole file into lines, or every problem found.
pub fn parse(src: &str) -> Result<Vec<Line>, Vec<Problem>> {
    let mut lines = vec![];
    let mut problems = vec![];
    let mut current: Option<(usize, Line)> = None;
    for (n, raw) in src.lines().enumerate() {
        let line = n + 1;
        let toks = match lex_line(raw, line) {
            Ok(t) => t,
            Err(p) => {
                problems.push(p);
                continue;
            }
        };
        if toks.is_empty() {
            continue;
        }
        let indent = raw.chars().take_while(|c| c.is_whitespace()).count();
        if let Some((part_indent, Line::Part { steps, .. })) = current.as_mut() {
            if indent > *part_indent {
                let mut p = P { toks, i: 0 };
                let Some((verb, pos)) = word(p.peek()) else {
                    problems.push(Problem::at(p.toks[0].pos, "expected_verb", format!("a part's line starts with a word, not {}", say(&p.toks[0].tok)), "Start with a shape (block, cylinder, cone, sphere, torus, prism, revolve) or add, subtract, intersect, hollow, round, chamfer, move, turn, scale, mirror, color, material."));
                    continue;
                };
                p.i = 1;
                match p.items() {
                    Ok(items) => steps.push(Step { verb, items, pos }),
                    Err(e) => problems.push(e),
                }
                continue;
            }
        }
        if indent > 0 && current.is_none() {
            // Indented but not under a part: read as a top line anyway.
        }
        if let Some((_, done)) = current.take() {
            lines.push(done);
        }
        let mut p = P { toks, i: 0 };
        let Some((head, pos)) = word(p.peek()) else {
            problems.push(Problem::at(p.toks[0].pos, "expected_word", format!("a line starts with a word, not {}", say(&p.toks[0].tok)), "Top lines start with units, let, material or part; a part's lines are indented under it."));
            continue;
        };
        p.i = 1;
        match head.as_str() {
            "units" => match word(p.peek()).and_then(|(w, _)| Unit::parse(&w)).filter(|u| *u != Unit::Deg) {
                Some(u) => lines.push(Line::Units(u, pos)),
                None => problems.push(Problem::at(pos, "bad_unit", "units needs mm, cm, m, in or ft".into(), "Write units mm (or cm, m, in, ft) as the first line.")),
            },
            "detail" => match word(p.peek()).map(|(w, _)| w) {
                Some(w) if matches!(w.as_str(), "low" | "normal" | "high") => lines.push(Line::Detail(
                    match w.as_str() {
                        "low" => 0.6,
                        "high" => 1.6,
                        _ => 1.0,
                    },
                    pos,
                )),
                _ => problems.push(Problem::at(pos, "bad_detail", "detail needs low, normal or high".into(), "Write detail low for light models (phones, Joy OS), detail high for smooth prints.")),
            },
            "let" => {
                let Some((name, npos)) = word(p.peek()) else {
                    problems.push(Problem::at(pos, "let_name", "let needs a name".into(), "Write let width = 40"));
                    continue;
                };
                if WORDS.contains(&name.as_str()) {
                    problems.push(Problem::at(npos, "reserved_name", format!("'{name}' is a word of the language and can't name a value"), "Pick another name, like w or plate_width."));
                    continue;
                }
                p.i += 1;
                if !matches!(p.peek().map(|t| &t.tok), Some(Tok::Eq)) {
                    problems.push(Problem::at(npos, "let_equals", format!("let {name} needs = and a value"), "Write let width = 40"));
                    continue;
                }
                p.i += 1;
                match p.expr(true) {
                    Ok(e) if p.i == p.toks.len() => lines.push(Line::Let(name, e, pos)),
                    Ok(_) => problems.push(Problem::at(p.toks[p.i].pos, "extra", "the line goes on after the value".into(), "One let per line.")),
                    Err(e) => problems.push(e),
                }
            }
            "material" => {
                let Some((name, _)) = word(p.peek()).filter(|(w, _)| !WORDS.contains(&w.as_str())) else {
                    problems.push(Problem::at(pos, "material_name", "material needs a name".into(), "Write material steel color #9aa0a6 metal 0.9 rough 0.35"));
                    continue;
                };
                p.i += 1;
                match p.items() {
                    Ok(items) => lines.push(Line::Material(name, items, pos)),
                    Err(e) => problems.push(e),
                }
            }
            "part" => {
                let Some((name, npos)) = word(p.peek()) else {
                    problems.push(Problem::at(pos, "part_name", "part needs a name".into(), "Write part base, then its lines indented under it."));
                    continue;
                };
                if WORDS.contains(&name.as_str()) {
                    problems.push(Problem::at(npos, "reserved_name", format!("'{name}' is a word of the language and can't name a part"), "Pick another name, like body or lid."));
                    continue;
                }
                p.i += 1;
                let mut material = None;
                if word(p.peek()).is_some_and(|(w, _)| w == "in") {
                    p.i += 1;
                    material = word(p.peek()).map(|(w, _)| w);
                    if material.is_none() {
                        problems.push(Problem::at(pos, "material_name", "in needs a material's name".into(), "Write part base in steel"));
                    }
                    p.i += 1;
                }
                if matches!(p.peek().map(|t| &t.tok), Some(Tok::Colon)) {
                    p.i += 1;
                }
                if p.i < p.toks.len() {
                    problems.push(Problem::at(p.toks[p.i].pos, "extra", "the part line goes on after its name".into(), "Write part name (in material), and the shapes on the indented lines below."));
                }
                current = Some((indent, Line::Part { name, material, steps: vec![], pos }));
            }
            other => problems.push(Problem::at(pos, "unknown_line", format!("'{other}' can't start a line here"), "Top lines start with units, let, material or part. Shapes and changes go on lines indented under a part.")),
        }
    }
    if let Some((_, done)) = current.take() {
        lines.push(done);
    }
    if problems.is_empty() {
        Ok(lines)
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_part() {
        let l = parse("units mm\nlet r = 4\npart a in steel\n  cylinder radius r*2 height (r + 1)\n  move 0 0 -5\n").unwrap();
        assert_eq!(l.len(), 3);
        let Line::Part { steps, material, .. } = &l[2] else { panic!() };
        assert_eq!(material.as_deref(), Some("steel"));
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[1].items.len(), 3);
        assert!(matches!(&steps[0].items[1], Item::Value(Expr::Bin('*', _, _), _)));
    }

    #[test]
    fn points_and_units() {
        let l = parse("part a\n  prism (0, 0) (2cm, 0) (0, 1in) height 5\n").unwrap();
        let Line::Part { steps, .. } = &l[0] else { panic!() };
        assert_eq!(steps[0].items.iter().filter(|i| matches!(i, Item::Point(..))).count(), 3);
    }

    #[test]
    fn problems_say_where_and_what_to_do() {
        let e = parse("units mm\npart a\n  block 4 4 4 * 2\nwidget 3\n").unwrap_err();
        assert_eq!(e.len(), 2);
        assert_eq!((e[0].line, e[0].code), (3, "spaced_sum"));
        assert!(!e[0].hint.is_empty());
        assert_eq!((e[1].line, e[1].code), (4, "unknown_line"));
    }
}
