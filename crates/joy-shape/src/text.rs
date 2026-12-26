//! 3D text: letter outlines from a bundled font, pushed up into solids.
//!
//! Fonts: Inter by Rasmus Andersson (SIL Open Font License 1.1, which
//! allows bundling with software; see fonts/OFL.txt). Read with ttf-parser
//! (MIT OR Apache-2.0).

use crate::csg::{self, Poly};
use crate::flat::P2;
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
    let mut letters: Vec<(f64, Vec<Vec<P2>>)> = vec![];
    let mut missing = vec![];
    for ch in text.chars() {
        let Some(g) = face.glyph_index(ch) else {
            missing.push(ch);
            continue;
        };
        let mut pen = Pen { loops: vec![], at: [0.0, 0.0], steps: steps.max(1) };
        face.outline_glyph(g, &mut pen);
        if !pen.loops.is_empty() {
            letters.push((x, pen.loops));
        }
        x += face.glyph_hor_advance(g).unwrap_or(0) as f64 * k;
    }
    if !missing.is_empty() {
        return Err(format!("the font has no letters for: {}", missing.iter().collect::<String>()));
    }
    if letters.is_empty() {
        return Err("the text has nothing to draw".into());
    }
    let shift = match align {
        Align::Left => 0.0,
        Align::Center => -x / 2.0,
        Align::Right => -x,
    };
    let mut out: Vec<Poly> = vec![];
    for (lx, loops) in letters {
        let loops: Vec<Vec<P2>> = loops.into_iter().map(|l| l.into_iter().map(|p| [p[0] * k + lx + shift, p[1] * k]).collect()).collect();
        let shapes = more::nest(loops);
        let piece = more::extrude(&shapes, height).ok_or("a letter outline could not be filled")?;
        out = if out.is_empty() { piece } else { csg::union(out, piece, eps) };
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh;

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
