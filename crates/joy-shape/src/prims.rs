//! The starting solids. Each is centred on the origin (a revolve keeps its
//! profile's heights) and made of convex planar polygons facing out.

use crate::csg::{self, Poly};
use crate::geom::{Xf, V3};
use std::f64::consts::TAU;

fn outward(mut polys: Vec<Poly>) -> Vec<Poly> {
    if csg::volume(&polys) < 0.0 {
        for p in &mut polys {
            p.flip();
        }
    }
    polys
}

fn push(out: &mut Vec<Poly>, v: Vec<V3>) {
    if let Some(p) = Poly::new(v) {
        out.push(p);
    }
}

pub fn block(s: V3) -> Vec<Poly> {
    let [x, y, z] = [s[0] / 2.0, s[1] / 2.0, s[2] / 2.0];
    let c = |i: usize| -> V3 { [if i & 1 == 0 { -x } else { x }, if i & 2 == 0 { -y } else { y }, if i & 4 == 0 { -z } else { z }] };
    let faces: [[usize; 4]; 6] = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
    let mut out = vec![];
    for f in faces {
        push(&mut out, f.iter().map(|&i| c(i)).collect());
    }
    outward(out)
}

/// A cylinder (`top` = `bottom`), a frustum, or a cone (`top` = 0).
pub fn cylinder(bottom: f64, top: f64, h: f64, sides: usize) -> Vec<Poly> {
    let n = sides.max(3);
    let ring = |r: f64, z: f64| -> Vec<V3> { (0..n).map(|i| (i as f64 / n as f64) * TAU).map(|a| [r * a.cos(), r * a.sin(), z]).collect() };
    let (lo, hi) = (ring(bottom, -h / 2.0), ring(top, h / 2.0));
    let mut out = vec![];
    if bottom > 0.0 {
        push(&mut out, lo.iter().rev().cloned().collect());
    }
    if top > 0.0 {
        push(&mut out, hi.clone());
    }
    for i in 0..n {
        let j = (i + 1) % n;
        if top > 0.0 && bottom > 0.0 {
            push(&mut out, vec![lo[i], lo[j], hi[j], hi[i]]);
        } else if top > 0.0 {
            push(&mut out, vec![[0.0, 0.0, -h / 2.0], hi[j], hi[i]]);
        } else {
            push(&mut out, vec![lo[i], lo[j], [0.0, 0.0, h / 2.0]]);
        }
    }
    outward(out)
}

pub fn sphere(r: f64, detail: usize) -> Vec<Poly> {
    let slices = detail.max(8);
    let stacks = (slices / 2).max(4);
    let at = |i: usize, j: usize| -> V3 {
        let t = (j as f64 / stacks as f64) * std::f64::consts::PI;
        let a = (i % slices) as f64 / slices as f64 * TAU;
        [r * t.sin() * a.cos(), r * t.sin() * a.sin(), -r * t.cos()]
    };
    let mut out = vec![];
    for j in 0..stacks {
        for i in 0..slices {
            let mut v = vec![at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            if j == 0 {
                v.remove(0);
            } else if j == stacks - 1 {
                v.remove(2);
            }
            push(&mut out, v);
        }
    }
    outward(out)
}

pub fn torus(big: f64, tube: f64, sides: usize, tube_sides: usize) -> Vec<Poly> {
    let (n, m) = (sides.max(8), tube_sides.max(6));
    let at = |i: usize, j: usize| -> V3 {
        let a = (i % n) as f64 / n as f64 * TAU;
        let b = (j % m) as f64 / m as f64 * TAU;
        let rr = big + tube * b.cos();
        [rr * a.cos(), rr * a.sin(), tube * b.sin()]
    };
    let mut out = vec![];
    for i in 0..n {
        for j in 0..m {
            // Torus quads bend, so each is two flat triangles.
            push(&mut out, vec![at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            push(&mut out, vec![at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    outward(out)
}

/// Signed area of a 2D outline (positive when counter-clockwise).
pub fn area2(p: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

fn inside_tri(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let s = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    s(a, b, p) >= 0.0 && s(b, c, p) >= 0.0 && s(c, a, p) >= 0.0
}

/// Ear clipping for a simple counter-clockwise outline.
pub fn ear_clip(p: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let mut idx: Vec<usize> = (0..p.len()).collect();
    let mut tris = vec![];
    let mut guard = 0;
    while idx.len() > 3 && guard < 10 * p.len() * p.len() + 10 {
        guard += 1;
        let n = idx.len();
        let mut cut = None;
        for k in 0..n {
            let (i, j, l) = (idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]);
            let (a, b, c) = (p[i], p[j], p[l]);
            let convex = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 1e-12;
            if !convex {
                continue;
            }
            let blocked = idx.iter().any(|&q| q != i && q != j && q != l && inside_tri(p[q], a, b, c));
            if !blocked {
                cut = Some(k);
                tris.push([i, j, l]);
                break;
            }
        }
        match cut {
            Some(k) => {
                idx.remove(k);
            }
            None => break,
        }
    }
    if idx.len() == 3 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    tris
}

/// An outline in the xy plane pushed up `h`, centred on z.
pub fn prism(outline: &[[f64; 2]], h: f64) -> Vec<Poly> {
    let mut pts: Vec<[f64; 2]> = outline.to_vec();
    pts.dedup();
    if pts.len() > 1 && pts.first() == pts.last() {
        pts.pop();
    }
    if area2(&pts) < 0.0 {
        pts.reverse();
    }
    let (z0, z1) = (-h / 2.0, h / 2.0);
    let mut out = vec![];
    for t in ear_clip(&pts) {
        let [a, b, c] = t.map(|i| pts[i]);
        push(&mut out, vec![[a[0], a[1], z1], [b[0], b[1], z1], [c[0], c[1], z1]]);
        push(&mut out, vec![[c[0], c[1], z0], [b[0], b[1], z0], [a[0], a[1], z0]]);
    }
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        push(&mut out, vec![[a[0], a[1], z0], [b[0], b[1], z0], [b[0], b[1], z1], [a[0], a[1], z1]]);
    }
    outward(out)
}

/// A profile of (radius, height) points spun around the z axis.
pub fn revolve(profile: &[[f64; 2]], sides: usize) -> Vec<Poly> {
    let n = sides.max(3);
    let mut pts: Vec<[f64; 2]> = profile.iter().map(|p| [p[0].max(0.0), p[1]]).collect();
    pts.dedup();
    if pts.len() > 1 && pts.first() == pts.last() {
        pts.pop();
    }
    let at = |p: [f64; 2], i: usize| -> V3 {
        let a = (i % n) as f64 / n as f64 * TAU;
        [p[0] * a.cos(), p[0] * a.sin(), p[1]]
    };
    let mut out = vec![];
    for k in 0..pts.len() {
        let (p, q) = (pts[k], pts[(k + 1) % pts.len()]);
        if p[0] == 0.0 && q[0] == 0.0 {
            continue;
        }
        for i in 0..n {
            let mut v = vec![at(p, i), at(p, i + 1), at(q, i + 1), at(q, i)];
            if q[0] == 0.0 {
                v.remove(2);
            } else if p[0] == 0.0 {
                v.remove(0);
            }
            push(&mut out, v);
        }
    }
    outward(out)
}

/// A rectangle's outline with its corners cut (`chamfer`) or rounded.
pub fn rect_outline(w: f64, d: f64, chamfer: f64, round: f64, arc_sides: usize) -> Vec<[f64; 2]> {
    let (x, y) = (w / 2.0, d / 2.0);
    if round > 0.0 {
        let r = round.min(x).min(y);
        let corners = [([x - r, y - r], 0.0), ([-x + r, y - r], 90.0), ([-x + r, -y + r], 180.0), ([x - r, -y + r], 270.0)];
        let mut out = vec![];
        for (c, start) in corners {
            for s in 0..=arc_sides {
                let a = (start + 90.0 * s as f64 / arc_sides as f64).to_radians();
                out.push([c[0] + r * a.cos(), c[1] + r * a.sin()]);
            }
        }
        out.dedup();
        return out;
    }
    if chamfer > 0.0 {
        let c = chamfer.min(x).min(y);
        return vec![[x, -y + c], [x, y - c], [x - c, y], [-x + c, y], [-x, y - c], [-x, -y + c], [-x + c, -y], [x - c, -y]];
    }
    vec![[x, -y], [x, y], [-x, y], [-x, -y]]
}

/// A block with every edge cut at 45°: three cut prisms, one per axis, intersected.
pub fn chamfered_block(s: V3, c: f64, eps: f64) -> Vec<Poly> {
    let z = prism(&rect_outline(s[0], s[1], c, 0.0, 0), s[2]);
    let swap_yz = Xf([[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 1.0, 0.0, 0.0]]);
    let swap_xz = Xf([[0.0, 0.0, 1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]]);
    let y: Vec<Poly> = prism(&rect_outline(s[0], s[2], c, 0.0, 0), s[1]).iter().filter_map(|p| p.transformed(&swap_yz)).collect();
    let x: Vec<Poly> = prism(&rect_outline(s[2], s[1], c, 0.0, 0), s[0]).iter().filter_map(|p| p.transformed(&swap_xz)).collect();
    csg::intersect(csg::intersect(z, y, eps), x, eps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(1e-9)
    }

    #[test]
    fn volumes_are_right() {
        assert!(close(csg::volume(&cylinder(1.0, 1.0, 2.0, 256)), TAU, 1e-3));
        assert!(close(csg::volume(&cylinder(1.0, 0.0, 3.0, 256)), std::f64::consts::PI, 1e-3));
        assert!(close(csg::volume(&sphere(1.0, 128)), 4.0 / 3.0 * std::f64::consts::PI, 3e-3));
        let ring = torus(3.0, 1.0, 96, 48);
        assert!(close(csg::volume(&ring), 2.0 * std::f64::consts::PI.powi(2) * 3.0, 5e-3));
        assert!(close(csg::volume(&prism(&[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]], 1.0)), 3.0, 1e-9));
        let disc = revolve(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], 256);
        assert!(close(csg::volume(&disc), std::f64::consts::PI, 1e-3));
    }

    #[test]
    fn chamfer_takes_the_edges() {
        let v = csg::volume(&chamfered_block([10.0, 10.0, 10.0], 1.0, 1e-9));
        // 12 edges each lose a triangular prism (0.5 x 1 x 1 x 8), corners lose a little more.
        assert!(v < 1000.0 - 12.0 * 0.5 * 8.0 + 1e-6 && v > 1000.0 - 12.0 * 0.5 * 10.0, "{v}");
    }
}
