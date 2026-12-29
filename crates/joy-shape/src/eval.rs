//! Lines to solids: values, materials, shapes and the steps of each part.

use crate::csg::{self, Poly};
use crate::geom::{Xf, V3};
use crate::lang::{Expr, Item, Line, Pos, Step, Unit};
use crate::soft::{self, Sdf};
use crate::{mesh, more, pick, prims, text, Material, Problem};
use std::collections::HashMap;

/// Most copies one shape line may make (around, grid, at together).
const MAX_COPIES: usize = 2000;
const MAX_SIDES: usize = 512;

pub struct Built {
    pub unit: Unit,
    /// Name, material, polygons, where it starts, and whether it is soft (drawn smooth).
    pub parts: Vec<(String, Material, Vec<Poly>, Pos, bool)>,
    /// Parts made from an imported model: whether it is closed, and whether
    /// it is still the model as brought in (no booleans since).
    pub imported: Vec<(String, bool, bool)>,
    /// Things worth telling the owner that are not problems (what a repair did).
    pub notes: Vec<String>,
    /// Boolean tolerance in the file's units.
    pub eps: f64,
}

struct Env<'f> {
    files: &'f crate::Files,
    notes: std::cell::RefCell<Vec<String>>,
    /// Whether the last model brought in came out of repair closed.
    import_closed: std::cell::Cell<Option<bool>>,
    unit: Unit,
    /// How round round things are: 1 normal, below 1 fewer sides.
    detail: f64,
    vars: HashMap<String, f64>,
    materials: HashMap<String, Material>,
}

type R<T> = Result<T, Problem>;

impl Env<'_> {
    /// Sides for a circle of radius `r` (file units): more for bigger
    /// circles, never fewer than 12, so small holes stay cheap to draw.
    fn auto_sides(&self, r: f64) -> usize {
        let mm = (r * self.unit.mm()).abs();
        let n = (6.0 * mm.sqrt() * self.detail).round() as usize;
        n.div_ceil(4).max(3) * 4
    }

    fn sides_for(&self, r: f64) -> usize {
        // Light models may go down to 8 sides on small circles.
        let least = ((12.0 * self.detail.min(1.0)) / 4.0).ceil() as usize * 4;
        self.auto_sides(r).clamp(least.max(8), 128)
    }
    fn value(&self, e: &Expr, pos: Pos) -> R<f64> {
        Ok(match e {
            Expr::Num(v, None) => *v,
            Expr::Num(v, Some(Unit::Deg)) => *v,
            Expr::Num(v, Some(u)) => v * u.mm() / self.unit.mm(),
            Expr::Var(n, p) => *self.vars.get(n).ok_or_else(|| Problem::at(*p, "unknown_name", format!("'{n}' has no value"), &format!("Give it one first with a line like: let {n} = 10")))?,
            Expr::Neg(a) => -self.value(a, pos)?,
            Expr::Bin(op, a, b) => {
                let (a, b) = (self.value(a, pos)?, self.value(b, pos)?);
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    _ => {
                        if b == 0.0 {
                            return Err(Problem::at(pos, "divide_by_zero", "this sum divides by zero".into(), "Check the value after /."));
                        }
                        a / b
                    }
                }
            }
        })
    }
}

/// A shape line split into runs: the values before any word, then each word with the values after it.
struct Runs<'a> {
    verb: &'a str,
    pos: Pos,
    runs: Vec<(Option<(&'a str, Pos)>, Vec<&'a Item>)>,
}

impl<'a> Runs<'a> {
    fn new(verb: &'a str, pos: Pos, items: &'a [Item]) -> Runs<'a> {
        let mut runs: Vec<(Option<(&str, Pos)>, Vec<&Item>)> = vec![(None, vec![])];
        for it in items {
            match it {
                Item::Word(w, p) => runs.push((Some((w.as_str(), *p)), vec![])),
                other => runs.last_mut().map(|r| r.1.push(other)).unwrap_or(()),
            }
        }
        Runs { verb, pos, runs }
    }

    fn has(&self, w: &str) -> bool {
        self.runs.iter().any(|r| r.0.is_some_and(|(x, _)| x == w))
    }

    fn after(&self, w: &str) -> Option<&Vec<&'a Item>> {
        self.runs.iter().find(|r| r.0.is_some_and(|(x, _)| x == w)).map(|r| &r.1)
    }

    fn nums(env: &Env, items: &[&Item]) -> R<Vec<f64>> {
        items
            .iter()
            .map(|it| match it {
                Item::Value(e, p) => env.value(e, *p),
                other => Err(Problem::at(other.pos(), "expected_number", "expected a number here".into(), "Give a plain number, a unit number like 4mm, or a let name.")),
            })
            .collect()
    }

    fn num(&self, env: &Env, w: &str) -> R<Option<f64>> {
        match self.after(w) {
            None => Ok(None),
            Some(items) => {
                let v = Self::nums(env, items)?;
                match v.as_slice() {
                    [x] => Ok(Some(*x)),
                    _ => Err(Problem::at(self.pos, "one_number", format!("{w} takes one number, it has {}", v.len()), &format!("Write {w} and one number, like {w} 10."))),
                }
            }
        }
    }

    fn need(&self, env: &Env, w: &str, example: &str) -> R<f64> {
        self.num(env, w)?.ok_or_else(|| Problem::at(self.pos, "missing", format!("{} needs {w}", self.verb), &format!("For example: {example}")))
    }

    fn positional(&self, env: &Env) -> R<Vec<f64>> {
        Self::nums(env, &self.runs[0].1)
    }

    fn triple(&self, env: &Env, w: &str) -> R<Option<V3>> {
        match self.after(w) {
            None => Ok(None),
            Some(items) => {
                let v = point_or_nums(env, items)?;
                match v.as_slice() {
                    [x, y, z] => Ok(Some([*x, *y, *z])),
                    _ => Err(Problem::at(self.pos, "three_numbers", format!("{w} takes x y z"), &format!("Write {w} 0 0 10 or {w} (0, 0, 10)."))),
                }
            }
        }
    }

    fn points(&self, env: &Env, items: &[&Item]) -> R<Vec<Vec<f64>>> {
        items
            .iter()
            .map(|it| match it {
                Item::Point(es, p) => es.iter().map(|e| env.value(e, *p)).collect(),
                other => Err(Problem::at(other.pos(), "expected_point", "expected a point like (1, 2) here".into(), "Write points in brackets: (x, y) or (x, y, z).")),
            })
            .collect()
    }

    fn sides(&self, env: &Env, w: &str, default: usize) -> R<usize> {
        let n = self.num(env, w)?.map(|v| v.round() as i64).unwrap_or(default as i64);
        if !(3..=MAX_SIDES as i64).contains(&n) {
            return Err(Problem::at(self.pos, "bad_sides", format!("{w} must be 3 to {MAX_SIDES}, not {n}"), "48 looks round for most parts; 96 for big round faces."));
        }
        Ok(n as usize)
    }
}

fn point_or_nums(env: &Env, items: &[&Item]) -> R<Vec<f64>> {
    if let [Item::Point(es, p)] = items {
        return es.iter().map(|e| env.value(e, *p)).collect();
    }
    Runs::nums(env, items)
}

/// An outline word with its values: circle R, rect W D, ngon N R, outline (x, y)...
fn outline_of(env: &Env, w: &str, vals: &[&Item], pos: Pos) -> R<Vec<[f64; 2]>> {
    let nums = |n: usize, ex: &str| -> R<Vec<f64>> {
        let v = Runs::nums(env, vals)?;
        if v.len() != n || v.iter().any(|x| *x <= 0.0) {
            return Err(Problem::at(pos, "outline", format!("{w} takes {n} number{} above 0", if n == 1 { "" } else { "s" }), &format!("For example: {ex}")));
        }
        Ok(v)
    };
    Ok(match w {
        "circle" => {
            let v = nums(1, "circle 10 (the radius)")?;
            more::circle(v[0], env.sides_for(v[0]))
        }
        "rect" => {
            let v = nums(2, "rect 40 20 (width and depth)")?;
            let (a, b) = (v[0] / 2.0, v[1] / 2.0);
            vec![[-a, -b], [a, -b], [a, b], [-a, b]]
        }
        "ngon" => {
            let v = nums(2, "ngon 6 10 (sides, then radius)")?;
            if v[0].round() < 3.0 || v[0].round() > MAX_SIDES as f64 {
                return Err(Problem::at(pos, "outline", "ngon needs 3 or more sides".into(), "For example: ngon 6 10"));
            }
            more::ngon(v[0].round() as usize, v[1])
        }
        "outline" => {
            let pts: Vec<[f64; 2]> = vals
                .iter()
                .map(|it| match it {
                    Item::Point(es, p) if es.len() == 2 => Ok([env.value(&es[0], *p)?, env.value(&es[1], *p)?]),
                    other => Err(Problem::at(other.pos(), "expected_point", "outline takes points of two numbers".into(), "Write outline (0, 0) (20, 0) (10, 15).")),
                })
                .collect::<R<_>>()?;
            if pts.len() < 3 || prims::area2(&pts).abs() < 1e-12 {
                return Err(Problem::at(pos, "outline", "an outline needs 3 or more points around an area".into(), "Write outline (0, 0) (20, 0) (10, 15)."));
            }
            more::tidy(pts)
        }
        other => return Err(Problem::at(pos, "outline", format!("'{other}' is not an outline"), "Outlines are circle R, rect W D, ngon N R and outline (x, y) ...")),
    })
}

fn positive(v: f64, what: &str, pos: Pos) -> R<f64> {
    if v > 0.0 && v.is_finite() {
        Ok(v)
    } else {
        Err(Problem::at(pos, "not_positive", format!("{what} must be more than 0, not {v}"), "Sizes are lengths above zero."))
    }
}

const SHAPES: &[&str] = &["block", "cylinder", "cone", "sphere", "torus", "prism", "revolve", "thread", "loft", "sweep", "text", "ellipsoid", "capsule", "tube", "lathe", "mesh"];
const SHAPE_LIST: &str = "Shapes are block, cylinder, cone, sphere, torus, prism, revolve, thread, loft, sweep and text, the soft ones: ellipsoid, capsule, tube and lathe, and mesh \"file.stl\" for a model you bring in.";
/// Shapes that only exist as soft (distance field) shapes.
const SOFT_SHAPES: &[&str] = &["ellipsoid", "capsule", "tube", "lathe"];

const PLACE: &[&str] = &["turn", "move", "around", "grid", "step", "at", "start"];

fn shape(env: &Env, verb: &str, items: &[Item], pos: Pos, eps: f64) -> R<Vec<Poly>> {
    // The shape's own words, then where it goes (radius after around is the ring's).
    let cut = items.iter().position(|i| matches!(i, Item::Word(w, _) if PLACE.contains(&w.as_str()))).unwrap_or(items.len());
    let r = Runs::new(verb, pos, &items[..cut]);
    let pl = Runs::new(verb, pos, &items[cut..]);
    let radius = |r: &Runs| -> R<Option<f64>> {
        Ok(match (r.num(env, "radius")?, r.num(env, "diameter")?) {
            (Some(v), _) => Some(v),
            (None, Some(d)) => Some(d / 2.0),
            _ => None,
        })
    };
    let base = match verb {
        "block" => {
            let p = r.positional(env)?;
            let mut s = match p.as_slice() {
                [a] => [*a, *a, *a],
                [a, b, c] => [*a, *b, *c],
                [] => [0.0; 3],
                _ => return Err(Problem::at(pos, "block_size", format!("block takes 1 or 3 sizes, it has {}", p.len()), "Write block 80 40 8 (width depth height) or block 10 for a cube.")),
            };
            for (k, w) in ["width", "depth", "height"].iter().enumerate() {
                if let Some(v) = r.num(env, w)? {
                    s[k] = v;
                }
            }
            for (k, w) in ["width", "depth", "height"].iter().enumerate() {
                positive(s[k], &format!("block {w}"), pos)?;
            }
            // Edges: round vertical edges R, chamfer vertical edges C, chamfer (all) edges C.
            let edge = ["round", "chamfer"].into_iter().find(|w| r.has(w));
            match edge {
                None => prims::block(s),
                Some(kind) => {
                    let mut amount = None;
                    let mut vertical = false;
                    let mut seen = false;
                    for (w, vals) in &r.runs {
                        let Some((w, _)) = w else { continue };
                        if *w == kind {
                            seen = true;
                        } else if seen && !matches!(*w, "vertical" | "all" | "edges") {
                            break;
                        }
                        if seen {
                            vertical |= *w == "vertical";
                            if amount.is_none() && !vals.is_empty() {
                                amount = Runs::nums(env, vals)?.first().copied();
                            }
                        }
                    }
                    let a = positive(amount.ok_or_else(|| Problem::at(pos, "edge_amount", format!("{kind} needs a size"), &format!("Write {kind} vertical edges 2 or {kind} edges 2.")))?, kind, pos)?;
                    let limit = if kind == "round" || vertical { s[0].min(s[1]) / 2.0 } else { s[0].min(s[1]).min(s[2]) / 2.0 };
                    if a >= limit {
                        return Err(Problem::at(pos, "edge_too_big", format!("{kind} {a} is too big for this block"), &format!("Keep it under {limit:.3}, half the smallest side it cuts.")));
                    }
                    if kind == "round" {
                        if !vertical && r.has("edges") && r.has("all") {
                            return Err(Problem::at(pos, "not_yet", "rounding every edge is not in this version".into(), "Use round vertical edges R, or chamfer edges C for every edge."));
                        }
                        prims::prism(&prims::rect_outline(s[0], s[1], 0.0, a, 8), s[2])
                    } else if vertical {
                        prims::prism(&prims::rect_outline(s[0], s[1], a, 0.0, 0), s[2])
                    } else {
                        prims::chamfered_block(s, a, eps)
                    }
                }
            }
        }
        "cylinder" => {
            let p = r.positional(env)?;
            let rad = radius(&r)?.or(p.first().copied()).ok_or_else(|| Problem::at(pos, "missing", "cylinder needs radius or diameter".into(), "For example: cylinder radius 10 height 20"))?;
            let h = r.num(env, "height")?.or(p.get(1).copied()).ok_or_else(|| Problem::at(pos, "missing", "cylinder needs height".into(), "For example: cylinder radius 10 height 20"))?;
            prims::cylinder(positive(rad, "radius", pos)?, rad, positive(h, "height", pos)?, r.sides(env, "sides", env.sides_for(rad))?)
        }
        "cone" => {
            let bottom = radius(&r)?.or(r.num(env, "bottom")?).ok_or_else(|| Problem::at(pos, "missing", "cone needs radius (the bottom) ".into(), "For example: cone radius 10 top 4 height 20"))?;
            let top = r.num(env, "top")?.unwrap_or(0.0);
            if top < 0.0 {
                return Err(Problem::at(pos, "not_positive", "cone top can't be below 0".into(), "top 0 makes a point."));
            }
            let h = r.need(env, "height", "cone radius 10 top 4 height 20")?;
            prims::cylinder(positive(bottom, "radius", pos)?, top, positive(h, "height", pos)?, r.sides(env, "sides", env.sides_for(bottom.max(top)))?)
        }
        "sphere" => {
            let rad = radius(&r)?.or(r.positional(env)?.first().copied()).ok_or_else(|| Problem::at(pos, "missing", "sphere needs radius or diameter".into(), "For example: sphere radius 10"))?;
            prims::sphere(positive(rad, "radius", pos)?, r.sides(env, "detail", env.sides_for(rad).max(16))?)
        }
        "torus" => {
            let big = r.need(env, "radius", "torus radius 30 tube 5")?;
            let tube = r.need(env, "tube", "torus radius 30 tube 5")?;
            if tube >= big {
                return Err(Problem::at(pos, "torus_tube", "the tube must be thinner than the radius".into(), "Make tube less than radius, like torus radius 30 tube 5."));
            }
            let n = r.sides(env, "sides", env.sides_for(big + tube))?;
            prims::torus(positive(big, "radius", pos)?, positive(tube, "tube", pos)?, n, (n / 2).max(8))
        }
        "prism" | "revolve" => {
            let pts = r.points(env, &r.runs[0].1)?;
            if pts.len() < 3 || pts.iter().any(|p| p.len() != 2) {
                return Err(Problem::at(pos, "outline", format!("{verb} needs at least 3 points of two numbers"), if verb == "prism" { "For example: prism (0, 0) (40, 0) (0, 30) height 5" } else { "For example: revolve (0, 0) (20, 0) (20, 5) (0, 5) — each point is (distance from the z axis, height)" }));
            }
            let pts: Vec<[f64; 2]> = pts.iter().map(|p| [p[0], p[1]]).collect();
            if prims::area2(&pts).abs() < 1e-12 {
                return Err(Problem::at(pos, "outline", "the points make no area".into(), "The points must go around a shape, not along a line."));
            }
            if verb == "prism" {
                let h = r.need(env, "height", "prism (0, 0) (40, 0) (0, 30) height 5")?;
                prims::prism(&pts, positive(h, "height", pos)?)
            } else {
                if pts.iter().any(|p| p[0] < 0.0) {
                    return Err(Problem::at(pos, "revolve_side", "revolve points must not cross the z axis".into(), "The first number of each point is the distance from the axis: 0 or more."));
                }
                prims::revolve(&pts, r.sides(env, "sides", env.sides_for(pts.iter().map(|p| p[0]).fold(0.0, f64::max)))?)
            }
        }
        "thread" => {
            let d = radius(&r)?.map(|v| v * 2.0).ok_or_else(|| Problem::at(pos, "missing", "thread needs diameter (or radius)".into(), "For example: thread diameter 10 length 20 (M10, pitch 1.5 is picked for you)"))?;
            let d = positive(d, "diameter", pos)?;
            let len = positive(r.need(env, "length", "thread diameter 10 length 20")?, "length", pos)?;
            let pitch = match r.num(env, "pitch")? {
                Some(p) => positive(p, "pitch", pos)?,
                None => more::metric_pitch(d * env.unit.mm()).map(|p| p / env.unit.mm()).ok_or_else(|| Problem::at(pos, "pitch", format!("there is no standard pitch for diameter {d}"), "Give one: thread diameter 7 pitch 1 length 20. Standard sizes (M2 to M36) get theirs automatically."))?,
            };
            if pitch * 0.6134 >= d / 2.0 * 0.8 {
                return Err(Problem::at(pos, "pitch", "the pitch is too big for this diameter".into(), "Use a smaller pitch; for M10 it is 1.5."));
            }
            let sides = r.sides(env, "sides", env.sides_for(d / 2.0).max(24))?;
            let rod = more::thread(d / 2.0, pitch, len, sides, eps);
            if r.has("chamfer") {
                // 45 degree chamfers at both ends, down to the thread's root.
                let (rr, root, h) = (d / 2.0 + pitch * 0.1, d / 2.0 - pitch * 0.6134, len / 2.0 + pitch * 0.01);
                let k = rr - root;
                if 2.0 * k >= len {
                    return Err(Problem::at(pos, "chamfer", "the thread is too short to chamfer".into(), "Make it longer than two pitches, or leave out chamfer."));
                }
                let cutter = prims::revolve(&[[0.0, -h], [root, -h], [rr, -h + k], [rr, h - k], [root, h], [0.0, h]], sides);
                csg::intersect(rod, cutter, eps)
            } else {
                rod
            }
        }
        "loft" => {
            let mut sections: Vec<(Vec<[f64; 2]>, f64)> = vec![];
            let mut cur: Option<(Vec<[f64; 2]>, Pos)> = None;
            let mut most = 0usize;
            for (w, vals) in &r.runs {
                let Some((w, wpos)) = w else { continue };
                if *w == "z" {
                    let (o, _) = cur.take().ok_or_else(|| Problem::at(*wpos, "loft", "z must come after an outline".into(), "Write loft circle 20 z 0 rect 20 20 z 30."))?;
                    let z = Runs::nums(env, vals)?;
                    let [z] = z.as_slice() else {
                        return Err(Problem::at(*wpos, "one_number", "z takes one number".into(), "Write z 30."));
                    };
                    sections.push((o, *z));
                } else if *w != "sides" {
                    if let Some((_, p)) = &cur {
                        return Err(Problem::at(*p, "loft", "this outline has no z".into(), "Give each outline its height: circle 20 z 0."));
                    }
                    let o = outline_of(env, w, vals, *wpos)?;
                    most = most.max(o.len());
                    cur = Some((o, *wpos));
                }
            }
            if let Some((_, p)) = cur {
                return Err(Problem::at(p, "loft", "the last outline has no z".into(), "Give each outline its height: rect 20 20 z 30."));
            }
            let n = r.sides(env, "sides", most.max(24))?;
            more::loft(&sections, n).map_err(|m| Problem::at(pos, "loft", m, "For example: loft circle 20 z 0 rect 24 24 z 40 circle 8 z 60"))?
        }
        "sweep" => {
            let (w, vals) = r.runs.iter().find_map(|(w, v)| w.filter(|(w, _)| matches!(*w, "circle" | "rect" | "ngon" | "outline")).map(|w| (w, v))).ok_or_else(|| Problem::at(pos, "sweep", "sweep needs an outline: circle, rect, ngon or outline".into(), "For example: sweep circle 3 path (0, 0, 0) (40, 0, 0) (40, 30, 10)"))?;
            let prof = outline_of(env, w.0, vals, w.1)?;
            let path = r.points(env, r.after("path").ok_or_else(|| Problem::at(pos, "sweep", "sweep needs a path".into(), "Write path and points of three numbers: path (0, 0, 0) (40, 0, 0)"))?)?;
            if path.iter().any(|p| p.len() != 3) {
                return Err(Problem::at(pos, "sweep", "path points need three numbers".into(), "Write path (0, 0, 0) (40, 0, 0) (40, 30, 10)."));
            }
            let path: Vec<V3> = path.iter().map(|p| [p[0], p[1], p[2]]).collect();
            more::sweep(&prof, &path).map_err(|m| Problem::at(pos, "sweep", m, "Paths bend at their points; keep bends under about 110 degrees."))?
        }
        "text" => {
            let Some(Item::Text(t, _)) = r.runs[0].1.first() else {
                return Err(Problem::at(pos, "text", "text needs words in quotes".into(), "For example: text \"Joy\" size 20 height 3"));
            };
            let size = positive(r.need(env, "size", "text \"Joy\" size 20 height 3")?, "size", pos)?;
            let h = positive(r.need(env, "height", "text \"Joy\" size 20 height 3")?, "height", pos)?;
            let font = match r.after("font").and_then(|v| v.first()) {
                None => "bold".to_string(),
                Some(Item::Value(Expr::Var(f, _), _)) | Some(Item::Text(f, _)) if text::FONTS.contains(&f.as_str()) => f.clone(),
                Some(_) => return Err(Problem::at(pos, "font", "that font is not bundled".into(), "Fonts are bold and regular (Inter).")),
            };
            let align = if r.has("left") { text::Align::Left } else if r.has("right") { text::Align::Right } else { text::Align::Center };
            let steps = ((size * env.unit.mm()).sqrt() * env.detail).round().clamp(2.0, 12.0) as usize;
            text::solid(t, &font, size, h, align, steps, eps).map_err(|m| Problem::at(pos, "text", m, "Use letters the font has (Latin, Greek and Cyrillic)."))?
        }
        "mesh" => imported_mesh(env, &r, pos)?,
        _ => return Err(Problem::at(pos, "unknown_shape", format!("'{verb}' is not a shape"), SHAPE_LIST)),
    };
    let places = placements(env, &pl, pos)?;
    let mut out: Vec<Poly> = vec![];
    for place in places {
        let piece: Vec<Poly> = base.iter().filter_map(|p| p.transformed(&place)).collect();
        out = if out.is_empty() { piece } else { csg::union(out, piece, eps) };
    }
    Ok(out)
}

/// The separate pieces of a model brought in, joined into one solid.
fn join_pieces(polys: Vec<Poly>, eps: f64) -> Vec<Poly> {
    let m = mesh::weld_plain(&polys, eps * 10.0);
    let mut root: Vec<usize> = (0..m.pos.len()).collect();
    fn find(r: &mut Vec<usize>, i: usize) -> usize {
        let mut i = i;
        while r[i] != i {
            r[i] = r[r[i]];
            i = r[i];
        }
        i
    }
    for t in &m.tri {
        let a = find(&mut root, t[0] as usize);
        for &v in &t[1..] {
            let b = find(&mut root, v as usize);
            root[b] = a;
        }
    }
    let mut groups: HashMap<usize, Vec<[u32; 3]>> = HashMap::new();
    for t in &m.tri {
        let g = find(&mut root, t[0] as usize);
        groups.entry(g).or_default().push(*t);
    }
    if groups.len() < 2 {
        return polys;
    }
    let mut out: Vec<Poly> = vec![];
    for (_, tris) in groups {
        let piece = soft::polys(&m.pos, &tris);
        out = if out.is_empty() { piece } else { csg::union(out, piece, eps) };
    }
    out
}

/// Most faces a body may have to be cut or joined (the BSP booleans slow
/// down past this); imported models above it can be simplified first.
const MAX_CSG_POLYS: usize = 20_000;

/// `mesh "file" [height H | width W | depth D | size S | scale K]`: a model
/// brought in, repaired, centred on 0,0,0 like every shape, and sized.
fn imported_mesh(env: &Env, r: &Runs, pos: Pos) -> R<Vec<Poly>> {
    let Some(Item::Text(file, _)) = r.runs[0].1.first() else {
        return Err(Problem::at(pos, "mesh", "mesh needs a file name in quotes".into(), "For example: mesh \"chair.stl\" height 900 (an .stl, .obj or .glb of your own)."));
    };
    if file.contains("://") {
        return Err(Problem::at(pos, "mesh", format!("'{file}' is not a file of yours"), "Models come from your own files, by name: mesh \"chair.stl\". Nothing is fetched from the web."));
    }
    let Some(bytes) = env.files.get(file) else {
        return Err(Problem::at(pos, "file_missing", format!("the model '{file}' wasn't given"), "Put the file next to the shape file (or hand it to make_files) and use its name exactly."));
    };
    let read = crate::import::read(file, bytes).map_err(|m| Problem::at(pos, "mesh", m, "Bring in a binary or text .stl, an .obj, or a .glb."))?;
    let (m, fix) = crate::import::repair(read);
    // Closed means a solid: no open edges, and room inside (a flat sheet whose
    // border was filled has none).
    let vol: f64 = m.tris.iter().map(|t| crate::geom::dot(m.pts[t[0] as usize], crate::geom::cross(m.pts[t[1] as usize], m.pts[t[2] as usize])) / 6.0).sum();
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &m.pts {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let boxed = (hi[0] - lo[0]).max(1e-9) * (hi[1] - lo[1]).max(1e-9) * (hi[2] - lo[2]).max(1e-9);
    env.import_closed.set(Some(fix.open_edges_left == 0 && vol > boxed * 1e-6));
    env.notes.borrow_mut().push(format!("line {}: brought in {file} ({} triangles): {}", pos.line, m.tris.len(), fix.words()));
    let to_units = 1.0 / env.unit.mm();
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &m.pts {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let size = [(hi[0] - lo[0]) * to_units, (hi[1] - lo[1]) * to_units, (hi[2] - lo[2]) * to_units];
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let mut k = to_units;
    let mut asked = 0;
    for (w, along) in [("width", size[0]), ("depth", size[1]), ("height", size[2]), ("size", size[0].max(size[1]).max(size[2]))] {
        if let Some(v) = r.num(env, w)? {
            k = to_units * positive(v, w, pos)? / along.max(1e-12);
            asked += 1;
        }
    }
    if let Some(v) = r.num(env, "scale")? {
        k = to_units * positive(v, "scale", pos)?;
        asked += 1;
    }
    if asked > 1 {
        return Err(Problem::at(pos, "mesh", "give one size for a model brought in".into(), "It keeps its proportions: write height 900, or width 400, or size 1200, or scale 2."));
    }
    let pts: Vec<V3> = m.pts.iter().map(|p| [0, 1, 2].map(|i| (p[i] - mid[i]) * k)).collect();
    Ok(soft::polys(&pts, &m.tris))
}

/// Where a shape line puts its shape: turn, then move, then copies (around, grid, at).
fn placements(env: &Env, pl: &Runs, pos: Pos) -> R<Vec<Xf>> {
    let mut m = Xf::ID;
    if let Some(t) = pl.triple(env, "turn")? {
        m = Xf::turn(t).then_after(m);
    }
    if let Some(d) = pl.triple(env, "move")? {
        m = Xf::move_by(d).then_after(m);
    }
    let mut copies = vec![Xf::ID];
    if let Some(items) = pl.after("around") {
        let n = Runs::nums(env, items)?;
        let [n] = n.as_slice() else {
            return Err(Problem::at(pos, "around", "around takes how many copies".into(), "Write around 6 radius 20 (and start 15 to turn the first one)."));
        };
        let n = n.round() as usize;
        let rad = pl.need(env, "radius", "around 6 radius 20")?;
        let start = pl.num(env, "start")?.unwrap_or(0.0);
        if n == 0 {
            return Err(Problem::at(pos, "around", "around needs at least 1 copy".into(), "Write around 6 radius 20."));
        }
        copies = (0..n).map(|i| start + 360.0 * i as f64 / n as f64).map(|a| Xf::turn([0.0, 0.0, a]).then_after(Xf::move_by([rad, 0.0, 0.0]))).collect();
    }
    if let Some(items) = pl.after("grid") {
        let g = Runs::nums(env, items)?;
        let step = pl.after("step").map(|s| Runs::nums(env, s)).transpose()?.unwrap_or_default();
        let ([nx, ny], [sx, sy]) = (g.as_slice(), step.as_slice()) else {
            return Err(Problem::at(pos, "grid", "grid takes counts across and along, and step their spacing".into(), "Write grid 4 3 step 20 15."));
        };
        let (nx, ny) = (nx.round().max(1.0) as usize, ny.round().max(1.0) as usize);
        let mut out = vec![];
        for c in &copies {
            for i in 0..nx {
                for j in 0..ny {
                    let d = [(i as f64 - (nx - 1) as f64 / 2.0) * sx, (j as f64 - (ny - 1) as f64 / 2.0) * sy, 0.0];
                    out.push(Xf::move_by(d).then_after(*c));
                }
            }
        }
        copies = out;
    }
    if let Some(items) = pl.after("at") {
        let pts = pl.points(env, items)?;
        if pts.is_empty() || pts.iter().any(|p| p.len() != 3) {
            return Err(Problem::at(pos, "at", "at takes points of three numbers".into(), "Write at (10, 0, 0) (-10, 0, 0)."));
        }
        let mut out = vec![];
        for c in &copies {
            for p in &pts {
                out.push(Xf::move_by([p[0], p[1], p[2]]).then_after(*c));
            }
        }
        copies = out;
    }
    if copies.len() > MAX_COPIES {
        return Err(Problem::at(pos, "too_many_copies", format!("this line makes {} copies", copies.len()), &format!("Keep it to {MAX_COPIES} or fewer.")));
    }
    Ok(copies.into_iter().map(|c| c.then_after(m)).collect())
}

pub fn named_color(w: &str) -> Option<[f32; 3]> {
    let hex = match w {
        "white" => "f2f2f0",
        "black" => "1d1d1f",
        "grey" | "gray" => "8a8d91",
        "steel" => "9aa0a6",
        "aluminium" | "aluminum" => "c4c8cc",
        "brass" => "c9a54a",
        "copper" => "b8734a",
        "gold" => "e6c04d",
        "oak" => "b88c5a",
        "walnut" => "6b4a33",
        "red" => "d64545",
        "orange" => "e8873a",
        "yellow" => "f2cf4a",
        "green" => "4aa564",
        "blue" => "3f74d6",
        "navy" => "1f2d5a",
        "purple" => "8456c8",
        "pink" => "e889b0",
        _ => return None,
    };
    hex_color(hex)
}

pub fn hex_color(h: &str) -> Option<[f32; 3]> {
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0])
}

fn color_of(items: &[Item], pos: Pos) -> R<[f32; 3]> {
    match items.first() {
        Some(Item::Color(h, _)) => hex_color(h).ok_or_else(|| Problem::at(pos, "bad_color", "bad colour".into(), "Write #rrggbb.")),
        Some(Item::Value(Expr::Var(w, _), p)) => named_color(w).ok_or_else(|| Problem::at(*p, "bad_color", format!("'{w}' is not a colour name"), "Use #rrggbb, or white, black, grey, steel, aluminium, brass, copper, gold, oak, walnut, red, orange, yellow, green, blue, navy, purple, pink.")),
        _ => Err(Problem::at(pos, "bad_color", "color needs a colour".into(), "Write color #9aa0a6 or color steel.")),
    }
}

fn material(env: &Env, name: &str, items: &[Item], pos: Pos) -> R<Material> {
    let mut m = Material { name: name.to_string(), ..Material::default() };
    let r = Runs::new("material", pos, items);
    for (w, vals) in &r.runs {
        let Some((w, wpos)) = w else {
            if !vals.is_empty() {
                return Err(Problem::at(pos, "material_words", "a material line is words with values".into(), "Write material steel color #9aa0a6 metal 0.9 rough 0.35"));
            }
            continue;
        };
        let owned: Vec<Item> = vals.iter().map(|i| (*i).clone()).collect();
        match *w {
            "color" | "colour" => m.color = color_of(&owned, *wpos)?,
            "pattern" => {
                let name = match owned.as_slice() {
                    [Item::Value(Expr::Var(n, _), _)] => n.clone(),
                    _ => return Err(Problem::at(*wpos, "pattern", "pattern needs a pattern name".into(), &format!("Write pattern brick. Patterns: {}.", crate::surface::PATTERNS.join(", ")))),
                };
                if !crate::surface::PATTERNS.contains(&name.as_str()) {
                    return Err(Problem::at(*wpos, "pattern", format!("'{name}' is not a pattern"), &format!("Patterns: {}.", crate::surface::PATTERNS.join(", "))));
                }
                let tile = crate::surface::default_tile_mm(&name) / env.unit.mm();
                m.surface = crate::Surface::Pattern { name, tile };
            }
            "image" => {
                let file = match owned.as_slice() {
                    [Item::Text(f, _)] => f.clone(),
                    _ => return Err(Problem::at(*wpos, "image", "image needs a file name in quotes".into(), "Write image \"logo.png\" (a PNG or JPEG of your own, next to the shape file).")),
                };
                if file.contains("://") || file.trim().is_empty() {
                    return Err(Problem::at(*wpos, "image", format!("'{file}' is not a file of yours"), "Pictures come from your own files, by name: image \"logo.png\". Nothing is fetched from the web."));
                }
                m.surface = crate::Surface::Picture { file, tile: 0.0 };
            }
            "fit" => {
                if let crate::Surface::Picture { tile, .. } = &mut m.surface {
                    *tile = 0.0;
                }
            }
            "scale" => {
                let v = Runs::nums(env, vals)?;
                let [v] = v.as_slice() else {
                    return Err(Problem::at(*wpos, "one_number", "scale takes one size: how big one repeat is".into(), "Write pattern brick scale 450 (one repeat is 450 of the file's units)."));
                };
                let v = positive(*v, "scale", *wpos)?;
                match &mut m.surface {
                    crate::Surface::Pattern { tile, .. } | crate::Surface::Picture { tile, .. } => *tile = v,
                    crate::Surface::Plain => return Err(Problem::at(*wpos, "scale", "scale sizes a pattern or picture".into(), "Put it after one: material wall pattern brick scale 450.")),
                }
            }
            "clear" => {
                let v = Runs::nums(env, vals)?;
                let [v] = v.as_slice() else {
                    return Err(Problem::at(*wpos, "one_number", "clear takes one number from 0 to 1".into(), "Write clear 0.9 for glass."));
                };
                m.clear = v.clamp(0.0, 1.0) as f32;
            }
            "metal" | "rough" | "glow" => {
                let v = Runs::nums(env, vals)?;
                let [v] = v.as_slice() else {
                    return Err(Problem::at(*wpos, "one_number", format!("{w} takes one number from 0 to 1"), &format!("Write {w} 0.5")));
                };
                let v = v.clamp(0.0, 1.0) as f32;
                match *w {
                    "metal" => m.metal = v,
                    "rough" => m.rough = v,
                    _ => m.glow = v,
                }
            }
            other => return Err(Problem::at(*wpos, "material_words", format!("'{other}' is not a material setting"), "Materials take color, metal, rough, glow, clear (glass), pattern NAME [scale S] and image \"file.png\" [scale S | fit].")),
        }
    }
    Ok(m)
}

fn apply(body: Vec<Poly>, m: Xf) -> Vec<Poly> {
    body.iter().filter_map(|p| p.transformed(&m)).collect()
}

fn hard_step(env: &Env, body: Vec<Poly>, mat: &mut Material, s: &Step, eps: f64) -> R<Vec<Poly>> {
    let pos = s.pos;
    let verb = s.verb.as_str();
    if SHAPES.contains(&verb) {
        let piece = shape(env, verb, &s.items, pos, eps)?;
        return Ok(if body.is_empty() { piece } else { csg::union(body, piece, eps) });
    }
    match verb {
        "add" | "subtract" | "intersect" => {
            let Some(Item::Word(kind, kpos)) = s.items.first() else {
                return Err(Problem::at(pos, "expected_shape", format!("{verb} needs a shape after it"), &format!("For example: {verb} cylinder radius 4 height 20")));
            };
            if !SHAPES.contains(&kind.as_str()) {
                return Err(Problem::at(*kpos, "unknown_shape", format!("'{kind}' is not a shape"), SHAPE_LIST));
            }
            if body.is_empty() && verb != "add" {
                return Err(Problem::at(pos, "nothing_yet", format!("nothing to {verb} from yet"), "Start the part with a shape line before subtract or intersect."));
            }
            let piece = shape(env, kind, &s.items[1..], *kpos, eps)?;
            Ok(match verb {
                "add" => csg::union(body, piece, eps),
                "subtract" => csg::subtract(body, piece, eps),
                _ => csg::intersect(body, piece, eps),
            })
        }
        "move" | "turn" | "scale" => {
            let v = point_or_nums(env, &s.items.iter().collect::<Vec<_>>())?;
            let m = match (verb, v.as_slice()) {
                ("scale", [k]) => Xf::scale([*k, *k, *k]),
                ("scale", [x, y, z]) => Xf::scale([*x, *y, *z]),
                ("move", [x, y, z]) => Xf::move_by([*x, *y, *z]),
                ("turn", [x, y, z]) => Xf::turn([*x, *y, *z]),
                _ => return Err(Problem::at(pos, "three_numbers", format!("{verb} takes x y z{}", if verb == "scale" { " or one number" } else { "" }), &format!("For example: {verb} {}", if verb == "turn" { "0 0 45" } else if verb == "scale" { "2" } else { "0 0 10" }))),
            };
            if verb == "scale" && v.iter().any(|k| *k == 0.0) {
                return Err(Problem::at(pos, "flat_scale", "scale by 0 flattens the part".into(), "Use numbers above 0; a negative one mirrors."));
            }
            Ok(apply(body, m))
        }
        "hollow" => {
            let v = Runs::nums(env, &s.items.iter().filter(|i| matches!(i, Item::Value(..))).collect::<Vec<_>>())?;
            let [t] = v.as_slice() else {
                return Err(Problem::at(pos, "hollow", "hollow takes the wall thickness".into(), "Write hollow 2, or hollow 2 open top for a cup."));
            };
            let t = positive(*t, "wall", pos)?;
            if body.is_empty() {
                return Err(Problem::at(pos, "nothing_yet", "nothing to hollow yet".into(), "Put hollow after the shapes it should empty."));
            }
            let has = |w: &str| s.items.iter().any(|i| matches!(i, Item::Word(x, _) if x == w));
            let open = if has("top") { more::Open::Top } else if has("bottom") { more::Open::Bottom } else { more::Open::Closed };
            more::hollow(body, t, open, eps * 10.0).map_err(|m| Problem::at(pos, "hollow", m, "Use thinner walls, or a bigger part."))
        }
        "round" | "chamfer" => {
            // A bare name with no value (like "wobbly") is a wrong edge word, not a missing number.
            let loose = |i: &Item| matches!(i, Item::Value(Expr::Var(n, _), _) if !env.vars.contains_key(n));
            let words: Vec<&str> = s.items.iter().filter_map(|i| match i {
                Item::Word(w, _) => Some(w.as_str()),
                Item::Value(Expr::Var(n, _), _) if loose(i) => Some(n.as_str()),
                _ => None,
            }).collect();
            let example = format!("{verb} the top edges 2, {verb} all edges 1, or {verb} the edges of the front face 3");
            pick::parse(&words).map_err(|m| Problem::at(pos, "edges", m, &example))?;
            let nums = Runs::nums(env, &s.items.iter().filter(|i| matches!(i, Item::Value(..)) && !loose(i)).collect::<Vec<_>>())?;
            let [size] = nums.as_slice() else {
                return Err(Problem::at(pos, "edge_amount", format!("{verb} needs one size after the edges"), &example));
            };
            let size = positive(*size, verb, pos)?;
            if body.is_empty() {
                return Err(Problem::at(pos, "nothing_yet", format!("nothing to {verb} yet"), "Put it after the shapes whose edges it should change."));
            }
            let which = pick::parse(&words).map_err(|m| Problem::at(pos, "edges", m, &example))?;
            let kind = if verb == "round" { pick::Kind::Round } else { pick::Kind::Chamfer };
            let arc = (env.sides_for(size) / 4).max(6);
            pick::round(body, &which, size, kind, arc, eps).map(|(b, _)| b).map_err(|m| Problem::at(pos, "edges", m, "Pick other edges, or use a smaller size."))
        }
        "mirror" => {
            let copy = s.items.iter().any(|i| matches!(i, Item::Word(w, _) if w == "copy"));
            let axis = s.items.iter().find_map(|i| match i {
                Item::Word(w, _) if matches!(w.as_str(), "x" | "y" | "z") => Some(w.clone()),
                _ => None,
            });
            let Some(axis) = axis else {
                return Err(Problem::at(pos, "mirror_axis", "mirror needs x, y or z".into(), "mirror x flips across the x = 0 plane; mirror copy x keeps both halves."));
            };
            let k = match axis.as_str() {
                "x" => [-1.0, 1.0, 1.0],
                "y" => [1.0, -1.0, 1.0],
                _ => [1.0, 1.0, -1.0],
            };
            let flipped = apply(body.clone(), Xf::scale(k));
            Ok(if copy { csg::union(body, flipped, eps) } else { flipped })
        }
        "color" | "colour" => {
            mat.color = color_of(&s.items, pos)?;
            Ok(body)
        }
        "material" => match s.items.first() {
            Some(Item::Value(Expr::Var(n, p), _)) => {
                *mat = env.materials.get(n).cloned().ok_or_else(|| Problem::at(*p, "unknown_material", format!("there is no material '{n}'"), &format!("Add a line above the part: material {n} color #9aa0a6")))?;
                Ok(body)
            }
            _ => Err(Problem::at(pos, "material_name", "material needs a name here".into(), "Write material steel (made by a material line at the top).")),
        },
        _ => Err(Problem::at(pos, "unknown_step", format!("'{verb}' is not something a part can do"), "A part's lines are a shape (block, cylinder, cone, sphere, torus, prism, revolve, thread, loft, sweep, text, ellipsoid, capsule, tube, lathe), add, subtract, intersect, hollow, round, chamfer, soften, bend, twist, move, turn, scale, mirror, color or material.")),
    }
}

pub fn build(lines: &[Line]) -> Result<Built, Vec<Problem>> {
    build_with(lines, None)
}

/// `detail` from outside the file wins over its `detail` line.
pub fn build_with(lines: &[Line], detail: Option<f64>) -> Result<Built, Vec<Problem>> {
    build_files(lines, detail, &crate::Files::new())
}

/// [`build_with`] with the files the shape names (imported models).
pub fn build_files(lines: &[Line], detail: Option<f64>, files: &crate::Files) -> Result<Built, Vec<Problem>> {
    let mut env = Env { files, notes: Default::default(), import_closed: Default::default(), unit: Unit::Mm, detail: detail.unwrap_or(1.0), vars: HashMap::new(), materials: HashMap::new() };
    let mut imported = vec![];
    let mut parts = vec![];
    let mut problems = vec![];
    let mut seen_part = false;
    for l in lines {
        match l {
            Line::Units(u, pos) => {
                if seen_part || !env.vars.is_empty() {
                    problems.push(Problem::at(*pos, "units_late", "units must come before any let or part".into(), "Move the units line to the top of the file."));
                }
                env.unit = *u;
            }
            Line::Detail(d, _) => {
                if detail.is_none() {
                    env.detail = *d;
                }
            }
            Line::Let(n, e, pos) => match env.value(e, *pos) {
                Ok(v) => {
                    env.vars.insert(n.clone(), v);
                }
                Err(p) => problems.push(p),
            },
            Line::Material(n, items, pos) => match material(&env, n, items, *pos) {
                Ok(m) => {
                    env.materials.insert(n.clone(), m);
                }
                Err(p) => problems.push(p),
            },
            Line::Part { .. } => {}
        }
    }
    let eps = 1e-5 / env.unit.mm();
    for l in lines {
        let Line::Part { name, material, steps, pos } = l else { continue };
        seen_part = true;
        if parts.iter().any(|(n, ..): &(String, Material, Vec<Poly>, Pos, bool)| n == name) {
            problems.push(Problem::at(*pos, "same_name", format!("there are two parts named '{name}'"), "Give each part its own name."));
            continue;
        }
        let mut mat = match material {
            Some(m) => match env.materials.get(m) {
                Some(x) => x.clone(),
                None => {
                    problems.push(Problem::at(*pos, "unknown_material", format!("there is no material '{m}'"), &format!("Add a line above the part: material {m} color #9aa0a6")));
                    continue;
                }
            },
            None => Material { name: "default".into(), ..Material::default() },
        };
        if steps.is_empty() {
            problems.push(Problem::at(*pos, "empty_part", format!("part '{name}' has no lines"), "Indent its shape lines under it, like:  part base\\n  block 40 40 4"));
            continue;
        }
        let mut b = Body::default();
        let mut failed = false;
        for s in steps {
            if let Err(p) = step(&env, &mut b, &mut mat, s, eps) {
                problems.push(p);
                failed = true;
                break;
            }
        }
        if failed {
            continue;
        }
        // A soft part becomes triangles here, once, at the file's detail.
        let soft_part = b.soft;
        let body = if b.soft {
            match b.field.as_ref().and_then(|f| soft::mesh(f, soft_mesher(&env, f))) {
                Some((pts, tris)) => soft::polys(&pts, &tris),
                None => vec![],
            }
        } else {
            b.polys
        };
        if body.is_empty() {
            problems.push(Problem::at(*pos, "empty_result", format!("nothing is left of part '{name}'"), "A subtract or intersect took everything away: check the sizes and places of the shapes it uses."));
            continue;
        }
        if let Some(closed) = b.imported {
            imported.push((name.clone(), closed, b.raw));
        }
        parts.push((name.clone(), mat, body, *pos, soft_part));
    }
    let _ = seen_part;
    if parts.is_empty() && problems.is_empty() {
        problems.push(Problem::at(Pos { line: 1, col: 1 }, "no_parts", "there are no parts".into(), "Add a part, like:\npart base\n  block 40 40 4"));
    }
    if problems.is_empty() {
        Ok(Built { unit: env.unit, parts, imported, notes: env.notes.into_inner(), eps })
    } else {
        Err(problems)
    }
}

// ── Soft parts ──

/// A part as it is built: hard polygons, and (while every step allows it) the
/// same shape as a distance field, so it can still be blended or softened.
#[derive(Default)]
struct Body {
    polys: Vec<Poly>,
    field: Option<Sdf>,
    /// Once soft, only the field is kept; it becomes triangles at the end.
    soft: bool,
    /// Why there's no field (for the problem's words).
    why: Option<String>,
    /// Made from an imported model: whether it was closed after repair.
    imported: Option<bool>,
    /// Still just models as brought in (and moved): their triangles already
    /// share points, so welding must not mend "cracks" between pieces.
    raw: bool,
}

impl Body {
    fn empty(&self) -> bool {
        if self.soft {
            self.field.is_none()
        } else {
            self.polys.is_empty()
        }
    }

    /// The field, for a soft step; a problem when an earlier step can't be made soft.
    fn field(&mut self, verb: &str, pos: Pos) -> R<Sdf> {
        match self.field.take() {
            Some(f) => Ok(f),
            None => Err(Problem::at(
                pos,
                "not_soft",
                format!("{verb} can't change this part: it has {}", self.why.clone().unwrap_or_else(|| "a shape that isn't soft".into())),
                "Soft steps (blend, soften, bend, twist and the soft shapes) work on block, cylinder, cone, sphere, torus, prism and revolve. Put text, threads, lofts, sweeps and picked-edge rounding in a part of their own.",
            )),
        }
    }
}

fn join(a: Sdf, b: Sdf, how: &str, k: f64) -> Sdf {
    match how {
        "subtract" => Sdf::Subtract(Box::new(a), Box::new(b), k),
        "intersect" => Sdf::Intersect(Box::new(a), Box::new(b), k),
        _ => Sdf::Union(Box::new(a), Box::new(b), k),
    }
}

/// Takes "blend K" out of a shape line: the rest, and K (0 when there's none).
fn blend_of(env: &Env, items: &[Item], pos: Pos) -> R<(Vec<Item>, f64)> {
    let Some(at) = items.iter().position(|i| matches!(i, Item::Word(w, _) if w == "blend")) else { return Ok((items.to_vec(), 0.0)) };
    let k = match items.get(at + 1) {
        Some(Item::Value(e, p)) => env.value(e, *p)?,
        _ => return Err(Problem::at(pos, "blend", "blend needs how far the shapes melt together".into(), "Write blend 4: a bigger number makes a softer, wider join.")),
    };
    if k < 0.0 {
        return Err(Problem::at(pos, "blend", "blend can't be below 0".into(), "blend 0 is a plain join; blend 4 melts the shapes together."));
    }
    let mut rest = items.to_vec();
    rest.drain(at..at + 2);
    Ok((rest, k))
}

/// The grid and triangle budget for a soft part: fine enough for its thinnest piece.
fn soft_mesher(env: &Env, f: &Sdf) -> soft::Mesher {
    let (lo, hi) = f.bounds();
    let longest = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]).max(1e-9);
    let want = (64.0 * env.detail).round().max(24.0);
    let fine = longest / (f.finest() / 1.6).max(1e-9);
    let cells = want.max(fine).min(176.0) as usize;
    soft::Mesher { cells, budget: (2500.0 * env.detail).clamp(600.0, 12000.0) as usize }
}

/// A shape as a distance field, or `None` for shapes that are only hard (text, thread, loft, sweep, chamfers).
fn field_shape(env: &Env, verb: &str, items: &[Item], pos: Pos) -> R<Option<Sdf>> {
    let cut = items.iter().position(|i| matches!(i, Item::Word(w, _) if PLACE.contains(&w.as_str()))).unwrap_or(items.len());
    let r = Runs::new(verb, pos, &items[..cut]);
    let pl = Runs::new(verb, pos, &items[cut..]);
    let radius = |r: &Runs| -> R<Option<f64>> {
        Ok(match (r.num(env, "radius")?, r.num(env, "diameter")?) {
            (Some(v), _) => Some(v),
            (None, Some(d)) => Some(d / 2.0),
            _ => None,
        })
    };
    let base = match verb {
        "block" => {
            let p = r.positional(env)?;
            let mut s = match p.as_slice() {
                [a] => [*a, *a, *a],
                [a, b, c] => [*a, *b, *c],
                _ => [0.0; 3],
            };
            for (k, w) in ["width", "depth", "height"].iter().enumerate() {
                if let Some(v) = r.num(env, w)? {
                    s[k] = v;
                }
            }
            for (k, w) in ["width", "depth", "height"].iter().enumerate() {
                positive(s[k], &format!("block {w}"), pos)?;
            }
            let half = [s[0] / 2.0, s[1] / 2.0, s[2] / 2.0];
            if r.has("chamfer") {
                return Ok(None);
            }
            if r.has("round") {
                let a = r.runs.iter().skip_while(|(w, _)| !w.is_some_and(|(w, _)| w == "round")).flat_map(|(_, v)| v.iter()).next().map(|it| Runs::nums(env, &[*it])).transpose()?.and_then(|v| v.first().copied());
                let a = positive(a.ok_or_else(|| Problem::at(pos, "edge_amount", "round needs a size".into(), "Write round edges 3, or round vertical edges 3."))?, "round", pos)?;
                let small = if r.has("vertical") { half[0].min(half[1]) } else { half[0].min(half[1]).min(half[2]) };
                if a >= small {
                    return Err(Problem::at(pos, "edge_too_big", format!("round {a} is too big for this block"), &format!("Keep it under {small:.3}, half the smallest side it rounds.")));
                }
                if r.has("vertical") {
                    Sdf::BlockVertical { half, round: a }
                } else {
                    Sdf::Block { half, round: a }
                }
            } else {
                Sdf::Block { half, round: 0.0 }
            }
        }
        "cylinder" => {
            let p = r.positional(env)?;
            let rad = radius(&r)?.or(p.first().copied()).ok_or_else(|| Problem::at(pos, "missing", "cylinder needs radius or diameter".into(), "For example: cylinder radius 10 height 20"))?;
            let h = r.num(env, "height")?.or(p.get(1).copied()).ok_or_else(|| Problem::at(pos, "missing", "cylinder needs height".into(), "For example: cylinder radius 10 height 20"))?;
            Sdf::Cone { r1: positive(rad, "radius", pos)?, r2: rad, h: positive(h, "height", pos)? / 2.0 }
        }
        "cone" => {
            let bottom = radius(&r)?.or(r.num(env, "bottom")?).ok_or_else(|| Problem::at(pos, "missing", "cone needs radius (the bottom) ".into(), "For example: cone radius 10 top 4 height 20"))?;
            let top = r.num(env, "top")?.unwrap_or(0.0).max(0.0);
            let h = r.need(env, "height", "cone radius 10 top 4 height 20")?;
            Sdf::Cone { r1: positive(bottom, "radius", pos)?, r2: top, h: positive(h, "height", pos)? / 2.0 }
        }
        "sphere" => {
            let rad = radius(&r)?.or(r.positional(env)?.first().copied()).ok_or_else(|| Problem::at(pos, "missing", "sphere needs radius or diameter".into(), "For example: sphere radius 10"))?;
            Sdf::Sphere { r: positive(rad, "radius", pos)? }
        }
        "torus" => {
            let big = r.need(env, "radius", "torus radius 30 tube 5")?;
            let tube = r.need(env, "tube", "torus radius 30 tube 5")?;
            if tube >= big {
                return Err(Problem::at(pos, "torus_tube", "the tube must be thinner than the radius".into(), "Make tube less than radius, like torus radius 30 tube 5."));
            }
            Sdf::Torus { big: positive(big, "radius", pos)?, tube: positive(tube, "tube", pos)? }
        }
        "prism" | "revolve" | "lathe" => {
            let pts = r.points(env, &r.runs[0].1)?;
            let need = if verb == "lathe" { 2 } else { 3 };
            if pts.len() < need || pts.iter().any(|p| p.len() != 2) {
                return Err(Problem::at(pos, "outline", format!("{verb} needs at least {need} points of two numbers"), match verb {
                    "prism" => "For example: prism (0, 0) (40, 0) (0, 30) height 5",
                    "lathe" => "For example: lathe (8, 0) (14, 10) (6, 30) (9, 40) — each point is (distance from the z axis, height), and the curve runs smoothly through them",
                    _ => "For example: revolve (0, 0) (20, 0) (20, 5) (0, 5) — each point is (distance from the z axis, height)",
                }));
            }
            let pts: Vec<[f64; 2]> = pts.iter().map(|p| [p[0], p[1]]).collect();
            if verb != "prism" && pts.iter().any(|p| p[0] < 0.0) {
                return Err(Problem::at(pos, "revolve_side", format!("{verb} points must not cross the z axis"), "The first number of each point is the distance from the axis: 0 or more."));
            }
            match verb {
                "prism" => Sdf::Prism { outline: pts, h: positive(r.need(env, "height", "prism (0, 0) (40, 0) (0, 30) height 5")?, "height", pos)? },
                "revolve" => soft::revolve(&pts),
                _ => soft::lathe(&pts),
            }
        }
        "ellipsoid" => {
            let p = r.positional(env)?;
            let mut s = match p.as_slice() {
                [a] => [*a, *a, *a],
                [a, b, c] => [*a, *b, *c],
                [] => [0.0; 3],
                _ => return Err(Problem::at(pos, "ellipsoid_size", format!("ellipsoid takes 1 or 3 sizes, it has {}", p.len()), "Write ellipsoid 40 30 20 (width depth height): an egg or a body.")),
            };
            for (k, w) in ["width", "depth", "height"].iter().enumerate() {
                if let Some(v) = r.num(env, w)? {
                    s[k] = v;
                }
            }
            for (k, w) in ["width", "depth", "height"].iter().enumerate() {
                positive(s[k], &format!("ellipsoid {w}"), pos)?;
            }
            Sdf::Ellipsoid { r: [s[0] / 2.0, s[1] / 2.0, s[2] / 2.0] }
        }
        "capsule" => {
            let rad = positive(radius(&r)?.ok_or_else(|| Problem::at(pos, "missing", "capsule needs radius".into(), "For example: capsule radius 5 height 30, or capsule radius 5 from (0, 0, 0) to (20, 0, 10)"))?, "radius", pos)?;
            let (a, b) = match (r.triple(env, "from")?, r.triple(env, "to")?) {
                (Some(a), Some(b)) => (a, b),
                _ => {
                    let h = positive(r.need(env, "height", "capsule radius 5 height 30")?, "height", pos)?;
                    let half = (h / 2.0 - rad).max(0.0);
                    ([0.0, 0.0, -half], [0.0, 0.0, half])
                }
            };
            Sdf::RoundCone { a, b, ra: rad, rb: rad }
        }
        "tube" => {
            let rad = positive(radius(&r)?.ok_or_else(|| Problem::at(pos, "missing", "tube needs radius".into(), "For example: tube radius 4 to 2 path (0, 0, 0) (10, 0, 15) (20, 5, 20)"))?, "radius", pos)?;
            let end = match r.num(env, "to")? {
                Some(v) => positive(v, "to", pos)?,
                None => rad,
            };
            let path = r.points(env, r.after("path").ok_or_else(|| Problem::at(pos, "tube", "tube needs a path".into(), "Write path and points of three numbers: path (0, 0, 0) (10, 0, 15) (20, 5, 20). The tube runs smoothly through them."))?)?;
            if path.len() < 2 || path.iter().any(|p| p.len() != 3) {
                return Err(Problem::at(pos, "tube", "tube path needs at least 2 points of three numbers".into(), "Write path (0, 0, 0) (10, 0, 15) (20, 5, 20)."));
            }
            let path: Vec<V3> = path.iter().map(|p| [p[0], p[1], p[2]]).collect();
            soft::tube(&path, rad, end)
        }
        _ => return Ok(None),
    };
    let places = placements(env, &pl, pos)?;
    let mut out: Option<Sdf> = None;
    for m in places {
        let piece = base.clone().moved(m);
        out = Some(match out {
            None => piece,
            Some(o) => Sdf::union(o, piece, 0.0),
        });
    }
    Ok(out)
}

/// The move, turn or scale a line asks for.
fn xf_of(env: &Env, s: &Step) -> R<Xf> {
    let pos = s.pos;
    let verb = s.verb.as_str();
    let v = point_or_nums(env, &s.items.iter().collect::<Vec<_>>())?;
    let m = match (verb, v.as_slice()) {
        ("scale", [k]) => Xf::scale([*k, *k, *k]),
        ("scale", [x, y, z]) => Xf::scale([*x, *y, *z]),
        ("move", [x, y, z]) => Xf::move_by([*x, *y, *z]),
        ("turn", [x, y, z]) => Xf::turn([*x, *y, *z]),
        _ => return Err(Problem::at(pos, "three_numbers", format!("{verb} takes x y z{}", if verb == "scale" { " or one number" } else { "" }), &format!("For example: {verb} {}", if verb == "turn" { "0 0 45" } else if verb == "scale" { "2" } else { "0 0 10" }))),
    };
    if verb == "scale" && v.iter().any(|k| *k == 0.0) {
        return Err(Problem::at(pos, "flat_scale", "scale by 0 flattens the part".into(), "Use numbers above 0; a negative one mirrors."));
    }
    Ok(m)
}

fn one_value(env: &Env, s: &Step, example: &str) -> R<f64> {
    let v = Runs::nums(env, &s.items.iter().filter(|i| matches!(i, Item::Value(..))).collect::<Vec<_>>())?;
    match v.as_slice() {
        [x] => Ok(*x),
        _ => Err(Problem::at(s.pos, "one_number", format!("{} takes one number", s.verb), &format!("For example: {example}"))),
    }
}

fn step(env: &Env, b: &mut Body, mat: &mut Material, s: &Step, eps: f64) -> R<()> {
    let pos = s.pos;
    let verb = s.verb.as_str();
    let joined: Option<(&str, &str, Pos, &[Item])> = if SHAPES.contains(&verb) {
        Some(("add", verb, pos, &s.items[..]))
    } else if matches!(verb, "add" | "subtract" | "intersect") {
        let Some(Item::Word(kind, kpos)) = s.items.first() else {
            return Err(Problem::at(pos, "expected_shape", format!("{verb} needs a shape after it"), &format!("For example: {verb} cylinder radius 4 height 20")));
        };
        if !SHAPES.contains(&kind.as_str()) {
            return Err(Problem::at(*kpos, "unknown_shape", format!("'{kind}' is not a shape"), SHAPE_LIST));
        }
        Some((verb, kind.as_str(), *kpos, &s.items[1..]))
    } else {
        None
    };
    if let Some((how, kind, kpos, items)) = joined {
        if b.empty() && how != "add" {
            return Err(Problem::at(pos, "nothing_yet", format!("nothing to {how} from yet"), "Start the part with a shape line before subtract or intersect."));
        }
        let (items, k) = blend_of(env, items, kpos)?;
        let piece = field_shape(env, kind, &items, kpos)?;
        if b.soft || SOFT_SHAPES.contains(&kind) || k > 0.0 {
            let Some(piece) = piece else {
                return Err(Problem::at(kpos, "not_soft", format!("{kind} can't be part of a soft part"), "Put it in a part of its own; soft parts are made of block, cylinder, cone, sphere, torus, prism, revolve, ellipsoid, capsule, tube and lathe."));
            };
            let field = if b.empty() { piece } else { join(b.field(verb, pos)?, piece, how, k) };
            b.field = Some(field);
            b.soft = true;
            b.polys.clear();
            return Ok(());
        }
        let first = b.empty();
        let hard = shape(env, kind, &items, kpos, eps)?;
        // A model brought in may be several pieces passing through each
        // other (a nose pushed into a head): join them before cutting.
        if !first && b.raw && b.imported == Some(true) && kind != "mesh" {
            b.polys = join_pieces(std::mem::take(&mut b.polys), eps);
        }
        if kind == "mesh" {
            let closed = env.import_closed.take().unwrap_or(false);
            b.imported = Some(closed && b.imported.unwrap_or(true));
            b.raw = first || (b.raw && how == "add");
        } else if !first {
            b.raw = false;
        }
        if !first {
            let open = b.imported == Some(false);
            if open {
                return Err(Problem::at(kpos, "open_model", "the model brought in is not a closed solid, so it can't be cut or joined".into(), "It can still be moved, turned, scaled, mirrored and coloured. Bring in a closed model (most made for 3D printing are) to cut it or join shapes to it."));
            }
            let big = b.polys.len().max(hard.len());
            if big > MAX_CSG_POLYS {
                return Err(Problem::at(kpos, "too_heavy", format!("{big} faces is too many to cut or join"), &format!("Thin it first with a line like: simplify {}", MAX_CSG_POLYS / 2)));
            }
        }
        b.polys = if first {
            hard
        } else {
            match how {
                "subtract" => csg::subtract(std::mem::take(&mut b.polys), hard, eps),
                "intersect" => csg::intersect(std::mem::take(&mut b.polys), hard, eps),
                _ => csg::union(std::mem::take(&mut b.polys), hard, eps),
            }
        };
        b.field = match (first, b.field.take(), piece) {
            (true, _, Some(p)) => Some(p),
            (false, Some(f), Some(p)) => Some(join(f, p, how, 0.0)),
            _ => {
                b.why.get_or_insert(format!("a {kind}"));
                None
            }
        };
        return Ok(());
    }
    match verb {
        "simplify" => {
            let n = one_value(env, s, "simplify 5000 (how many triangles to keep)")?;
            let n = positive(n, "simplify", pos)?.round().max(16.0) as usize;
            if b.soft {
                return Err(Problem::at(pos, "not_hard", "soft parts are already thinned".into(), "Use detail light for fewer triangles in soft parts."));
            }
            if b.empty() {
                return Err(Problem::at(pos, "nothing_yet", "nothing to simplify yet".into(), "Put simplify after the shapes."));
            }
            let m = if b.raw { mesh::weld_plain(&b.polys, eps * 10.0) } else { mesh::weld(&b.polys, eps * 10.0) };
            let tris: usize = m.tri.len();
            if tris <= n {
                return Ok(());
            }
            if !mesh::check(&m).watertight {
                return Err(Problem::at(pos, "open_model", "only a closed solid can be simplified".into(), "It can still be moved, turned, scaled and coloured."));
            }
            let (pts, tri) = soft::decimate(m.pos, m.tri, n);
            env.notes.borrow_mut().push(format!("line {}: simplified from {tris} to {} triangles", pos.line, tri.len()));
            b.polys = soft::polys(&pts, &tri);
            b.field = None;
            b.why.get_or_insert("a simplified model".into());
            Ok(())
        }
        "soften" => {
            let r = positive(one_value(env, s, "soften 3")?, "soften", pos)?;
            if b.empty() {
                return Err(Problem::at(pos, "nothing_yet", "nothing to soften yet".into(), "Put soften after the shapes whose edges it should soften."));
            }
            let f = b.field(verb, pos)?;
            let (lo, hi) = f.bounds();
            let longest = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]);
            let cell = (longest / (64.0 * env.detail).max(24.0)).min(r / 1.5).max(longest / 160.0);
            b.field = Some(soft::soften(&f, r, cell));
            b.soft = true;
            b.polys.clear();
            Ok(())
        }
        "bend" | "twist" => {
            let deg = one_value(env, s, if verb == "bend" { "bend 40 (degrees, along the part's length)" } else { "twist 90 (degrees, bottom to top)" })?;
            if b.empty() {
                return Err(Problem::at(pos, "nothing_yet", format!("nothing to {verb} yet"), &format!("Put {verb} after the shapes it should {verb}.")));
            }
            if deg.abs() > 720.0 {
                return Err(Problem::at(pos, verb_code(verb), format!("{verb} {deg} is more than two full turns"), "Keep it between -720 and 720 degrees."));
            }
            let f = b.field(verb, pos)?;
            let (lo, hi) = f.bounds();
            let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2]];
            let field = if verb == "bend" {
                // Bent around its middle along x.
                let mid = [c[0], 0.0, (lo[2] + hi[2]) / 2.0];
                let inner = f.moved(Xf::move_by([-mid[0], 0.0, -mid[2]]));
                Sdf::Bend { angle: deg.to_radians(), len: hi[0] - lo[0], child: Box::new(inner) }.moved(Xf::move_by([mid[0], 0.0, mid[2]]))
            } else {
                let inner = f.moved(Xf::move_by([-c[0], -c[1], -c[2]]));
                Sdf::Twist { angle: deg.to_radians(), height: (hi[2] - lo[2]).max(1e-9), child: Box::new(inner) }.moved(Xf::move_by(c))
            };
            b.field = Some(field);
            b.soft = true;
            b.polys.clear();
            Ok(())
        }
        "move" | "turn" | "scale" => {
            let m = xf_of(env, s)?;
            b.field = b.field.take().map(|f| f.moved(m));
            if !b.soft {
                b.polys = apply(std::mem::take(&mut b.polys), m);
            }
            Ok(())
        }
        "mirror" if b.soft => {
            let copy = s.items.iter().any(|i| matches!(i, Item::Word(w, _) if w == "copy"));
            let k = match s.items.iter().find_map(|i| match i {
                Item::Word(w, _) if matches!(w.as_str(), "x" | "y" | "z") => Some(w.clone()),
                _ => None,
            }).as_deref() {
                Some("x") => [-1.0, 1.0, 1.0],
                Some("y") => [1.0, -1.0, 1.0],
                Some(_) => [1.0, 1.0, -1.0],
                None => return Err(Problem::at(pos, "mirror_axis", "mirror needs x, y or z".into(), "mirror x flips across the x = 0 plane; mirror copy x keeps both halves.")),
            };
            let f = b.field(verb, pos)?;
            let flipped = f.clone().moved(Xf::scale(k));
            b.field = Some(if copy { Sdf::union(f, flipped, 0.0) } else { flipped });
            Ok(())
        }
        "hollow" if b.soft => {
            let t = positive(one_value(env, s, "hollow 2")?, "wall", pos)?;
            let open = s.items.iter().any(|i| matches!(i, Item::Word(w, _) if w == "top"));
            if s.items.iter().any(|i| matches!(i, Item::Word(w, _) if w == "bottom")) {
                return Err(Problem::at(pos, "hollow", "a soft part opens only at the top".into(), "Write hollow 2 open top, or turn the part over first."));
            }
            let f = b.field(verb, pos)?;
            b.field = Some(Sdf::Shell { t, open_top: open, child: Box::new(f) });
            Ok(())
        }
        "round" | "chamfer" if b.soft => Err(Problem::at(pos, "not_hard", format!("{verb} picks edges of hard parts; this part is soft"), "Soft parts round off with soften 2, or with blend on the shapes that meet.")),
        _ => {
            let hard_verb = matches!(verb, "round" | "chamfer" | "hollow" | "mirror");
            let polys = hard_step(env, std::mem::take(&mut b.polys), mat, s, eps)?;
            b.polys = polys;
            if hard_verb {
                // Mirror keeps its field; the others change edges the field can't follow.
                if verb == "mirror" {
                    let copy = s.items.iter().any(|i| matches!(i, Item::Word(w, _) if w == "copy"));
                    let k = match s.items.iter().find_map(|i| match i {
                        Item::Word(w, _) if matches!(w.as_str(), "x" | "y" | "z") => Some(w.clone()),
                        _ => None,
                    }).as_deref() {
                        Some("x") => [-1.0, 1.0, 1.0],
                        Some("y") => [1.0, -1.0, 1.0],
                        _ => [1.0, 1.0, -1.0],
                    };
                    b.field = b.field.take().map(|f| {
                        let flipped = f.clone().moved(Xf::scale(k));
                        if copy { Sdf::union(f, flipped, 0.0) } else { flipped }
                    });
                } else if verb == "hollow" {
                    let t = one_value(env, s, "hollow 2").unwrap_or(1.0);
                    let open = s.items.iter().any(|i| matches!(i, Item::Word(w, _) if w == "top"));
                    let bottom = s.items.iter().any(|i| matches!(i, Item::Word(w, _) if w == "bottom"));
                    b.field = if bottom { None } else { b.field.take().map(|f| Sdf::Shell { t, open_top: open, child: Box::new(f) }) };
                    b.why.get_or_insert("a hollow open at the bottom".into());
                } else {
                    b.field = None;
                    b.why.get_or_insert(format!("{verb}ed edges"));
                }
            }
            Ok(())
        }
    }
}

fn verb_code(verb: &str) -> &'static str {
    if verb == "bend" {
        "bend"
    } else {
        "twist"
    }
}
