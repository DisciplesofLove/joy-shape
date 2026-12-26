//! 3D text: letter outlines from a bundled font, pushed up into solids.
//!
//! Fonts: Inter by Rasmus Andersson (SIL Open Font License 1.1, which
//! allows bundling with software; see fonts/OFL.txt). Read with ttf-parser
//! (MIT OR Apache-2.0).

use crate::csg::{self, Poly};
use crate::flat::P2;
use crate::mesh;
use crate::more;
use ttf_parser::{Face, OutlineBuilder};

const BOLD: &[u8] = include_bytes!("../fonts/Inter-Bold.otf");
const REGULAR: &[u8] = include_bytes!("../fonts/Inter-Regular.otf");

pub const FONTS: &[&str] = &["bold", "regular"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Turns curves into short straight pieces.
struct Pen {
    loops: Vec<Vec<P2>>,
    at: P2,
    steps: usize,
}

impl Pen {
    fn add(&mut self, p: P2) {
        if let Some(l) = self.loops.last_mut() {
            l.push(p);
        }
        self.at = p;
    }
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.loops.push(vec![]);
        self.add([x as f64, y as f64]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.add([x as f64, y as f64]);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (p0, p1, p2) = (self.at, [x1 as f64, y1 as f64], [x as f64, y as f64]);
        for k in 1..=self.steps {
            let t = k as f64 / self.steps as f64;
            let u = 1.0 - t;
            self.add([u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0], u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1]]);
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (p0, p1, p2, p3) = (self.at, [x1 as f64, y1 as f64], [x2 as f64, y2 as f64], [x as f64, y as f64]);
        for k in 1..=self.steps {
            let t = k as f64 / self.steps as f64;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.add([a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0], a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1]]);
        }
    }
    fn close(&mut self) {}
}

/// Text as a solid: letters `size` tall (the font's em), pushed up
/// `height`, centred on z, standing on y = 0 at the baseline. `steps`
/// says how many straight pieces a curve gets.
pub fn solid(text: &str, font: &str, size: f64, height: f64, align: Align, steps: usize, eps: f64) -> Result<Vec<Poly>, String> {
    let data = match font {
        "regular" => REGULAR,
        _ => BOLD,
    };
    let face = Face::parse(data, 0).map_err(|e| format!("the font could not be read: {e}"))?;
    let k = size / face.units_per_em() as f64;
    let mut x = 0.0;
    let mut letters: Vec<(f64, ttf_parser::GlyphId)> = vec![];
    let mut missing = vec![];
    for ch in text.chars() {
        let Some(g) = face.glyph_index(ch) else {
            missing.push(ch);
            continue;
        };
        letters.push((x, g));
        x += face.glyph_hor_advance(g).unwrap_or(0) as f64 * k;
    }
    if !missing.is_empty() {
        return Err(format!("the font has no letters for: {}", missing.iter().collect::<String>()));
    }
    let shift = match align {
        Align::Left => 0.0,
        Align::Center => -x / 2.0,
        Align::Right => -x,
    };
    // One letter as a solid, its curves cut into `steps` pieces. Fonts may
    // draw one letter as overlapping outlines (Inter's M is drawn that way),
    // so each outline becomes its own solid and they are joined.
    let letter = |lx: f64, g: ttf_parser::GlyphId, steps: usize| -> Option<Vec<Poly>> {
        let mut pen = Pen { loops: vec![], at: [0.0, 0.0], steps: steps.max(1) };
        face.outline_glyph(g, &mut pen);
        let loops: Vec<Vec<P2>> = pen.loops.into_iter().map(|l| straight(l.into_iter().map(|p| [p[0] * k + lx + shift, p[1] * k]).collect(), size)).filter(|l: &Vec<P2>| l.len() >= 3).collect();
        let mut piece: Vec<Poly> = vec![];
        for shape in more::nest(loops) {
            let one = more::extrude(std::slice::from_ref(&shape), height)?;
            piece = if piece.is_empty() { one } else { csg::union(piece, one, eps) };
        }
        Some(piece)
    };
    let mut out: Vec<Poly> = vec![];
    let mut drawn = false;
    for (lx, g) in letters {
        // Now and then a curve cut into a given number of pieces makes a lid
        // that doesn't close; a neighbouring number of pieces always has.
        let tries = [steps, steps + 1, steps.saturating_sub(1), steps + 2, steps.saturating_sub(2), steps + 3];
        let mut best: Option<Vec<Poly>> = None;
        for s in tries.into_iter().filter(|s| *s >= 1) {
            let Some(p) = letter(lx, g, s) else { continue };
            if p.is_empty() {
                best = Some(p);
                break;
            }
            let closed = mesh::check(&mesh::weld(&p, eps * 10.0)).watertight;
            let first = best.is_none();
            if closed || first {
                best = Some(p);
            }
            if closed {
                break;
            }
        }
        let piece = best.ok_or("a letter outline could not be filled")?;
        if piece.is_empty() {
            continue; // a space
        }
        drawn = true;
        out = if out.is_empty() { piece } else { csg::union(out, piece, eps) };
    }
    if !drawn {
        return Err("the text has nothing to draw".into());
    }
    Ok(out)
}

/// Drops repeated points and points in the middle of a straight (or all
/// but straight) run. Fonts
/// draw some straight sides in several pieces (Inter's M does); left in, the
/// lid skips the flat triangle there while the wall keeps the point, and the
/// letter isn't closed.
fn straight(mut l: Vec<P2>, size: f64) -> Vec<P2> {
    // Points closer than this are one point (0.08 mm on 80 mm letters).
    let close = 1e-3 * size.max(1e-9);
    l.dedup_by(|a, b| (a[0] - b[0]).abs() < close && (a[1] - b[1]).abs() < close);
    while l.len() > 1 && (l[0][0] - l[l.len() - 1][0]).abs() < close && (l[0][1] - l[l.len() - 1][1]).abs() < close {
        l.pop();
    }
    loop {
        let n = l.len();
        if n < 4 {
            return l;
        }
        let flat = (0..n).find(|&i| {
            let (a, b, c) = (l[(i + n - 1) % n], l[i], l[(i + 1) % n]);
            // How far b sits off the line from a to c: points on a nearly
            // straight curve (Inter's M has gently curved sides) make lids
            // of hair-thin triangles that don't weld, so they go too.
            let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
            let ac = (dx * dx + dy * dy).sqrt();
            let off = ((b[0] - a[0]) * dy - (b[1] - a[1]) * dx).abs() / ac.max(1e-12);
            let between = (b[0] - a[0]) * dx + (b[1] - a[1]) * dy > 0.0 && (c[0] - b[0]) * dx + (c[1] - b[1]) * dy > 0.0;
            between && off <= 1e-3 * size
        });
        match flat {
            Some(i) => {
                l.remove(i);
            }
            None => return l,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh;

    #[test]
    fn every_capital_is_closed() {
        // Each capital and digit, both fonts: one closed solid per letter.
        for font in ["bold", "regular"] {
            for ch in "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789&?!".chars() {
                for steps in 2..=12 {
                    let p = solid(&ch.to_string(), font, 80.0, 10.0, Align::Center, steps, 1e-5).unwrap();
                    // The weld tolerance make() uses for a file in mm.
                    let c = mesh::check(&mesh::weld(&p, 1e-4));
                    assert!(c.watertight, "{font} {ch} at {steps} steps: {c:?}");
                }
            }
        }
    }

    #[test]
    fn joy_in_3d() {
        let s = solid("Joy", "bold", 20.0, 3.0, Align::Center, 4, 1e-6).unwrap();
        let c = mesh::check(&mesh::weld(&s, 1e-7));
        assert!(c.watertight, "{c:?}");
        assert_eq!(c.pieces, 3);
        assert_eq!(c.holes, Some(1)); // only the o has a hole
        assert!((c.size[2] - 3.0).abs() < 1e-9);
        assert!((c.min[0] + c.max[0]).abs() < 2.0, "centred: {c:?}");
        assert!(solid("J☃", "bold", 20.0, 3.0, Align::Center, 4, 1e-6).is_err());
    }
}
