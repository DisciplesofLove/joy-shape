//! Version 2 solids: outlines with holes pushed up, lofts between
//! outlines, sweeps along a path, and screw threads. Each is one closed
//! surface of flat triangles (or convex polygons) facing out, ready for
//! the booleans.

use crate::csg::{self, Poly};
use crate::flat::{area, bridge, ear_clip, point_in, P2};
use crate::geom::{add, cross, dot, len, mul, norm, sub, V3};
use std::f64::consts::TAU;

fn push(out: &mut Vec<Poly>, v: Vec<V3>) {
    if let Some(p) = Poly::new(v) {
        out.push(p);
    }
}

fn outward(mut polys: Vec<Poly>) -> Vec<Poly> {
    if csg::volume(&polys) < 0.0 {
        for p in &mut polys {
            p.flip();
        }
    }
    polys
}

/// Two triangles for a quad that may not be flat.
fn quad(out: &mut Vec<Poly>, a: V3, b: V3, c: V3, d: V3) {
    push(out, vec![a, b, c]);
    push(out, vec![a, c, d]);
}

// ── Outlines ────────────────────────────────────────────────────────────────

pub fn circle(r: f64, sides: usize) -> Vec<P2> {
    (0..sides).map(|i| i as f64 / sides as f64 * TAU).map(|a| [r * a.cos(), r * a.sin()]).collect()
}

pub fn ngon(n: usize, r: f64) -> Vec<P2> {
    circle(r, n.max(3))
}

/// Counter-clockwise, no repeated last point.
pub fn tidy(mut p: Vec<P2>) -> Vec<P2> {
    p.dedup();
    while p.len() > 1 && p.first() == p.last() {
        p.pop();
    }
    if area(&p) < 0.0 {
        p.reverse();
    }
    p
}

/// The outline moved inward by `t` (sharp corners stay sharp). `None`
/// when the wall is too thick for the outline.
pub fn inset(p: &[P2], t: f64) -> Option<Vec<P2>> {
    let p = tidy(p.to_vec());
    let n = p.len();
    if n < 3 {
        return None;
    }
    let normal = |i: usize| -> P2 {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dy * dy).sqrt().max(1e-300);
        [-dy / l, dx / l]
    };
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (n0, n1) = (normal((i + n - 1) % n), normal(i));
        let s = [n0[0] + n1[0], n0[1] + n1[1]];
        let k = 1.0 + n0[0] * n1[0] + n0[1] * n1[1];
        if k < 1e-6 {
            return None; // a spike folding back on itself
        }
        out.push([p[i][0] + s[0] * t / k, p[i][1] + s[1] * t / k]);
    }
    // Every edge must keep its direction, and the area must stay.
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let (c, d) = (out[i], out[(i + 1) % n]);
        if (b[0] - a[0]) * (d[0] - c[0]) + (b[1] - a[1]) * (d[1] - c[1]) <= 0.0 {
            return None;
        }
    }
    (area(&out) > 1e-12).then_some(out)
}

/// Where a ray from `c` at angle `a` leaves the outline (the farthest crossing).
fn ray_hit(p: &[P2], c: P2, a: f64) -> Option<P2> {
    let d = [a.cos(), a.sin()];
    let mut best: Option<f64> = None;
    for i in 0..p.len() {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        let e = [v[0] - u[0], v[1] - u[1]];
        let den = d[0] * e[1] - d[1] * e[0];
        if den.abs() < 1e-15 {
            continue;
        }
        let w = [u[0] - c[0], u[1] - c[1]];
        let t = (w[0] * e[1] - w[1] * e[0]) / den;
        let s = (w[0] * d[1] - w[1] * d[0]) / den;
        if t >= 0.0 && (-1e-12..=1.0 + 1e-12).contains(&s) {
            best = Some(best.map_or(t, |b: f64| b.max(t)));
        }
    }
    best.map(|t| [c[0] + d[0] * t, c[1] + d[1] * t])
}

fn centroid(p: &[P2]) -> P2 {
    let (mut cx, mut cy, mut a) = (0.0, 0.0, 0.0);
    for i in 0..p.len() {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        let k = u[0] * v[1] - v[0] * u[1];
        a += k;
        cx += (u[0] + v[0]) * k;
        cy += (u[1] + v[1]) * k;
    }
    if a.abs() < 1e-300 {
        return p[0];
    }
    [cx / (3.0 * a), cy / (3.0 * a)]
}

/// True when every point of the outline can be seen from its centre.
fn star_shaped(p: &[P2], c: P2) -> bool {
    (0..p.len()).all(|i| {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        (u[0] - c[0]) * (v[1] - c[1]) - (u[1] - c[1]) * (v[0] - c[0]) > 0.0
    })
}

// ── Filling outlines that have holes ────────────────────────────────────────

/// Loops (any winding) sorted into outlines with their holes by how many
/// loops surround each one: even depth is solid, odd is a hole.
pub fn nest(loops: Vec<Vec<P2>>) -> Vec<(Vec<P2>, Vec<Vec<P2>>)> {
    let loops: Vec<Vec<P2>> = loops.into_iter().map(tidy).filter(|l| l.len() >= 3 && area(l) > 1e-14).collect();
    let depth: Vec<usize> = (0..loops.len()).map(|i| (0..loops.len()).filter(|&j| j != i && area(&loops[j]) > area(&loops[i]) && point_in(loops[i][0], &loops[j])).count()).collect();
    let mut out: Vec<(Vec<P2>, Vec<Vec<P2>>)> = vec![];
    let mut owner = vec![usize::MAX; loops.len()];
    let mut order: Vec<usize> = (0..loops.len()).collect();
    order.sort_by_key(|&i| depth[i]);
    for &i in &order {
        if depth[i] % 2 == 0 {
            owner[i] = out.len();
            out.push((loops[i].clone(), vec![]));
        } else {
            // The smallest solid loop around it.
            let host = (0..loops.len()).filter(|&j| depth[j] % 2 == 0 && depth[j] + 1 == depth[i] && point_in(loops[i][0], &loops[j])).min_by(|&a, &b| area(&loops[a]).total_cmp(&area(&loops[b])));
            if let Some(h) = host {
                let mut hole = loops[i].clone();
                hole.reverse();
                out[owner[h]].1.push(hole);
            }
        }
    }
    out
}

/// Triangles covering an outline minus its holes, as indices into
/// `outline` followed by each hole's points.
pub fn fill(outline: &[P2], holes: &[Vec<P2>]) -> Option<Vec<[usize; 3]>> {
    let mut next = 0u32;
    let mut ids = |n: usize| -> Vec<u32> {
        let v = (next..next + n as u32).collect();
        next += n as u32;
        v
    };
    let o = (outline.to_vec(), ids(outline.len()));
    let hs: Vec<(Vec<P2>, Vec<u32>)> = holes.iter().map(|h| (h.clone(), ids(h.len()))).collect();
    let scale = outline.iter().fold(0.0f64, |s, p| s.max(p[0].abs()).max(p[1].abs())).max(1e-12);
    let (pts, idv) = bridge(o, hs)?;
    Some(ear_clip(&pts, &idv, scale)?.into_iter().map(|t| t.map(|i| i as usize)).collect())
}

/// Outlines (each with holes) pushed up `h`, centred on z. Holes clockwise.
pub fn extrude(shapes: &[(Vec<P2>, Vec<Vec<P2>>)], h: f64) -> Option<Vec<Poly>> {
    let (z0, z1) = (-h / 2.0, h / 2.0);
    let mut out = vec![];
    for (o, holes) in shapes {
        let all: Vec<P2> = o.iter().chain(holes.iter().flatten()).copied().collect();
        for t in fill(o, holes)? {
            let [a, b, c] = t.map(|i| all[i]);
            push(&mut out, vec![[a[0], a[1], z1], [b[0], b[1], z1], [c[0], c[1], z1]]);
            push(&mut out, vec![[c[0], c[1], z0], [b[0], b[1], z0], [a[0], a[1], z0]]);
        }
        for l in std::iter::once(o).chain(holes.iter()) {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                push(&mut out, vec![[a[0], a[1], z0], [b[0], b[1], z0], [b[0], b[1], z1], [a[0], a[1], z1]]);
            }
        }
    }
    Some(out)
}

// ── Loft ────────────────────────────────────────────────────────────────────

/// A solid through outlines at heights (lowest first). Each outline must be
/// seen whole from its centre (circles, rectangles, regular polygons and
/// most hand-drawn outlines are). Corners of every outline are kept.
pub fn loft(sections: &[(Vec<P2>, f64)], min_sides: usize) -> Result<Vec<Poly>, String> {
    if sections.len() < 2 {
        return Err("a loft needs at least two outlines".into());
    }
    if sections.windows(2).any(|w| w[1].1 <= w[0].1) {
        return Err("each outline must be higher than the one before (z must go up)".into());
    }
    let secs: Vec<(Vec<P2>, P2, f64)> = sections.iter().map(|(p, z)| {
        let p = tidy(p.clone());
        let c = centroid(&p);
        (p, c, *z)
    }).collect();
    for (i, (p, c, _)) in secs.iter().enumerate() {
        if !star_shaped(p, *c) {
            return Err(format!("outline {} folds behind its own centre; loft needs outlines like circles, rectangles or regular polygons", i + 1));
        }
    }
    // Sample every outline at the same angles: an even spread plus each outline's own corners.
    let mut angles: Vec<f64> = (0..min_sides.max(8)).map(|i| i as f64 / min_sides.max(8) as f64 * TAU).collect();
    for (p, c, _) in &secs {
        for q in p {
            angles.push((q[1] - c[1]).atan2(q[0] - c[0]).rem_euclid(TAU));
        }
    }
    angles.sort_by(|a, b| a.total_cmp(b));
    angles.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let rings: Vec<Vec<V3>> = secs
        .iter()
        .map(|(p, c, z)| angles.iter().map(|&a| ray_hit(p, *c, a).map(|q| [q[0], q[1], *z]).unwrap_or([c[0], c[1], *z])).collect())
        .collect();
    let n = angles.len();
    let mut out = vec![];
    for w in rings.windows(2) {
        for i in 0..n {
            let j = (i + 1) % n;
            quad(&mut out, w[0][i], w[0][j], w[1][j], w[1][i]);
        }
    }
    for (k, ring) in [(0, &rings[0]), (1, &rings[rings.len() - 1])] {
        // The lid: ear-clipped from the ring, or (if that fails on nearly
        // straight stretches) a fan from the section's centre, which the
        // star-shaped outline always allows.
        let whole: Vec<P2> = ring.iter().map(|p| [p[0], p[1]]).collect();
        let tris: Vec<[V3; 3]> = match fill(&whole, &[]) {
            Some(t) => t.into_iter().map(|t| t.map(|i| ring[i])).collect(),
            None => {
                let c = secs[if k == 0 { 0 } else { secs.len() - 1 }].1;
                let mid = [c[0], c[1], ring[0][2]];
                (0..ring.len()).map(|i| [mid, ring[i], ring[(i + 1) % ring.len()]]).collect()
            }
        };
        for [a, b, c] in tris {
            if k == 1 {
                push(&mut out, vec![a, b, c]);
            } else {
                push(&mut out, vec![c, b, a]);
            }
        }
    }
    Ok(outward(out))
}

// ── Sweep ───────────────────────────────────────────────────────────────────

fn rotate(v: V3, from: V3, to: V3) -> V3 {
    // Rodrigues: the smallest turn taking `from` to `to`, applied to v.
    let k = cross(from, to);
    let s = len(k);
    let c = dot(from, to);
    if s < 1e-12 {
        return v;
    }
    let k = mul(k, 1.0 / s);
    add(add(mul(v, c), mul(cross(k, v), s)), mul(k, dot(k, v) * (1.0 - c)))
}

/// An outline carried along a path of points, square to the path, with
/// mitred corners and flat ends.
pub fn sweep(profile: &[P2], path: &[V3]) -> Result<Vec<Poly>, String> {
    let mut pts: Vec<V3> = path.to_vec();
    pts.dedup_by(|a, b| len(sub(*a, *b)) < 1e-12);
    if pts.len() < 2 {
        return Err("a sweep needs a path of at least two different points".into());
    }
    let prof = tidy(profile.to_vec());
    let tan: Vec<V3> = pts.windows(2).map(|w| norm(sub(w[1], w[0]))).collect();
    for w in tan.windows(2) {
        if dot(w[0], w[1]) < -0.3 {
            return Err("the path turns back too sharply; add a point to make the bend gentler".into());
        }
    }
    let t0 = tan[0];
    let mut u = norm(cross(if t0[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }, t0));
    let mut rings: Vec<Vec<V3>> = vec![];
    for j in 0..pts.len() {
        let tin = if j == 0 { tan[0] } else { tan[j - 1] };
        let v = cross(tin, u);
        let ring: Vec<V3> = prof.iter().map(|q| add(pts[j], add(mul(u, q[0]), mul(v, q[1])))).collect();
        let ring = if j > 0 && j < pts.len() - 1 {
            // Mitre: slide each point along the incoming direction onto the bisecting plane.
            let m = norm(add(tan[j - 1], tan[j]));
            ring.into_iter().map(|q| add(q, mul(tin, dot(sub(pts[j], q), m) / dot(tin, m)))).collect()
        } else {
            ring
        };
        rings.push(ring);
        if j + 1 < pts.len() && j > 0 {
            u = norm(rotate(u, tan[j - 1], tan[j]));
        }
    }
    let n = prof.len();
    let mut out = vec![];
    for w in rings.windows(2) {
        for i in 0..n {
            let k = (i + 1) % n;
            quad(&mut out, w[0][i], w[0][k], w[1][k], w[1][i]);
        }
    }
    let caps = fill(&prof, &[]).ok_or("the outline could not be filled")?;
    let last = rings.len() - 1;
    for t in &caps {
        let [a, b, c] = t.map(|i| rings[0][i]);
        push(&mut out, vec![c, b, a]);
        let [a, b, c] = t.map(|i| rings[last][i]);
        push(&mut out, vec![a, b, c]);
    }
    Ok(outward(out))
}

// ── Threads ─────────────────────────────────────────────────────────────────

/// Coarse metric pitches (mm).
pub fn metric_pitch(d: f64) -> Option<f64> {
    let table = [(1.6, 0.35), (2.0, 0.4), (2.5, 0.45), (3.0, 0.5), (4.0, 0.7), (5.0, 0.8), (6.0, 1.0), (8.0, 1.25), (10.0, 1.5), (12.0, 1.75), (14.0, 2.0), (16.0, 2.0), (20.0, 2.5), (24.0, 3.0), (30.0, 3.5), (36.0, 4.0)];
    table.iter().find(|(x, _)| (x - d).abs() < 1e-9).map(|(_, p)| *p)
}

/// A threaded rod (outer radius `r`, `pitch`, `length`), centred, z up.
/// The thread is a V of depth 0.6134·pitch, one start, right-handed. The
/// grid follows the helix, so two rows per turn draw the V exactly; the
/// ends are cut flat by `slab_cut`.
pub fn thread_rough(r: f64, pitch: f64, length: f64, sides: usize) -> Vec<Poly> {
    let depth = 0.6134 * pitch;
    let r0 = r - depth;
    let n = sides.max(12);
    let z0 = -length / 2.0 - 1.25 * pitch;
    let rows = ((length / 2.0 + 0.25 * pitch - z0) / (pitch / 2.0)).ceil() as usize + 1;
    let at = |i: usize, j: usize| -> V3 {
        let a = i as f64 / n as f64 * TAU;
        let z = z0 + j as f64 * pitch / 2.0 + i as f64 / n as f64 * pitch;
        let rr = if j % 2 == 0 { r0 } else { r };
        [rr * a.cos(), rr * a.sin(), z]
    };
    let mut out = vec![];
    for j in 0..rows {
        for i in 0..n {
            quad(&mut out, at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
        }
    }
    // The two open ends: a row plus the short seam column, each closed by a fan.
    let bottom: Vec<V3> = (0..=n).map(|i| at(i, 0)).chain([at(0, 1)]).collect();
    let top: Vec<V3> = (0..=n).rev().map(|i| at(i, rows)).chain([at(n, rows - 1)]).collect();
    for ring in [bottom, top] {
        let c = mul(ring.iter().fold([0.0; 3], |s, p| add(s, *p)), 1.0 / ring.len() as f64);
        for k in 0..ring.len() {
            push(&mut out, vec![c, ring[(k + 1) % ring.len()], ring[k]]);
        }
    }
    outward(out)
}

/// Keeps the part of a closed surface with `side`·z ≤ `side`·`h` (side
/// +1 keeps below, -1 keeps above) and closes the cut with a flat lid.
/// Straight plane clipping: no booleans, so curved surfaces stay light.
pub fn cut_z(polys: &[Poly], h: f64, side: f64) -> Option<Vec<Poly>> {
    use std::collections::HashMap;
    let inside = |p: V3| side * (p[2] - h) <= 0.0;
    let key = |p: V3| [(p[0] * 1e9).round() as i64, (p[1] * 1e9).round() as i64];
    // The same point from both faces sharing an edge: work from the edge's smaller end.
    let hit = |a: V3, b: V3| -> V3 {
        let (a, b) = if (a[0], a[1], a[2]) <= (b[0], b[1], b[2]) { (a, b) } else { (b, a) };
        let t = (h - a[2]) / (b[2] - a[2]);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, h]
    };
    let mut out = vec![];
    let mut next: HashMap<[i64; 2], ([i64; 2], V3)> = HashMap::new();
    for poly in polys {
        let v = &poly.v;
        if v.iter().all(|p| inside(*p)) {
            out.push(poly.clone());
            continue;
        }
        if v.iter().all(|p| !inside(*p)) {
            continue;
        }
        let mut kept = vec![];
        let (mut exit, mut entry) = (None, None);
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            if inside(a) {
                kept.push(a);
            }
            if inside(a) != inside(b) {
                let x = hit(a, b);
                kept.push(x);
                if inside(a) {
                    exit = Some(x);
                } else {
                    entry = Some(x);
                }
            }
        }
        let (Some(exit), Some(entry)) = (exit, entry) else { return None };
        // The face runs exit -> entry along the cut; the lid runs entry -> exit.
        if key(entry) != key(exit) && next.insert(key(entry), (key(exit), exit)).is_some() {
            return None;
        }
        push(&mut out, kept);
    }
    // Follow the lid edges into loops.
    let mut loops: Vec<Vec<P2>> = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut starts: Vec<[i64; 2]> = next.keys().copied().collect();
    starts.sort_unstable();
    for s0 in starts {
        if seen.contains(&s0) {
            continue;
        }
        let mut l = vec![];
        let mut at = s0;
        while seen.insert(at) {
            let (to, p) = *next.get(&at)?;
            l.push([p[0], p[1]]);
            at = to;
        }
        if at != s0 {
            return None;
        }
        loops.push(l);
    }
    for (o, holes) in nest(loops) {
        let all: Vec<P2> = o.iter().chain(holes.iter().flatten()).copied().collect();
        for t in fill(&o, &holes)? {
            let [a, b, c] = t.map(|i| [all[i][0], all[i][1], h]);
            push(&mut out, if side > 0.0 { vec![a, b, c] } else { vec![c, b, a] });
        }
    }
    Some(out)
}

/// A threaded rod cut to length with flat ends.
pub fn thread(r: f64, pitch: f64, length: f64, sides: usize, eps: f64) -> Vec<Poly> {
    let rough = thread_rough(r, pitch, length, sides);
    if let Some(cut) = cut_z(&rough, length / 2.0, 1.0).and_then(|p| cut_z(&p, -length / 2.0, -1.0)) {
        return cut;
    }
    let slab = crate::prims::block([4.0 * r, 4.0 * r, length]);
    csg::intersect(rough, slab, eps)
}

// ── Hollowing ───────────────────────────────────────────────────────────────

/// Which side is left open by `hollow ... open`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Open {
    Closed,
    Top,
    Bottom,
}

/// Eigenvalues and eigenvectors of a symmetric 3x3 matrix (Jacobi turns).
fn eigen3(mut a: [[f64; 3]; 3]) -> ([f64; 3], [V3; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        let (mut p, mut q, mut big) = (0, 1, 0.0);
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            if a[i][j].abs() > big {
                (p, q, big) = (i, j, a[i][j].abs());
            }
        }
        if big < 1e-15 {
            break;
        }
        let th = 0.5 * (2.0 * a[p][q]).atan2(a[q][q] - a[p][p]);
        let (c, s) = (th.cos(), th.sin());
        let mut r = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                r[i][j] = if i == j { 1.0 } else { 0.0 };
            }
        }
        r[p][p] = c;
        r[q][q] = c;
        r[p][q] = s;
        r[q][p] = -s;
        // a = rᵀ a r, v = v r
        let mut t = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                t[i][j] = (0..3).map(|k| a[i][k] * r[k][j]).sum();
            }
        }
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] = (0..3).map(|k| r[k][i] * t[k][j]).sum();
            }
        }
        let mut nv = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                nv[i][j] = (0..3).map(|k| v[i][k] * r[k][j]).sum();
            }
        }
        v = nv;
    }
    let col = |j: usize| [v[0][j], v[1][j], v[2][j]];
    ([a[0][0], a[1][1], a[2][2]], [col(0), col(1), col(2)])
}

/// Walls `t` thick, made without booleans: the surface is copied, each
/// corner moved inward so every face it touches moves in by `t` (exact
/// for flat faces and sharp edges), and the copy turned inside out.
/// `open` takes the flat top (or bottom) face away and joins the two
/// surfaces with a rim.
pub fn hollow(polys: Vec<Poly>, t: f64, open: Open, tol: f64) -> Result<Vec<Poly>, String> {
    let m = crate::mesh::weld(&polys, tol);
    let c = crate::mesh::check(&m);
    if !c.watertight {
        return Err("only a closed solid can be hollowed".into());
    }
    let n = m.pos.len();
    let face_n: Vec<V3> = m.tri.iter().map(|f| norm(cross(sub(m.pos[f[1] as usize], m.pos[f[0] as usize]), sub(m.pos[f[2] as usize], m.pos[f[0] as usize])))).collect();
    let up = if open == Open::Bottom { -1.0 } else { 1.0 };
    let edge_z = if open == Open::Bottom { c.min[2] } else { c.max[2] };
    let removed: Vec<bool> = m
        .tri
        .iter()
        .zip(&face_n)
        .map(|(f, fnl)| open != Open::Closed && fnl[2] * up > 1.0 - 1e-9 && f.iter().all(|&i| (m.pos[i as usize][2] - edge_z).abs() <= tol))
        .collect();
    if open != Open::Closed && !removed.iter().any(|r| *r) {
        return Err(format!("there is no flat {} face to leave open", if up > 0.0 { "top" } else { "bottom" }));
    }
    // Each corner's distinct face directions, with how far each face moves:
    // in by t, or not at all for a face left open (so the rim stays flat).
    let mut dirs: Vec<Vec<(V3, f64)>> = vec![vec![]; n];
    for (k, f) in m.tri.iter().enumerate() {
        let target = if removed[k] { 0.0 } else { -t };
        for &i in f {
            let d = &mut dirs[i as usize];
            if !d.iter().any(|(q, _)| dot(*q, face_n[k]) > 1.0 - 1e-9) {
                d.push((face_n[k], target));
            }
        }
    }
    let mut inner = m.pos.clone();
    for i in 0..n {
        let ds = &dirs[i];
        if ds.is_empty() {
            continue;
        }
        // Least squares for d·n = target. Directions the faces barely pin
        // down (a gently curved surface) follow the average face instead.
        let mut a = [[0.0; 3]; 3];
        let mut r = [0.0; 3];
        let mut avg = [0.0; 3];
        for (q, tg) in ds {
            for x in 0..3 {
                for y in 0..3 {
                    a[x][y] += q[x] * q[y];
                }
                r[x] += tg * q[x];
            }
            if *tg != 0.0 {
                avg = add(avg, *q);
            }
        }
        let d0 = if len(avg) > 1e-12 { mul(norm(avg), -t) } else { [0.0; 3] };
        let (vals, vecs) = eigen3(a);
        let top = vals.iter().cloned().fold(0.0, f64::max);
        let mut d = [0.0; 3];
        for k in 0..3 {
            let e = vecs[k];
            let along = if vals[k] >= 0.05 * top { dot(e, r) / vals[k] } else { dot(e, d0) };
            d = add(d, mul(e, along));
        }
        // A corner on the open face stays exactly on it.
        for (q, tg) in ds {
            if *tg == 0.0 {
                d = sub(d, mul(*q, dot(d, *q)));
            }
        }
        if len(d) > 4.0 * t {
            return Err(format!("walls {t} thick are too thick for a sharp point of this shape"));
        }
        inner[i] = add(m.pos[i], d);
    }
    let mut out = vec![];
    for (k, f) in m.tri.iter().enumerate() {
        if removed[k] {
            continue;
        }
        let [a, b, cc] = f.map(|i| m.pos[i as usize]);
        push(&mut out, vec![a, b, cc]);
        let [ia, ib, ic] = f.map(|i| inner[i as usize]);
        // The copy must face the same way it did, or the wall has folded.
        let nn = cross(sub(ib, ia), sub(ic, ia));
        if dot(nn, face_n[k]) <= 0.0 {
            return Err(format!("walls {t} thick are too thick for the small details of this shape"));
        }
        push(&mut out, vec![ic, ib, ia]);
    }
    // Rim: every edge the open face left behind joins its copy.
    if open != Open::Closed {
        let mut count: std::collections::HashMap<(u32, u32), i32> = Default::default();
        for (k, f) in m.tri.iter().enumerate() {
            if removed[k] {
                continue;
            }
            for e in 0..3 {
                *count.entry((f[e], f[(e + 1) % 3])).or_default() += 1;
            }
        }
        for (&(a, b), _) in count.iter().filter(|(e, _)| !count.contains_key(&(e.1, e.0))) {
            let (pa, pb) = (m.pos[a as usize], m.pos[b as usize]);
            let (ia, ib) = (inner[a as usize], inner[b as usize]);
            push(&mut out, vec![pb, pa, ia]);
            push(&mut out, vec![pb, ia, ib]);
        }
    }
    let v = csg::volume(&out);
    if v <= 0.0 || v >= c.volume {
        return Err(format!("walls {t} thick leave no room inside"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh;

    fn closed(p: &[Poly]) -> mesh::Check {
        let c = mesh::check(&mesh::weld(p, 1e-7));
        assert!(c.watertight, "{c:?}");
        c
    }

    #[test]
    fn inset_square_and_too_thick() {
        let sq = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let i = inset(&sq, 1.0).unwrap();
        assert!((area(&i) - 64.0).abs() < 1e-9);
        assert!(inset(&sq, 6.0).is_none());
    }

    #[test]
    fn letter_o_has_a_hole() {
        let shapes = nest(vec![circle(10.0, 32), circle(6.0, 32)]);
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes[0].1.len(), 1);
        let c = closed(&extrude(&shapes, 2.0).unwrap());
        assert_eq!(c.holes, Some(1));
    }

    #[test]
    fn loft_circle_to_square_keeps_corners() {
        let s = loft(&[(circle(10.0, 48), 0.0), (vec![[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], 20.0)], 48).unwrap();
        let c = closed(&s);
        assert!((c.max[0] - 10.0).abs() < 1e-9 && (c.size[2] - 20.0).abs() < 1e-9);
        // The square's corner is a real point of the top.
        assert!(s.iter().any(|p| p.v.iter().any(|q| (q[0] - 5.0).abs() < 1e-9 && (q[1] - 5.0).abs() < 1e-9 && (q[2] - 20.0).abs() < 1e-9)));
    }

    #[test]
    fn sweep_round_an_elbow() {
        let s = sweep(&circle(1.0, 16), &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]]).unwrap();
        let c = closed(&s);
        assert_eq!(c.pieces, 1);
        assert!(sweep(&circle(1.0, 16), &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 0.1, 0.0]]).is_err());
    }

    #[test]
    fn hollow_box_walls() {
        let b = crate::prims::block([20.0, 20.0, 20.0]);
        let h = hollow(b.clone(), 2.0, Open::Closed, 1e-7).unwrap();
        let c = closed(&h);
        assert_eq!(c.pieces, 2); // outside and the sealed space inside
        assert!((c.volume - (8000.0 - 4096.0)).abs() < 1e-5, "{}", c.volume);
        let o = hollow(b, 2.0, Open::Top, 1e-7).unwrap();
        let c = closed(&o);
        assert_eq!(c.pieces, 1);
        assert!((c.volume - (8000.0 - 16.0 * 16.0 * 18.0)).abs() < 1e-5, "{}", c.volume);
        assert!(hollow(crate::prims::block([3.0, 3.0, 3.0]), 2.0, Open::Closed, 1e-7).is_err());
    }

    #[test]
    fn m10_thread_is_closed_and_sized() {
        let t = thread(5.0, metric_pitch(10.0).unwrap(), 20.0, 32, 1e-6);
        let c = closed(&t);
        assert!(c.triangles < 6000, "{}", c.triangles);
        assert!(c.max[0] <= 5.0 + 1e-9 && c.max[0] > 4.5);
        assert!((c.size[2] - 20.0).abs() < 1e-9);
    }
}

