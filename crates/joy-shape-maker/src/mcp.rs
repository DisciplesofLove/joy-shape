//! An MCP server (Model Context Protocol, JSON-RPC 2.0 over stdio, one JSON
//! message per line) that lets any agent make 3D things the way a person
//! does in Joy Create: say it, look at it, change it, check it, save it.
//!
//! Everything happens in one workspace folder the caller chooses: things
//! are kept in `things/`, files are written to `exports/`, and models to
//! bring in are read from inside the workspace only. Nothing is written
//! anywhere else, nothing goes on the network, and no other program is run.
//!
//! Written from the MCP specification (modelcontextprotocol.io), not from
//! any other server.

use crate::{print, recipe::plain, Recipe};
use joy_shape::{export, preview, Model, Problem, View};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Component, Path, PathBuf};

/// The protocol version answered when the client asks for none we know.
pub const PROTOCOL: &str = "2025-06-18";
const KNOWN: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
/// The most a model file brought in may weigh.
const MAX_IMPORT: u64 = 64 * 1024 * 1024;
/// How many earlier recipes each thing keeps for `undo`.
const UNDO: usize = 30;

/// A thing being made: its recipe now and the ones before.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Thing {
    pub name: String,
    pub now: Recipe,
    pub before: Vec<Recipe>,
}

/// The server: one workspace folder.
pub struct Server {
    root: PathBuf,
}

/// A tool's failure, written for an agent: what failed, where, how to fix.
type Fail = String;

impl Server {
    /// A server working in `root` (made if missing).
    pub fn new(root: &Path) -> std::io::Result<Server> {
        std::fs::create_dir_all(root.join("things"))?;
        std::fs::create_dir_all(root.join("exports"))?;
        Ok(Server { root: root.canonicalize()? })
    }

    /// Answers one JSON-RPC message; `None` for a notification.
    pub fn handle(&mut self, msg: &Value) -> Option<Value> {
        let id = msg.get("id").cloned();
        let method = msg["method"].as_str().unwrap_or("");
        let id = id?;
        let result = match method {
            "initialize" => {
                let asked = msg["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL);
                let v = if KNOWN.contains(&asked) { asked } else { PROTOCOL };
                Ok(json!({
                    "protocolVersion": v,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "joy-shape", "title": "Joy Shape maker", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": INSTRUCTIONS,
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools() })),
            "tools/call" => {
                let name = msg["params"]["name"].as_str().unwrap_or("");
                let args = msg["params"].get("arguments").cloned().unwrap_or(json!({}));
                Ok(match self.call(name, &args) {
                    Ok(content) => json!({ "content": content, "isError": false }),
                    Err(why) => json!({ "content": [{ "type": "text", "text": why }], "isError": true }),
                })
            }
            _ => Err(json!({ "code": -32601, "message": format!("There is no method {method}.") })),
        };
        Some(match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
        })
    }

    /// Runs a tool: its content (text and pictures) or what went wrong.
    pub fn call(&mut self, tool: &str, a: &Value) -> Result<Vec<Value>, Fail> {
        match tool {
            "language" => Ok(vec![text(joy_shape::GUIDE)]),
            "kits" => Ok(vec![text(&kits_text(a["find"].as_str()))]),
            "make" => self.make(a),
            "change" => self.change(a),
            "inspect" => {
                let t = self.load(a)?;
                let m = self.finished(&t)?;
                Ok(vec![text(&serde_json::to_string_pretty(&self.about(&t, &m)).unwrap_or_default())])
            }
            "look" => {
                let t = self.load(a)?;
                let m = crate::dressed(&self.finished(&t)?, &t.now);
                let size = a["size"].as_u64().unwrap_or(768).clamp(128, 2048) as u32;
                let pics = t.now.files();
                let mut out = vec![];
                if a["style"].as_str() == Some("lit") {
                    let (turn, tilt) = joy_shape::render::Shot::angle(a["angle"].as_str().unwrap_or("corner")).ok_or_else(|| "angle takes corner, front, right, back, left, top, low, or TURN,TILT in degrees.".to_string())?;
                    let shot = joy_shape::render::Shot { size: size.min(1600), turn, tilt, ..Default::default() };
                    out.push(text(&format!("{}, lit: sun, sky and soft shadows on a floor. Sizes {} mm.", t.name, mm3(crate::size_mm(&m, &[1.0; 3])))));
                    out.push(image(&joy_shape::render::png_with(&m, &shot, &pics)));
                    return Ok(out);
                }
                match a["view"].as_str().filter(|v| *v != "all") {
                    Some(v) => {
                        let view = View::parse(v).ok_or_else(|| format!("There is no view called {v}. Use all, front, right, top or corner."))?;
                        out.push(image(&preview::png_with(&m, size, Some(view), &pics)));
                    }
                    None => {
                        out.push(text(&format!("{}: front, right, top and a corner view, then the corner view large. Sizes {} mm.", t.name, mm3(crate::size_mm(&m, &[1.0; 3])))));
                        out.push(image(&preview::png_with(&m, size, None, &pics)));
                        out.push(image(&preview::png_with(&m, size, Some(View::Corner), &pics)));
                    }
                }
                Ok(out)
            }
            "compare" => {
                let (ta, tb) = (self.load(&json!({ "name": a["a"] }))?, self.load(&json!({ "name": a["b"] }))?);
                let (ma, mb) = (self.finished(&ta)?, self.finished(&tb)?);
                let (sa, sb) = (crate::size_mm(&ma, &[1.0; 3]), crate::size_mm(&mb, &[1.0; 3]));
                let (pa, pb) = (ma.part_names(), mb.part_names());
                let vol = |m: &Model| m.parts.iter().map(|p| p.check.volume).sum::<f64>() * m.unit.mm().powi(3) / 1000.0;
                let ratio = [0, 1, 2].map(|i| if sa[i] > 0.0 { r1(sb[i] / sa[i] * 100.0) / 100.0 } else { 0.0 });
                let words = json!({
                    "a": { "name": ta.name, "size_mm": sa.map(r1), "volume_cm3": r1(vol(&ma)), "parts": pa },
                    "b": { "name": tb.name, "size_mm": sb.map(r1), "volume_cm3": r1(vol(&mb)), "parts": pb },
                    "only_in_a": pa.iter().filter(|p| !pb.contains(p)).collect::<Vec<_>>(),
                    "only_in_b": pb.iter().filter(|p| !pa.contains(p)).collect::<Vec<_>>(),
                    "b_over_a_size": ratio,
                });
                let pics = |t: &Thing, m: &Model| image(&preview::png_with(&crate::dressed(m, &t.now), 512, Some(View::Corner), &t.now.files()));
                Ok(vec![text(&serde_json::to_string_pretty(&words).unwrap_or_default()), pics(&ta, &ma), pics(&tb, &mb)])
            }
            "import" => self.import(a),
            "print_check" => {
                let t = self.load(a)?;
                let m = self.finished(&t)?;
                let (r, words) = crate::print_check(&m, &t.name, a["printer"].as_str().unwrap_or(""));
                Ok(vec![text(&serde_json::to_string_pretty(&json!({ "ready": r.ready(), "fits": r.fits, "open_parts": r.open_parts, "overhang_share": r1(r.overhang * 100.0) / 100.0, "thin_share": r1(r.thin * 100.0) / 100.0, "thinnest_mm": r.thinnest_mm.map(r1), "volume_cm3": r1(r.volume_cm3), "says": words })).unwrap_or_default())])
            }
            "split" => {
                let t = self.load(a)?;
                let m = self.finished(&t)?;
                let bed = print::Printer::from_words(a["printer"].as_str().unwrap_or("")).bed;
                let s = joy_shape::split::split_to_fit(&m, bed, a["pegs"].as_bool().unwrap_or(true)).map_err(|e| format!("Splitting {} failed: {e}", t.name))?;
                let pieces = s.model(&m);
                let file = self.write(&format!("{}-pieces.stl", t.name), &export::stl(&pieces, &[]))?;
                let open: Vec<&str> = s.pieces.iter().filter(|p| !p.check.watertight).map(|p| p.name.as_str()).collect();
                Ok(vec![
                    text(&serde_json::to_string_pretty(&json!({ "pieces": s.pieces.iter().map(|p| json!({ "name": p.name, "size_mm": p.check.size.map(|v| r1(v * m.unit.mm())), "closed": p.check.watertight, "pegs": p.pegs, "holes": p.holes })).collect::<Vec<_>>(), "not_closed": open, "notes": s.notes, "wrote": file })).unwrap_or_default()),
                    image(&preview::png(&pieces, 640, Some(View::Corner))),
                ])
            }
            "export" => {
                let t = self.load(a)?;
                let root = self.shown_root();
                let m = self.finished(&t)?;
                let format = a["format"].as_str().unwrap_or("glb").trim_start_matches('.').to_lowercase();
                let pics = t.now.files();
                let wrote = match format.as_str() {
                    "glb" => {
                        let (d, anims) = crate::moving(&t.now, &crate::dressed(&m, &t.now));
                        vec![self.write(&format!("{}.glb", t.name), &export::glb_animated(&d, &[], &pics, &anims))?]
                    }
                    "stl" => vec![self.write(&format!("{}.stl", t.name), &export::stl(&m, &[]))?],
                    "3mf" => vec![self.write(&format!("{}.3mf", t.name), &print::three_mf(&print::solids(&m), &t.now.title))?],
                    "joy3d" | "joy-3d" | "joy 3d" => {
                        let file = format!("{}.glb", t.name);
                        let (glb, obj) = export::joy3d_with(&crate::dressed(&m, &t.now), &[], &t.now.title, &file, &pics);
                        vec![self.write(&file, &glb)?, self.write(&format!("{}.json", t.name), &serde_json::to_vec_pretty(&obj).unwrap_or_default())?]
                    }
                    "joyshape" | "source" => vec![self.write(&format!("{}.joyshape", t.name), t.now.source().map_err(|e| format!("{e:#}"))?.as_bytes())?],
                    f => return Err(format!("There is no export format {f}. Use glb, stl, 3mf, joy3d or joyshape.")),
                };
                Ok(vec![text(&serde_json::to_string_pretty(&json!({ "wrote": wrote, "in": root })).unwrap_or_default())])
            }
            "list" => {
                let mut names: Vec<String> = std::fs::read_dir(self.root.join("things")).map(|d| d.flatten().filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(String::from)).collect()).unwrap_or_default();
                names.sort();
                Ok(vec![text(&serde_json::to_string(&json!({ "things": names })).unwrap_or_default())])
            }
            t => Err(format!("There is no tool called {t}. The tools are: {}.", tools().iter().filter_map(|t| t["name"].as_str()).collect::<Vec<_>>().join(", "))),
        }
    }

    fn make(&mut self, a: &Value) -> Result<Vec<Value>, Fail> {
        let words = a["words"].as_str().unwrap_or("").trim();
        let source = a["source"].as_str().unwrap_or("");
        let mut note = None;
        let r = if !source.trim().is_empty() {
            let r = crate::written(source, if words.is_empty() { "a shape" } else { words }, "agent");
            check_source(&r)?;
            r
        } else if let Some((r, how)) = crate::from_words(words).is_none().then(|| crate::close(words)).flatten() {
            note = Some(format!("No kit is made for this; this is {how}. For a truer one, call make again with source (Joy Shape text), starting from this recipe."));
            r
        } else if words.is_empty() {
            return Err("make needs words (\"a table 1.2 m wide in oak\") or source (Joy Shape text; see the language tool).".into());
        } else {
            crate::from_words(words).ok_or_else(|| {
                format!(
                    "No kit fits \"{words}\". Write it yourself: call make again with source set to Joy Shape text (the language tool has the guide, and kits shows ready-made recipes you can start from). Kits: {}.",
                    joy_shape::kits::all().iter().map(|k| k.name.clone()).collect::<Vec<_>>().join(", ")
                )
            })?
        };
        let name = match a["name"].as_str().filter(|n| !n.trim().is_empty()) {
            Some(n) => safe_name(n)?,
            None => self.fresh(&r.title),
        };
        let t = Thing { name, now: r, before: vec![] };
        let m = self.finished(&t)?;
        self.save(&t)?;
        let mut about = self.about(&t, &m);
        if let Some(n) = note {
            about["note"] = json!(n);
        }
        Ok(vec![text(&serde_json::to_string_pretty(&about).unwrap_or_default())])
    }

    fn change(&mut self, a: &Value) -> Result<Vec<Value>, Fail> {
        let mut t = self.load(a)?;
        let did;
        let next = if a["undo"].as_bool() == Some(true) {
            did = "Put it back as it was before the last change".to_string();
            t.before.pop().ok_or_else(|| format!("{} has no change to undo.", t.name))?
        } else if let Some(src) = a["source"].as_str().filter(|s| !s.trim().is_empty()) {
            // A whole new Joy Shape text; the changes said in words stay on it.
            let mut r = t.now.clone();
            r.kit.clear();
            r.knobs.clear();
            r.extra.clear();
            r.written = src.to_string();
            r.by = "agent".into();
            check_source(&r)?;
            did = "Wrote it again from the new Joy Shape".to_string();
            r
        } else if let Some(knobs) = a["knobs"].as_object() {
            let kit = joy_shape::kits::all().into_iter().find(|k| k.name == t.now.kit).ok_or_else(|| format!("{} isn't from a kit, so it has no knobs: change its source instead.", t.name))?;
            let mut r = t.now.clone();
            for (k, v) in knobs {
                let knob = kit.knobs.iter().find(|x| &x.name == k).ok_or_else(|| format!("The {} kit has no knob {k}. Its knobs: {}.", kit.name, kit.knobs.iter().map(|x| format!("{} {}..{}", x.name, x.min, x.max)).collect::<Vec<_>>().join(", ")))?;
                let v = v.as_f64().ok_or_else(|| format!("Knob {k} needs a number."))?;
                r.knobs.retain(|x| &x.0 != k);
                r.knobs.push((k.clone(), v.clamp(knob.min, knob.max)));
            }
            did = "Set the knobs".to_string();
            r
        } else {
            let said = a["words"].as_str().unwrap_or("").trim();
            if said.is_empty() {
                return Err("change needs words (\"taller\", \"paint the legs black\"), knobs ({\"wide\": 900}), source (new Joy Shape) or undo: true.".into());
            }
            let (r, d) = crate::change(&t.now, said, a["part"].as_str())?;
            did = d;
            r
        };
        if a["undo"].as_bool() != Some(true) {
            t.before.push(t.now.clone());
            if t.before.len() > UNDO {
                t.before.remove(0);
            }
        }
        let prev = std::mem::replace(&mut t.now, next);
        let m = match self.finished(&t) {
            Ok(m) => m,
            Err(e) => {
                t.now = prev;
                return Err(format!("{e} Nothing was changed."));
            }
        };
        self.save(&t)?;
        let mut about = self.about(&t, &m);
        about["did"] = json!(did);
        Ok(vec![text(&serde_json::to_string_pretty(&about).unwrap_or_default())])
    }

    fn import(&mut self, a: &Value) -> Result<Vec<Value>, Fail> {
        let file = a["file"].as_str().unwrap_or("");
        let path = self.inside(file)?;
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if !["stl", "obj", "glb"].contains(&ext.as_str()) {
            return Err(format!("{file}: I can bring in .stl, .obj and .glb models."));
        }
        let meta = std::fs::metadata(&path).map_err(|e| format!("I couldn't open {file} in the workspace: {e}. Put the file inside the workspace folder and give its path from there."))?;
        if meta.len() > MAX_IMPORT {
            return Err(format!("{file} is over 64 MB. Save a lighter copy."));
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("I couldn't read {file}: {e}"))?;
        let read = joy_shape::import::read(&format!("x.{ext}"), &bytes).map_err(|e| format!("{file} isn't a model I can read: {e}"))?;
        let (_, repair) = joy_shape::import::repair(read.clone());
        let longest = (0..3).map(|k| read.pts.iter().map(|p| p[k]).fold(f64::MIN, f64::max) - read.pts.iter().map(|p| p[k]).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
        let size = match a["size_mm"].as_f64() {
            Some(s) => format!(" size {s}"),
            None if !(1.0..=8000.0).contains(&longest) => " size 200".into(),
            None => String::new(),
        };
        let folder = path.parent().unwrap_or(&self.root).to_path_buf();
        let keep = path.file_name().and_then(|n| n.to_str()).unwrap_or("model").to_string();
        let mut src = format!("units mm\npart thing\n  mesh \"{keep}\"{size}\n");
        if read.tris.len() > 60_000 {
            src += "  simplify 45000\n";
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
        let r = Recipe { words: format!("bring in {keep}"), title: crate::name_of(stem), written: src, by: format!("brought in from {keep}"), imported: keep.clone(), files_dir: folder.to_string_lossy().into_owned(), stretch: [1.0; 3], ..Default::default() };
        let name = match a["name"].as_str().filter(|n| !n.trim().is_empty()) {
            Some(n) => safe_name(n)?,
            None => self.fresh(stem),
        };
        let t = Thing { name, now: r, before: vec![] };
        let m = self.finished_lenient(&t)?;
        self.save(&t)?;
        let mut about = self.about(&t, &m);
        about["repair"] = json!(repair.words());
        about["note"] = json!("Brought in, not designed here: say so if you show it, and don't offer it for sale as your own design.");
        Ok(vec![text(&serde_json::to_string_pretty(&about).unwrap_or_default())])
    }

    /// What an agent needs to judge a thing: size, parts, checks, looks, recipe.
    fn about(&self, t: &Thing, m: &Model) -> Value {
        let mut r = m.report();
        r["name"] = json!(t.name);
        r["title"] = json!(t.now.title);
        r["size_mm"] = json!(crate::size_mm(m, &[1.0; 3]).map(r1));
        r["looks_wrong"] = json!(crate::look(&t.now.words, m));
        r["recipe"] = json!({
            "kit": t.now.kit,
            "knobs": t.now.knobs,
            "paint": t.now.paint,
            "stretch": t.now.stretch,
            "turn": t.now.turn,
            "pattern": t.now.pattern,
            "lying": t.now.lying,
            "moves": t.now.moves,
            "by": t.now.by,
            "changes": t.before.len(),
        });
        if let Some(kit) = joy_shape::kits::all().into_iter().find(|k| k.name == t.now.kit) {
            r["knobs_can_be"] = json!(kit.knobs.iter().map(|k| json!({ "name": k.name, "min": k.min, "max": k.max, "about": k.about })).collect::<Vec<_>>());
        }
        r["source"] = json!(t.now.source().unwrap_or_default());
        r
    }

    fn finished(&self, t: &Thing) -> Result<Model, Fail> {
        crate::finish(&t.now, true).map_err(|p| problems_text(&t.now, &p))
    }

    fn finished_lenient(&self, t: &Thing) -> Result<Model, Fail> {
        crate::finish(&t.now, false).map_err(|p| problems_text(&t.now, &p))
    }

    fn load(&self, a: &Value) -> Result<Thing, Fail> {
        let name = a["name"].as_str().ok_or("Say which thing: name (see the list tool).")?;
        let name = safe_name(name)?;
        let file = self.root.join("things").join(format!("{name}.json"));
        let body = std::fs::read(&file).map_err(|_| format!("There is no thing called {name} in this workspace. Make it first (make), or see what there is (list)."))?;
        serde_json::from_slice(&body).map_err(|e| format!("{name}'s file is damaged: {e}"))
    }

    fn save(&self, t: &Thing) -> Result<(), Fail> {
        let body = serde_json::to_vec_pretty(t).map_err(|e| e.to_string())?;
        std::fs::write(self.root.join("things").join(format!("{}.json", t.name)), body).map_err(|e| format!("I couldn't save {}: {e}", t.name))?;
        if let Ok(src) = t.now.source() {
            let _ = std::fs::write(self.root.join("things").join(format!("{}.joyshape", t.name)), src);
        }
        Ok(())
    }

    /// Writes a file into exports/ and gives its path.
    fn write(&self, file: &str, bytes: &[u8]) -> Result<String, Fail> {
        let path = self.root.join("exports").join(file);
        std::fs::write(&path, bytes).map_err(|e| format!("I couldn't write {file}: {e}"))?;
        Ok(format!("exports/{file}"))
    }

    /// A path inside the workspace, from one given relative to it.
    fn inside(&self, rel: &str) -> Result<PathBuf, Fail> {
        let p = Path::new(rel);
        if rel.trim().is_empty() || p.is_absolute() || p.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err(format!("{rel}: give a path inside the workspace ({}), from there, with no .. and no drive.", self.shown_root()));
        }
        let full = self.root.join(p);
        // A link that leads out of the workspace is refused too.
        match full.canonicalize() {
            Ok(c) if c.starts_with(&self.root) => Ok(c),
            Ok(_) => Err(format!("{rel} leads outside the workspace.")),
            Err(_) => Err(format!("There is no {rel} in the workspace ({}).", self.shown_root())),
        }
    }

    /// The workspace folder as a person writes it (no Windows `\\?\` prefix).
    pub fn shown_root(&self) -> String {
        let s = self.root.to_string_lossy();
        s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
    }

    fn fresh(&self, title: &str) -> String {
        let base: String = title.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>().split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
        let base = if base.is_empty() { "thing".to_string() } else { base.chars().take(32).collect() };
        let taken = |n: &str| self.root.join("things").join(format!("{n}.json")).exists();
        if !taken(&base) {
            return base;
        }
        (2..).map(|i| format!("{base}-{i}")).find(|n| !taken(n)).unwrap_or(base)
    }
}

/// A thing's name: letters, digits, - and _ only, so it is always a plain file name.
fn safe_name(n: &str) -> Result<String, Fail> {
    let n = n.trim();
    if n.is_empty() || n.len() > 64 || !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(format!("\"{n}\" can't be a name: use letters, digits, - and _ (up to 64)."));
    }
    Ok(n.to_string())
}

/// Problems in a recipe's Joy Shape, each with the line it is on and how to fix it.
pub fn problems_text(r: &Recipe, problems: &[Problem]) -> String {
    let src = r.source().unwrap_or_default();
    let lines: Vec<&str> = src.lines().collect();
    let mut out = vec![format!("It didn't make closed solids ({} problem{}):", problems.len(), if problems.len() == 1 { "" } else { "s" })];
    for p in problems.iter().take(8) {
        let at = lines.get(p.line.wrapping_sub(1)).map(|l| format!(" `{}`", l.trim())).unwrap_or_default();
        out.push(format!("- line {}:{}{at} [{}] {}. Fix: {}", p.line, p.col, p.code, p.message, if p.hint.is_empty() { "see the language tool" } else { &p.hint }));
    }
    if problems.len() > 8 {
        out.push(format!("- and {} more like these.", problems.len() - 8));
    }
    if !r.kit.is_empty() {
        out.push(format!("It is the {} kit with changes; undo the last change, or set its knobs within their ranges.", r.kit));
    }
    let _ = plain;
    out.join("\n")
}

fn check_source(r: &Recipe) -> Result<(), Fail> {
    crate::finish(r, true).map(|_| ()).map_err(|p| problems_text(r, &p))
}

fn kits_text(find: Option<&str>) -> String {
    let kits = joy_shape::kits::all();
    let kits: Vec<_> = match find.filter(|f| !f.trim().is_empty()) {
        Some(f) => kits.into_iter().filter(|k| k.name.contains(f) || k.words.iter().any(|w| w.contains(f)) || k.about.to_lowercase().contains(&f.to_lowercase())).collect(),
        None => kits,
    };
    serde_json::to_string_pretty(&kits.iter().map(|k| json!({ "name": k.name, "about": k.about, "words": k.words, "knobs": k.knobs.iter().map(|n| json!({ "name": n.name, "about": n.about, "min": n.min, "max": n.max, "value": n.value })).collect::<Vec<_>>(), "takes_text": k.text.is_some() })).collect::<Vec<_>>()).unwrap_or_default()
}

fn r1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn mm3(s: [f64; 3]) -> String {
    format!("{:.0} x {:.0} x {:.0}", s[0], s[1], s[2])
}

fn text(t: &str) -> Value {
    json!({ "type": "text", "text": t })
}

fn image(png: &[u8]) -> Value {
    json!({ "type": "image", "data": base64(png), "mimeType": "image/png" })
}

/// Standard base64 (RFC 4648), with padding.
pub fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

const INSTRUCTIONS: &str = "Joy Shape makes 3D objects as checked closed solids. Start with make: plain words fill a kit (try kits to see them), or write Joy Shape yourself as source (read language first). Then look at it (pictures), change it by words, knobs or new source, inspect its numbers, print_check it, split it to fit a printer, and export it as .glb, .stl, colour .3mf or a Joy 3D object. Errors say the line, what is wrong and how to fix it: fix that and call again. Every file stays in the workspace folder.";

fn tools() -> Vec<Value> {
    let name = json!({ "type": "string", "description": "The thing's name in this workspace (letters, digits, - and _)." });
    let printer = json!({ "type": "string", "description": "The printer's bed in words, like \"256x256x256\" (mm). Empty: 220 x 220 x 250." });
    let ro = json!({ "readOnlyHint": true, "openWorldHint": false });
    let rw = json!({ "readOnlyHint": false, "destructiveHint": false, "openWorldHint": false });
    vec![
        json!({ "name": "language", "title": "Joy Shape language guide", "description": "The Joy Shape language: units, materials, parts, shapes, booleans, round, copies, text, meshes. Read it before writing source.", "inputSchema": { "type": "object", "properties": {} }, "annotations": ro }),
        json!({ "name": "kits", "title": "Kits", "description": "Ready-made recipes with named knobs (sizes in mm, counts), and the words that pick each. make fills one from plain words.", "inputSchema": { "type": "object", "properties": { "find": { "type": "string", "description": "Only kits whose name, words or about contain this." } } }, "annotations": ro }),
        json!({ "name": "make", "title": "Make a thing", "description": "Make a new thing from plain words (\"a shelf 2 metres wide with five shelves\", \"a huge brown teddy bear with white spots, waving\") when a kit fits, or from Joy Shape source you write. Gives its size, parts, checks, what looks wrong and its recipe.", "inputSchema": { "type": "object", "properties": { "words": { "type": "string", "description": "What it is, in plain words." }, "source": { "type": "string", "description": "Joy Shape text (see language). Wins over words; words then only name it and judge its looks." }, "name": name }, }, "annotations": rw }),
        json!({ "name": "change", "title": "Change a thing", "description": "Change a thing by words (\"taller\", \"25% smaller\", \"turn it 90 degrees\", \"paint it oak\", \"give it black stripes\", \"lay it down\", \"round the corners\", \"cut a hole in the middle\", \"make the lid open\"), on one part with part, or set kit knobs, or give new source, or undo the last change.", "inputSchema": { "type": "object", "properties": { "name": name, "words": { "type": "string" }, "part": { "type": "string", "description": "Only this part (its name from inspect)." }, "knobs": { "type": "object", "additionalProperties": { "type": "number" }, "description": "Kit knobs to set, like {\"wide\": 900, \"shelves\": 4}." }, "source": { "type": "string", "description": "New Joy Shape text for the whole thing." }, "undo": { "type": "boolean" } }, "required": ["name"] }, "annotations": rw }),
        json!({ "name": "inspect", "title": "Inspect a thing", "description": "A thing's numbers: size in mm, each part's size, volume, closedness, holes and triangles, what looks wrong (with fixes), its recipe and its Joy Shape source.", "inputSchema": { "type": "object", "properties": { "name": name }, "required": ["name"] }, "annotations": ro }),
        json!({ "name": "look", "title": "Look at a thing", "description": "Pictures of a thing (PNG): front, right, top and corner views on one sheet and the corner view large, or one view. Check proportions and that parts touch. style \"lit\" gives one finished picture instead: sun, sky, soft shadows, a floor, from angle (corner, front, right, back, left, top, low, or \"TURN,TILT\" in degrees); a few seconds, up to 1600 px.", "inputSchema": { "type": "object", "properties": { "name": name, "view": { "type": "string", "enum": ["all", "front", "right", "top", "corner"] }, "style": { "type": "string", "enum": ["plain", "lit"] }, "angle": { "type": "string" }, "size": { "type": "integer", "minimum": 128, "maximum": 2048 } }, "required": ["name"] }, "annotations": ro }),
        json!({ "name": "compare", "title": "Compare two things", "description": "Two things side by side: sizes, volumes, which parts each has, and a picture of each.", "inputSchema": { "type": "object", "properties": { "a": name, "b": name }, "required": ["a", "b"] }, "annotations": ro }),
        json!({ "name": "import", "title": "Bring in a model", "description": "Bring in an .stl, .obj or .glb file from inside the workspace folder, repaired where it can be (holes closed, faces turned the right way), as a thing you can change by words and export.", "inputSchema": { "type": "object", "properties": { "file": { "type": "string", "description": "Path inside the workspace, like in/vase.stl." }, "name": name, "size_mm": { "type": "number", "description": "Its longest side in mm, when the file's own size is wrong." } }, "required": ["file"] }, "annotations": rw }),
        json!({ "name": "print_check", "title": "Check for printing", "description": "Will it come out of a 3D printer: closed parts, overhangs past 45°, walls too thin, fits the bed, with what to do about each.", "inputSchema": { "type": "object", "properties": { "name": name, "printer": printer }, "required": ["name"] }, "annotations": ro }),
        json!({ "name": "split", "title": "Split to fit a printer", "description": "Cut parts too big for the printer's bed into pieces that fit, with pegs and holes to join them. Writes the pieces as one .stl in exports/.", "inputSchema": { "type": "object", "properties": { "name": name, "printer": printer, "pegs": { "type": "boolean" } }, "required": ["name"] }, "annotations": rw }),
        json!({ "name": "export", "title": "Save as a file", "description": "Write a thing to exports/: glb (with colours and patterns), stl (for printing), 3mf (a colour per part, for slicers), joy3d (a Joy 3D world object: .glb and .json), or joyshape (its source).", "inputSchema": { "type": "object", "properties": { "name": name, "format": { "type": "string", "enum": ["glb", "stl", "3mf", "joy3d", "joyshape"] } }, "required": ["name", "format"] }, "annotations": rw }),
        json!({ "name": "list", "title": "Things in the workspace", "description": "The names of the things made in this workspace.", "inputSchema": { "type": "object", "properties": {} }, "annotations": ro }),
    ]
}

/// Serves MCP over stdin and stdout until stdin closes. Logs go to stderr.
/// The answer to one message (or a batch) as text; None when nothing is owed (notifications).
pub fn answer(s: &mut Server, text: &str) -> Option<Value> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Array(batch)) => {
            let r: Vec<Value> = batch.iter().filter_map(|m| s.handle(m)).collect();
            (!r.is_empty()).then(|| Value::Array(r))
        }
        Ok(msg) => s.handle(&msg),
        Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": format!("That isn't JSON: {e}") } })),
    }
}

pub fn serve_stdio(root: &Path) -> std::io::Result<()> {
    let mut s = Server::new(root)?;
    eprintln!("joy-shape MCP server: workspace {}", s.shown_root());
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(r) = answer(&mut s, &line) {
            writeln!(out, "{r}")?;
            out.flush()?;
        }
    }
    Ok(())
}
