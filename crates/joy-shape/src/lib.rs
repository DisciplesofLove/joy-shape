//! Joy Shape: Joy's own 3D modelling engine, made for agents.
//!
//! A short text in the Joy Shape language (see [`lang`] and [`GUIDE`])
//! names parts and builds each from shapes, added, subtracted and
//! intersected. [`make`] turns it into checked, watertight triangle meshes;
//! [`export::glb`] and [`export::stl`] write files, [`preview::png`] draws
//! a picture with no GPU, and [`save`] keeps a shape in the data folder
//! where it is `joy://shape/<id>`.
//!
//! Everything here is Joy's own code (Apache-2.0) on a small BSP boolean
//! core, with no geometry dependencies. See docs/DESIGN.md.

pub mod csg;
pub mod eval;
pub mod export;
pub mod flat;
pub mod geom;
pub mod kits;
pub mod lang;
pub mod mesh;
pub mod preview;
pub mod more;
pub mod pick;
pub mod render;
pub mod prims;
pub mod slice;
pub mod soft;
pub mod split;
pub mod surface;
pub mod import;
pub mod text;

use anyhow::{bail, Context, Result};
use lang::{Pos, Unit};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub use preview::View;

/// Something wrong with a shape text, said so an agent can fix it: where,
/// a short code, what is wrong, and what to do.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Problem {
    pub line: usize,
    pub col: usize,
    pub code: &'static str,
    pub message: String,
    pub hint: String,
}

impl Problem {
    pub fn at(pos: Pos, code: &'static str, message: String, hint: &str) -> Problem {
        Problem { line: pos.line, col: pos.col, code, message, hint: hint.to_string() }
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}:{} [{}] {}. {}", self.line, self.col, self.code, self.message, self.hint)
    }
}

/// How a part looks: colour (sRGB 0..1), metal, roughness, glow, how
/// clear it is (glass), and what is laid on its surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    pub color: [f32; 3],
    pub metal: f32,
    pub rough: f32,
    pub glow: f32,
    /// 0 is solid, 1 is clear glass (light passes through).
    #[serde(default)]
    pub clear: f32,
    #[serde(default)]
    pub surface: Surface,
}

/// What is laid on a material's surface.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Surface {
    #[default]
    Plain,
    /// A built-in pattern ([`surface::PATTERNS`]) in the material's colour,
    /// repeating every `tile` file units.
    Pattern { name: String, tile: f64 },
    /// One of the owner's pictures, by file name. `tile` 0 stretches it once
    /// over the part, seen from the front, top or side it faces most.
    Picture { file: String, tile: f64 },
}

impl Default for Material {
    fn default() -> Self {
        Material { name: "default".into(), color: [0.78, 0.8, 0.83], metal: 0.0, rough: 0.6, glow: 0.0, clear: 0.0, surface: Surface::Plain }
    }
}

/// The owner's pictures a shape names, by the name the shape uses, as file
/// bytes (PNG or JPEG). The engine never opens files itself.
pub type Pictures = std::collections::HashMap<String, Vec<u8>>;

/// Files a shape names (models brought in with `mesh`, pictures), by name.
pub type Files = Pictures;

/// Every file name a shape names (models and pictures), to read before
/// [`make_files`] and export. Text that doesn't parse names none.
pub fn files_needed(src: &str) -> Vec<String> {
    let Ok(lines) = lang::parse(src) else { return vec![] };
    let mut v = vec![];
    for l in &lines {
        match l {
            lang::Line::Material(_, items, _) => {
                let mut it = items.iter();
                while let Some(i) = it.next() {
                    if matches!(i, lang::Item::Word(w, _) if w == "image") {
                        if let Some(lang::Item::Text(f, _)) = it.next() {
                            v.push(f.clone());
                        }
                    }
                }
            }
            lang::Line::Part { steps, .. } => {
                for s in steps {
                    let items: &[lang::Item] = if s.verb == "mesh" {
                        &s.items
                    } else if matches!(s.items.first(), Some(lang::Item::Word(w, _)) if w == "mesh") {
                        &s.items[1..]
                    } else {
                        &[]
                    };
                    if let Some(lang::Item::Text(f, _)) = items.first() {
                        v.push(f.clone());
                    }
                }
            }
            _ => {}
        }
    }
    v.sort();
    v.dedup();
    v
}

impl Model {
    /// The picture files the shape's materials name (to read before export).
    pub fn picture_files(&self) -> Vec<String> {
        let mut v: Vec<String> = self.parts.iter().filter_map(|p| match &p.material.surface {
            Surface::Picture { file, .. } => Some(file.clone()),
            _ => None,
        }).collect();
        v.sort();
        v.dedup();
        v
    }
}

#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub material: Material,
    pub mesh: mesh::TriMesh,
    pub check: mesh::Check,
    pub line: usize,
    /// Soft parts are drawn with smooth shading (normals shared across faces).
    pub smooth: bool,
    /// Made from a model someone brought in (not designed here): an app
    /// should say so, and not offer it for sale as its owner's own design.
    pub imported: bool,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub unit: Unit,
    pub parts: Vec<Part>,
    /// Problems with the solids that `strict` would have refused.
    pub warnings: Vec<Problem>,
    /// What was done that isn't a problem (a repaired import, a simplify).
    pub notes: Vec<String>,
    pub millis: f64,
}

/// Turns a Joy Shape text into checked parts. With `strict`, a part that
/// isn't a clean closed solid is a problem rather than a warning.
/// How finely round things are cut, chosen from outside the file (it wins
/// over the file's own `detail` line): light for big Joy 3D worlds and
/// phones, heavy for smooth prints.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Detail {
    Light,
    Normal,
    Heavy,
}

impl Detail {
    pub fn parse(s: &str) -> Option<Detail> {
        Some(match s.trim().to_lowercase().as_str() {
            "light" | "low" => Detail::Light,
            "normal" | "medium" => Detail::Normal,
            "heavy" | "high" | "fine" => Detail::Heavy,
            _ => return None,
        })
    }

    pub fn factor(self) -> f64 {
        match self {
            Detail::Light => 0.6,
            Detail::Normal => 1.0,
            Detail::Heavy => 1.6,
        }
    }
}

pub fn make(src: &str, strict: bool) -> std::result::Result<Model, Vec<Problem>> {
    make_with(src, strict, None)
}

/// [`make`] with the detail chosen from outside the file.
pub fn make_with(src: &str, strict: bool, detail: Option<Detail>) -> std::result::Result<Model, Vec<Problem>> {
    make_files(src, strict, detail, &Files::new())
}

/// [`make_with`] with the files the shape names ([`files_needed`]): models
/// brought in with `mesh "file.stl"`. The engine never opens files itself.
pub fn make_files(src: &str, strict: bool, detail: Option<Detail>, files: &Files) -> std::result::Result<Model, Vec<Problem>> {
    let started = std::time::Instant::now();
    let lines = lang::parse(src)?;
    let built = eval::build_files(&lines, detail.map(Detail::factor), files)?;
    let imported = built.imported.clone();
    let tol = built.eps * 10.0;
    let mut parts = vec![];
    let mut issues = vec![];
    for (name, material, polys, pos, smooth) in built.parts {
        let raw = imported.iter().any(|(n, _, raw)| n == &name && *raw);
        let (fans, planes) = mesh::weld_planes_with(&polys, tol, !raw);
        let first = mesh::check(&fans);
        // Fewer triangles on flat faces, kept only if the solid is unchanged.
        let merged = flat::merge(&fans, &planes, tol);
        let again = mesh::check(&merged);
        let same = again.watertight && (again.volume - first.volume).abs() <= 1e-6 * first.volume.abs().max(1e-12);
        let (m, check) = if same || !first.watertight && again.watertight { (merged, again) } else { (fans, first) };
        let open_import = imported.iter().any(|(n, closed, _)| n == &name && !closed);
        if !check.watertight && !open_import {
            let at = check.first_crack.map(|p| format!(" near ({:.3}, {:.3}, {:.3})", p[0], p[1], p[2])).unwrap_or_default();
            let what = if check.open_edges > 0 {
                format!("part '{name}' is not closed: {} open edges{at}", check.open_edges)
            } else if check.bad_edges > 0 {
                format!("part '{name}' has {} edges shared by more than two faces{at}", check.bad_edges)
            } else {
                format!("part '{name}' is inside out or empty")
            };
            let brought = imported.iter().any(|(n, ..)| n == &name);
            if brought {
                issues.push(Problem::at(pos, "not_watertight", what, "Cutting a dense model brought in can leave cracks. Put simplify 3000 (or fewer) right after its mesh line, then cut."));
                parts.push(Part { name, material, mesh: m, check, line: pos.line, smooth: true, imported: true });
                continue;
            }
            issues.push(Problem::at(pos, "not_watertight", what, "This usually comes from faces that exactly touch. Make a cutting shape a little longer so it passes right through (add 0.1 to its height), and let added shapes overlap a little instead of meeting face to face."));
        }
        let imported = imported.iter().any(|(n, ..)| n == &name);
        // Models brought in are drawn smooth too; edges sharper than 60° stay sharp.
        parts.push(Part { name, material, mesh: m, check, line: pos.line, smooth: smooth || imported, imported });
    }
    if strict && !issues.is_empty() {
        return Err(issues);
    }
    Ok(Model { unit: built.unit, parts, warnings: issues, notes: built.notes, millis: started.elapsed().as_secs_f64() * 1000.0 })
}

impl Model {
    /// What an agent needs to judge the result: per part size, volume,
    /// holes, closedness and counts, in the file's units.
    pub fn report(&self) -> Value {
        let r3 = |v: [f64; 3]| [v[0], v[1], v[2]].map(|x| (x * 1000.0).round() / 1000.0);
        json!({
            "units": self.unit.name(),
            "millis": (self.millis * 10.0).round() / 10.0,
            "notes": self.notes,
            "parts": self.parts.iter().map(|p| json!({
                "name": p.name,
                "material": p.material.name,
                "watertight": p.check.watertight,
                "imported": p.imported,
                "holes": p.check.holes,
                "pieces": p.check.pieces,
                "volume": (p.check.volume * 1000.0).round() / 1000.0,
                "area": (p.check.area * 1000.0).round() / 1000.0,
                "size": r3(p.check.size),
                "min": r3(p.check.min),
                "max": r3(p.check.max),
                "triangles": p.check.triangles,
                "open_edges": p.check.open_edges,
                "bad_edges": p.check.bad_edges,
            })).collect::<Vec<_>>(),
            "warnings": self.warnings,
        })
    }

    pub fn part_names(&self) -> Vec<String> {
        self.parts.iter().map(|p| p.name.clone()).collect()
    }
}

/// A shape kept in the data folder.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Saved {
    pub id: String,
    pub name: String,
    pub link: String,
    pub folder: PathBuf,
    pub source: PathBuf,
    pub glb: PathBuf,
    pub preview: PathBuf,
    pub parts: Vec<String>,
    pub made_at: i64,
}

pub fn shapes_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("shapes")
}

fn slug(s: &str) -> String {
    let mut out: String = s.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    let out = out.trim_matches('-').chars().take(40).collect::<String>();
    if out.is_empty() {
        "shape".into()
    } else {
        out
    }
}

pub fn ok_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Makes the shape and keeps it: the text, a .glb, a preview and a report,
/// in `<data>/shapes/<id>/`. An existing id is replaced.
pub fn save(data_dir: &Path, name: &str, src: &str, strict: bool) -> std::result::Result<(Saved, Model), Vec<Problem>> {
    save_with(data_dir, name, src, strict, &Files::new())
}

/// [`save`] with the files the shape names (models brought in, pictures).
pub fn save_with(data_dir: &Path, name: &str, src: &str, strict: bool, files: &Files) -> std::result::Result<(Saved, Model), Vec<Problem>> {
    let model = make_files(src, strict, None, files)?;
    let fail = |e: anyhow::Error| vec![Problem { line: 0, col: 0, code: "save_failed", message: format!("{e:#}"), hint: "Check the data folder can be written.".into() }];
    let id = slug(name);
    let folder = shapes_dir(data_dir).join(&id);
    let write = || -> Result<Saved> {
        std::fs::create_dir_all(&folder).with_context(|| format!("making {}", folder.display()))?;
        let s = Saved {
            id: id.clone(),
            name: name.to_string(),
            link: format!("joy://shape/{id}"),
            folder: folder.clone(),
            source: folder.join("shape.joyshape"),
            glb: folder.join("shape.glb"),
            preview: folder.join("preview.png"),
            parts: model.part_names(),
            made_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0),
        };
        std::fs::write(&s.source, src)?;
        std::fs::write(&s.glb, export::glb_with(&model, &[], files))?;
        std::fs::write(&s.preview, preview::png_with(&model, 512, None, files))?;
        std::fs::write(folder.join("report.json"), serde_json::to_vec_pretty(&model.report())?)?;
        std::fs::write(folder.join("shape.json"), serde_json::to_vec_pretty(&s)?)?;
        Ok(s)
    };
    let saved = write().map_err(fail)?;
    Ok((saved, model))
}

pub fn get(data_dir: &Path, id: &str) -> Option<Saved> {
    let id = id.trim().trim_start_matches("joy://shape/");
    if !ok_id(id) {
        return None;
    }
    let text = std::fs::read(shapes_dir(data_dir).join(id).join("shape.json")).ok()?;
    serde_json::from_slice(&text).ok()
}

pub fn list(data_dir: &Path) -> Vec<Saved> {
    let mut out: Vec<Saved> = std::fs::read_dir(shapes_dir(data_dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| get(data_dir, &e.file_name().to_string_lossy()))
        .collect();
    out.sort_by(|a, b| b.made_at.cmp(&a.made_at));
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    Glb,
    Stl,
    /// A Joy 3D world object: a .glb standing on its base, plus the add command.
    Joy3d,
}

impl Format {
    pub fn parse(s: &str) -> Option<Format> {
        match s.trim().trim_start_matches('.').to_lowercase().as_str() {
            "glb" | "gltf" => Some(Format::Glb),
            "stl" => Some(Format::Stl),
            "joy3d" | "joy-3d" | "joy 3d" => Some(Format::Joy3d),
            _ => None,
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Format::Glb => "glb",
            Format::Stl => "stl",
            Format::Joy3d => "glb",
        }
    }
}

/// Writes a saved shape (or some of its parts) as a file in `out_dir`
/// (default: the shape's own exports folder) and says where.
pub fn export_saved(data_dir: &Path, id: &str, format: Format, parts: &[String], out_dir: Option<&Path>, detail: Option<Detail>) -> Result<PathBuf> {
    let s = get(data_dir, id).with_context(|| format!("there is no shape '{id}'"))?;
    let src = std::fs::read_to_string(&s.source)?;
    let model = make_with(&src, false, detail).map_err(|p| anyhow::anyhow!("{}", p.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("\n")))?;
    for p in parts {
        if !model.parts.iter().any(|x| &x.name == p) {
            bail!("shape '{}' has no part '{p}' (it has {})", s.id, model.part_names().join(", "));
        }
    }
    let dir = out_dir.map(Path::to_path_buf).unwrap_or_else(|| s.folder.join("exports"));
    std::fs::create_dir_all(&dir)?;
    let mut stem = if parts.is_empty() { s.id.clone() } else { format!("{}-{}", s.id, parts.join("-")) };
    if format == Format::Joy3d {
        stem.push_str("-joy3d");
    }
    let path = dir.join(format!("{stem}.{}", format.ext()));
    let bytes = match format {
        Format::Glb => export::glb(&model, parts),
        Format::Stl => export::stl(&model, parts),
        Format::Joy3d => {
            let file = format!("{stem}.glb");
            let (glb, obj) = export::joy3d(&model, parts, &s.id, &file);
            std::fs::write(path.with_extension("json"), serde_json::to_vec_pretty(&obj)?)?;
            glb
        }
    };
    std::fs::write(&path, bytes)?;
    Ok(path)
}

/// The language in one page, for agents (and the shape_language tool).
pub const GUIDE: &str = r#"JOY SHAPE: write 3D objects as plain lines. Lines starting with // are notes.

TOP LINES
  units mm                       (mm, cm, m, in, ft; first line; default mm)
  detail low                     (low | normal | high: how many sides round things get; low for phones and Joy OS)
  let wall = 2.5                 (a named value; use it as wall, or wall*2, or (wall + 1))
  material steel color #9aa0a6 metal 0.9 rough 0.35 glow 0
     + clear 0.9                  (glass: 0 solid .. 1 clear)
     + pattern P [scale S]        (a repeating surface in the colour; S = one repeat in file units)
                                  P: wood planks brick tiles marble stone grass fabric checker stripes
     + image "file.png" [fit | scale S]  (one of your own pictures, PNG or JPEG next to the shape file;
                                  fit stretches it once over each side; for a poster, a label or a screen,
                                  make a thin block part in that material)
  part NAME [in MATERIAL]        (its lines are indented under it)

A PART'S LINES (in order; the first shape makes the body)
  SHAPE ...                      add another shape line = union
  add SHAPE ... / subtract SHAPE ... / intersect SHAPE ...
  move X Y Z / turn X Y Z (degrees about x, then y, then z) / scale K or scale X Y Z
  mirror x|y|z / mirror copy x|y|z (keeps both halves)
  hollow T [open top|open bottom]  (walls T thick; put it before shapes that must stay solid, like a handle)
  round EDGES R / chamfer EDGES C  (any edges of the body so far; inside corners stay sharp)
     EDGES: all edges | the vertical edges | the horizontal edges | the top edges | the edges of the front face
            | the top front edge (between two faces). Faces: top bottom front back left right (front faces -y).
  color #rrggbb or a name (white black grey steel aluminium brass copper gold oak walnut red orange yellow green blue navy purple pink)
  material NAME

SHAPES (all centred on 0,0,0; z is up)
  block W D H                    (or block W for a cube; or width/depth/height words)
     + round vertical edges R | chamfer vertical edges C | chamfer edges C
  cylinder radius R height H [sides N]        (diameter D instead of radius; sides default by size)
  cone radius R [top R2] height H [sides N]   (top 0 = a point)
  sphere radius R [detail N]
  torus radius R tube T [sides N]
  prism (x,y) (x,y) (x,y) ... height H        (an outline pushed up, centred on z)
  revolve (r,z) (r,z) ... [sides N]          (profile spun around the z axis; r = distance from axis)
  thread diameter D length L [pitch P] [chamfer]  (a screw thread; M2 to M36 get the metric pitch; chamfer bevels both ends; subtract one for a nut)
  loft OUTLINE z Z OUTLINE z Z ...            (a solid through outlines at heights, lowest first)
  sweep OUTLINE path (x,y,z) (x,y,z) ...      (an outline carried along a path; bends at the points)
  text "Words" size S height H [font bold|regular] [left|right]  (3D letters; baseline at y 0, centred)
  OUTLINE is one of: circle R | rect W D | ngon N R | outline (x,y) (x,y) ...

MODELS YOU BRING IN
  mesh "file.stl" [height H | width W | depth D | size S | scale K]   (.stl, .obj or .glb of your own, next to the
                                 shape file; repaired, centred on 0,0,0 and sized keeping its proportions; STL and OBJ
                                 are read as millimetres, .glb as metres)
  simplify N                     (thins the part so far to about N triangles; do it before cutting a dense model)
  Then move, turn, scale, mirror, color, add, subtract and intersect work on it like any shape. A model that is
  not closed can be moved, turned, scaled and coloured but not cut. Parts made this way are marked imported.

SOFT SHAPES AND STEPS (for living, natural and soft things: animals, people, plants, cushions, clouds)
  ellipsoid W D H                (an egg or a body; or width/depth/height words)
  capsule radius R height H      (a rounded rod, standing) or capsule radius R from (x,y,z) to (x,y,z)
  tube radius R [to R2] path (x,y,z) (x,y,z) ...  (runs smoothly through the points, thinning to R2: limbs, tails, stems, branches)
  lathe (r,z) (r,z) ...          (a smooth profile spun around z: vases, mushroom caps, bodies of bottles)
  ... blend K                    (on any shape, add, subtract or intersect line: the shapes melt together over about K)
  soften R                       (rounds every edge and corner of the part so far by about R)
  bend A                         (bends the part so far through A degrees along its length on x)
  twist A                        (twists the part so far A degrees around z, bottom to top)
  A part with any soft shape or step is soft: it is drawn smooth, always closed, and made of block, cylinder,
  cone, sphere, torus, prism, revolve and the soft shapes (no text, thread, loft or sweep; no picked-edge round).
  In a soft part, block W D H round R rounds every edge, and hollow T [open top] makes a skin.
  Build a creature as ONE soft part (body, head, legs, tail joined with blend), with eyes or a nose as small parts.

PLACING A SHAPE (after its own words, in this order)
  turn X Y Z   move X Y Z
  around N radius R [start A]    (N copies in a ring around z)
  grid NX NY step SX SY          (copies in a grid, centred)
  at (x,y,z) (x,y,z) ...         (copies at each point)

VALUES: numbers may carry units: 12mm 4cm 1.5in 2ft 90deg. Bare numbers are in the file's units (angles in degrees).
Inside a line a space starts the next value: write r*2 or (r * 2), not r * 2.

GOOD HABITS
  Make cutters longer than what they cut (a 10 high plate: subtract cylinder ... height 12).
  Let added shapes overlap a little rather than touch face to face.
  One part per separate piece or material; name parts by what they are (lid, hinge, leg).

EXAMPLE
  units mm
  material steel color steel metal 0.9 rough 0.35
  part flange in steel
    cylinder radius 40 height 8
    add cylinder radius 18 height 24
    subtract cylinder radius 10 height 30
    subtract cylinder radius 4 height 12 around 8 radius 28

  part mug
    cylinder radius 40 height 90 move 0 0 45
    hollow 4 open top
    add sweep circle 5 path (38, 0, 72) (60, 0, 72) (68, 0, 45) (60, 0, 18) (38, 0, 18)

  part bear in fur
    ellipsoid 150 120 170 move 0 0 95
    add sphere radius 62 move 0 0 225 blend 25
    add sphere radius 22 move 45 0 275 blend 8
    add sphere radius 22 move -45 0 275 blend 8
    add capsule radius 24 from (55, 0, 140) to (95, -20, 80) blend 15
    add capsule radius 24 from (-55, 0, 140) to (-95, -20, 80) blend 15
    add capsule radius 28 from (40, -10, 40) to (55, -60, 28) blend 15
    add capsule radius 28 from (-40, -10, 40) to (-55, -60, 28) blend 15
"#;

#[cfg(test)]
mod tests;
