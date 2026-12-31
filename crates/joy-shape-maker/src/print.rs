//! Making a thing real: a print check (will it come out of a 3D printer?)
//! and files a slicer opens (.stl and .3mf).
//!
//! The check looks at the shape as it would sit on the printer's bed:
//! whether each part is one closed solid, how much hangs over thin air
//! (steeper than 45° with nothing under it), walls thinner than a printer
//! can lay down, and whether it fits on the bed. It says what to do about
//! each in plain words.

type V3 = [f64; 3];

/// A 3D printer's build volume in millimetres, and its nozzle width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Printer {
    pub bed: V3,
    pub nozzle: f64,
}

impl Default for Printer {
    /// A common desktop printer: 220 × 220 × 250 mm with a 0.4 mm nozzle.
    fn default() -> Self {
        Printer { bed: [220.0, 220.0, 250.0], nozzle: 0.4 }
    }
}

impl Printer {
    /// Reads a bed size from words: "256x256x256", "300 by 300 by 400", "a 180 mm bed".
    pub fn from_words(text: &str) -> Printer {
        let nums: Vec<f64> = text
            .split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .filter_map(|w| w.parse::<f64>().ok())
            .filter(|n| (50.0..=2000.0).contains(n))
            .collect();
        let mut p = Printer::default();
        match nums.as_slice() {
            [a] => p.bed = [*a, *a, p.bed[2].max(*a)],
            [a, b] => p.bed = [*a, *b, p.bed[2]],
            [a, b, c, ..] => p.bed = [*a, *b, *c],
            _ => {}
        }
        p
    }
}

/// One mesh in millimetres, z up, standing on z = 0.
#[derive(Debug, Clone, Default)]
pub struct Solid {
    pub name: String,
    pub pos: Vec<V3>,
    pub tri: Vec<[u32; 3]>,
    pub watertight: bool,
    /// Its colour (sRGB 0..1), for a colour 3MF.
    pub color: [f32; 3],
}

/// What the check found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub size_mm: V3,
    pub fits: bool,
    pub open_parts: Vec<String>,
    /// Share of the outside that hangs over thin air, 0..1.
    pub overhang: f64,
    /// Share of sampled spots where the wall is thinner than two nozzle widths, 0..1.
    pub thin: f64,
    pub thinnest_mm: Option<f64>,
    pub volume_cm3: f64,
    /// Rough filament use in grams at 15 % infill (PLA, 1.24 g/cm³).
    pub grams: f64,
}

impl Report {
    pub fn ready(&self) -> bool {
        self.fits && self.open_parts.is_empty() && self.overhang < 0.05 && self.thin < 0.02
    }

    /// The report in plain words, with what to do about each problem.
    pub fn words(&self, title: &str, printer: &Printer) -> String {
        let [x, y, z] = self.size_mm;
        let mut out = vec![format!("Print check for the {title}: {x:.0} × {y:.0} × {z:.0} mm, about {:.0} g of filament.", self.grams.max(1.0))];
        if self.ready() {
            out.push("It's ready to print: one closed solid, no big overhangs, walls thick enough, and it fits the bed.".into());
        }
        if !self.fits {
            let k = (0..3).map(|a| printer.bed[a] / self.size_mm[a].max(1e-9)).fold(f64::MAX, f64::min);
            out.push(format!(
                "It's bigger than the {:.0} × {:.0} × {:.0} mm bed. Say \"make it {:.0}% smaller\" or print it in parts.",
                printer.bed[0],
                printer.bed[1],
                printer.bed[2],
                ((1.0 - k * 0.98) * 100.0).ceil().clamp(1.0, 99.0)
            ));
        }
        if !self.open_parts.is_empty() {
            out.push(format!("These parts aren't closed solids, so a slicer may fill them oddly: {}. Ask A.T.O.M to rebuild them as solids.", self.open_parts.join(", ")));
        }
        if self.overhang >= 0.05 {
            out.push(format!("About {:.0}% of it hangs over thin air at more than 45°. Turn on supports in the slicer, or turn it so the flat side is down.", self.overhang * 100.0));
        }
        if self.thin >= 0.02 {
            let t = self.thinnest_mm.map(|t| format!(" (thinnest about {t:.1} mm)")).unwrap_or_default();
            out.push(format!("Some walls are thinner than {:.1} mm{t}, so they may not print or may snap. Say \"make it bigger\", or ask A.T.O.M to thicken them.", printer.nozzle * 2.0));
        }
        out.join(" ")
    }
}

/// Lays a made thing's parts on the bed: millimetres, stretched as made, lowest point on z = 0, centred.
/// The model's parts in millimetres, standing on the bed (z = 0) and
/// centred on it.
pub fn solids(model: &joy_shape::Model) -> Vec<Solid> {
    let mm = model.unit.mm();
    let mut out: Vec<Solid> = model
        .parts
        .iter()
        .map(|p| Solid {
            name: p.name.clone(),
            pos: p.mesh.pos.iter().map(|v| [v[0] * mm, v[1] * mm, v[2] * mm]).collect(),
            tri: p.mesh.tri.clone(),
            watertight: p.check.watertight,
            color: p.material.color,
        })
        .collect();
    let (lo, hi) = bounds(&out);
    let shift = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2]];
    for s in &mut out {
        for v in &mut s.pos {
            for a in 0..3 {
                v[a] -= shift[a];
            }
        }
    }
    out
}

fn bounds(solids: &[Solid]) -> (V3, V3) {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for v in solids.iter().flat_map(|s| &s.pos) {
        for a in 0..3 {
            lo[a] = lo[a].min(v[a]);
            hi[a] = hi[a].max(v[a]);
        }
    }
    if lo[0] > hi[0] {
        return ([0.0; 3], [0.0; 3]);
    }
    (lo, hi)
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Checks the solids (from [`solids`]) against a printer.
pub fn check(solids: &[Solid], printer: &Printer) -> Report {
    let (lo, hi) = bounds(solids);
    let size = sub(hi, lo);
    // Fits either way round on the bed.
    let fits = size[2] <= printer.bed[2] && ((size[0] <= printer.bed[0] && size[1] <= printer.bed[1]) || (size[1] <= printer.bed[0] && size[0] <= printer.bed[1]));
    let (mut area, mut over, mut volume) = (0.0, 0.0, 0.0);
    let floor = lo[2] + 0.3;
    let tris: Vec<(V3, V3, V3)> = solids.iter().flat_map(|s| s.tri.iter().map(|t| (s.pos[t[0] as usize], s.pos[t[1] as usize], s.pos[t[2] as usize]))).collect();
    for &(a, b, c) in &tris {
        let n = cross(sub(b, a), sub(c, a));
        let len = dot(n, n).sqrt();
        if len < 1e-12 {
            continue;
        }
        let tri_area = len / 2.0;
        area += tri_area;
        volume += dot(a, cross(b, c)) / 6.0;
        // Facing down steeper than 45° from upright, and not lying on the bed.
        let down = -n[2] / len;
        if down > std::f64::consts::FRAC_1_SQRT_2 && a[2].min(b[2]).min(c[2]) > floor {
            over += tri_area;
        }
    }
    // Wall thickness: from spots on the outside, straight in, to the far side.
    let limit = printer.nozzle * 2.0;
    let step = (tris.len() / 400).max(1);
    let (mut sampled, mut thin, mut thinnest) = (0usize, 0usize, f64::MAX);
    for &(a, b, c) in tris.iter().step_by(step) {
        let n = cross(sub(b, a), sub(c, a));
        let len = dot(n, n).sqrt();
        if len < 1e-9 {
            continue;
        }
        let inward = [-n[0] / len, -n[1] / len, -n[2] / len];
        let mid = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0];
        let from = [mid[0] + inward[0] * 1e-4, mid[1] + inward[1] * 1e-4, mid[2] + inward[2] * 1e-4];
        let mut nearest = f64::MAX;
        for &(p, q, r) in &tris {
            if let Some(t) = ray_hits(from, inward, p, q, r) {
                nearest = nearest.min(t);
            }
        }
        if nearest == f64::MAX {
            continue;
        }
        sampled += 1;
        thinnest = thinnest.min(nearest);
        if nearest < limit {
            thin += 1;
        }
    }
    let volume_cm3 = volume.abs() / 1000.0;
    // Walls and top/bottom solid, the inside at 15 %: roughly a third of the solid volume.
    let shell = (area * 1.2 / 1000.0).min(volume_cm3);
    let grams = (shell + (volume_cm3 - shell).max(0.0) * 0.15) * 1.24;
    Report {
        size_mm: size,
        fits,
        open_parts: solids.iter().filter(|s| !s.watertight).map(|s| s.name.clone()).collect(),
        overhang: if area > 0.0 { over / area } else { 0.0 },
        thin: if sampled > 0 { thin as f64 / sampled as f64 } else { 0.0 },
        thinnest_mm: (thinnest < f64::MAX).then_some(thinnest),
        volume_cm3,
        grams,
    }
}

/// Möller–Trumbore: how far along `dir` from `from` the ray meets triangle p q r.
fn ray_hits(from: V3, dir: V3, p: V3, q: V3, r: V3) -> Option<f64> {
    let e1 = sub(q, p);
    let e2 = sub(r, p);
    let h = cross(dir, e2);
    let det = dot(e1, h);
    if det.abs() < 1e-12 {
        return None;
    }
    let f = 1.0 / det;
    let s = sub(from, p);
    let u = f * dot(s, h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qv = cross(s, e1);
    let v = f * dot(dir, qv);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * dot(e2, qv);
    (t > 1e-6).then_some(t)
}

/// Binary STL of the solids, in millimetres, z up.
pub fn stl(solids: &[Solid]) -> Vec<u8> {
    let count: usize = solids.iter().map(|s| s.tri.len()).sum();
    let mut out = Vec::with_capacity(84 + count * 50);
    let mut head = [0u8; 80];
    let label = b"Joy Space, millimetres";
    head[..label.len()].copy_from_slice(label);
    out.extend(head);
    out.extend((count as u32).to_le_bytes());
    for s in solids {
        for t in &s.tri {
            let [a, b, c] = t.map(|i| s.pos[i as usize]);
            let n = cross(sub(b, a), sub(c, a));
            let l = dot(n, n).sqrt().max(1e-12);
            for f in [n[0] / l, n[1] / l, n[2] / l] {
                out.extend((f as f32).to_le_bytes());
            }
            for v in [a, b, c] {
                for f in v {
                    out.extend((f as f32).to_le_bytes());
                }
            }
            out.extend([0u8, 0u8]);
        }
    }
    out
}

fn xml_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A 3MF file (the zipped XML most slicers prefer): one object per part, in
/// millimetres, each with its colour (3MF core base materials), so a
/// multi-colour printer can be given a colour per part.
pub fn three_mf(solids: &[Solid], title: &str) -> Vec<u8> {
    let mut model = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n");
    model.push_str(&format!(" <metadata name=\"Title\">{}</metadata>\n <metadata name=\"Application\">Joy Shape</metadata>\n <resources>\n", xml_text(title)));
    let kept: Vec<(usize, &Solid)> = solids.iter().enumerate().filter(|(_, s)| !s.tri.is_empty()).collect();
    // One base material per part: its name and colour.
    let colours = 1 + kept.len();
    model.push_str(&format!("  <basematerials id=\"{colours}\">\n"));
    for (_, s) in &kept {
        let c = s.color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        model.push_str(&format!("   <base name=\"{}\" displaycolor=\"#{:02X}{:02X}{:02X}FF\"/>\n", xml_text(&s.name), c[0], c[1], c[2]));
    }
    model.push_str("  </basematerials>\n");
    let mut ids = Vec::new();
    for (n, (i, s)) in kept.iter().enumerate() {
        let id = i + 1;
        ids.push(id);
        model.push_str(&format!("  <object id=\"{id}\" type=\"model\" name=\"{}\" pid=\"{colours}\" pindex=\"{n}\">\n   <mesh>\n    <vertices>\n", xml_text(&s.name)));
        for v in &s.pos {
            model.push_str(&format!("     <vertex x=\"{:.4}\" y=\"{:.4}\" z=\"{:.4}\"/>\n", v[0], v[1], v[2]));
        }
        model.push_str("    </vertices>\n    <triangles>\n");
        for t in &s.tri {
            model.push_str(&format!("     <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>\n", t[0], t[1], t[2]));
        }
        model.push_str("    </triangles>\n   </mesh>\n  </object>\n");
    }
    model.push_str(" </resources>\n <build>\n");
    for id in &ids {
        model.push_str(&format!("  <item objectid=\"{id}\"/>\n"));
    }
    model.push_str(" </build>\n</model>\n");
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>\n";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>\n";
    crate::zip::stored(&[("[Content_Types].xml", types.as_bytes()), ("_rels/.rels", rels.as_bytes()), ("3D/3dmodel.model", model.as_bytes())])
}

/// Which file a request asks for: "stl", "3mf", or none.
pub fn format_of(text: &str) -> Option<&'static str> {
    let low = text.to_lowercase();
    if low.contains("3mf") {
        Some("3mf")
    } else if low.contains("stl") || low.contains("print file") || low.contains("for my printer") || low.contains("for the printer") || low.contains("slicer") {
        Some("stl")
    } else {
        None
    }
}

/// Whether the words ask to check printing or make a print file.
pub fn print_ask(text: &str) -> Option<(bool, Option<&'static str>)> {
    let low = text.to_lowercase();
    let low = low.trim().trim_end_matches(['?', '.', '!']);
    let check = ["print check", "check it for print", "check for print", "can i print", "can this be printed", "can it be printed", "will it print", "is it printable", "is this printable", "printable", "ready to print", "3d print it", "3d print this", "print it", "print this"]
        .iter()
        .any(|w| low.contains(w));
    let export = ["export", "save it as", "save as", "give me", "make a file", "download"].iter().any(|w| low.contains(w)) || low.contains("stl") || low.contains("3mf");
    let format = format_of(low);
    if export && format.is_some() {
        return Some((check, format));
    }
    check.then_some((true, None))
}


#[cfg(test)]
mod tests {
    use super::*;

    fn cube(size: f64, at: V3) -> Solid {
        let s = size;
        let pos = vec![[0.0, 0.0, 0.0], [s, 0.0, 0.0], [s, s, 0.0], [0.0, s, 0.0], [0.0, 0.0, s], [s, 0.0, s], [s, s, s], [0.0, s, s]].into_iter().map(|v: V3| [v[0] + at[0], v[1] + at[1], v[2] + at[2]]).collect();
        let tri = vec![[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
        Solid { name: "cube".into(), pos, tri, watertight: true, color: [0.8, 0.1, 0.1] }
    }

    #[test]
    fn a_cube_on_the_bed_is_ready_to_print() {
        let r = check(&[cube(20.0, [0.0; 3])], &Printer::default());
        assert!(r.fits && r.open_parts.is_empty() && r.overhang < 0.01 && r.thin == 0.0, "{r:?}");
        assert!((r.volume_cm3 - 8.0).abs() < 1e-6);
        assert!((r.thinnest_mm.unwrap() - 20.0).abs() < 1e-3);
        assert!(r.ready());
        assert!(r.words("cube", &Printer::default()).contains("ready to print"));
    }

    #[test]
    fn a_floating_block_hangs_over_air_and_a_thin_sheet_is_thin() {
        // A block on the bed with another floating beside it, 30 mm up: its bottom is all overhang.
        let r = check(&[cube(20.0, [0.0; 3]), cube(20.0, [40.0, 0.0, 30.0])], &Printer::default());
        assert!(r.overhang > 0.05, "{r:?}");
        assert!(r.words("pair", &Printer::default()).contains("supports"));
        // A 0.3 mm sheet.
        let mut sheet = cube(1.0, [0.0; 3]);
        for v in &mut sheet.pos {
            v[0] *= 40.0;
            v[1] *= 40.0;
            v[2] *= 0.3;
        }
        let r = check(&[sheet], &Printer::default());
        assert!(r.thin > 0.3 && r.thinnest_mm.unwrap() < 0.5, "{r:?}");
    }

    #[test]
    fn too_big_for_the_bed_says_how_much_smaller() {
        let r = check(&[cube(300.0, [0.0; 3])], &Printer::default());
        assert!(!r.fits);
        let w = r.words("crate", &Printer::default());
        assert!(w.contains("smaller") && w.contains("29%"), "{w}");
        assert_eq!(Printer::from_words("my bed is 256x256x256").bed, [256.0; 3]);
        assert!(check(&[cube(240.0, [0.0; 3])], &Printer::from_words("256 by 256 by 256")).fits);
    }

    #[test]
    fn files_open_in_a_slicer() {
        let solids = vec![cube(10.0, [0.0; 3])];
        let s = stl(&solids);
        assert_eq!(s.len(), 84 + 12 * 50);
        let m = three_mf(&solids, "A <cube>");
        let files = crate::zip::read(&m).unwrap();
        let body = String::from_utf8(files.iter().find(|f| f.0 == "3D/3dmodel.model").unwrap().1.clone()).unwrap();
        assert!(body.contains("unit=\"millimeter\"") && body.matches("<triangle ").count() == 12 && body.contains("A &lt;cube&gt;"));
        assert!(body.contains("displaycolor=\"#CC1A1AFF\"") && body.contains("pindex=\"0\""), "{body}");
        assert!(files.iter().any(|f| f.0 == "[Content_Types].xml") && files.iter().any(|f| f.0 == "_rels/.rels"));
    }

    #[test]
    fn print_words_are_read() {
        assert_eq!(print_ask("can I print this?"), Some((true, None)));
        assert_eq!(print_ask("is it printable"), Some((true, None)));
        assert_eq!(print_ask("export it as STL"), Some((false, Some("stl"))));
        assert_eq!(print_ask("give me a 3mf"), Some((false, Some("3mf"))));
        assert_eq!(print_ask("save it as a file for my printer"), Some((false, Some("stl"))));
        assert_eq!(print_ask("make it red"), None);
        assert_eq!(print_ask("print my calendar"), None);
    }
}

