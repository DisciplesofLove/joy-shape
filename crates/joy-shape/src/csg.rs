//! Solids as sets of convex planar polygons, and the three booleans on a
//! binary space partition (BSP) tree.
//!
//! A solid is closed and its polygons wind counter-clockwise seen from
//! outside. Each tree node splits space by one plane; booleans clip each
//! solid's polygons by the other's tree. Trees live in an arena and are
//! walked with explicit stacks, so a deep tree can't overflow the stack.
//! Split pieces keep their parent's exact plane, so planes never drift.
//!
//! The output of a boolean has T-junctions (a vertex of one polygon in the
//! middle of a neighbour's edge); `mesh::weld` mends those into a
//! watertight triangle mesh.

use crate::geom::{cross, dot, lerp, norm, sub, Xf, V3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub n: V3,
    pub w: f64,
}

impl Plane {
    fn flip(self) -> Plane {
        Plane { n: [-self.n[0], -self.n[1], -self.n[2]], w: -self.w }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Poly {
    pub v: Vec<V3>,
    pub plane: Plane,
}

impl Poly {
    /// A polygon from its points (counter-clockwise from outside). `None`
    /// when the points have no area.
    pub fn new(v: Vec<V3>) -> Option<Poly> {
        if v.len() < 3 {
            return None;
        }
        // Newell's normal: steady for any planar polygon.
        let mut n = [0.0; 3];
        for i in 0..v.len() {
            let a = v[i];
            let b = v[(i + 1) % v.len()];
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let l = dot(n, n).sqrt();
        if l < 1e-18 {
            return None;
        }
        let n = norm(n);
        let c = v.iter().fold([0.0; 3], |s, p| crate::geom::add(s, *p));
        let c = crate::geom::mul(c, 1.0 / v.len() as f64);
        Some(Poly { plane: Plane { n, w: dot(n, c) }, v })
    }

    pub fn flip(&mut self) {
        self.v.reverse();
        self.plane = self.plane.flip();
    }

    pub fn transformed(&self, m: &Xf) -> Option<Poly> {
        let mut v: Vec<V3> = self.v.iter().map(|p| m.point(*p)).collect();
        if m.flips() {
            v.reverse();
        }
        Poly::new(v)
    }
}

/// Signed volume enclosed by the polygons (positive when they face out).
pub fn volume(polys: &[Poly]) -> f64 {
    let mut s = 0.0;
    for p in polys {
        for i in 1..p.v.len().saturating_sub(1) {
            s += dot(p.v[0], cross(p.v[i], p.v[i + 1]));
        }
    }
    s / 6.0
}

const COPLANAR: u8 = 0;
const FRONT: u8 = 1;
const BACK: u8 = 2;
const SPANNING: u8 = 3;

struct Sorted {
    co_front: Vec<Poly>,
    co_back: Vec<Poly>,
    front: Vec<Poly>,
    back: Vec<Poly>,
}

impl Sorted {
    fn new() -> Sorted {
        Sorted { co_front: vec![], co_back: vec![], front: vec![], back: vec![] }
    }
}

fn split(plane: Plane, p: Poly, eps: f64, out: &mut Sorted) {
    let mut kind = 0u8;
    let mut kinds = Vec::with_capacity(p.v.len());
    for v in &p.v {
        let t = dot(plane.n, *v) - plane.w;
        let k = if t < -eps {
            BACK
        } else if t > eps {
            FRONT
        } else {
            COPLANAR
        };
        kind |= k;
        kinds.push(k);
    }
    match kind {
        COPLANAR => {
            if dot(plane.n, p.plane.n) > 0.0 {
                out.co_front.push(p)
            } else {
                out.co_back.push(p)
            }
        }
        FRONT => out.front.push(p),
        BACK => out.back.push(p),
        _ => {
            let (mut f, mut b) = (Vec::new(), Vec::new());
            let n = p.v.len();
            for i in 0..n {
                let j = (i + 1) % n;
                let (ki, kj) = (kinds[i], kinds[j]);
                let (vi, vj) = (p.v[i], p.v[j]);
                if ki != BACK {
                    f.push(vi);
                }
                if ki != FRONT {
                    b.push(vi);
                }
                if (ki | kj) == SPANNING {
                    let t = (plane.w - dot(plane.n, vi)) / dot(plane.n, sub(vj, vi));
                    let v = lerp(vi, vj, t);
                    f.push(v);
                    b.push(v);
                }
            }
            if f.len() >= 3 {
                out.front.push(Poly { v: f, plane: p.plane });
            }
            if b.len() >= 3 {
                out.back.push(Poly { v: b, plane: p.plane });
            }
        }
    }
}

#[derive(Default)]
struct Node {
    plane: Option<Plane>,
    front: Option<usize>,
    back: Option<usize>,
    polys: Vec<Poly>,
}

struct Tree {
    nodes: Vec<Node>,
    eps: f64,
}

impl Tree {
    fn new(polys: Vec<Poly>, eps: f64) -> Tree {
        let mut t = Tree { nodes: vec![Node::default()], eps };
        t.build(polys);
        t
    }

    fn build(&mut self, polys: Vec<Poly>) {
        let mut stack = vec![(0usize, polys)];
        while let Some((at, polys)) = stack.pop() {
            if polys.is_empty() {
                continue;
            }
            let plane = *self.nodes[at].plane.get_or_insert(polys[0].plane);
            let mut s = Sorted::new();
            for p in polys {
                split(plane, p, self.eps, &mut s);
            }
            let node = &mut self.nodes[at];
            node.polys.extend(s.co_front);
            node.polys.extend(s.co_back);
            if !s.front.is_empty() {
                let i = match self.nodes[at].front {
                    Some(i) => i,
                    None => {
                        self.nodes.push(Node::default());
                        let i = self.nodes.len() - 1;
                        self.nodes[at].front = Some(i);
                        i
                    }
                };
                stack.push((i, s.front));
            }
            if !s.back.is_empty() {
                let i = match self.nodes[at].back {
                    Some(i) => i,
                    None => {
                        self.nodes.push(Node::default());
                        let i = self.nodes.len() - 1;
                        self.nodes[at].back = Some(i);
                        i
                    }
                };
                stack.push((i, s.back));
            }
        }
    }

    /// Solid becomes its complement.
    fn invert(&mut self) {
        for n in &mut self.nodes {
            for p in &mut n.polys {
                p.flip();
            }
            n.plane = n.plane.map(Plane::flip);
            std::mem::swap(&mut n.front, &mut n.back);
        }
    }

    /// The parts of `polys` outside this solid.
    fn clip(&self, polys: Vec<Poly>) -> Vec<Poly> {
        let mut kept = Vec::new();
        let mut stack = vec![(0usize, polys)];
        while let Some((at, polys)) = stack.pop() {
            let node = &self.nodes[at];
            let Some(plane) = node.plane else {
                kept.extend(polys);
                continue;
            };
            let mut s = Sorted::new();
            for p in polys {
                split(plane, p, self.eps, &mut s);
            }
            let mut f = s.front;
            f.extend(s.co_front);
            let mut b = s.back;
            b.extend(s.co_back);
            match node.front {
                Some(i) => stack.push((i, f)),
                None => kept.extend(f),
            }
            if let Some(i) = node.back {
                stack.push((i, b));
            }
        }
        kept
    }
}

// The booleans follow the classic BSP sequence, with two changes that
// give the same solid in far fewer pieces:
// - the output polygons are the original ones, split only by the other
//   solid's planes (a tree's own splitting stays inside the tree, where it
//   only answers "inside or outside?");
// - polygons wholly outside the other solid's box skip clipping.

type Bounds = ([f64; 3], [f64; 3]);

fn bounds(p: &[Poly], pad: f64) -> Bounds {
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for q in p {
        for v in &q.v {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k] - pad);
                hi[k] = hi[k].max(v[k] + pad);
            }
        }
    }
    (lo, hi)
}

fn touches(q: &Poly, b: &Bounds) -> bool {
    (0..3).all(|k| q.v.iter().any(|v| v[k] >= b.0[k]) && q.v.iter().any(|v| v[k] <= b.1[k]))
}

/// Polygons near the box, and those clear of it.
fn near(p: Vec<Poly>, b: &Bounds) -> (Vec<Poly>, Vec<Poly>) {
    p.into_iter().partition(|q| touches(q, b))
}

fn flipped(mut p: Vec<Poly>) -> Vec<Poly> {
    for q in &mut p {
        q.flip();
    }
    p
}

pub fn union(a: Vec<Poly>, b: Vec<Poly>, eps: f64) -> Vec<Poly> {
    if a.is_empty() {
        return b;
    }
    if b.is_empty() {
        return a;
    }
    let (ba, bb) = (bounds(&a, 10.0 * eps), bounds(&b, 10.0 * eps));
    let ta = Tree::new(a.clone(), eps);
    let tb = Tree::new(b.clone(), eps);
    let (an, mut out) = near(a, &bb);
    let (bn, bf) = near(b, &ba);
    out.extend(tb.clip(an));
    out.extend(flipped(ta.clip(flipped(ta.clip(bn)))));
    out.extend(bf);
    out
}

pub fn subtract(a: Vec<Poly>, b: Vec<Poly>, eps: f64) -> Vec<Poly> {
    if a.is_empty() || b.is_empty() {
        return a;
    }
    let (ba, bb) = (bounds(&a, 10.0 * eps), bounds(&b, 10.0 * eps));
    let (an, mut out) = near(a, &bb);
    if an.is_empty() {
        return out;
    }
    let (bn, _) = near(b.clone(), &ba);
    let mut ta = Tree::new(an.iter().cloned().chain(out.iter().cloned()).collect(), eps);
    let tb = Tree::new(b, eps);
    out.extend(flipped(tb.clip(flipped(an))));
    ta.invert();
    out.extend(ta.clip(flipped(ta.clip(bn))));
    out
}

pub fn intersect(a: Vec<Poly>, b: Vec<Poly>, eps: f64) -> Vec<Poly> {
    if a.is_empty() || b.is_empty() {
        return vec![];
    }
    let (ba, bb) = (bounds(&a, 10.0 * eps), bounds(&b, 10.0 * eps));
    let mut ta = Tree::new(a.clone(), eps);
    let mut tb = Tree::new(b.clone(), eps);
    let (an, _) = near(a, &bb);
    let (bn, _) = near(b, &ba);
    ta.invert();
    tb.invert();
    let mut out = flipped(tb.clip(flipped(an)));
    out.extend(flipped(ta.clip(flipped(ta.clip(bn)))));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prims;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6 * b.abs().max(1.0)
    }

    #[test]
    fn cube_volume() {
        assert!(close(volume(&prims::block([2.0, 3.0, 4.0])), 24.0));
    }

    #[test]
    fn booleans_of_two_cubes() {
        let a = prims::block([2.0, 2.0, 2.0]);
        let b: Vec<Poly> = prims::block([2.0, 2.0, 2.0]).iter().filter_map(|p| p.transformed(&Xf::move_by([1.0, 0.0, 0.0]))).collect();
        assert!(close(volume(&union(a.clone(), b.clone(), 1e-9)), 12.0));
        assert!(close(volume(&subtract(a.clone(), b.clone(), 1e-9)), 4.0));
        assert!(close(volume(&intersect(a, b, 1e-9)), 4.0));
    }

    #[test]
    fn hole_through_plate() {
        let plate = prims::block([10.0, 10.0, 1.0]);
        let pin = prims::cylinder(1.0, 1.0, 4.0, 64);
        let v = volume(&subtract(plate, pin.clone(), 1e-9));
        let hole = volume(&prims::cylinder(1.0, 1.0, 1.0, 64));
        assert!(close(v, 100.0 - hole), "{v}");
    }
}
