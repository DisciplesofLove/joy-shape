//! Surfaces: built-in tiling patterns, the owner's own pictures, and how
//! they are laid on a part (texture coordinates).
//!
//! Patterns are drawn here, in code, so a shape file needs nothing else to
//! look like brick or wood. Pictures are read only from files the caller
//! hands over (the command-line program reads them next to the shape file);
//! the engine itself never opens a file or the network.

use crate::geom::V3;

/// The built-in patterns, for `material NAME pattern P`.
pub const PATTERNS: &[&str] = &["wood", "brick", "tiles", "marble", "fabric", "grass", "stone", "checker", "stripes", "planks"];

/// How big one repeat of a pattern is by default, in millimetres.
pub fn default_tile_mm(pattern: &str) -> f64 {
    match pattern {
        "brick" => 450.0,
        "tiles" => 300.0,
        "planks" => 800.0,
        "wood" => 300.0,
        "marble" => 600.0,
        "stone" => 500.0,
        "grass" => 400.0,
        "fabric" => 60.0,
        "checker" => 100.0,
        "stripes" => 100.0,
        _ => 300.0,
    }
}

/// A picture to lay on a surface: sRGB colours, rows from the top.
#[derive(Clone, Debug)]
pub struct Texture {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<[f32; 3]>,
}

impl Texture {
    /// The colour at (u, v), repeating, v up (glTF's v runs down; see [`Texture::png`]).
    pub fn at(&self, u: f64, v: f64) -> [f32; 3] {
        let x = ((u.rem_euclid(1.0)) * self.w as f64) as usize % self.w;
        let y = (((1.0 - v).rem_euclid(1.0)) * self.h as f64) as usize % self.h;
        self.rgb[y * self.w + x]
    }

    /// The picture as PNG bytes, for a .glb.
    pub fn png(&self) -> Vec<u8> {
        let mut out = vec![];
        {
            let mut enc = png::Encoder::new(&mut out, self.w as u32, self.h as u32);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            if let Ok(mut wr) = enc.write_header() {
                let data: Vec<u8> = self.rgb.iter().flat_map(|c| c.map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8)).collect();
                let _ = wr.write_image_data(&data);
            }
        }
        out
    }

    /// The average colour (what a flat preview of it would show).
    pub fn mean(&self) -> [f32; 3] {
        let n = self.rgb.len().max(1) as f32;
        let s = self.rgb.iter().fold([0.0f32; 3], |a, c| [a[0] + c[0], a[1] + c[1], a[2] + c[2]]);
        s.map(|x| x / n)
    }
}

/// Reads a PNG the owner gave (any bit depth, with or without alpha; alpha
/// is laid over white). JPEG pictures go into a .glb as they are but have
/// no preview here.
pub fn read_png(bytes: &[u8]) -> Option<Texture> {
    let mut dec = png::Decoder::new(bytes);
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    if w == 0 || h == 0 || w * h > 4096 * 4096 {
        return None;
    }
    let ch = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return None,
    };
    let rgb = buf[..w * h * ch]
        .chunks(ch)
        .map(|p| {
            let f = |i: usize| p[i] as f32 / 255.0;
            let (c, a) = match ch {
                1 => ([f(0); 3], 1.0),
                2 => ([f(0); 3], f(1)),
                3 => ([f(0), f(1), f(2)], 1.0),
                _ => ([f(0), f(1), f(2)], f(3)),
            };
            c.map(|x| x * a + (1.0 - a))
        })
        .collect();
    Some(Texture { w, h, rgb })
}

/// What kind of file a picture is, from its first bytes.
pub fn picture_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else {
        None
    }
}

// ── Patterns ──

const N: usize = 256;

fn hash(x: i64, y: i64, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6b343) ^ (y as u32).wrapping_mul(0xd8163841) ^ seed.wrapping_mul(0xcb1ab31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1e995);
    h ^= h >> 15;
    (h & 0xffffff) as f32 / 0xffffff as f32
}

/// Smooth noise that repeats every `px` cells across and `py` down, so a
/// pattern tiles. Call it with u*px and v*py.
fn noise(x: f32, y: f32, px: i64, py: i64, seed: u32) -> f32 {
    let (xi, yi) = (x.floor() as i64, y.floor() as i64);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let g = |a: i64, b: i64| hash(a.rem_euclid(px), b.rem_euclid(py), seed);
    let (a, b, c, d) = (g(xi, yi), g(xi + 1, yi), g(xi, yi + 1), g(xi + 1, yi + 1));
    let (u, v) = (s(fx), s(fy));
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}

/// A few octaves of [`noise`], 0..1, repeating over the whole picture.
fn fbm(u: f32, v: f32, base: i64, seed: u32) -> f32 {
    let (mut sum, mut amp, mut total, mut p) = (0.0, 0.5, 0.0, base);
    for o in 0..4 {
        sum += amp * noise(u * p as f32, v * p as f32, p, p, seed + o);
        total += amp;
        amp *= 0.5;
        p *= 2;
    }
    sum / total
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn shade(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|x| (x * k).clamp(0.0, 1.0))
}

/// A built-in pattern in the material's colour: 256 pixels square, and it
/// repeats without a seam.
pub fn pattern(name: &str, color: [f32; 3]) -> Option<Texture> {
    if !PATTERNS.contains(&name) {
        return None;
    }
    let mut rgb = Vec::with_capacity(N * N);
    for y in 0..N {
        for x in 0..N {
            rgb.push(texel(name, color, x as f32 / N as f32, y as f32 / N as f32));
        }
    }
    Some(Texture { w: N, h: N, rgb })
}

/// One point of a pattern; it repeats every 1 in u and in v.
fn texel(name: &str, color: [f32; 3], u: f32, v: f32) -> [f32; 3] {
    let mortar = [0.82f32, 0.8, 0.76];
    let n = fbm(u, v, 4, 7);
    match name {
                "wood" => {
                    // Rings across v, pulled about by noise; fine grain along u.
                    let ring = ((v * 6.0 + fbm(u, v, 2, 3) * 1.6) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                    let grain = noise(u * 64.0, v * 4.0, 64, 4, 11);
                    shade(color, 0.78 + 0.22 * ring.powf(3.0) + 0.1 * (grain - 0.5))
                }
                "planks" => {
                    // Four boards across v, each its own tone, ends staggered.
                    let row = (v * 4.0).floor().rem_euclid(4.0);
                    let off = hash(row as i64, 0, 5) * 0.8;
                    let along = (u + off).rem_euclid(1.0);
                    let edge = (v * 4.0).rem_euclid(1.0) < 0.03 || along < 0.006;
                    let tone = 0.82 + 0.3 * hash(row as i64, (u.rem_euclid(1.0) + off).floor() as i64, 9);
                    let grain = noise(along * 48.0, v * 32.0, 48, 32, 13);
                    if edge {
                        shade(color, 0.45)
                    } else {
                        shade(color, tone + 0.12 * (grain - 0.5))
                    }
                }
                "brick" => {
                    // Six courses of two bricks; every other course moved half a brick.
                    let row = (v * 6.0).floor().rem_euclid(6.0);
                    let bu = u.rem_euclid(1.0) * 2.0 + if row as i64 % 2 == 1 { 0.5 } else { 0.0 };
                    let (fu, fv) = (bu.rem_euclid(1.0), (v * 6.0).rem_euclid(1.0));
                    let joint = fu < 0.035 || fv < 0.09;
                    let tone = 0.85 + 0.25 * hash(row as i64, bu.floor() as i64 % 2, 17);
                    if joint {
                        shade(mortar, 0.9 + 0.1 * n)
                    } else {
                        shade(color, tone * (0.9 + 0.2 * n))
                    }
                }
                "tiles" => {
                    let (fu, fv) = ((u * 2.0).rem_euclid(1.0), (v * 2.0).rem_euclid(1.0));
                    if fu < 0.025 || fv < 0.025 {
                        shade(mortar, 0.85)
                    } else {
                        shade(color, 0.95 + 0.08 * n)
                    }
                }
                "marble" => {
                    // Thin dark veins where a wavy band crosses zero; soft clouding elsewhere.
                    let vein = ((u * 2.0 + v * 1.0 + fbm(u, v, 3, 21) * 2.5) * std::f32::consts::TAU).sin().abs();
                    let line = (1.0 - (vein / 0.06).min(1.0)).powf(1.5);
                    mix(shade(color, 0.93 + 0.07 * n), shade(color, 0.55), line * 0.8)
                }
                "fabric" => {
                    // A plain weave: threads over and under.
                    let (tu, tv) = ((u * 16.0).rem_euclid(1.0), (v * 16.0).rem_euclid(1.0));
                    let over = ((u * 16.0).floor() as i64 + (v * 16.0).floor() as i64).rem_euclid(2) == 0;
                    let k = if over { 0.8 + 0.2 * (tv * std::f32::consts::PI).sin() } else { 0.8 + 0.2 * (tu * std::f32::consts::PI).sin() };
                    shade(color, k + 0.06 * (n - 0.5))
                }
                "grass" => {
                    let blade = noise(u * 64.0, v * 8.0, 64, 8, 31);
                    shade(color, 0.7 + 0.45 * (0.6 * blade + 0.4 * n))
                }
                "stone" => {
                    // Rounded stones in mortar: the nearest of jittered points.
                    let cells = 4.0;
                    let (cu, cv) = (u * cells, v * cells);
                    let (mut d1, mut d2, mut id) = (9.0f32, 9.0f32, 0.0f32);
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let (gx, gy) = (cu.floor() as i64 + dx, cv.floor() as i64 + dy);
                            let (wx, wy) = (gx.rem_euclid(cells as i64), gy.rem_euclid(cells as i64));
                            let px = gx as f32 + 0.2 + 0.6 * hash(wx, wy, 41);
                            let py = gy as f32 + 0.2 + 0.6 * hash(wx, wy, 43);
                            let d = ((cu - px).powi(2) + (cv - py).powi(2)).sqrt();
                            if d < d1 {
                                d2 = d1;
                                d1 = d;
                                id = hash(wx, wy, 47);
                            } else if d < d2 {
                                d2 = d;
                            }
                        }
                    }
                    if d2 - d1 < 0.06 {
                        shade(mortar, 0.8)
                    } else {
                        shade(color, 0.75 + 0.35 * id + 0.1 * (n - 0.5))
                    }
                }
                "checker" => {
                    let on = ((u * 2.0).floor() as i64 + (v * 2.0).floor() as i64).rem_euclid(2) == 0;
                    if on { color } else { mix(color, [1.0; 3], 0.75) }
                }
                _ => {
                    // stripes
                    if (u * 2.0).rem_euclid(1.0) < 0.5 { color } else { mix(color, [1.0; 3], 0.75) }
                }
    }
}

// ── Laying a surface on a part ──

/// Texture coordinates for a point on a triangle facing `n`: the picture is
/// laid flat along the axis the face looks down most (a box projection),
/// one repeat every `tile` units. Up on walls is up in the picture.
pub fn box_uv(p: V3, n: V3, tile: f64) -> [f64; 2] {
    let (ax, ay, az) = (n[0].abs(), n[1].abs(), n[2].abs());
    let t = tile.max(1e-9);
    let (u, v) = if az >= ax && az >= ay {
        (p[0] * n[2].signum(), p[1])
    } else if ax >= ay {
        (p[1] * n[0].signum(), p[2])
    } else {
        (-p[0] * n[1].signum(), p[2])
    };
    [u / t, v / t]
}

/// Texture coordinates for every corner of every triangle of a part, or
/// None for a plain surface. A picture with `tile` 0 is stretched once over
/// each side (front/back, left/right, top/bottom) of the part.
pub fn corner_uvs(mesh: &crate::mesh::TriMesh, surface: &crate::Surface) -> Option<Vec<[[f64; 2]; 3]>> {
    use crate::geom::{cross, sub};
    let tile = match surface {
        crate::Surface::Plain => return None,
        crate::Surface::Pattern { tile, .. } | crate::Surface::Picture { tile, .. } => *tile,
    };
    let side = |n: V3| {
        let (ax, ay, az) = (n[0].abs(), n[1].abs(), n[2].abs());
        if az >= ax && az >= ay { 2 } else if ax >= ay { 0 } else { 1 }
    };
    let mut out: Vec<([[f64; 2]; 3], usize)> = mesh
        .tri
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| mesh.pos[i as usize]);
            let n = cross(sub(b, a), sub(c, a));
            ([a, b, c].map(|p| box_uv(p, n, if tile > 0.0 { tile } else { 1.0 })), side(n))
        })
        .collect();
    if tile <= 0.0 {
        for s in 0..3 {
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for (uv, _) in out.iter().filter(|o| o.1 == s) {
                for q in uv {
                    for k in 0..2 {
                        lo[k] = lo[k].min(q[k]);
                        hi[k] = hi[k].max(q[k]);
                    }
                }
            }
            for (uv, _) in out.iter_mut().filter(|o| o.1 == s) {
                for q in uv.iter_mut() {
                    for k in 0..2 {
                        // Just inside 0..1, so a repeating sampler never shows the next copy's edge.
                        q[k] = 0.001 + 0.998 * (q[k] - lo[k]) / (hi[k] - lo[k]).max(1e-12);
                    }
                }
            }
        }
    }
    Some(out.into_iter().map(|o| o.0).collect())
}

/// The picture laid on a material, ready to draw: a pattern is drawn here;
/// a picture comes from `pictures` (a PNG is read; a JPEG has no preview).
pub fn texture_of(m: &crate::Material, pictures: &crate::Pictures) -> Option<Texture> {
    match &m.surface {
        crate::Surface::Plain => None,
        crate::Surface::Pattern { name, .. } => pattern(name, m.color),
        crate::Surface::Picture { file, .. } => pictures.get(file).and_then(|b| read_png(b)),
    }
}

/// The bytes and kind of the picture a .glb carries for a material.
pub fn image_of(m: &crate::Material, pictures: &crate::Pictures) -> Option<(Vec<u8>, &'static str)> {
    match &m.surface {
        crate::Surface::Plain => None,
        crate::Surface::Pattern { name, .. } => pattern(name, m.color).map(|t| (t.png(), "image/png")),
        crate::Surface::Picture { file, .. } => pictures.get(file).and_then(|b| picture_kind(b).map(|k| (b.clone(), k))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_tiles_without_a_seam() {
        for p in PATTERNS {
            let t = pattern(p, [0.6, 0.4, 0.3]).unwrap();
            // One step past the edge is the same as the first pixel: it repeats.
            for k in 0..64 {
                let (u, v) = (k as f32 / 64.0, (k * 37 % 64) as f32 / 64.0);
                let a = texel(p, [0.6, 0.4, 0.3], u, v);
                for b in [texel(p, [0.6, 0.4, 0.3], u + 1.0, v), texel(p, [0.6, 0.4, 0.3], u, v + 1.0)] {
                    assert!((0..3).all(|i| (a[i] - b[i]).abs() < 0.02), "{p} at {u} {v}: {a:?} vs {b:?}");
                }
            }
            let png = t.png();
            let back = read_png(&png).unwrap();
            assert_eq!((back.w, back.h), (N, N));
        }
        assert!(pattern("velvet", [1.0; 3]).is_none());
    }

    #[test]
    fn walls_put_up_in_the_picture_up() {
        // On a wall facing -y (the front), going up in z goes up in v.
        let a = box_uv([0.0, -5.0, 0.0], [0.0, -1.0, 0.0], 10.0);
        let b = box_uv([0.0, -5.0, 10.0], [0.0, -1.0, 0.0], 10.0);
        assert!((b[1] - a[1] - 1.0).abs() < 1e-9 && (a[0] - b[0]).abs() < 1e-12);
        // Going right (+x) on the front goes right in u.
        let c = box_uv([10.0, -5.0, 0.0], [0.0, -1.0, 0.0], 10.0);
        assert!(c[0] > a[0]);
    }
}
