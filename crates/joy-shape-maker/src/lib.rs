//! The Joy Shape maker on its own: say a thing and get a checked solid,
//! change it by saying so, check it for printing, and save it, with no app,
//! no network and no model needed.
//!
//! - [`from_words`] fills a kit from plain words: "a shelf 2 metres wide
//!   with five shelves", "a huge brown teddy bear with white spots, waving".
//! - [`change`] changes a recipe by words: "taller", "paint the legs black",
//!   "give it stripes", "round the corners", "make the lid open".
//! - [`finish`] makes a recipe into a [`joy_shape::Model`] with every change
//!   on it, checked as closed solids; [`dressed`] adds its pattern for
//!   pictures and game files.
//! - [`look`] says what still looks wrong (floating parts, odd sizes,
//!   lopsided) with how to fix each; [`print`] checks a model for a 3D
//!   printer and writes .stl and colour .3mf files.
//! - [`make`] does all of it: a kit when the words fit one, else the
//!   caller's own designer (any model, asked through a function), checked
//!   and asked again from what went wrong.

pub mod change;
pub mod design;
pub mod http;
pub mod mcp;
pub mod pattern;
pub mod print;
pub mod recipe;
pub mod words;
pub mod zip;

pub use recipe::{Motion, Move, Recipe};
pub use words::{change_of, kit_ask, Change, KitAsk};

use joy_shape::{Model, Problem};

/// A short name for a thing from the words that asked for it ("Teddy bear").
pub fn name_of(words: &str) -> String {
    let skip = ["a", "an", "the", "some", "me", "please", "make", "build", "create", "shape", "add", "put", "give", "of", "for", "here", "in", "my", "room", "space", "to", "this"];
    let kept: Vec<&str> = words.split(|c: char| !c.is_alphanumeric() && c != '-' && c != '\'').filter(|w| !w.is_empty() && !skip.contains(&w.to_lowercase().as_str())).take(5).collect();
    let mut name = kept.join(" ").to_lowercase();
    if let Some(f) = name.get(..1).map(|f| f.to_uppercase()) {
        name.replace_range(..1, &f);
    }
    name.chars().take(40).collect()
}

/// The size of a model along x, y and z in millimetres, stretched by `stretch`.
pub fn size_mm(m: &Model, stretch: &[f64; 3]) -> [f64; 3] {
    let mm = m.unit.mm();
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for v in m.parts.iter().flat_map(|p| p.mesh.pos.iter()) {
        for a in 0..3 {
            lo[a] = lo[a].min(v[a] * mm * stretch[a]);
            hi[a] = hi[a].max(v[a] * mm * stretch[a]);
        }
    }
    if lo[0] > hi[0] {
        return [0.0; 3];
    }
    [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]
}

/// A recipe from plain words when they fit a kit, with its knobs, colour,
/// pattern, pose and size read from the words. `None` when no kit fits.
pub fn from_words(words: &str) -> Option<Recipe> {
    let ask = kit_ask(words)?;
    let mut r = recipe::kit_recipe(words, &ask, "kit");
    r.title = name_of(words);
    Some(r)
}

/// A recipe for Joy Shape text someone wrote (an agent, a model, a person).
pub fn written(source: &str, words: &str, by: &str) -> Recipe {
    Recipe { words: words.into(), title: name_of(words), written: source.into(), stretch: [1.0; 3], by: by.into(), ..Default::default() }
}

/// What a recipe makes, with every change on it (lying down, stretched,
/// turned, painted, parts moved open), checked as closed solids. With
/// `strict` false a part that isn't closed is a warning, not an error.
pub fn finish(r: &Recipe, strict: bool) -> Result<Model, Vec<Problem>> {
    let made = r.make(strict)?;
    let mut m = if r.lying { pattern::lie_down(&made) } else { made };
    let s = r.stretched();
    let (sin, cos) = r.turn.to_radians().sin_cos();
    let main = m.parts.first().map(|p| p.name.clone()).unwrap_or_default();
    for p in &mut m.parts {
        let mut pos: Vec<[f64; 3]> = p.mesh.pos.iter().map(|v| [v[0] * s[0], v[1] * s[1], v[2] * s[2]]).collect();
        if let Some(mv) = r.moves.iter().find(|m| m.part == p.name) {
            mv.apply(&mut pos);
        }
        for v in &mut pos {
            let (x, y) = (v[0] * cos - v[1] * sin, v[0] * sin + v[1] * cos);
            v[0] = x;
            v[1] = y;
        }
        // Stretching one way by a negative amount (or an odd number of mirrors) would turn faces inside out.
        if s[0] * s[1] * s[2] < 0.0 {
            for t in &mut p.mesh.tri {
                t.swap(1, 2);
            }
        }
        p.mesh.pos = pos;
        if let Some((_, word)) = r.paint.iter().rev().find(|(part, _)| part == "*" || *part == p.name || (part.is_empty() && p.name == main)) {
            let word = word.to_lowercase();
            if let Some(look) = words::look_of(&word) {
                p.material.color = look.rgb;
                p.material.rough = look.rough;
                p.material.metal = look.metal;
                p.material.name = word.replace(' ', "-");
                p.material.surface = Default::default();
                p.material.clear = if word.contains("glass") { 0.7 } else { 0.0 };
            }
        }
        p.check = joy_shape::mesh::check(&p.mesh);
    }
    Ok(m)
}

/// The model with its pattern drawn on the main part, for pictures and game
/// files: the main part is cut finer and its marked triangles become a part
/// of their own (`<main>-spots`), in the pattern's colour. The marked part
/// and what is left are not closed solids: print the [`finish`]ed model.
pub fn dressed(m: &Model, r: &Recipe) -> Model {
    let mut out = m.clone();
    if r.pattern.is_empty() || out.parts.is_empty() {
        return out;
    }
    let size = size_mm(m, &[1.0; 3]);
    let longest = size.iter().cloned().fold(0.0, f64::max).max(1e-6);
    let long_axis = if size[2] > 1.6 * size[0].max(size[1]) { 2 } else if size[0] >= size[1] { 0 } else { 1 };
    let mm = m.unit.mm();
    let main = out.parts.remove(0);
    let (mut plain, mut marked) = (joy_shape::mesh::TriMesh::default(), joy_shape::mesh::TriMesh::default());
    for t in &main.mesh.tri {
        let [a, b, c] = t.map(|i| main.mesh.pos[i as usize]);
        let mid = |p: [f64; 3], q: [f64; 3]| [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0];
        let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
        for tri in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
            let centre: [f64; 3] = std::array::from_fn(|i| (tri[0][i] + tri[1][i] + tri[2][i]) / 3.0 * mm / longest);
            let into = if pattern::pattern_at(&r.pattern, centre, long_axis) > 0.5 { &mut marked } else { &mut plain };
            let at = into.pos.len() as u32;
            into.pos.extend(tri);
            into.tri.push([at, at + 1, at + 2]);
        }
    }
    let mut keep = main.clone();
    keep.mesh = plain;
    keep.check = joy_shape::mesh::check(&keep.mesh);
    let mut marks = main.clone();
    marks.name = format!("{}-{}", main.name, r.pattern);
    marks.material.color = pattern::pattern_rgb(main.material.color, &r.pattern_colour);
    marks.material.name = format!("{}-{}", main.material.name, r.pattern);
    marks.material.surface = Default::default();
    marks.mesh = marked;
    marks.check = joy_shape::mesh::check(&marks.mesh);
    out.parts.insert(0, keep);
    if !marks.mesh.tri.is_empty() {
        out.parts.insert(1, marks);
    }
    out
}

/// A recipe changed by words ("taller", "paint it red", "give it spots"),
/// on one part when `part` names it. Gives the new recipe and what was
/// done ("Made it taller"). A change it can't do by itself says so, with
/// what to do instead: write the Joy Shape again, or ask a designer.
pub fn change(r: &Recipe, said: &str, part: Option<&str>) -> Result<(Recipe, String), String> {
    let c = change_of(said);
    let c = match part.filter(|p| !p.trim().is_empty()) {
        Some(p) => words::on_part(c, p, said).map_err(|why| format!("Changing one part like that needs a designer: {why}. Write the part again in Joy Shape (see `language`), or say a colour, \"make it open\" or \"open it\" for that part."))?,
        None => c.ok_or_else(|| format!("\"{said}\" isn't a change I can make by myself. I can: bigger/smaller/taller/wider/deeper (or by a percentage), turn it, paint it or a part a colour or material, give it spots/stripes/patches, lay it down or stand it up, round the corners, cut a hole in the middle, make a part open on a hinge or slide. Anything else: write the Joy Shape again."))?,
    };
    if matches!(c, Change::Undo) {
        return Err("Undo: go back to the recipe you had before.".into());
    }
    let (next, did) = change::apply(r, &c).map_err(|e| format!("{e:#}"))?;
    finish(&next, false).map_err(|p| format!("After that change it doesn't make a shape any more: {}. Nothing was changed.", recipe::plain(&p)))?;
    Ok((next, did.replacen("{}", "it", 1)))
}

/// What still looks wrong about a model made for `words`: parts floating
/// apart, sizes far from the usual for that kind of thing, lopsided. Each
/// says how to fix it. Empty when it looks right.
pub fn look(words: &str, m: &Model) -> Vec<String> {
    design::look_problems(words, m)
}

/// A print check for a model on a printer described in words ("my bed is
/// 256x256x256"; empty for a common 220 x 220 x 250 mm bed), in plain words.
pub fn print_check(m: &Model, title: &str, printer: &str) -> (print::Report, String) {
    let printer = print::Printer::from_words(printer);
    let r = print::check(&print::solids(m), &printer);
    let w = r.words(title, &printer);
    (r, w)
}

/// How a thing came to be made.
#[derive(Debug, Clone)]
pub struct Made {
    pub recipe: Recipe,
    pub model: Model,
    /// Kit, or how many answers the designer took.
    pub how: String,
    /// What still looks wrong, from [`look`].
    pub looks: Vec<String>,
}

/// A chat model asked to design: chat turns in (`role`, `content` objects),
/// one answer out. The maker never opens the network: the caller does.
pub type Designer<'a> = &'a mut dyn FnMut(Vec<serde_json::Value>) -> anyhow::Result<String>;

/// Makes `words` into a checked solid: from a kit when the words fit one
/// (no model, at once), else by the caller's designer, checked and asked
/// again from the problems found (up to `tries` answers). With no designer
/// and no kit it says which kits there are and how to write Joy Shape.
pub fn make(words: &str, designer: Option<Designer>, tries: usize) -> anyhow::Result<Made> {
    if let Some(r) = from_words(words) {
        if let Ok(m) = finish(&r, true) {
            let looks = look(words, &m);
            return Ok(Made { how: format!("from the {} kit", r.kit), recipe: r, model: m, looks });
        }
    }
    let Some(ask) = designer else {
        anyhow::bail!(
            "No kit fits \"{}\" and there is no designer to write one. Write it yourself in Joy Shape (see `language`), or use one of the kits: {}.",
            words.chars().take(80).collect::<String>(),
            joy_shape::kits::all().iter().map(|k| k.name.clone()).collect::<Vec<_>>().join(", ")
        )
    };
    let w = design::design(words, "your designer", tries, ask)?;
    let m = finish(&w.recipe, w.strict).map_err(|p| anyhow::anyhow!(recipe::plain(&p)))?;
    Ok(Made { how: format!("written by the designer in {} answer{}", w.tries, if w.tries == 1 { "" } else { "s" }), recipe: w.recipe, model: m, looks: w.looks })
}

#[cfg(test)]
mod tests;
