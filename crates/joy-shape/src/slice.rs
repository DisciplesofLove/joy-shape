//! Cutting a closed triangle mesh by a flat plane, keeping one side and
//! closing the cut with a flat cap.
//!
//! Unlike a solid boolean against a block, every triangle is clipped on its
//! own and a point where the plane crosses an edge is made once for both
//! triangles that share that edge. So the kept side has no hairline cracks,
//! however dense and curved the surface is. The cap is the plane's
//! cross-section: its outlines are found from the cut edges, holes are joined
//! to the outline around them, and the result is filled by ear clipping
//! (D. Eberly, "Triangulation by Ear Clipping", Geometric Tools, 2002).

use crate::geom::V3;
use crate::mesh::TriMesh;
use std::collections::HashMap;

/// `m` cut by the plane `axis = at`, keeping the side below (`below`) or above.
/// The plane is moved a hair when it would pass through a corner of the
/// mesh, so every crossing is clean; the same `at` always gives the same
/// plane, so two neighbouring pieces meet exactly.
pub fn cut(m: &TriMesh, axis: usize, at: f64, below: bool) -> TriMesh {
    cut_with(m, axis, at, below, &[])
}

/// A round peg or hole on a cut face: a tube from the plane towards +axis.
/// On the side kept below the plane it is a peg standing out of the cap; on
/// the side kept above it is a hole going into the solid. Its circle must
/// lie inside the cap with solid all round it, and the tube must not meet
/// the rest of the surface (`split` checks this before it asks).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tube {
    /// The middle of its circle (the coordinate along the axis is ignored).
    pub mid: V3,
    pub r: f64,
    pub len: f64,
}

/// [`cut`] with pegs or holes in the cap.
pub fn cut_with(m: &TriMesh, axis: usize, at: f64, below: bool, tubes: &[Tube]) -> TriMesh {
    if m.tri.is_empty() {
        return TriMesh { pos: vec![], tri: vec![] };
    }
    let at = clear_plane(m, axis, at);
    let side = if below { -1.0 } else { 1.0 };
    let d: Vec<f64> = m.pos.iter().map(|p| p[axis] - at).collect();
    let mut pos: Vec<V3> = vec![];
    let mut kept: HashMap<u32, u32> = HashMap::new();
    let mut crossed: HashMap<(u32, u32), u32> = HashMap::new();
    let mut tri: Vec<[u32; 3]> = vec![];
    for t in &m.tri {
        let inside = t.map(|i| d[i as usize] * side > 0.0);
        if inside.iter().all(|x| !x) {
            continue;
        }
        let mut poly: Vec<u32> = Vec::with_capacity(4);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (ia, ib) = (inside[k], inside[(k + 1) % 3]);
            if ia {
                let n = *kept.entry(a).or_insert_with(|| {
                    pos.push(m.pos[a as usize]);
                    pos.len() as u32 - 1
                });
                poly.push(n);
            }
            if ia != ib {
                // The crossing, worked out the same way from whichever triangle asks.
                let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                let n = *crossed.entry((lo, hi)).or_insert_with(|| {
                    let (p, q) = (m.pos[lo as usize], m.pos[hi as usize]);
                    let (dp, dq) = (d[lo as usize], d[hi as usize]);
                    let s = dp / (dp - dq);
                    let mut x: V3 = std::array::from_fn(|i| p[i] + (q[i] - p[i]) * s);
                    x[axis] = at;
                    pos.push(x);
                    pos.len() as u32 - 1
                });
                poly.push(n);
            }
        }
        for k in 1..poly.len().saturating_sub(1) {
            tri.push([poly[0], poly[k], poly[k + 1]]);
        }
    }
    let caps = cap(&mut pos, &tri, axis, below, at, tubes);
    tri.extend(caps);
    TriMesh { pos, tri }
}

/// `at`, or a value a hair from it that no corner of the mesh lies on.
fn clear_plane(m: &TriMesh, axis: usize, at: f64) -> f64 {
    let (lo, hi) = m.pos.iter().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p[axis]), h.max(p[axis])));
    let tol = ((hi - lo).abs().max(at.abs()).max(1.0)) * 1e-9;
    let mut at = at;
    for step in 0..64 {
        if !m.pos.iter().any(|p| (p[axis] - at).abs() <= tol) {
            break;
        }
        // Small and uneven steps, so a grid of corners can't keep matching.
        at += tol * (3.7 + step as f64 * 1.3);
    }
    at
}

/// The triangles that close the cut: the open edges of `tri` (all on the
/// plane) joined into outlines and filled.
fn cap(pos: &mut Vec<V3>, tri: &[[u32; 3]], axis: usize, below: bool, at: f64, tubes: &[Tube]) -> Vec<[u32; 3]> {
    let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
    for t in tri {
        for k in 0..3 {
            *edges.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
        }
    }
    // Each open edge a→b needs a cap edge b→a: the cap's outlines run b→a.
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    for (&(a, b), _) in edges.iter().filter(|(&(a, b), _)| !edges.contains_key(&(b, a))) {
        next.entry(b).or_default().push(a);
    }
    for v in next.values_mut() {
        v.sort_unstable();
    }
    let mut starts: Vec<u32> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut loops: Vec<Vec<u32>> = vec![];
    for s in starts {
        while next.get(&s).is_some_and(|v| !v.is_empty()) {
            let mut l = vec![s];
            let mut at = s;
            loop {
                let Some(n) = next.get_mut(&at).and_then(|v| v.pop()) else { break };
                if n == s {
                    break;
                }
                l.push(n);
                at = n;
                if l.len() > pos.len() + 1 {
                    break;
                }
            }
            if l.len() >= 3 {
                loops.push(l);
            }
        }
    }
    // Pegs and holes: each circle is one more hole in the cap, and its tube is added on.
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut out = vec![];
    for t in tubes {
        const SIDES: usize = 24;
        let ring = |pos: &mut Vec<V3>, r: f64, along: f64| -> Vec<u32> {
            (0..SIDES)
                .map(|k| {
                    let a = std::f64::consts::TAU * k as f64 / SIDES as f64;
                    let mut p = t.mid;
                    p[axis] = at + along;
                    p[u] += r * a.cos();
                    p[v] += r * a.sin();
                    pos.push(p);
                    pos.len() as u32 - 1
                })
                .collect()
        };
        let near = ring(pos, t.r, 0.0);
        let far = ring(pos, t.r, t.len);
        let mut end = t.mid;
        end[axis] = at + t.len;
        pos.push(end);
        let e = pos.len() as u32 - 1;
        // Facing out of the solid: a peg's side faces away from its middle, a hole's towards it.
        let facing = |pos: &Vec<V3>, t3: [u32; 3], want: V3| -> [u32; 3] {
            let (a, b, c) = (pos[t3[0] as usize], pos[t3[1] as usize], pos[t3[2] as usize]);
            let n = crate::geom::cross(crate::geom::sub(b, a), crate::geom::sub(c, a));
            if crate::geom::dot(n, want) < 0.0 { [t3[0], t3[2], t3[1]] } else { t3 }
        };
        let out_way = if below { 1.0 } else { -1.0 };
        for k in 0..SIDES {
            let k2 = (k + 1) % SIDES;
            let a = std::f64::consts::TAU * (k as f64 + 0.5) / SIDES as f64;
            let mut radial = [0.0; 3];
            radial[u] = a.cos() * out_way;
            radial[v] = a.sin() * out_way;
            out.push(facing(pos, [near[k], near[k2], far[k2]], radial));
            out.push(facing(pos, [near[k], far[k2], far[k]], radial));
            let mut up = [0.0; 3];
            up[axis] = out_way;
            out.push(facing(pos, [e, far[k], far[k2]], up));
        }
        loops.push(near);
    }
    let pos: &Vec<V3> = pos;
    // Flat on the plane: the other two axes, turned so outlines go anticlockwise.
    let flip = if below { 1.0 } else { -1.0 };
    let xy = |i: u32| -> [f64; 2] { [pos[i as usize][u], pos[i as usize][v] * flip] };
    let area = |l: &[u32]| -> f64 {
        let mut a = 0.0;
        for k in 0..l.len() {
            let (p, q) = (xy(l[k]), xy(l[(k + 1) % l.len()]));
            a += p[0] * q[1] - q[0] * p[1];
        }
        a / 2.0
    };
    let mut outers: Vec<(Vec<u32>, f64, Vec<Vec<u32>>)> = vec![];
    let mut holes: Vec<Vec<u32>> = vec![];
    let rings = tubes.len();
    let first_ring = loops.len() - rings;
    for (n, mut l) in loops.into_iter().enumerate() {
        let a = area(&l);
        if n >= first_ring {
            // A peg's or hole's circle is always a hole in the cap.
            if a > 0.0 {
                l.reverse();
            }
            holes.push(l);
        } else if a > 0.0 {
            outers.push((l, a, vec![]));
        } else if a < 0.0 {
            holes.push(l);
        }
    }
    // Each hole belongs to the smallest outline around it.
    for h in holes {
        let p = xy(h[0]);
        let home = outers.iter().enumerate().filter(|(_, (o, _, _))| contains(&o.iter().map(|&i| xy(i)).collect::<Vec<_>>(), p)).min_by(|a, b| a.1 .1.total_cmp(&b.1 .1)).map(|(i, _)| i);
        if let Some(i) = home {
            outers[i].2.push(h);
        }
    }
    for (outer, _, hs) in outers {
        let poly = bridge(outer, hs, &xy);
        out.extend(ears(&poly, &xy));
    }
    out
}

/// Whether `p` is inside the closed outline `poly` (even–odd rule).
fn contains(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + n - 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
    }
    inside
}

fn orient(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Whether segments ab and cd cross at a point inside both (touching at an end doesn't count).
fn crosses(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let (d1, d2, d3, d4) = (orient(a, b, c), orient(a, b, d), orient(c, d, a), orient(c, d, b));
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// The outline with each hole joined in by a cut to a vertex it can see,
/// rightmost hole first (Eberly §3).
fn bridge(outer: Vec<u32>, mut holes: Vec<Vec<u32>>, xy: &dyn Fn(u32) -> [f64; 2]) -> Vec<u32> {
    let right = |h: &Vec<u32>| h.iter().map(|&i| xy(i)[0]).fold(f64::MIN, f64::max);
    holes.sort_by(|a, b| right(b).total_cmp(&right(a)));
    let mut poly = outer;
    for (n, h) in holes.iter().enumerate() {
        let mi = (0..h.len()).max_by(|&a, &b| xy(h[a])[0].total_cmp(&xy(h[b])[0])).unwrap_or(0);
        let m = xy(h[mi]);
        // Vertices of the outline so far, nearest first; the first one the hole's corner can see.
        let mut order: Vec<usize> = (0..poly.len()).collect();
        let dist = |i: usize| {
            let p = xy(poly[i]);
            (p[0] - m[0]).powi(2) + (p[1] - m[1]).powi(2)
        };
        order.sort_by(|&a, &b| {
            let right_a = xy(poly[a])[0] >= m[0];
            let right_b = xy(poly[b])[0] >= m[0];
            right_b.cmp(&right_a).then(dist(a).total_cmp(&dist(b)))
        });
        let sees = |i: usize| -> bool {
            let p = xy(poly[i]);
            let clear_of = |l: &[u32]| (0..l.len()).all(|k| !crosses(m, p, xy(l[k]), xy(l[(k + 1) % l.len()])));
            clear_of(&poly) && holes[n..].iter().all(|o| clear_of(o))
        };
        let vi = order.iter().copied().find(|&i| sees(i)).unwrap_or(order[0]);
        let mut joined = Vec::with_capacity(poly.len() + h.len() + 2);
        joined.extend_from_slice(&poly[..=vi]);
        joined.extend(h[mi..].iter().chain(h[..=mi].iter()));
        joined.extend_from_slice(&poly[vi..]);
        poly = joined;
    }
    poly
}

/// Fills an anticlockwise outline (which may touch itself along hole cuts) with triangles.
fn ears(poly: &[u32], xy: &dyn Fn(u32) -> [f64; 2]) -> Vec<[u32; 3]> {
    let mut idx: Vec<u32> = poly.to_vec();
    let mut out = Vec::with_capacity(poly.len());
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for &i in poly {
        let p = xy(i);
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let eps = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2)) * 1e-14;
    let mut start = 0usize;
    while idx.len() > 3 {
        let n = idx.len();
        let mut found = None;
        for s in 0..n {
            let k = (start + s) % n;
            let (p, c, q) = (idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]);
            let (a, b, d) = (xy(p), xy(c), xy(q));
            if orient(a, b, d) <= eps {
                continue;
            }
            // No other corner inside the ear, or on the new edge.
            let blocked = idx.iter().any(|&o| {
                if o == p || o == c || o == q {
                    return false;
                }
                let x = xy(o);
                if x == a || x == b || x == d {
                    return false;
                }
                let (w1, w2, w3) = (orient(a, b, x), orient(b, d, x), orient(d, a, x));
                w1 >= -eps && w2 >= -eps && w3 >= -eps
            });
            if !blocked {
                found = Some(k);
                break;
            }
        }
        // Nothing clean (rounding on a sliver): take the least bad corner so the cap still closes.
        let k = found.unwrap_or_else(|| (0..n).max_by(|&i, &j| {
            let o = |k: usize| orient(xy(idx[(k + n - 1) % n]), xy(idx[k]), xy(idx[(k + 1) % n]));
            o(i).total_cmp(&o(j))
        }).unwrap_or(0));
        out.push([idx[(k + n - 1) % n], idx[k], idx[(k + 1) % n]]);
        idx.remove(k);
        start = k.saturating_sub(1);
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh;

    fn box_mesh() -> TriMesh {
        let m = crate::make("units mm\npart a\n  block 100 60 40\n", false).unwrap();
        TriMesh { pos: m.parts[0].mesh.pos.clone(), tri: m.parts[0].mesh.tri.clone() }
    }

    #[test]
    fn a_cut_box_is_closed_with_the_right_volume() {
        let b = box_mesh();
        for (axis, at) in [(0, 10.0), (1, -5.0), (2, 0.0)] {
            for below in [true, false] {
                let c = cut(&b, axis, at, below);
                let ch = mesh::check(&c);
                assert!(ch.watertight, "axis {axis} at {at} below {below}");
                let size = [100.0, 60.0, 40.0];
                let part = if below { size[axis] / 2.0 + at } else { size[axis] / 2.0 - at };
                let want = size[0] * size[1] * size[2] / size[axis] * part;
                assert!((ch.volume - want).abs() < 1e-6 * want, "{} vs {want}", ch.volume);
            }
        }
    }

    #[test]
    fn a_ring_cut_across_keeps_its_hole_and_a_soft_shape_has_no_cracks() {
        let ring = crate::make("units mm\npart r\n  cylinder radius 50 height 30\n  subtract cylinder radius 20 height 40\n", false).unwrap();
        let r = TriMesh { pos: ring.parts[0].mesh.pos.clone(), tri: ring.parts[0].mesh.tri.clone() };
        let half = cut(&r, 2, 3.0, true);
        let ch = mesh::check(&half);
        assert!(ch.watertight);
        let full = mesh::check(&r).volume;
        assert!(ch.volume > 0.5 * full && ch.volume < 0.65 * full, "{} of {full}", ch.volume);
        let soft = crate::make("units mm\npart c\n  sphere radius 60\n  add sphere radius 45 move 70 0 10 blend 30\n  add sphere radius 40 move -60 10 -5 blend 25\n", false).unwrap();
        let s = TriMesh { pos: soft.parts[0].mesh.pos.clone(), tri: soft.parts[0].mesh.tri.clone() };
        let mut total = 0.0;
        for below in [true, false] {
            let a = cut(&s, 0, 17.3, below);
            for b in [true, false] {
                let piece = cut(&a, 1, -8.1, b);
                let c = mesh::check(&piece);
                assert!(c.watertight, "piece {below} {b}");
                total += c.volume;
            }
        }
        let whole = mesh::check(&s).volume;
        assert!((total - whole).abs() < 1e-6 * whole, "{total} vs {whole}");
    }
}
