//! A preview picture with no GPU: four views (front, right, top, and a
//! three-quarter view) drawn by a small software rasteriser into a PNG.
//! Agents look at it to judge proportions; people see it in chat.

use crate::geom::{cross, dot, norm, sub, V3};
use crate::Model;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Front,
    Right,
    Top,
    Corner,
}

impl View {
    pub fn parse(s: &str) -> Option<View> {
        Some(match s {
            "front" => View::Front,
            "right" | "side" => View::Right,
            "top" => View::Top,
            "corner" | "iso" | "three-quarter" => View::Corner,
            _ => return None,
        })
    }

    /// Screen right, screen up, and towards the viewer, in model space (z up).
    fn axes(self) -> (V3, V3, V3) {
        match self {
            View::Front => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]),
            View::Right => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            View::Top => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            View::Corner => {
                let toward = norm([1.0, -1.0, 0.8]);
                let right = norm(cross([0.0, 0.0, 1.0], toward));
                (right, cross(toward, right), toward)
            }
        }
    }

    fn label(self) -> &'static str {
        match self {
            View::Front => "F",
            View::Right => "R",
            View::Top => "T",
            View::Corner => "3/4",
        }
    }
}

struct Canvas {
    w: usize,
    h: usize,
    rgb: Vec<[f32; 3]>,
    depth: Vec<f32>,
}

impl Canvas {
    fn tri(&mut self, p: [[f32; 3]; 3], paint: &Paint, ox: usize, oy: usize, cw: usize, ch: usize) {
        let minx = p.iter().map(|q| q[0]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let maxx = (p.iter().map(|q| q[0]).fold(f32::MIN, f32::max).ceil() as usize).min(cw.saturating_sub(1));
        let miny = p.iter().map(|q| q[1]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let maxy = (p.iter().map(|q| q[1]).fold(f32::MIN, f32::max).ceil() as usize).min(ch.saturating_sub(1));
        let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if area.abs() < 1e-9 {
            return;
        }
        for y in miny..=maxy {
            for x in minx..=maxx {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let e = |a: [f32; 3], b: [f32; 3]| (b[0] - a[0]) * (fy - a[1]) - (b[1] - a[1]) * (fx - a[0]);
                let (w0, w1, w2) = (e(p[1], p[2]) / area, e(p[2], p[0]) / area, e(p[0], p[1]) / area);
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }
                let z = w0 * p[0][2] + w1 * p[1][2] + w2 * p[2][2];
                let i = (oy + y) * self.w + ox + x;
                if z > self.depth[i] {
                    let lit = w0 * paint.light[0] + w1 * paint.light[1] + w2 * paint.light[2];
                    let colour = match paint.tex {
                        Some((t, uv)) => {
                            let u = w0 as f64 * uv[0][0] + w1 as f64 * uv[1][0] + w2 as f64 * uv[2][0];
                            let v = w0 as f64 * uv[0][1] + w1 as f64 * uv[1][1] + w2 as f64 * uv[2][1];
                            t.at(u, v)
                        }
                        None => paint.base,
                    };
                    let c = colour.map(|x| (x * lit).min(1.0));
                    if paint.alpha < 1.0 {
                        // Glass: what is behind shows through; it doesn't hide later parts.
                        let a = paint.alpha;
                        let behind = self.rgb[i];
                        self.rgb[i] = [0, 1, 2].map(|k| behind[k] * (1.0 - a) + (c[k] + 0.15 * (1.0 - a)).min(1.0) * a);
                    } else {
                        self.depth[i] = z;
                        self.rgb[i] = c;
                    }
                }
            }
        }
    }
}

/// How to colour one triangle: light at each corner, and either a flat
/// colour or a picture with its coordinates at each corner.
struct Paint<'a> {
    light: [f32; 3],
    base: [f32; 3],
    tex: Option<(&'a crate::surface::Texture, [[f64; 2]; 3])>,
    alpha: f32,
}

/// A PNG of the model: `size` pixels square, four views, or one when `view` is given.
pub fn png(model: &Model, size: u32, view: Option<View>) -> Vec<u8> {
    png_with(model, size, view, &crate::Pictures::new())
}

/// [`png`] with the owner's pictures the shape names, so picture surfaces
/// show (PNG pictures; a JPEG shows as the material's colour).
pub fn png_with(model: &Model, size: u32, view: Option<View>, pictures: &crate::Pictures) -> Vec<u8> {
    let size = size.clamp(64, 2048) as usize;
    let ss = 2; // drawn at twice the size, then averaged down
    let big = size * ss;
    let views: Vec<View> = match view {
        Some(v) => vec![v],
        None => vec![View::Front, View::Right, View::Top, View::Corner],
    };
    let cols = if views.len() == 1 { 1 } else { 2 };
    let cell = big / cols;
    let bg = [0.95f32, 0.955, 0.965];
    let mut cv = Canvas { w: big, h: big, rgb: vec![bg; big * big], depth: vec![f32::MIN; big * big] };
    for (k, v) in views.iter().enumerate() {
        let (ox, oy) = ((k % cols) * cell, (k / cols) * cell);
        let (right, up, toward) = v.axes();
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in &model.parts {
            for t in &p.mesh.tri {
                for &i in t {
                    let q = p.mesh.pos[i as usize];
                    let s = [dot(q, right), dot(q, up)];
                    for a in 0..2 {
                        lo[a] = lo[a].min(s[a]);
                        hi[a] = hi[a].max(s[a]);
                    }
                }
            }
        }
        if lo[0] > hi[0] {
            continue;
        }
        let span = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-12);
        let scale = (cell as f64 * 0.84) / span;
        let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let light = norm([0.35, 0.55, 0.75]);
        // Solid parts first, then glass over them.
        let mut order: Vec<&crate::Part> = model.parts.iter().collect();
        order.sort_by(|a, b| (a.material.clear > 0.0).cmp(&(b.material.clear > 0.0)));
        for p in order {
            let base = p.material.color;
            let corners = crate::mesh::corner_normals(&p.mesh, p.smooth, 60.0);
            let tex = crate::surface::texture_of(&p.material, pictures);
            let uvs = tex.as_ref().and_then(|_| crate::surface::corner_uvs(&p.mesh, &p.material.surface));
            let alpha = 1.0 - 0.7 * p.material.clear;
            for (ti, (t, cn)) in p.mesh.tri.iter().zip(&corners).enumerate() {
                let [a, b, c] = t.map(|i| p.mesh.pos[i as usize]);
                let n = norm(cross(sub(b, a), sub(c, a)));
                let facing = dot(n, toward);
                if facing <= 0.0 {
                    continue;
                }
                let lit = |n: V3| {
                    let vn = [dot(n, right), dot(n, up), dot(n, toward)];
                    (0.38 + 0.62 * dot(vn, light).max(0.0) + 0.12 * (p.material.metal as f64) * dot(vn, light).max(0.0).powi(8)) as f32
                };
                let light3 = [lit(cn[0]), lit(cn[1]), lit(cn[2])];
                let scr = [a, b, c].map(|q| {
                    let x = (dot(q, right) - mid[0]) * scale + cell as f64 / 2.0;
                    let y = cell as f64 / 2.0 - (dot(q, up) - mid[1]) * scale;
                    [x as f32, y as f32, dot(q, toward) as f32]
                });
                let paint = Paint { light: light3, base, tex: tex.as_ref().zip(uvs.as_ref().map(|u| u[ti])), alpha };
                cv.tri(scr, &paint, ox, oy, cell, cell);
            }
        }
        // A thin frame between views.
        if views.len() > 1 {
            for i in 0..cell {
                for (x, y) in [(ox + i, oy), (ox, oy + i)] {
                    cv.rgb[y * big + x] = [0.78, 0.8, 0.84];
                }
            }
        }
        draw_label(&mut cv, ox + 6 * ss, oy + 6 * ss, ss * 2, v.label());
    }
    // Average down.
    let mut px = Vec::with_capacity(size * size * 3);
    for y in 0..size {
        for x in 0..size {
            let mut s = [0.0f32; 3];
            for dy in 0..ss {
                for dx in 0..ss {
                    let c = cv.rgb[(y * ss + dy) * big + x * ss + dx];
                    for k in 0..3 {
                        s[k] += c[k];
                    }
                }
            }
            for v in s {
                px.push((v / (ss * ss) as f32 * 255.0).round().clamp(0.0, 255.0) as u8);
            }
        }
    }
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, size as u32, size as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        if let Ok(mut w) = enc.write_header() {
            let _ = w.write_image_data(&px);
        }
    }
    out
}

/// Tiny 3x5 block letters for the view labels.
fn draw_label(cv: &mut Canvas, x0: usize, y0: usize, s: usize, text: &str) {
    let glyph = |c: char| -> [u8; 5] {
        match c {
            'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
            'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
            'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
            '3' => [0b111, 0b001, 0b011, 0b001, 0b111],
            '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
            '/' => [0b001, 0b001, 0b010, 0b100, 0b100],
            _ => [0; 5],
        }
    };
    for (n, c) in text.chars().enumerate() {
        let g = glyph(c);
        for (row, bits) in g.iter().enumerate() {
            for col in 0..3 {
                if bits >> (2 - col) & 1 == 1 {
                    for dy in 0..s {
                        for dx in 0..s {
                            let (x, y) = (x0 + (n * 4 + col) * s + dx, y0 + row * s + dy);
                            if x < cv.w && y < cv.h {
                                cv.rgb[y * cv.w + x] = [0.35, 0.37, 0.42];
                            }
                        }
                    }
                }
            }
        }
    }
}
