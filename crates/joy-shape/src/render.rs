//! A lit picture of a model, drawn on the CPU (no GPU): the model standing
//! on a ground plane under a sun and an open sky, with soft shadows, light
//! that reaches less into corners, smooth shading, shine on metal and
//! glossy parts, glass that lets light through, and the parts' surfaces
//! (patterns and pictures). It is for judging how a thing will look, and
//! for a picture to show; [`crate::preview`] is the quick one for shape.
//!
//! How it works, from public descriptions only:
//! - rays against triangles: T. Möller and B. Trumbore, "Fast, Minimum
//!   Storage Ray/Triangle Intersection", Journal of Graphics Tools, 1997;
//! - a bounding volume hierarchy to find the triangles a ray can hit;
//! - soft shadows by sending shadow rays across the sun's disc, and sky
//!   light with ambient occlusion by cosine-weighted rays over the
//!   hemisphere (as in M. Pharr, W. Jakob, G. Humphreys, "Physically
//!   Based Rendering", the book's description of these ideas);
//! - Blinn-Phong highlights (J. Blinn, "Models of Light Reflection for
//!   Computer Synthesized Pictures", SIGGRAPH 1977).
//!
//! The picture is the same for the same model and settings: the "random"
//! directions come from a fixed hash, not a random number generator.

use crate::geom::{add, cross, dot, len, mul, norm, sub, V3};
use crate::surface::Texture;
use crate::Model;

/// How to take the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// Width and height in pixels (64 to 1600).
    pub size: u32,
    /// Degrees around the model: 0 looks at its front, 90 at its right side.
    pub turn: f64,
    /// Degrees above the ground the camera looks down from (0 to 89).
    pub tilt: f64,
    /// Samples per pixel along each side (1 to 4): 2 gives smooth edges.
    pub smooth: u32,
    /// Shadow and sky rays per sample (1 to 32): more is softer and slower.
    pub rays: u32,
}

impl Default for Shot {
    fn default() -> Shot {
        Shot { size: 800, turn: 30.0, tilt: 22.0, smooth: 2, rays: 8 }
    }
}

impl Shot {
    /// The camera angle from words: "front", "right", "back", "left", "top",
    /// "corner" (the default), or "TURN,TILT" in degrees.
    pub fn angle(words: &str) -> Option<(f64, f64)> {
        let w = words.trim().to_lowercase();
        Some(match w.as_str() {
            "" | "corner" | "three-quarter" | "iso" => (30.0, 22.0),
            "front" => (0.0, 8.0),
            "right" | "side" => (90.0, 8.0),
            "back" => (180.0, 8.0),
            "left" => (270.0, 8.0),
            "top" => (0.0, 88.0),
            "low" => (30.0, 4.0),
            _ => {
                let (a, b) = w.split_once(',')?;
                (a.trim().parse().ok()?, b.trim().parse().ok()?)
            }
        })
    }
}

/// One triangle with what it needs for shading.
struct Tri {
    p: [V3; 3],
    n: [V3; 3],
    uv: Option<[[f64; 2]; 3]>,
    part: usize,
}

/// How a part looks, in linear light.
struct Look {
    color: [f64; 3],
    metal: f64,
    rough: f64,
    glow: f64,
    clear: f64,
    tex: Option<Texture>,
}

struct Node {
    lo: V3,
    hi: V3,
    /// Leaf: first triangle and how many; inner: the two children.
    first: usize,
    count: usize,
    left: usize,
    right: usize,
}

struct Scene {
    tris: Vec<Tri>,
    nodes: Vec<Node>,
    order: Vec<usize>,
    looks: Vec<Look>,
    floor: f64,
    centre: V3,
    radius: f64,
}

fn lin(c: f32) -> f64 {
    (c.clamp(0.0, 1.0) as f64).powf(2.2)
}

fn lo3(a: V3, b: V3) -> V3 {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])]
}

fn hi3(a: V3, b: V3) -> V3 {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])]
}

impl Scene {
    fn new(model: &Model, pictures: &crate::Pictures) -> Scene {
        let mm = model.unit.mm();
        let mut tris = vec![];
        let mut looks = vec![];
        for (k, p) in model.parts.iter().enumerate() {
            let corners = crate::mesh::corner_normals(&p.mesh, p.smooth, 60.0);
            let tex = crate::surface::texture_of(&p.material, pictures);
            let uvs = tex.as_ref().and_then(|_| crate::surface::corner_uvs(&p.mesh, &p.material.surface));
            for (ti, t) in p.mesh.tri.iter().enumerate() {
                let pts = t.map(|i| mul(p.mesh.pos[i as usize], mm));
                if len(cross(sub(pts[1], pts[0]), sub(pts[2], pts[0]))) < 1e-12 {
                    continue;
                }
                tris.push(Tri { p: pts, n: corners[ti], uv: uvs.as_ref().map(|u| u[ti]), part: k });
            }
            let m = &p.material;
            looks.push(Look { color: m.color.map(lin), metal: m.metal.clamp(0.0, 1.0) as f64, rough: m.rough.clamp(0.02, 1.0) as f64, glow: m.glow.max(0.0) as f64, clear: m.clear.clamp(0.0, 1.0) as f64, tex });
        }
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for t in &tris {
            for q in t.p {
                lo = lo3(lo, q);
                hi = hi3(hi, q);
            }
        }
        if tris.is_empty() {
            (lo, hi) = ([-50.0; 3], [50.0; 3]);
        }
        let centre = mul(add(lo, hi), 0.5);
        let radius = (len(sub(hi, lo)) / 2.0).max(1e-6);
        let mut s = Scene { order: (0..tris.len()).collect(), tris, nodes: vec![], looks, floor: lo[2], centre, radius };
        if !s.tris.is_empty() {
            s.build(0, s.tris.len());
        }
        s
    }

    /// Builds the hierarchy over `order[first..first + count]`; returns the node's index.
    fn build(&mut self, first: usize, count: usize) -> usize {
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        let (mut clo, mut chi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for &i in &self.order[first..first + count] {
            for q in self.tris[i].p {
                lo = lo3(lo, q);
                hi = hi3(hi, q);
            }
            let c = mul(add(add(self.tris[i].p[0], self.tris[i].p[1]), self.tris[i].p[2]), 1.0 / 3.0);
            clo = lo3(clo, c);
            chi = hi3(chi, c);
        }
        let at = self.nodes.len();
        self.nodes.push(Node { lo, hi, first, count, left: 0, right: 0 });
        if count <= 4 {
            return at;
        }
        // Split the triangles at the middle of their centres along the longest side.
        let ext = sub(chi, clo);
        let axis = if ext[0] >= ext[1] && ext[0] >= ext[2] { 0 } else if ext[1] >= ext[2] { 1 } else { 2 };
        if ext[axis] < 1e-12 {
            return at;
        }
        let tris = &self.tris;
        let centre = |i: usize| (tris[i].p[0][axis] + tris[i].p[1][axis] + tris[i].p[2][axis]) / 3.0;
        let slice = &mut self.order[first..first + count];
        slice.sort_by(|a, b| centre(*a).total_cmp(&centre(*b)));
        let half = count / 2;
        let left = self.build(first, half);
        let right = self.build(first + half, count - half);
        let n = &mut self.nodes[at];
        n.count = 0;
        n.left = left;
        n.right = right;
        at
    }

    /// The nearest hit along a ray, closer than `far`: (distance, triangle, barycentrics).
    fn hit(&self, o: V3, d: V3, far: f64) -> Option<(f64, usize, f64, f64)> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = d.map(|x| if x.abs() < 1e-300 { 1e300 } else { 1.0 / x });
        let mut best: Option<(f64, usize, f64, f64)> = None;
        let mut near = far;
        let mut stack = vec![0usize];
        while let Some(k) = stack.pop() {
            let n = &self.nodes[k];
            if !slab(n.lo, n.hi, o, inv, near) {
                continue;
            }
            if n.count > 0 {
                for &i in &self.order[n.first..n.first + n.count] {
                    if let Some((t, u, v)) = ray_tri(o, d, &self.tris[i].p) {
                        if t < near {
                            near = t;
                            best = Some((t, i, u, v));
                        }
                    }
                }
            } else {
                stack.push(n.left);
                stack.push(n.right);
            }
        }
        best
    }

    /// How much light gets from `o` along `d` within `far`: 1 open, 0 blocked; glass lets some through.
    fn through(&self, o: V3, d: V3, far: f64) -> f64 {
        let mut light = 1.0;
        let mut o = o;
        let mut far = far;
        for _ in 0..4 {
            match self.hit(o, d, far) {
                None => return light,
                Some((t, i, ..)) => {
                    let clear = self.looks[self.tris[i].part].clear;
                    if clear <= 0.0 {
                        return 0.0;
                    }
                    light *= clear * 0.9;
                    o = add(o, mul(d, t + self.radius * 1e-5));
                    far -= t;
                }
            }
        }
        light
    }
}

/// Whether a ray (origin, inverse direction) meets a box before `far`.
fn slab(lo: V3, hi: V3, o: V3, inv: V3, far: f64) -> bool {
    let (mut t0, mut t1) = (0.0f64, far);
    for a in 0..3 {
        let (mut ta, mut tb) = ((lo[a] - o[a]) * inv[a], (hi[a] - o[a]) * inv[a]);
        if ta > tb {
            std::mem::swap(&mut ta, &mut tb);
        }
        t0 = t0.max(ta);
        t1 = t1.min(tb);
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// Möller-Trumbore: (distance, u, v) where the ray meets the triangle.
fn ray_tri(o: V3, d: V3, p: &[V3; 3]) -> Option<(f64, f64, f64)> {
    let e1 = sub(p[1], p[0]);
    let e2 = sub(p[2], p[0]);
    let h = cross(d, e2);
    let a = dot(e1, h);
    if a.abs() < 1e-14 {
        return None;
    }
    let f = 1.0 / a;
    let s = sub(o, p[0]);
    let u = f * dot(s, h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = f * dot(d, q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * dot(e2, q);
    (t > 1e-9).then_some((t, u, v))
}

/// A fixed "random" number in 0..1 from a few integers.
fn hash(a: u32, b: u32, c: u32) -> f64 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B) ^ c.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x as f64 / u32::MAX as f64
}

/// Two directions at right angles to `n`.
fn frame(n: V3) -> (V3, V3) {
    let a = if n[0].abs() > 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let t = norm(cross(n, a));
    (t, cross(n, t))
}

/// The sky's colour looking along `d` (linear light): pale at the horizon, bluer up high.
fn sky(d: V3) -> [f64; 3] {
    let up = d[2].clamp(0.0, 1.0);
    let horizon = [0.86, 0.89, 0.93];
    let zenith = [0.42, 0.56, 0.80];
    [0, 1, 2].map(|k| horizon[k] + (zenith[k] - horizon[k]) * up.powf(0.6))
}

const SUN: [f64; 3] = [2.6, 2.45, 2.2];
const SKY: f64 = 0.55;
/// The sun's disc, in radians across: about four times the real sun's, for a soft shadow.
const SUN_SIZE: f64 = 0.04;

/// A lit PNG of the model: `shot` sets the size and camera.
pub fn png(model: &Model, shot: &Shot) -> Vec<u8> {
    png_with(model, shot, &crate::Pictures::new())
}

/// [`png`] with the owner's pictures the shape names, so picture surfaces show.
pub fn png_with(model: &Model, shot: &Shot, pictures: &crate::Pictures) -> Vec<u8> {
    let (w, rgb) = pixels(model, shot, pictures);
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, w as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        if let Ok(mut wr) = enc.write_header() {
            let _ = wr.write_image_data(&rgb);
        }
    }
    out
}

/// The picture as rows of RGB bytes, and its size.
pub fn pixels(model: &Model, shot: &Shot, pictures: &crate::Pictures) -> (usize, Vec<u8>) {
    let size = shot.size.clamp(64, 1600) as usize;
    let ss = shot.smooth.clamp(1, 4) as usize;
    let rays = shot.rays.clamp(1, 32);
    let scene = Scene::new(model, pictures);
    // The camera: around the model, looking at its middle, far enough that it fills most of the picture.
    let (turn, tilt) = (shot.turn.to_radians(), shot.tilt.clamp(0.0, 89.0).to_radians());
    // Front is -y: turn 0 looks along +y from in front.
    let back = [turn.sin() * tilt.cos(), -turn.cos() * tilt.cos(), tilt.sin()];
    let fov = 30f64.to_radians();
    let dist = scene.radius * 1.12 / (fov / 2.0).sin();
    let target = scene.centre;
    let eye = add(target, mul(back, dist));
    let fwd = norm(sub(target, eye));
    let right = norm(cross(fwd, [0.0, 0.0, 1.0]));
    let right = if len(right) < 0.5 || right.iter().any(|v| v.is_nan()) { [1.0, 0.0, 0.0] } else { right };
    let up = cross(right, fwd);
    let half = (fov / 2.0).tan();
    // The sun: high, from the front left of the camera, so shadows fall back and to the right.
    let sun = norm(add(add(mul(right, -0.55), mul(back, 0.45)), [0.0, 0.0, 1.1]));
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 16);
    let mut img = vec![0u8; size * size * 3];
    let rows_each = size.div_ceil(threads);
    std::thread::scope(|s| {
        for (chunk_i, chunk) in img.chunks_mut(rows_each * size * 3).enumerate() {
            let scene = &scene;
            s.spawn(move || {
                for (r, row) in chunk.chunks_mut(size * 3).enumerate() {
                    let y = chunk_i * rows_each + r;
                    for x in 0..size {
                        let mut c = [0.0f64; 3];
                        for sy in 0..ss {
                            for sx in 0..ss {
                                let px = (x as f64 + (sx as f64 + 0.5) / ss as f64) / size as f64 * 2.0 - 1.0;
                                let py = 1.0 - (y as f64 + (sy as f64 + 0.5) / ss as f64) / size as f64 * 2.0;
                                let d = norm(add(fwd, add(mul(right, px * half), mul(up, py * half))));
                                let seed = (y * size + x) as u32 * 16 + (sy * ss + sx) as u32;
                                let got = shade(scene, eye, d, sun, rays, seed, 0);
                                for k in 0..3 {
                                    c[k] += got[k];
                                }
                            }
                        }
                        for k in 0..3 {
                            // Exposure, a soft roll-off for bright light, then back to sRGB.
                            let v = c[k] / (ss * ss) as f64 * 0.9;
                            let v = v / (1.0 + v * 0.35);
                            row[x * 3 + k] = (v.max(0.0).powf(1.0 / 2.2) * 255.0).round().clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            });
        }
    });
    (size, img)
}

/// The light coming back along a ray from `o` in direction `d`.
fn shade(s: &Scene, o: V3, d: V3, sun: V3, rays: u32, seed: u32, depth: u32) -> [f64; 3] {
    let far = s.radius * 400.0;
    let hit = s.hit(o, d, far);
    // The ground: under the model, catching its shadow, fading into the backdrop far off.
    let ground_t = if d[2] < -1e-9 { (s.floor - o[2]) / d[2] } else { f64::INFINITY };
    if hit.as_ref().map_or(true, |h| h.0 > ground_t) && ground_t.is_finite() {
        let p = add(o, mul(d, ground_t));
        let lift = [p[0], p[1], s.floor + s.radius * 1e-4];
        let n = [0.0, 0.0, 1.0];
        let (sun_seen, sky_seen) = light_at(s, lift, n, sun, rays, seed);
        let base = [0.80, 0.80, 0.79];
        let lit = [0, 1, 2].map(|k| base[k] * (SUN[k] * sun_seen * sun[2].max(0.0) + SKY * sky_seen * 1.6));
        // Away from the model the floor melts into the backdrop.
        let r = len(sub([p[0], p[1], 0.0], [s.centre[0], s.centre[1], 0.0])) / s.radius;
        let fade = ((r - 1.6) / 2.4).clamp(0.0, 1.0);
        let back = backdrop(d);
        return [0, 1, 2].map(|k| lit[k] * (1.0 - fade) + back[k] * fade);
    }
    let Some((t, i, u, v)) = hit else { return backdrop(d) };
    let tri = &s.tris[i];
    let look = &s.looks[tri.part];
    let w = 1.0 - u - v;
    let p = add(o, mul(d, t));
    let mut n = norm(add(add(mul(tri.n[0], w), mul(tri.n[1], u)), mul(tri.n[2], v)));
    let face = norm(cross(sub(tri.p[1], tri.p[0]), sub(tri.p[2], tri.p[0])));
    // Seen from inside (a thin or open part): shade the side we see.
    if dot(face, d) > 0.0 {
        n = mul(n, -1.0);
    }
    let face = if dot(face, d) > 0.0 { mul(face, -1.0) } else { face };
    if dot(n, face) < 0.0 {
        n = face;
    }
    let mut albedo = look.color;
    if let (Some(tex), Some(uv)) = (&look.tex, tri.uv) {
        let tu = w * uv[0][0] + u * uv[1][0] + v * uv[2][0];
        let tv = w * uv[0][1] + u * uv[1][1] + v * uv[2][1];
        albedo = tex.at(tu, tv).map(lin);
    }
    let lift = add(p, mul(face, s.radius * 1e-4));
    let (sun_seen, sky_seen) = light_at(s, lift, n, sun, rays, seed);
    let ndl = dot(n, sun).max(0.0);
    let diffuse_share = 1.0 - look.metal * 0.85;
    let mut c = [0, 1, 2].map(|k| albedo[k] * diffuse_share * (SUN[k] * sun_seen * ndl + SKY * sky_seen * sky(n)[k] * 1.7));
    // Shine: a highlight from the sun, tinted by the colour on metal.
    let h = norm(sub(sun, d));
    let power = 2.0 / (look.rough * look.rough).max(1e-3);
    let spec = dot(n, h).max(0.0).powf(power.min(4000.0)) * (power + 8.0) / 25.0 * sun_seen * ndl.signum();
    let tint = [0, 1, 2].map(|k| 0.04 + (albedo[k] - 0.04) * look.metal);
    for k in 0..3 {
        c[k] += SUN[k] * spec * tint[k] * (1.0 - look.rough * 0.7);
    }
    // Polished things and metal mirror the sky and the floor a little.
    if depth == 0 && (look.metal > 0.3 || look.rough < 0.3) {
        let r = sub(d, mul(n, 2.0 * dot(d, n)));
        let fres = 0.04 + 0.96 * (1.0 - dot(n, mul(d, -1.0)).max(0.0)).powi(5);
        let amount = (look.metal.max(fres) * (1.0 - look.rough)).clamp(0.0, 1.0);
        if amount > 0.02 {
            let seen = shade(s, lift, r, sun, rays.min(2), seed ^ 0x5bd1, depth + 1);
            for k in 0..3 {
                c[k] = c[k] * (1.0 - amount * 0.5) + seen[k] * amount * tint[k].max(0.3);
            }
        }
    }
    // Glow adds its own light.
    for k in 0..3 {
        c[k] += albedo[k] * look.glow * 2.0;
    }
    // Glass: some of what is behind shows through, tinted.
    if look.clear > 0.0 && depth < 3 {
        let behind = shade(s, add(p, mul(d, s.radius * 1e-4)), d, sun, rays.min(4), seed ^ 0x2f6b, depth + 1);
        let a = 1.0 - look.clear * 0.85;
        for k in 0..3 {
            c[k] = c[k] * a + behind[k] * (1.0 - a) * (0.6 + 0.4 * albedo[k]);
        }
    }
    c
}

/// How much sun (0..1, soft at the edges of shadows) and how much sky (0..1,
/// less in corners and under things) a point sees.
fn light_at(s: &Scene, p: V3, n: V3, sun: V3, rays: u32, seed: u32) -> (f64, f64) {
    let (st, sb) = frame(sun);
    let mut sun_seen = 0.0;
    if dot(n, sun) > 0.0 {
        for r in 0..rays {
            // Spread over the sun's disc, a stratified ring pattern.
            let a = (r as f64 + hash(seed, r, 1)) / rays as f64 * std::f64::consts::TAU;
            let rad = hash(seed, r, 2).sqrt() * SUN_SIZE;
            let dir = norm(add(sun, add(mul(st, a.cos() * rad), mul(sb, a.sin() * rad))));
            sun_seen += s.through(p, dir, s.radius * 50.0);
        }
        sun_seen /= rays as f64;
    }
    let (t, b) = frame(n);
    let reach = s.radius * 0.9;
    let mut open = 0.0;
    for r in 0..rays {
        // Cosine-weighted over the hemisphere: more rays straight out.
        let u1 = (r as f64 + hash(seed, r, 3)) / rays as f64;
        let u2 = hash(seed, r, 4);
        let (rad, a) = (u1.sqrt(), u2 * std::f64::consts::TAU);
        let dir = norm(add(add(mul(t, rad * a.cos()), mul(b, rad * a.sin())), mul(n, (1.0 - u1).max(0.0).sqrt())));
        // The ground hides the sky below the horizon.
        if dir[2] < 0.0 && p[2] + dir[2] * reach < s.floor {
            continue;
        }
        open += s.through(p, dir, reach);
    }
    (sun_seen, open / rays as f64)
}

/// Behind everything: a soft studio backdrop, lighter at the top.
fn backdrop(d: V3) -> [f64; 3] {
    let up = (d[2] * 0.5 + 0.5).clamp(0.0, 1.0);
    let low = [0.70, 0.71, 0.72];
    let high = [0.90, 0.91, 0.93];
    [0, 1, 2].map(|k| low[k] + (high[k] - low[k]) * up)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lum(px: &[u8], size: usize, x: usize, y: usize) -> f64 {
        let i = (y * size + x) * 3;
        (px[i] as f64 * 0.3 + px[i + 1] as f64 * 0.59 + px[i + 2] as f64 * 0.11) / 255.0
    }

    #[test]
    fn a_lit_block_casts_a_shadow_and_is_the_same_each_time() {
        let m = crate::make("units mm\nmaterial red color #c83c32 rough 0.5\npart box in red\n  block 100 100 100 move 0 0 50\n", true).unwrap();
        let shot = Shot { size: 160, rays: 6, ..Default::default() };
        let (n, a) = pixels(&m, &shot, &crate::Pictures::new());
        let (_, b) = pixels(&m, &shot, &crate::Pictures::new());
        assert_eq!(n, 160);
        assert_eq!(a, b, "the same picture each time");
        // The middle of the picture is the red block.
        let i = (80 * n + 80) * 3;
        assert!(a[i] as i32 > a[i + 1] as i32 + 40, "{:?}", &a[i..i + 3]);
        // Somewhere on the floor is in shadow: darker than the brightest floor.
        let floor: Vec<f64> = (0..n).map(|x| lum(&a, n, x, n - 30)).collect();
        let (dark, light) = (floor.iter().cloned().fold(1.0, f64::min), floor.iter().cloned().fold(0.0, f64::max));
        assert!(light - dark > 0.15, "floor from {dark} to {light}");
        let png = png(&m, &shot);
        assert!(png.starts_with(b"\x89PNG"));
    }

    #[test]
    fn angles_from_words() {
        assert_eq!(Shot::angle("front"), Some((0.0, 8.0)));
        assert_eq!(Shot::angle("45, 30"), Some((45.0, 30.0)));
        assert_eq!(Shot::angle(""), Some((30.0, 22.0)));
        assert!(Shot::angle("sideways").is_none());
    }

    #[test]
    fn a_shiny_metal_ball_and_glass_draw() {
        let m = crate::make("units mm\nmaterial chrome color #d0d4da metal 1 rough 0.08\nmaterial glass color #e0f0ff rough 0.05 clear 0.8\npart ball in chrome\n  sphere radius 40 move 0 0 40\npart pane in glass\n  block 120 4 80 move 0 -70 40\n", true).unwrap();
        let (n, px) = pixels(&m, &Shot { size: 96, rays: 2, smooth: 1, ..Default::default() }, &crate::Pictures::new());
        assert_eq!(px.len(), n * n * 3);
        assert!(px.iter().any(|v| *v > 200) && px.iter().any(|v| *v < 120));
    }
}
