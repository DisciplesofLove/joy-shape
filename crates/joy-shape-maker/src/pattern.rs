//! Poses and patterns: lying a thing down, and spots, stripes or patches
//! across its main part. Spots are Worley-style cells (S. Worley, "A
//! Cellular Texture Basis Function", SIGGRAPH 1996); patches and stripes
//! are smoothed value noise.

use crate::words::look_of;

/// The thing lying down: a tall thing on its back, face up; a long one on
/// its side. Turned a quarter about the side-to-side axis (x).
pub fn lie_down(m: &joy_shape::Model) -> joy_shape::Model {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for v in m.parts.iter().flat_map(|p| p.mesh.pos.iter()) {
        for a in 0..3 {
            lo[a] = lo[a].min(v[a]);
            hi[a] = hi[a].max(v[a]);
        }
    }
    let tall = hi[2] - lo[2] >= (hi[0] - lo[0]).max(hi[1] - lo[1]);
    let mut out = m.clone();
    for p in &mut out.parts {
        for v in &mut p.mesh.pos {
            // Front is -y: on its back the front looks up (+z).
            *v = if tall { [v[0], v[2], -v[1]] } else { [v[0], -v[2], v[1]] };
        }
    }
    out
}

/// The colour a pattern is drawn in: the colour asked for, or a shade that
/// shows on the thing (dark marks on a light coat, light ones on a dark coat).
pub fn pattern_rgb(base: [f32; 3], word: &str) -> [f32; 3] {
    if let Some(l) = look_of(&word.to_lowercase()) {
        return l.rgb;
    }
    let lum = 0.3 * base[0] + 0.59 * base[1] + 0.11 * base[2];
    if lum > 0.45 { [base[0] * 0.28, base[1] * 0.24, base[2] * 0.22] } else { [base[0] + (0.96 - base[0]) * 0.8, base[1] + (0.93 - base[1]) * 0.8, base[2] + (0.86 - base[2]) * 0.8] }
}

fn hash3(c: [i64; 3], salt: u32) -> f64 {
    let mut h = (c[0] as u32).wrapping_mul(73_856_093) ^ (c[1] as u32).wrapping_mul(19_349_663) ^ (c[2] as u32).wrapping_mul(83_492_791) ^ salt.wrapping_mul(2_654_435_761);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xff_ffff) as f64 / 16_777_216.0
}

fn smooth(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Smooth noise from 0 to 1 (value noise, trilinear with eased weights).
fn noise3(p: [f64; 3]) -> f64 {
    let f = [p[0].floor(), p[1].floor(), p[2].floor()];
    let w: Vec<f64> = (0..3).map(|a| smooth(0.0, 1.0, p[a] - f[a])).collect();
    let mut sum = 0.0;
    for corner in 0..8 {
        let o = [corner & 1, (corner >> 1) & 1, (corner >> 2) & 1];
        let c = [f[0] as i64 + o[0] as i64, f[1] as i64 + o[1] as i64, f[2] as i64 + o[2] as i64];
        let k: f64 = (0..3).map(|a| if o[a] == 1 { w[a] } else { 1.0 - w[a] }).product();
        sum += k * hash3(c, 7);
    }
    sum
}

/// How much of the pattern's colour a point wears, 0 to 1. `p` is in the
/// thing's own size (its longest side is 1), so a giant teddy has the same
/// spots as a small one. Drawn from the point in space, not laid on like a
/// picture, so there are no seams: spots are cells with a round mark each
/// (Worley's cellular texture, 1996), patches and stripe wobble are value
/// noise (Perlin, 1985).
pub fn pattern_at(kind: &str, p: [f64; 3], long_axis: usize) -> f64 {
    match kind {
        "spots" => {
            let cell = 0.16;
            let c = [(p[0] / cell).floor() as i64, (p[1] / cell).floor() as i64, (p[2] / cell).floor() as i64];
            let mut best = f64::MAX;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let n = [c[0] + dx, c[1] + dy, c[2] + dz];
                        let at = [(n[0] as f64 + hash3(n, 1)) * cell, (n[1] as f64 + hash3(n, 2)) * cell, (n[2] as f64 + hash3(n, 3)) * cell];
                        let r = cell * (0.22 + 0.16 * hash3(n, 4));
                        let d = ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2) + (p[2] - at[2]).powi(2)).sqrt() - r;
                        best = best.min(d);
                    }
                }
            }
            1.0 - smooth(-0.012, 0.012, best)
        }
        "stripes" => {
            let (a, b, c) = (long_axis, (long_axis + 1) % 3, (long_axis + 2) % 3);
            let t = p[a] * 9.0 + 0.9 * (noise3([p[b] * 5.0, p[c] * 5.0, p[a] * 2.0]) - 0.5) * 2.0;
            let s = (t * std::f64::consts::PI).sin();
            smooth(0.25, 0.55, s)
        }
        "patches" => {
            let q = [p[0] * 4.5, p[1] * 4.5, p[2] * 4.5];
            let v = (noise3(q) + 0.5 * noise3([q[0] * 2.1 + 11.0, q[1] * 2.1, q[2] * 2.1])) / 1.5;
            smooth(0.54, 0.6, v)
        }
        _ => 0.0,
    }
}

/// Words that clearly ask to change the thing ("give it legs", "add a
/// handle", "make it look like a race car"); only these go to a model as a
/// change when the thing is pointed at.
