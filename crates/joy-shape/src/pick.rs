//! Picking faces and edges in plain words ("the top face", "the front
//! edges", "the edges of the top face", "the vertical edges", "all edges"),
//! and rounding or chamfering the picked edges.
//!
//! Faces are the flat regions of the welded solid. An edge is where two
//! flat faces meet at a real angle (more than 25 degrees), so the facets of
//! a curved surface don't count as edges, but the rim of a cylinder's top
//! does. A round is cut by a cutter laid along each edge: the corner
//! region outside a circle that touches both faces.

use crate::csg::{self, Poly};
use crate::geom::{add, cross, dot, mul, norm, sub, V3};
use crate::mesh::{self, TriMesh};
use std::collections::HashMap;

/// A flat face of the solid.
#[derive(Clone, Debug)]
pub struct Face {
    pub n: V3,
    pub w: f64,
    pub tris: Vec<usize>,
}

/// A straight edge between two flat faces.
#[derive(Clone, Debug)]
pub struct Edge {
    pub a: V3,
    pub b: V3,
    pub faces: [usize; 2],
    /// True when the solid bends outward here (a box's edges), false for an inside corner.
    pub convex: bool,
}

/// Directions named by words (z up; the front is the side facing -y, as the preview's F view).
pub fn direction(w: &str) -> Option<V3> {
    Some(match w {
        "top" => [0.0, 0.0, 1.0],
        "bottom" => [0.0, 0.0, -1.0],
        "front" => [0.0, -1.0, 0.0],
        "back" => [0.0, 1.0, 0.0],
        "left" => [-1.0, 0.0, 0.0],
        "right" => [1.0, 0.0, 0.0],
        _ => return None,
    })
}

pub struct Solid {
    pub mesh: TriMesh,
    pub faces: Vec<Face>,
    pub edges: Vec<Edge>,
}

/// Faces and edges of a closed solid.
pub fn read(polys: &[Poly], tol: f64) -> Result<Solid, String> {
    let (m, planes) = mesh::weld_planes(polys, tol);
    if !mesh::check(&m).watertight {
        return Err("only a closed solid's edges can be picked".into());
    }
    let mut keys: HashMap<([i64; 3], i64), usize> = HashMap::new();
    let mut faces: Vec<Face> = vec![];
    let mut face_of = vec![0usize; m.tri.len()];
    for (t, (n, w)) in planes.iter().enumerate() {
        let key = (n.map(|x| (x * 1e7).round() as i64), (w / tol.max(1e-12)).round() as i64);
        let f = *keys.entry(key).or_insert_with(|| {
            faces.push(Face { n: *n, w: *w, tris: vec![] });
            faces.len() - 1
        });
        faces[f].tris.push(t);
        face_of[t] = f;
    }
    // Mesh edges between different faces, grouped by the pair of faces.
    let mut owner: HashMap<(u32, u32), usize> = HashMap::new();
    for (t, f) in m.tri.iter().enumerate() {
        for k in 0..3 {
            owner.insert((f[k], f[(k + 1) % 3]), t);
        }
    }
    // Each piece of edge, with whether the solid bends outward there: seen
    // from face A, the far corner of the triangle on face B lies behind A.
    let mut runs: HashMap<(usize, usize), Vec<(V3, V3, bool)>> = HashMap::new();
    for (&(a, b), &t) in &owner {
        let Some(&u) = owner.get(&(b, a)) else { continue };
        let (fa, fb) = (face_of[t], face_of[u]);
        if fa >= fb || dot(faces[fa].n, faces[fb].n) > (25f64).to_radians().cos() {
            continue;
        }
        let far = m.tri[u].iter().copied().find(|&i| i != a && i != b).unwrap_or(a);
        let convex = dot(sub(m.pos[far as usize], m.pos[a as usize]), faces[fa].n) < 0.0;
        runs.entry((fa, fb)).or_default().push((m.pos[a as usize], m.pos[b as usize], convex));
    }
    let mut edges = vec![];
    let mut pairs: Vec<_> = runs.into_iter().collect();
    pairs.sort_by_key(|(k, _)| *k);
    for ((fa, fb), mut segs) in pairs {
        // The hash map gives the pieces in any order; sort them so the same
        // text always makes the same solid.
        segs.sort_by(|x, y| x.0.iter().chain(&x.1).zip(y.0.iter().chain(&y.1)).map(|(a, b)| a.total_cmp(b)).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal));
        // Two planes meet on one line: join the pieces into stretches along it,
        // keeping outward and inward stretches apart.
        let dir = norm(cross(faces[fa].n, faces[fb].n));
        let origin = segs[0].0;
        let mut spans: Vec<(f64, f64, bool)> = segs.iter().map(|(p, q, c)| {
            let (s, t) = (dot(sub(*p, origin), dir), dot(sub(*q, origin), dir));
            (s.min(t), s.max(t), *c)
        }).collect();
        spans.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.total_cmp(&y.1)));
        let mut merged: Vec<(f64, f64, bool)> = vec![];
        for s in spans {
            match merged.last_mut() {
                Some(l) if s.0 <= l.1 + tol && s.2 == l.2 => l.1 = l.1.max(s.1),
                _ => merged.push(s),
            }
        }
        for (s, t, convex) in merged {
            edges.push(Edge { a: add(origin, mul(dir, s)), b: add(origin, mul(dir, t)), faces: [fa, fb], convex });
        }
    }
    Ok(Solid { mesh: m, faces, edges })
}

impl Solid {
    /// The outermost face(s) facing `d`.
    pub fn faces_toward(&self, d: V3) -> Vec<usize> {
        let facing: Vec<usize> = (0..self.faces.len()).filter(|&f| dot(self.faces[f].n, d) > 1.0 - 1e-6).collect();
        let most = facing.iter().map(|&f| self.faces[f].w).fold(f64::MIN, f64::max);
        let tol = 1e-9 * (1.0 + most.abs());
        facing.into_iter().filter(|&f| self.faces[f].w >= most - tol).collect()
    }

    fn face_extent(&self, f: usize, from: V3, u: V3) -> f64 {
        self.faces[f].tris.iter().flat_map(|&t| self.mesh.tri[t]).map(|i| dot(sub(self.mesh.pos[i as usize], from), u)).fold(0.0, f64::max)
    }
}

/// What a line picked, in words, for problems and reports.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    All,
    Vertical,
    Horizontal,
    /// Edges of these faces (one word: the edges around that face; two: the edges between them).
    Of(Vec<&'static str>),
}

/// Reads a picking phrase: `all edges`, `the vertical edges`, `the top edges`,
/// `the edges of the top face`, `the top front edge`.
pub fn parse(words: &[&str]) -> Result<Pick, String> {
    let words: Vec<&str> = words.iter().copied().filter(|w| !matches!(*w, "the" | "of" | "face" | "faces" | "edge" | "edges")).collect();
    let names = ["top", "bottom", "front", "back", "left", "right"];
    match words.as_slice() {
        ["all"] => Ok(Pick::All),
        ["vertical"] => Ok(Pick::Vertical),
        ["horizontal"] => Ok(Pick::Horizontal),
        ws if !ws.is_empty() && ws.len() <= 2 && ws.iter().all(|w| names.contains(w)) => Ok(Pick::Of(ws.iter().map(|w| *names.iter().find(|n| *n == w).unwrap()).collect())),
        [] => Err("say which edges: all, vertical, horizontal, or the edges of a face (top, bottom, front, back, left, right)".into()),
        other => Err(format!("'{}' doesn't name edges; use all, vertical, horizontal, top, bottom, front, back, left or right", other.join(" "))),
    }
}

pub fn select(s: &Solid, pick: &Pick) -> Vec<usize> {
    let z = [0.0, 0.0, 1.0];
    (0..s.edges.len())
        .filter(|&i| {
            let e = &s.edges[i];
            let d = norm(sub(e.b, e.a));
            match pick {
                Pick::All => true,
                Pick::Vertical => dot(d, z).abs() > 1.0 - 1e-6,
                Pick::Horizontal => dot(d, z).abs() < 1e-6,
                Pick::Of(names) => {
                    let sets: Vec<Vec<usize>> = names.iter().map(|w| s.faces_toward(direction(w).unwrap())).collect();
                    match sets.as_slice() {
                        [one] => e.faces.iter().any(|f| one.contains(f)),
                        [a, b] => (a.contains(&e.faces[0]) && b.contains(&e.faces[1])) || (a.contains(&e.faces[1]) && b.contains(&e.faces[0])),
                        _ => false,
                    }
                }
            }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Round,
    Chamfer,
}

fn push(out: &mut Vec<Poly>, v: Vec<V3>) {
    if let Some(p) = Poly::new(v) {
        out.push(p);
    }
}

/// The piece to cut away along one edge.
fn cutter(s: &Solid, e: &Edge, size: f64, kind: Kind, arc: usize) -> Result<Vec<Poly>, String> {
    let (na, nb) = (s.faces[e.faces[0]].n, s.faces[e.faces[1]].n);
    let dir = norm(sub(e.b, e.a));
    // Into each face, square to the edge.
    let into = |n: V3, other: V3| {
        let u = norm(cross(n, dir));
        if dot(u, other) > 0.0 { mul(u, -1.0) } else { u }
    };
    let (u, v) = (into(na, nb), into(nb, na));
    let theta = dot(u, v).clamp(-1.0, 1.0).acos(); // the inside angle between the faces
    let d = match kind {
        Kind::Round => size / (theta / 2.0).tan(),
        Kind::Chamfer => size,
    };
    for (f, w) in [(e.faces[0], u), (e.faces[1], v)] {
        let room = s.face_extent(f, e.a, w);
        if d >= room * 0.5 - 1e-9 * (1.0 + room) {
            return Err(format!("{size} is too big for an edge whose face is only {room:.3} across (keep it under {:.3})", room * 0.5 * size / d));
        }
    }
    let e_out = (size * 0.05).max(1e-6);
    let (ta, tb) = (mul(u, d), mul(v, d));
    // The outline square to the edge, relative to a point on the edge.
    let mut ring: Vec<V3> = vec![ta, add(ta, mul(na, e_out)), add(mul(na, e_out), mul(nb, e_out)), add(tb, mul(nb, e_out)), tb];
    if kind == Kind::Round {
        let c = sub(ta, mul(na, size));
        // From where the circle touches face B back to face A, the short way.
        for k in 1..arc {
            let t = k as f64 / arc as f64;
            let ang = (dot(nb, na)).clamp(-1.0, 1.0).acos();
            let q = add(mul(nb, ((1.0 - t) * ang).sin()), mul(na, (t * ang).sin()));
            ring.push(add(c, mul(q, size / ang.sin())));
        }
    }
    // Wind the outline counter-clockwise seen from the edge's far end, so
    // the sides and both end caps all face out.
    let x = norm(cross(dir, if dir[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }));
    let y = cross(dir, x);
    if crate::flat::area(&ring.iter().map(|r| [dot(*r, x), dot(*r, y)]).collect::<Vec<_>>()) < 0.0 {
        ring.reverse();
    }
    let flat: Vec<[f64; 2]> = ring.iter().map(|r| [dot(*r, x), dot(*r, y)]).collect();
    let (p0, p1) = (sub(e.a, mul(dir, e_out)), add(e.b, mul(dir, e_out)));
    let lo: Vec<V3> = ring.iter().map(|r| add(p0, *r)).collect();
    let hi: Vec<V3> = ring.iter().map(|r| add(p1, *r)).collect();
    let mut out = vec![];
    let n = ring.len();
    for i in 0..n {
        let j = (i + 1) % n;
        push(&mut out, vec![lo[i], lo[j], hi[j], hi[i]]);
    }
    for [a, b, c] in crate::more::fill(&flat, &[]).ok_or("an edge cutter could not be filled")? {
        push(&mut out, vec![lo[c], lo[b], lo[a]]);
        push(&mut out, vec![hi[a], hi[b], hi[c]]);
    }
    if csg::volume(&out) < 0.0 {
        for p in &mut out {
            p.flip();
        }
    }
    Ok(out)
}

/// Rounds (or chamfers) the picked edges by `size`. Inside corners are
/// left sharp (rounding them would add material); if every picked edge is
/// an inside corner, that is a problem.
pub fn round(body: Vec<Poly>, pick: &Pick, size: f64, kind: Kind, arc: usize, eps: f64) -> Result<(Vec<Poly>, usize), String> {
    let s = read(&body, eps * 10.0)?;
    let picked = select(&s, pick);
    if picked.is_empty() {
        return Err("no edges match".into());
    }
    let outward: Vec<usize> = picked.iter().copied().filter(|&i| s.edges[i].convex).collect();
    if outward.is_empty() {
        return Err("every picked edge is an inside corner, and inside corners can't be rounded yet".into());
    }
    let mut cut: Vec<Poly> = vec![];
    for i in &outward {
        let c = cutter(&s, &s.edges[*i], size, kind, arc)?;
        cut = csg::union(cut, c, eps);
    }
    Ok((csg::subtract(body, cut, eps), outward.len()))
}
