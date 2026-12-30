//! Polygons to an indexed triangle mesh, and the checks a solid must pass.
//!
//! Booleans leave T-junctions: a corner of one polygon sitting in the middle
//! of a neighbour's edge. Left alone those are cracks. [`weld`] merges
//! points closer than the tolerance, puts every point that lies on an edge
//! into that edge, and triangulates each polygon without slivers, so a
//! closed solid becomes a closed mesh.

use crate::csg::Poly;
use crate::geom::{add, cross, dot, len, mul, sub, V3};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TriMesh {
    pub pos: Vec<V3>,
    pub tri: Vec<[u32; 3]>,
}

/// A normal for each corner of each triangle: the face's own normal, or for a
/// smooth part the area-weighted average of the faces around the point that
/// bend less than `crease` degrees from it (so sharp edges stay sharp).
pub fn corner_normals(m: &TriMesh, smooth: bool, crease: f64) -> Vec<[V3; 3]> {
    use crate::geom::{add, cross, dot, len, norm, sub};
    let face: Vec<V3> = m.tri.iter().map(|t| cross(sub(m.pos[t[1] as usize], m.pos[t[0] as usize]), sub(m.pos[t[2] as usize], m.pos[t[0] as usize]))).collect();
    if !smooth {
        return face.iter().map(|n| [norm(*n); 3]).collect();
    }
    let mut around: Vec<Vec<usize>> = vec![vec![]; m.pos.len()];
    for (f, t) in m.tri.iter().enumerate() {
        for &v in t {
            around[v as usize].push(f);
        }
    }
    let cos = crease.to_radians().cos();
    m.tri
        .iter()
        .enumerate()
        .map(|(f, t)| {
            let me = norm(face[f]);
            t.map(|v| {
                let mut s = [0.0; 3];
                for &g in &around[v as usize] {
                    let n = face[g];
                    if len(n) > 0.0 && dot(norm(n), me) >= cos {
                        s = add(s, n);
                    }
                }
                if len(s) > 0.0 { norm(s) } else { me }
            })
        })
        .collect()
}

/// Points within `tol` of each other become one.
struct Welder {
    cell: f64,
    tol: f64,
    grid: HashMap<[i64; 3], Vec<u32>>,
    pos: Vec<V3>,
}

impl Welder {
    fn key(&self, p: V3) -> [i64; 3] {
        [(p[0] / self.cell).floor() as i64, (p[1] / self.cell).floor() as i64, (p[2] / self.cell).floor() as i64]
    }

    fn id(&mut self, p: V3) -> u32 {
        let k = self.key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(ids) = self.grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) {
                        for &i in ids {
                            if len(sub(self.pos[i as usize], p)) <= self.tol {
                                return i;
                            }
                        }
                    }
                }
            }
        }
        let i = self.pos.len() as u32;
        self.pos.push(p);
        self.grid.entry(k).or_default().push(i);
        i
    }
}

/// Every point strictly inside the segment a-b (within `tol` of it), in order from a.
fn on_edge(a: V3, b: V3, pos: &[V3], grid: &HashMap<[i64; 3], Vec<u32>>, cell: f64, tol: f64, ia: u32, ib: u32) -> Vec<u32> {
    let lo = [a[0].min(b[0]) - tol, a[1].min(b[1]) - tol, a[2].min(b[2]) - tol];
    let hi = [a[0].max(b[0]) + tol, a[1].max(b[1]) + tol, a[2].max(b[2]) + tol];
    let k0 = lo.map(|v| (v / cell).floor() as i64);
    let k1 = hi.map(|v| (v / cell).floor() as i64);
    let d = sub(b, a);
    let l2 = dot(d, d);
    if l2 <= 0.0 {
        return vec![];
    }
    let mut found: Vec<(f64, u32)> = vec![];
    let span = (k1[0] - k0[0] + 1) * (k1[1] - k0[1] + 1) * (k1[2] - k0[2] + 1);
    let mut test = |i: u32| {
        if i == ia || i == ib {
            return;
        }
        let p = pos[i as usize];
        let t = dot(sub(p, a), d) / l2;
        let lt = tol / l2.sqrt();
        if t <= lt || t >= 1.0 - lt {
            return;
        }
        if len(sub(p, add(a, mul(d, t)))) <= tol {
            found.push((t, i));
        }
    };
    if span > 4096 {
        // A long edge over a fine grid: look at every point instead.
        for i in 0..pos.len() as u32 {
            test(i);
        }
    } else {
        for x in k0[0]..=k1[0] {
            for y in k0[1]..=k1[1] {
                for z in k0[2]..=k1[2] {
                    if let Some(ids) = grid.get(&[x, y, z]) {
                        for &i in ids {
                            test(i);
                        }
                    }
                }
            }
        }
    }
    found.sort_by(|x, y| x.0.total_cmp(&y.0));
    found.dedup_by_key(|x| x.1);
    found.into_iter().map(|x| x.1).collect()
}

/// Polygons to a mesh with shared points, T-junctions mended.
pub fn weld(polys: &[Poly], tol: f64) -> TriMesh {
    weld_planes(polys, tol).0
}

/// [`weld`], also giving each triangle's plane (normal, offset).
pub fn weld_planes(polys: &[Poly], tol: f64) -> (TriMesh, Vec<(V3, f64)>) {
    weld_planes_with(polys, tol, true)
}

/// [`weld`] without splitting edges at points that lie on them: for a model
/// brought in, whose triangles already share their points, and whose
/// separate pieces may pass through each other (a point of one piece lying
/// on an edge of another is not a crack to mend).
pub fn weld_plain(polys: &[Poly], tol: f64) -> TriMesh {
    weld_planes_with(polys, tol, false).0
}

/// [`weld_planes`], choosing whether T-junctions (points on other faces'
/// edges, as booleans leave them) are mended.
pub fn weld_planes_with(polys: &[Poly], tol: f64, mend: bool) -> (TriMesh, Vec<(V3, f64)>) {
    let cell = (tol * 64.0).max(1e-12);
    let mut w = Welder { cell, tol, grid: HashMap::new(), pos: vec![] };
    let mut faces: Vec<(Vec<u32>, V3, f64)> = vec![];
    for p in polys {
        let mut ids: Vec<u32> = p.v.iter().map(|v| w.id(*v)).collect();
        ids.dedup();
        while ids.len() > 1 && ids.first() == ids.last() {
            ids.pop();
        }
        if ids.len() >= 3 {
            faces.push((ids, p.plane.n, p.plane.w));
        }
    }
    let pos = w.pos;
    // A coarser grid for the edge search.
    let ecell = {
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in &pos {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let diag = if pos.is_empty() { 1.0 } else { len(sub(hi, lo)) };
        (diag / (pos.len() as f64).cbrt().max(1.0)).max(tol * 4.0).max(1e-12)
    };
    let mut egrid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    for (i, p) in pos.iter().enumerate() {
        egrid.entry(p.map(|v| (v / ecell).floor() as i64)).or_default().push(i as u32);
    }
    let mut cache: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    let mut out = TriMesh { pos, tri: vec![] };
    let mut planes = vec![];
    for (ids, n, pw) in faces {
        let mut ring = vec![];
        let mut extra = false;
        for k in 0..ids.len() {
            let (a, b) = (ids[k], ids[(k + 1) % ids.len()]);
            ring.push(a);
            let key = (a.min(b), a.max(b));
            let mid = if mend { cache.entry(key).or_insert_with(|| on_edge(out.pos[key.0 as usize], out.pos[key.1 as usize], &out.pos, &egrid, ecell, tol, key.0, key.1)).clone() } else { vec![] };
            if !mid.is_empty() {
                extra = true;
                if a == key.0 {
                    ring.extend(mid);
                } else {
                    ring.extend(mid.into_iter().rev());
                }
            }
        }
        let before = out.tri.len();
        triangulate(&mut out, &ring, n, extra);
        planes.extend(std::iter::repeat((n, pw)).take(out.tri.len() - before));
    }
    (out, planes)
}

/// A convex ring of points (maybe with extra points along its edges) to
/// triangles. With extra points a fan from the middle avoids flat slivers.
fn triangulate(m: &mut TriMesh, ring: &[u32], n: V3, extra: bool) {
    if ring.len() < 3 {
        return;
    }
    if ring.len() == 3 {
        m.tri.push([ring[0], ring[1], ring[2]]);
        return;
    }
    if !extra && corners_only(m, ring) {
        for i in 1..ring.len() - 1 {
            m.tri.push([ring[0], ring[i], ring[i + 1]]);
        }
        return;
    }
    let c = ring.iter().fold([0.0; 3], |s, &i| add(s, m.pos[i as usize]));
    let c = mul(c, 1.0 / ring.len() as f64);
    let ci = m.pos.len() as u32;
    m.pos.push(c);
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        let t = cross(sub(m.pos[a as usize], c), sub(m.pos[b as usize], c));
        if dot(t, n) > 0.0 {
            m.tri.push([ci, a, b]);
        }
    }
}

fn corners_only(m: &TriMesh, ring: &[u32]) -> bool {
    let n = ring.len();
    (0..n).all(|k| {
        let (a, b, c) = (m.pos[ring[(k + n - 1) % n] as usize], m.pos[ring[k] as usize], m.pos[ring[(k + 1) % n] as usize]);
        let t = cross(sub(b, a), sub(c, b));
        len(t) > 1e-12 * (len(sub(b, a)) * len(sub(c, b))).max(1e-300)
    })
}

/// What the checks found about one part.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Check {
    pub watertight: bool,
    /// Edges with only one face: cracks.
    pub open_edges: usize,
    /// Edges with more than two faces, or two faces facing the same way.
    pub bad_edges: usize,
    /// Separate pieces.
    pub pieces: usize,
    /// Holes through the solid (genus), when watertight.
    pub holes: Option<i64>,
    pub volume: f64,
    pub area: f64,
    pub min: V3,
    pub max: V3,
    pub size: V3,
    pub triangles: usize,
    pub points: usize,
    /// Where the first crack is, to point an agent at it.
    pub first_crack: Option<V3>,
}

pub fn check(m: &TriMesh) -> Check {
    let mut edges: HashMap<(u32, u32), (i32, i32)> = HashMap::new();
    let mut c = Check { min: [f64::MAX; 3], max: [f64::MIN; 3], triangles: m.tri.len(), ..Default::default() };
    let mut used = vec![false; m.pos.len()];
    for t in &m.tri {
        let [a, b, cc] = t.map(|i| m.pos[i as usize]);
        c.volume += dot(a, cross(b, cc)) / 6.0;
        c.area += len(cross(sub(b, a), sub(cc, a))) / 2.0;
        for k in 0..3 {
            let (i, j) = (t[k], t[(k + 1) % 3]);
            used[i as usize] = true;
            let e = edges.entry((i.min(j), i.max(j))).or_insert((0, 0));
            if i < j {
                e.0 += 1;
            } else {
                e.1 += 1;
            }
        }
    }
    for (i, p) in m.pos.iter().enumerate() {
        if used[i] {
            c.points += 1;
            for k in 0..3 {
                c.min[k] = c.min[k].min(p[k]);
                c.max[k] = c.max[k].max(p[k]);
            }
        }
    }
    if c.points == 0 {
        c.min = [0.0; 3];
        c.max = [0.0; 3];
    }
    c.size = sub(c.max, c.min);
    for (&(i, _), &(f, b)) in &edges {
        if f + b == 1 {
            c.open_edges += 1;
            if c.first_crack.is_none() {
                c.first_crack = Some(m.pos[i as usize]);
            }
        } else if f != 1 || b != 1 {
            c.bad_edges += 1;
        }
    }
    // Pieces: faces joined through shared edges.
    let mut parent: Vec<usize> = (0..m.pos.len()).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for t in &m.tri {
        let a = find(&mut parent, t[0] as usize);
        for &o in &t[1..] {
            let b = find(&mut parent, o as usize);
            parent[b] = a;
        }
    }
    let mut roots = std::collections::HashSet::new();
    for (i, u) in used.iter().enumerate() {
        if *u {
            roots.insert(find(&mut parent, i));
        }
    }
    c.pieces = roots.len();
    c.watertight = c.open_edges == 0 && c.bad_edges == 0 && !m.tri.is_empty() && c.volume > 0.0;
    if c.watertight {
        let chi = c.points as i64 - edges.len() as i64 + m.tri.len() as i64;
        c.holes = Some((2 * c.pieces as i64 - chi) / 2);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{csg, prims};

    #[test]
    fn box_is_watertight() {
        let c = check(&weld(&prims::block([1.0, 2.0, 3.0]), 1e-9));
        assert!(c.watertight, "{c:?}");
        assert_eq!(c.holes, Some(0));
        assert!((c.volume - 6.0).abs() < 1e-9);
    }

    #[test]
    fn boolean_t_junctions_are_mended() {
        let a = prims::block([2.0, 2.0, 2.0]);
        let b: Vec<_> = prims::block([1.0, 1.0, 1.0]).iter().filter_map(|p| p.transformed(&crate::geom::Xf::move_by([1.0, 0.3, 0.2]))).collect();
        let u = csg::union(a, b, 1e-9);
        let c = check(&weld(&u, 1e-7));
        assert!(c.watertight, "{c:?}");
        assert_eq!(c.pieces, 1);
    }

    #[test]
    fn hole_counts_as_genus_one() {
        let plate = prims::block([10.0, 10.0, 1.0]);
        let pin = prims::cylinder(1.0, 1.0, 3.0, 32);
        let c = check(&weld(&csg::subtract(plate, pin, 1e-9), 1e-7));
        assert!(c.watertight, "{c:?}");
        assert_eq!(c.holes, Some(1));
    }

    #[test]
    fn open_box_is_caught() {
        let mut faces = prims::block([1.0, 1.0, 1.0]);
        faces.pop();
        let c = check(&weld(&faces, 1e-9));
        assert!(!c.watertight);
        assert_eq!(c.open_edges, 4);
        assert!(c.first_crack.is_some());
    }
}
