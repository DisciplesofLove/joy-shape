//! Soft shapes: smooth blends, organic shapes, bends, twists and softened
//! edges, made from signed distance fields and turned into closed meshes.
//!
//! A soft part is a tree of distance functions ([`Sdf`]): negative inside,
//! positive outside, zero on the surface. Shapes are combined with smooth
//! minimum and maximum, so two shapes can melt into each other ("blend").
//! The finished field is sampled on a grid, its zero surface is cut out with
//! marching tetrahedra (every cube split into six tetrahedra the same way,
//! so neighbouring cubes always agree and the surface has no cracks), and
//! the result is thinned to a triangle budget by edge collapses guided by
//! quadric error, refusing any collapse that would break the closed
//! surface. See docs/SOFT.md for the methods, the papers they come from
//! and the limits.

use crate::csg::Poly;
use crate::geom::{add, cross, dot, len, mul, sub, Xf, V3};
use std::collections::{BinaryHeap, HashMap};

/// A distance field node.
#[derive(Clone, Debug)]
pub enum Sdf {
    /// A box of half sizes, its edges rounded by `round` (0 for sharp).
    Block {
        half: V3,
        round: f64,
    },
    /// A box whose vertical edges only are rounded.
    BlockVertical {
        half: V3,
        round: f64,
    },
    /// Cylinder, frustum or cone along z, centred: bottom and top radius, half height.
    Cone {
        r1: f64,
        r2: f64,
        h: f64,
    },
    Sphere {
        r: f64,
    },
    /// Half sizes on x, y and z.
    Ellipsoid {
        r: V3,
    },
    Torus {
        big: f64,
        tube: f64,
    },
    /// A cone with round ends from `a` (radius `ra`) to `b` (radius `rb`); a capsule when they're equal.
    RoundCone {
        a: V3,
        b: V3,
        ra: f64,
        rb: f64,
    },
    /// A 2D outline (x, y) pushed up `h`, centred on z.
    Prism {
        outline: Vec<[f64; 2]>,
        h: f64,
    },
    /// A 2D outline of (distance from the z axis, height) spun around z.
    Revolve {
        outline: Vec<[f64; 2]>,
    },
    Union(Box<Sdf>, Box<Sdf>, f64),
    Subtract(Box<Sdf>, Box<Sdf>, f64),
    Intersect(Box<Sdf>, Box<Sdf>, f64),
    /// A child moved by `fwd`; `inv` takes world points to the child's, `k` scales distances back.
    Moved {
        fwd: Xf,
        inv: Xf,
        k: f64,
        child: Box<Sdf>,
    },
    /// Bent into an arc in the x-z plane: `angle` radians over the child's length along x.
    Bend {
        angle: f64,
        len: f64,
        child: Box<Sdf>,
    },
    /// Twisted around z: `angle` radians over the child's height.
    Twist {
        angle: f64,
        height: f64,
        child: Box<Sdf>,
    },
    /// A wall `t` thick inside the child's surface; open at the top when `open_top`.
    Shell {
        t: f64,
        open_top: bool,
        child: Box<Sdf>,
    },
    /// A sampled field (from softening), read with trilinear interpolation.
    Grid(Box<Grid>),
}

/// Values on a regular grid of points.
#[derive(Clone, Debug)]
pub struct Grid {
    pub lo: V3,
    pub cell: f64,
    pub n: [usize; 3],
    pub v: Vec<f64>,
}

impl Grid {
    fn at(&self, i: usize, j: usize, k: usize) -> f64 {
        self.v[(k * self.n[1] + j) * self.n[0] + i]
    }

    fn sample(&self, p: V3) -> f64 {
        let mut idx = [0usize; 3];
        let mut t = [0.0; 3];
        let mut outside = 0.0f64;
        for a in 0..3 {
            let g = (p[a] - self.lo[a]) / self.cell;
            let max = (self.n[a] - 1) as f64;
            let c = g.clamp(0.0, max);
            outside = outside.max((g - c).abs() * self.cell);
            let i = (c.floor() as usize).min(self.n[a] - 2);
            idx[a] = i;
            t[a] = c - i as f64;
        }
        let [i, j, k] = idx;
        let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
        let c00 = lerp(self.at(i, j, k), self.at(i + 1, j, k), t[0]);
        let c10 = lerp(self.at(i, j + 1, k), self.at(i + 1, j + 1, k), t[0]);
        let c01 = lerp(self.at(i, j, k + 1), self.at(i + 1, j, k + 1), t[0]);
        let c11 = lerp(self.at(i, j + 1, k + 1), self.at(i + 1, j + 1, k + 1), t[0]);
        let v = lerp(lerp(c00, c10, t[1]), lerp(c01, c11, t[1]), t[2]);
        v.max(0.0) + outside + v.min(0.0)
    }
}

/// Smooth minimum (quadratic polynomial): `k` is how far the blend reaches.
pub fn smin(a: f64, b: f64, k: f64) -> f64 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

fn smax(a: f64, b: f64, k: f64) -> f64 {
    -smin(-a, -b, k)
}

/// Signed distance to a closed 2D polygon (any winding).
fn polygon(p: [f64; 2], v: &[[f64; 2]]) -> f64 {
    let n = v.len();
    let d0 = [p[0] - v[0][0], p[1] - v[0][1]];
    let mut d = d0[0] * d0[0] + d0[1] * d0[1];
    let mut s = 1.0;
    let mut j = n - 1;
    for i in 0..n {
        let e = [v[j][0] - v[i][0], v[j][1] - v[i][1]];
        let w = [p[0] - v[i][0], p[1] - v[i][1]];
        let ee = e[0] * e[0] + e[1] * e[1];
        let t = if ee > 0.0 {
            ((w[0] * e[0] + w[1] * e[1]) / ee).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let b = [w[0] - e[0] * t, w[1] - e[1] * t];
        d = d.min(b[0] * b[0] + b[1] * b[1]);
        let c = [p[1] >= v[i][1], p[1] < v[j][1], e[0] * w[1] > e[1] * w[0]];
        if (c[0] && c[1] && c[2]) || (!c[0] && !c[1] && !c[2]) {
            s = -s;
        }
        j = i;
    }
    s * d.sqrt()
}

fn extrude(d2: f64, z: f64, h: f64) -> f64 {
    let w = [d2, z.abs() - h];
    w[0].max(w[1]).min(0.0) + (w[0].max(0.0).powi(2) + w[1].max(0.0).powi(2)).sqrt()
}

fn round_cone(p: V3, a: V3, b: V3, r1: f64, r2: f64) -> f64 {
    let ba = sub(b, a);
    let l2 = dot(ba, ba);
    if l2 < 1e-18 || (r1 - r2).abs() >= l2.sqrt() {
        // One end swallows the other: the bigger ball.
        return if r1 >= r2 {
            len(sub(p, a)) - r1
        } else {
            len(sub(p, b)) - r2
        };
    }
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let pa = sub(p, a);
    let y = dot(pa, ba);
    let z = y - l2;
    let q = sub(mul(pa, l2), mul(ba, y));
    let x2 = dot(q, q);
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = rr.signum() * rr * rr * x2;
    if z.signum() * a2 * z2 > k {
        return (x2 + z2).sqrt() * il2 - r2;
    }
    if y.signum() * a2 * y2 < k {
        return (x2 + y2).sqrt() * il2 - r1;
    }
    ((x2 * a2 * il2).sqrt() + y * rr) * il2 - r1
}

fn capped_cone(p: V3, h: f64, r1: f64, r2: f64) -> f64 {
    let q = [(p[0] * p[0] + p[1] * p[1]).sqrt(), p[2]];
    let k1 = [r2, h];
    let k2 = [r2 - r1, 2.0 * h];
    let ca = [
        q[0] - q[0].min(if q[1] < 0.0 { r1 } else { r2 }),
        q[1].abs() - h,
    ];
    let d2 = |v: [f64; 2]| v[0] * v[0] + v[1] * v[1];
    let t = (((k1[0] - q[0]) * k2[0] + (k1[1] - q[1]) * k2[1]) / d2(k2)).clamp(0.0, 1.0);
    let cb = [q[0] - k1[0] + k2[0] * t, q[1] - k1[1] + k2[1] * t];
    let s = if cb[0] < 0.0 && ca[1] < 0.0 {
        -1.0
    } else {
        1.0
    };
    s * d2(ca).min(d2(cb)).sqrt()
}

impl Sdf {
    pub fn eval(&self, p: V3) -> f64 {
        match self {
            Sdf::Block { half, round } => {
                let q = [
                    p[0].abs() - half[0] + round,
                    p[1].abs() - half[1] + round,
                    p[2].abs() - half[2] + round,
                ];
                len([q[0].max(0.0), q[1].max(0.0), q[2].max(0.0)])
                    + q[0].max(q[1]).max(q[2]).min(0.0)
                    - round
            }
            Sdf::BlockVertical { half, round } => {
                let q = [p[0].abs() - half[0] + round, p[1].abs() - half[1] + round];
                let d2 = (q[0].max(0.0).powi(2) + q[1].max(0.0).powi(2)).sqrt()
                    + q[0].max(q[1]).min(0.0)
                    - round;
                extrude(d2, p[2], half[2])
            }
            Sdf::Cone { r1, r2, h } => capped_cone(p, *h, *r1, *r2),
            Sdf::Sphere { r } => len(p) - r,
            Sdf::Ellipsoid { r } => {
                let k0 = len([p[0] / r[0], p[1] / r[1], p[2] / r[2]]);
                let k1 = len([
                    p[0] / (r[0] * r[0]),
                    p[1] / (r[1] * r[1]),
                    p[2] / (r[2] * r[2]),
                ]);
                if k1 < 1e-12 {
                    -r[0].min(r[1]).min(r[2])
                } else {
                    k0 * (k0 - 1.0) / k1
                }
            }
            Sdf::Torus { big, tube } => {
                let q = [(p[0] * p[0] + p[1] * p[1]).sqrt() - big, p[2]];
                (q[0] * q[0] + q[1] * q[1]).sqrt() - tube
            }
            Sdf::RoundCone { a, b, ra, rb } => round_cone(p, *a, *b, *ra, *rb),
            Sdf::Prism { outline, h } => extrude(polygon([p[0], p[1]], outline), p[2], h / 2.0),
            Sdf::Revolve { outline } => {
                polygon([(p[0] * p[0] + p[1] * p[1]).sqrt(), p[2]], outline)
            }
            Sdf::Union(a, b, k) => smin(a.eval(p), b.eval(p), *k),
            Sdf::Subtract(a, b, k) => smax(a.eval(p), -b.eval(p), *k),
            Sdf::Intersect(a, b, k) => smax(a.eval(p), b.eval(p), *k),
            Sdf::Moved { inv, k, child, .. } => child.eval(inv.point(p)) * k,
            Sdf::Bend {
                angle,
                len: l,
                child,
            } => {
                if angle.abs() < 1e-9 || *l <= 0.0 {
                    return child.eval(p);
                }
                // The child lies along x; bent upward around a centre above it.
                let r = l / angle;
                let (dx, dz) = (p[0], r - p[2]);
                let theta = dx.atan2(dz * r.signum()) * r.signum();
                let local = [r * theta, p[1], r - (dx * dx + dz * dz).sqrt() * r.signum()];
                child.eval(local)
            }
            Sdf::Twist {
                angle,
                height,
                child,
            } => {
                let a = -angle * p[2] / height.max(1e-12);
                let (s, c) = a.sin_cos();
                child.eval([c * p[0] - s * p[1], s * p[0] + c * p[1], p[2]])
            }
            Sdf::Shell { t, open_top, child } => {
                let d = child.eval(p);
                let wall = d.max(-(d + t));
                if *open_top {
                    let (_, hi) = child.bounds();
                    wall.max(p[2] - (hi[2] - t))
                } else {
                    wall
                }
            }
            Sdf::Grid(g) => g.sample(p),
        }
    }

    /// A box that holds the shape (it may be a little bigger).
    pub fn bounds(&self) -> (V3, V3) {
        match self {
            Sdf::Block { half, .. } | Sdf::BlockVertical { half, .. } => {
                ([-half[0], -half[1], -half[2]], *half)
            }
            Sdf::Cone { r1, r2, h } => {
                let r = r1.max(*r2);
                ([-r, -r, -h], [r, r, *h])
            }
            Sdf::Sphere { r } => ([-r; 3], [*r; 3]),
            Sdf::Ellipsoid { r } => ([-r[0], -r[1], -r[2]], *r),
            Sdf::Torus { big, tube } => {
                let r = big + tube;
                ([-r, -r, -tube], [r, r, *tube])
            }
            Sdf::RoundCone { a, b, ra, rb } => {
                let mut lo = [0.0; 3];
                let mut hi = [0.0; 3];
                for i in 0..3 {
                    lo[i] = (a[i] - ra).min(b[i] - rb);
                    hi[i] = (a[i] + ra).max(b[i] + rb);
                }
                (lo, hi)
            }
            Sdf::Prism { outline, h } => {
                let (lo, hi) = box2(outline);
                ([lo[0], lo[1], -h / 2.0], [hi[0], hi[1], h / 2.0])
            }
            Sdf::Revolve { outline } => {
                let (lo, hi) = box2(outline);
                let r = lo[0].abs().max(hi[0].abs());
                ([-r, -r, lo[1]], [r, r, hi[1]])
            }
            Sdf::Union(a, b, k) => {
                let (al, ah) = a.bounds();
                let (bl, bh) = b.bounds();
                let g = k * 0.25;
                (
                    [
                        al[0].min(bl[0]) - g,
                        al[1].min(bl[1]) - g,
                        al[2].min(bl[2]) - g,
                    ],
                    [
                        ah[0].max(bh[0]) + g,
                        ah[1].max(bh[1]) + g,
                        ah[2].max(bh[2]) + g,
                    ],
                )
            }
            Sdf::Subtract(a, _, _) => a.bounds(),
            Sdf::Intersect(a, b, _) => {
                let (al, ah) = a.bounds();
                let (bl, bh) = b.bounds();
                (
                    [al[0].max(bl[0]), al[1].max(bl[1]), al[2].max(bl[2])],
                    [ah[0].min(bh[0]), ah[1].min(bh[1]), ah[2].min(bh[2])],
                )
            }
            Sdf::Moved { fwd, child, .. } => {
                let (lo, hi) = child.bounds();
                corners_box((0..8).map(|i| {
                    fwd.point([
                        if i & 1 == 0 { lo[0] } else { hi[0] },
                        if i & 2 == 0 { lo[1] } else { hi[1] },
                        if i & 4 == 0 { lo[2] } else { hi[2] },
                    ])
                }))
            }
            Sdf::Bend {
                angle,
                len: l,
                child,
            } => {
                let (lo, hi) = child.bounds();
                if angle.abs() < 1e-9 || *l <= 0.0 {
                    return (lo, hi);
                }
                let r = l / angle;
                let mut pts = vec![];
                for i in 0..=16 {
                    for j in 0..=1 {
                        for k in 0..=4 {
                            let x = lo[0] + (hi[0] - lo[0]) * i as f64 / 16.0;
                            let y = if j == 0 { lo[1] } else { hi[1] };
                            let z = lo[2] + (hi[2] - lo[2]) * k as f64 / 4.0;
                            let th = x / r;
                            pts.push([(r - z) * th.sin(), y, r - (r - z) * th.cos()]);
                        }
                    }
                }
                let (lo, hi) = corners_box(pts.into_iter());
                let g = 0.05 * len(sub(hi, lo));
                (sub(lo, [g; 3]), add(hi, [g; 3]))
            }
            Sdf::Twist { child, .. } => {
                let (lo, hi) = child.bounds();
                let r = [lo[0].abs(), hi[0].abs()]
                    .iter()
                    .cloned()
                    .fold(0.0, f64::max)
                    .hypot(
                        [lo[1].abs(), hi[1].abs()]
                            .iter()
                            .cloned()
                            .fold(0.0, f64::max),
                    );
                ([-r, -r, lo[2]], [r, r, hi[2]])
            }
            Sdf::Shell { child, .. } => child.bounds(),
            Sdf::Grid(g) => (
                g.lo,
                [
                    g.lo[0] + g.cell * (g.n[0] - 1) as f64,
                    g.lo[1] + g.cell * (g.n[1] - 1) as f64,
                    g.lo[2] + g.cell * (g.n[2] - 1) as f64,
                ],
            ),
        }
    }

    /// About the size of the thinnest piece, so the grid can be fine enough to keep it.
    pub fn finest(&self) -> f64 {
        match self {
            Sdf::Block { half, .. } | Sdf::BlockVertical { half, .. } => half[0].min(half[1]).min(half[2]),
            Sdf::Cone { r1, r2, h } => r1.max(*r2).min(*h),
            Sdf::Sphere { r } => *r,
            Sdf::Ellipsoid { r } => r[0].min(r[1]).min(r[2]),
            Sdf::Torus { tube, .. } => *tube,
            Sdf::RoundCone { ra, rb, .. } => ra.min(*rb),
            Sdf::Prism { outline, h } => {
                let (lo, hi) = box2(outline);
                (hi[0] - lo[0]).min(hi[1] - lo[1]).min(*h) / 2.0
            }
            Sdf::Revolve { outline } => {
                let (lo, hi) = box2(outline);
                (hi[0] - lo[0]).min(hi[1] - lo[1]) / 2.0
            }
            Sdf::Union(a, b, _) | Sdf::Intersect(a, b, _) => a.finest().min(b.finest()),
            Sdf::Subtract(a, b, _) => a.finest().min(b.finest()),
            Sdf::Moved { child, k, .. } => child.finest() * k,
            Sdf::Bend { child, .. } | Sdf::Twist { child, .. } => child.finest(),
            Sdf::Shell { t, child, .. } => (t / 2.0).min(child.finest()),
            Sdf::Grid(g) => g.cell * 2.0,
        }
    }

    /// The child moved by `m` (any mix of turn, move and scale).
    pub fn moved(self, m: Xf) -> Sdf {
        let inv = m.inverse();
        let rows = (0..3)
            .map(|i| (0..3).map(|j| inv.0[i][j] * inv.0[i][j]).sum::<f64>())
            .sum::<f64>();
        let k = if rows > 0.0 {
            3f64.sqrt() / rows.sqrt()
        } else {
            1.0
        };
        Sdf::Moved {
            fwd: m,
            inv,
            k,
            child: Box::new(self),
        }
    }

    pub fn union(a: Sdf, b: Sdf, k: f64) -> Sdf {
        Sdf::Union(Box::new(a), Box::new(b), k)
    }
}

fn box2(v: &[[f64; 2]]) -> ([f64; 2], [f64; 2]) {
    let mut lo = [f64::MAX; 2];
    let mut hi = [f64::MIN; 2];
    for p in v {
        for a in 0..2 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    (lo, hi)
}

fn corners_box(pts: impl Iterator<Item = V3>) -> (V3, V3) {
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for p in pts {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    (lo, hi)
}

/// A smooth curve through points (Catmull-Rom), `per` points between each pair.
pub fn smooth_path(pts: &[V3], per: usize) -> Vec<V3> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut out = vec![];
    for i in 0..pts.len() - 1 {
        let p0 = if i == 0 {
            sub(mul(pts[0], 2.0), pts[1])
        } else {
            pts[i - 1]
        };
        let (p1, p2) = (pts[i], pts[i + 1]);
        let p3 = if i + 2 < pts.len() {
            pts[i + 2]
        } else {
            sub(mul(pts[i + 1], 2.0), pts[i])
        };
        for s in 0..per {
            let t = s as f64 / per as f64;
            let (t2, t3) = (t * t, t * t * t);
            let mut q = [0.0; 3];
            for a in 0..3 {
                q[a] = 0.5
                    * (2.0 * p1[a]
                        + (-p0[a] + p2[a]) * t
                        + (2.0 * p0[a] - 5.0 * p1[a] + 4.0 * p2[a] - p3[a]) * t2
                        + (-p0[a] + 3.0 * p1[a] - 3.0 * p2[a] + p3[a]) * t3);
            }
            out.push(q);
        }
    }
    out.push(*pts.last().unwrap());
    out
}

/// A tube along a smooth path through `pts`, its radius going from `r0` to `r1`.
pub fn tube(pts: &[V3], r0: f64, r1: f64) -> Sdf {
    let path = smooth_path(pts, 8);
    let mut total = 0.0;
    let mut at = vec![0.0];
    for w in path.windows(2) {
        total += len(sub(w[1], w[0]));
        at.push(total);
    }
    let rad = |s: f64| {
        if total > 0.0 {
            r0 + (r1 - r0) * s / total
        } else {
            r0
        }
    };
    let mut out: Option<Sdf> = None;
    for i in 0..path.len().saturating_sub(1) {
        let piece = Sdf::RoundCone {
            a: path[i],
            b: path[i + 1],
            ra: rad(at[i]),
            rb: rad(at[i + 1]),
        };
        out = Some(match out {
            None => piece,
            Some(o) => Sdf::union(o, piece, 0.0),
        });
    }
    out.unwrap_or(Sdf::Sphere { r: r0 })
}

/// An outline spun around z, with its points on the axis moved just past it,
/// so the axis is inside the solid and not a seam on its surface.
pub fn revolve(outline: &[[f64; 2]]) -> Sdf {
    let wide = outline.iter().map(|p| p[0]).fold(0.0, f64::max).max(1e-9);
    Sdf::Revolve { outline: outline.iter().map(|p| [if p[0] <= wide * 1e-6 { -wide * 0.02 } else { p[0] }, p[1]]).collect() }
}

/// A lathe: a smooth profile of (distance from the axis, height) points, closed along the axis, spun around z.
pub fn lathe(profile: &[[f64; 2]]) -> Sdf {
    let pts: Vec<V3> = profile.iter().map(|p| [p[0].max(0.0), p[1], 0.0]).collect();
    let curve = smooth_path(&pts, 8);
    let mut outline: Vec<[f64; 2]> = curve.iter().map(|p| [p[0].max(0.0), p[1]]).collect();
    let (first, last) = (outline[0], *outline.last().unwrap());
    if last[0] > 0.0 {
        outline.push([0.0, last[1]]);
    }
    if first[0] > 0.0 {
        outline.push([0.0, first[1]]);
    }
    revolve(&outline)
}

/// Samples `f` on a grid that holds `lo..hi` with `pad` cells to spare.
pub fn sample(f: &Sdf, lo: V3, hi: V3, cell: f64, pad: usize) -> Grid {
    let lo = sub(lo, [cell * pad as f64; 3]);
    let n = [0, 1, 2].map(|a| (((hi[a] - lo[a]) / cell).ceil() as usize + pad + 1).max(2));
    let mut v = Vec::with_capacity(n[0] * n[1] * n[2]);
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                v.push(f.eval([
                    lo[0] + i as f64 * cell,
                    lo[1] + j as f64 * cell,
                    lo[2] + k as f64 * cell,
                ]));
            }
        }
    }
    Grid { lo, cell, n, v }
}

/// Softens every edge by about `r`: the field is blurred (Gaussian) on a grid.
pub fn soften(f: &Sdf, r: f64, cell: f64) -> Sdf {
    let (lo, hi) = f.bounds();
    let sigma = (r / 2.0 / cell).max(0.5);
    let reach = (sigma * 3.0).ceil() as usize;
    let mut g = sample(f, lo, hi, cell, reach + 3);
    let w: Vec<f64> = (0..=reach)
        .map(|i| (-(i as f64).powi(2) / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum: f64 = w[0] + 2.0 * w[1..].iter().sum::<f64>();
    let w: Vec<f64> = w.iter().map(|x| x / sum).collect();
    let n = g.n;
    for axis in 0..3 {
        let stride = [1, n[0], n[0] * n[1]][axis];
        let mut out = g.v.clone();
        for k in 0..n[2] {
            for j in 0..n[1] {
                for i in 0..n[0] {
                    let at = [i, j, k][axis] as isize;
                    let idx = (k * n[1] + j) * n[0] + i;
                    let mut s = 0.0;
                    for (d, wd) in w.iter().enumerate() {
                        let d = d as isize;
                        for sign in if d == 0 { [1, 0] } else { [1, -1] } {
                            if sign == 0 {
                                continue;
                            }
                            let q = (at + sign * d).clamp(0, n[axis] as isize - 1);
                            s += wd * g.v[(idx as isize + (q - at) * stride as isize) as usize];
                        }
                    }
                    out[idx] = s;
                }
            }
        }
        g.v = out;
    }
    Sdf::Grid(Box::new(g))
}

/// Settings for turning a field into triangles.
#[derive(Clone, Copy, Debug)]
pub struct Mesher {
    /// Cells along the longest side.
    pub cells: usize,
    /// Most triangles in the result.
    pub budget: usize,
}

/// The closed surface of `f` as triangles (outward), or `None` when there's nothing.
pub fn mesh(f: &Sdf, m: Mesher) -> Option<(Vec<V3>, Vec<[u32; 3]>)> {
    let (lo, hi) = f.bounds();
    let size = sub(hi, lo);
    let longest = size[0].max(size[1]).max(size[2]);
    if !(longest > 0.0) || !longest.is_finite() {
        return None;
    }
    let cell = longest / m.cells.max(8) as f64;
    let g = sample(f, lo, hi, cell, 2);
    let (pts, tris) = tetra(&g);
    if tris.is_empty() {
        return None;
    }
    let (pts, tris) = decimate(pts, tris, m.budget.max(16));
    Some((pts, tris))
}

/// Marching tetrahedra over the grid.
fn tetra(g: &Grid) -> (Vec<V3>, Vec<[u32; 3]>) {
    let n = g.n;
    let tiny = g.cell * 1e-9;
    let val = |i: usize, j: usize, k: usize| -> f64 {
        let v = g.at(i, j, k);
        // A point exactly on the surface counts as outside, so no corner is ever ambiguous.
        if v.abs() < tiny {
            tiny
        } else {
            v
        }
    };
    let gid = |i: usize, j: usize, k: usize| -> usize { (k * n[1] + j) * n[0] + i };
    let pos = |i: usize, j: usize, k: usize| -> V3 {
        [
            g.lo[0] + i as f64 * g.cell,
            g.lo[1] + j as f64 * g.cell,
            g.lo[2] + k as f64 * g.cell,
        ]
    };
    // Six tetrahedra around the cube's main diagonal (corner bits: x 1, y 2, z 4).
    const TETS: [[usize; 4]; 6] = [
        [0, 1, 3, 7],
        [0, 3, 2, 7],
        [0, 2, 6, 7],
        [0, 6, 4, 7],
        [0, 4, 5, 7],
        [0, 5, 1, 7],
    ];
    let mut edge_vert: HashMap<(usize, usize), u32> = HashMap::new();
    let mut pts: Vec<V3> = vec![];
    let mut tris: Vec<[u32; 3]> = vec![];
    for k in 0..n[2] - 1 {
        for j in 0..n[1] - 1 {
            for i in 0..n[0] - 1 {
                let c: [(usize, f64, V3); 8] = std::array::from_fn(|b| {
                    let (x, y, z) = (i + (b & 1), j + ((b >> 1) & 1), k + ((b >> 2) & 1));
                    (gid(x, y, z), val(x, y, z), pos(x, y, z))
                });
                if c.iter().all(|x| x.1 > 0.0) || c.iter().all(|x| x.1 < 0.0) {
                    continue;
                }
                for t in TETS {
                    let v = t.map(|b| c[b]);
                    let inside: Vec<usize> = (0..4).filter(|&q| v[q].1 < 0.0).collect();
                    if inside.is_empty() || inside.len() == 4 {
                        continue;
                    }
                    let outside: Vec<usize> = (0..4).filter(|&q| v[q].1 >= 0.0).collect();
                    let mut cut = |a: usize, b: usize| -> u32 {
                        let (ga, gb) = (v[a].0, v[b].0);
                        let key = (ga.min(gb), ga.max(gb));
                        *edge_vert.entry(key).or_insert_with(|| {
                            let (fa, fb) = (v[a].1, v[b].1);
                            // Kept off the grid corners, so no triangle collapses to nothing.
                            let t = (fa / (fa - fb)).clamp(0.02, 0.98);
                            pts.push(add(v[a].2, mul(sub(v[b].2, v[a].2), t)));
                            (pts.len() - 1) as u32
                        })
                    };
                    let ci: V3 = mul(
                        inside.iter().fold([0.0; 3], |s, &q| add(s, v[q].2)),
                        1.0 / inside.len() as f64,
                    );
                    let co: V3 = mul(
                        outside.iter().fold([0.0; 3], |s, &q| add(s, v[q].2)),
                        1.0 / outside.len() as f64,
                    );
                    let out_dir = sub(co, ci);
                    let mut face = |a: u32, b: u32, c: u32, pts: &Vec<V3>| {
                        let nrm = cross(
                            sub(pts[b as usize], pts[a as usize]),
                            sub(pts[c as usize], pts[a as usize]),
                        );
                        tris.push(if dot(nrm, out_dir) >= 0.0 {
                            [a, b, c]
                        } else {
                            [a, c, b]
                        });
                    };
                    match inside.len() {
                        1 | 3 => {
                            let (lone, others) = if inside.len() == 1 {
                                (inside[0], outside.clone())
                            } else {
                                (outside[0], inside.clone())
                            };
                            let a = cut(lone, others[0]);
                            let b = cut(lone, others[1]);
                            let c2 = cut(lone, others[2]);
                            face(a, b, c2, &pts);
                        }
                        _ => {
                            let (i0, i1, o0, o1) = (inside[0], inside[1], outside[0], outside[1]);
                            let a = cut(i0, o0);
                            let b = cut(i0, o1);
                            let c2 = cut(i1, o1);
                            let d = cut(i1, o0);
                            face(a, b, c2, &pts);
                            face(a, c2, d, &pts);
                        }
                    }
                }
            }
        }
    }
    (pts, tris)
}

#[derive(Clone, Copy, Default)]
struct Quad([f64; 10]);

impl Quad {
    fn plane(n: V3, d: f64, w: f64) -> Quad {
        let [a, b, c] = n;
        Quad([
            a * a * w,
            a * b * w,
            a * c * w,
            a * d * w,
            b * b * w,
            b * c * w,
            b * d * w,
            c * c * w,
            c * d * w,
            d * d * w,
        ])
    }
    fn plus(self, o: Quad) -> Quad {
        let mut q = self.0;
        for (x, y) in q.iter_mut().zip(o.0) {
            *x += y;
        }
        Quad(q)
    }
    fn err(&self, p: V3) -> f64 {
        let q = &self.0;
        let [x, y, z] = p;
        q[0] * x * x
            + 2.0 * q[1] * x * y
            + 2.0 * q[2] * x * z
            + 2.0 * q[3] * x
            + q[4] * y * y
            + 2.0 * q[5] * y * z
            + 2.0 * q[6] * y
            + q[7] * z * z
            + 2.0 * q[8] * z
            + q[9]
    }
    /// The point with the least error, when the system is well conditioned.
    fn best(&self) -> Option<V3> {
        let q = &self.0;
        let m = [[q[0], q[1], q[2]], [q[1], q[4], q[5]], [q[2], q[5], q[7]]];
        let b = [-q[3], -q[6], -q[8]];
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        let scale = (m[0][0] + m[1][1] + m[2][2]).powi(3);
        if det.abs() <= 1e-9 * scale.abs().max(1e-300) {
            return None;
        }
        let solve = |col: usize| {
            let mut a = m;
            for r in 0..3 {
                a[r][col] = b[r];
            }
            (a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
                - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
                + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]))
                / det
        };
        Some([solve(0), solve(1), solve(2)])
    }
}

#[derive(PartialEq)]
struct Cand(f64, u32, u32, u32, u32, V3);
impl Eq for Cand {}
impl PartialOrd for Cand {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Cand {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        o.0.partial_cmp(&self.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    }
}

/// Thins a closed mesh to about `budget` triangles by edge collapses that keep it closed and unfolded.
pub fn decimate(
    mut pts: Vec<V3>,
    mut tris: Vec<[u32; 3]>,
    budget: usize,
) -> (Vec<V3>, Vec<[u32; 3]>) {
    let nv = pts.len();
    let mut alive = vec![true; tris.len()];
    let mut faces: Vec<Vec<u32>> = vec![vec![]; nv];
    for (f, t) in tris.iter().enumerate() {
        for &v in t {
            faces[v as usize].push(f as u32);
        }
    }
    let normal = |pts: &[V3], t: [u32; 3]| {
        cross(
            sub(pts[t[1] as usize], pts[t[0] as usize]),
            sub(pts[t[2] as usize], pts[t[0] as usize]),
        )
    };
    let mut quad = vec![Quad::default(); nv];
    for t in &tris {
        let n = normal(&pts, *t);
        let a = len(n);
        if a <= 0.0 {
            continue;
        }
        let u = mul(n, 1.0 / a);
        let q = Quad::plane(u, -dot(u, pts[t[0] as usize]), a);
        for &v in t {
            quad[v as usize] = quad[v as usize].plus(q);
        }
    }
    let mut stamp = vec![0u32; nv];
    let mut count = tris.len();
    let neighbours =
        |faces: &Vec<Vec<u32>>, tris: &Vec<[u32; 3]>, alive: &Vec<bool>, v: u32| -> Vec<u32> {
            let mut out: Vec<u32> = faces[v as usize]
                .iter()
                .filter(|&&f| alive[f as usize])
                .flat_map(|&f| tris[f as usize])
                .filter(|&x| x != v)
                .collect();
            out.sort_unstable();
            out.dedup();
            out
        };
    let candidate = |pts: &[V3], quad: &[Quad], stamp: &[u32], a: u32, b: u32| -> Cand {
        let q = quad[a as usize].plus(quad[b as usize]);
        let (pa, pb) = (pts[a as usize], pts[b as usize]);
        let mid = mul(add(pa, pb), 0.5);
        let mut best = (q.err(mid), mid);
        for p in [pa, pb] {
            let e = q.err(p);
            if e < best.0 {
                best = (e, p);
            }
        }
        if let Some(p) = q.best() {
            // Only trust the best point when it stays near the edge.
            if len(sub(p, mid)) <= len(sub(pa, pb)) {
                let e = q.err(p);
                if e < best.0 {
                    best = (e, p);
                }
            }
        }
        Cand(
            best.0.max(0.0),
            a,
            b,
            stamp[a as usize],
            stamp[b as usize],
            best.1,
        )
    };
    let mut heap = BinaryHeap::new();
    // Rounds: edges refused once are tried again after their neighbourhood changed.
    let mut last = usize::MAX;
    while count > budget && count < last {
        last = count;
        heap.clear();
        for (f, t) in tris.iter().enumerate() {
            if !alive[f] {
                continue;
            }
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                if a < b {
                    heap.push(candidate(&pts, &quad, &stamp, a, b));
                }
            }
        }
        while count > budget {
            let Some(Cand(_, a, b, sa, sb, p)) = heap.pop() else {
                break;
            };
            if stamp[a as usize] != sa || stamp[b as usize] != sb {
                continue;
            }
            let na = neighbours(&faces, &tris, &alive, a);
            let nb = neighbours(&faces, &tris, &alive, b);
            if !na.contains(&b) {
                continue;
            }
            // Link condition: on a closed surface the edge's two ends share exactly two neighbours.
            let shared: Vec<u32> = na.iter().copied().filter(|x| nb.contains(x)).collect();
            if shared.len() != 2 {
                continue;
            }
            // The two shared neighbours each lose an edge: they must keep at least three.
            if na.len() + nb.len() <= 6 || shared.iter().any(|&c| neighbours(&faces, &tris, &alive, c).len() <= 3) {
                continue;
            }
            // No face may flip or collapse: try the best point, then either end, then the middle.
            let fits = |p: V3| -> Option<Vec<u32>> {
                let mut gone = vec![];
                for v in [a, b] {
                    for &f in &faces[v as usize] {
                        if !alive[f as usize] {
                            continue;
                        }
                        let t = tris[f as usize];
                        if t.contains(&a) && t.contains(&b) {
                            if !gone.contains(&f) {
                                gone.push(f);
                            }
                            continue;
                        }
                        let old = normal(&pts, t);
                        let moved: [V3; 3] =
                            t.map(|x| if x == a || x == b { p } else { pts[x as usize] });
                        let new = cross(sub(moved[1], moved[0]), sub(moved[2], moved[0]));
                        let (lo, ln) = (len(old), len(new));
                        if ln <= 1e-12 * lo.max(1e-300) || dot(old, new) <= 0.1 * lo * ln {
                            return None;
                        }
                        // Thin slivers make poor faces; refuse very skinny results.
                        let e = [
                            len(sub(moved[1], moved[0])),
                            len(sub(moved[2], moved[1])),
                            len(sub(moved[0], moved[2])),
                        ];
                        let longest = e[0].max(e[1]).max(e[2]);
                        if ln < 0.005 * longest * longest {
                            return None;
                        }
                    }
                }
                (gone.len() == 2).then_some(gone)
            };
            let (pa, pb) = (pts[a as usize], pts[b as usize]);
            let Some((p, gone)) = [p, pa, pb, mul(add(pa, pb), 0.5)]
                .into_iter()
                .find_map(|q| fits(q).map(|g| (q, g)))
            else {
                continue;
            };
            for f in &gone {
                alive[*f as usize] = false;
                count -= 1;
            }
            pts[a as usize] = p;
            quad[a as usize] = quad[a as usize].plus(quad[b as usize]);
            let moving: Vec<u32> = faces[b as usize]
                .iter()
                .copied()
                .filter(|&f| alive[f as usize])
                .collect();
            for f in moving {
                for x in tris[f as usize].iter_mut() {
                    if *x == b {
                        *x = a;
                    }
                }
                faces[a as usize].push(f);
            }
            faces[b as usize].clear();
            faces[a as usize].retain(|&f| alive[f as usize]);
            stamp[a as usize] += 1;
            stamp[b as usize] += 1;
            for n in neighbours(&faces, &tris, &alive, a) {
                let (x, y) = if a < n { (a, n) } else { (n, a) };
                heap.push(candidate(&pts, &quad, &stamp, x, y));
            }
        }
    }
    // Keep only what's left, numbered afresh.
    let mut map = vec![u32::MAX; nv];
    let mut out_pts = vec![];
    let mut out = vec![];
    for (f, t) in tris.iter().enumerate() {
        if !alive[f] {
            continue;
        }
        let t = t.map(|v| {
            if map[v as usize] == u32::MAX {
                map[v as usize] = out_pts.len() as u32;
                out_pts.push(pts[v as usize]);
            }
            map[v as usize]
        });
        out.push(t);
    }
    (out_pts, out)
}

/// The triangles as polygons for the rest of the engine.
pub fn polys(pts: &[V3], tris: &[[u32; 3]]) -> Vec<Poly> {
    tris.iter()
        .filter_map(|t| Poly::new(t.iter().map(|&i| pts[i as usize]).collect()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closed(pts: &[V3], tris: &[[u32; 3]]) -> bool {
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        for t in tris {
            for e in 0..3 {
                *edges.entry((t[e], t[(e + 1) % 3])).or_default() += 1;
            }
        }
        // Every edge once each way: closed and consistently facing.
        let _ = pts;
        edges
            .iter()
            .all(|(&(a, b), &n)| n == 1 && edges.get(&(b, a)) == Some(&1))
    }

    fn volume(pts: &[V3], tris: &[[u32; 3]]) -> f64 {
        tris.iter()
            .map(|t| {
                dot(
                    pts[t[0] as usize],
                    cross(pts[t[1] as usize], pts[t[2] as usize]),
                ) / 6.0
            })
            .sum()
    }

    #[test]
    fn a_ball_is_closed_and_the_right_size() {
        let (p, t) = mesh(
            &Sdf::Sphere { r: 10.0 },
            Mesher {
                cells: 40,
                budget: 3000,
            },
        )
        .unwrap();
        assert!(closed(&p, &t));
        assert!(t.len() <= 3000, "{}", t.len());
        let v = volume(&p, &t);
        let want = 4.0 / 3.0 * std::f64::consts::PI * 1000.0;
        assert!((v - want).abs() / want < 0.03, "{v} vs {want}");
    }

    #[test]
    fn two_balls_blend_into_one_closed_shape() {
        let f = Sdf::union(
            Sdf::Sphere { r: 8.0 },
            Sdf::Sphere { r: 6.0 }.moved(Xf::move_by([12.0, 0.0, 0.0])),
            4.0,
        );
        let (p, t) = mesh(
            &f,
            Mesher {
                cells: 48,
                budget: 4000,
            },
        )
        .unwrap();
        assert!(closed(&p, &t));
        // The blend fills the neck: more than the two balls alone.
        let balls = 4.0 / 3.0 * std::f64::consts::PI * (512.0 + 216.0);
        assert!(volume(&p, &t) > balls * 0.99);
        // Halfway between, the surface is wider than where two plain balls meet.
        assert!(f.eval([8.0, 0.0, 3.5]) < 0.0);
    }

    #[test]
    fn tubes_bends_twists_and_softening_stay_closed() {
        let limb = tube(
            &[[0.0, 0.0, 0.0], [10.0, 0.0, 8.0], [20.0, 4.0, 10.0]],
            4.0,
            2.0,
        );
        let bent = Sdf::Bend {
            angle: 1.2,
            len: 40.0,
            child: Box::new(Sdf::Block {
                half: [20.0, 3.0, 3.0],
                round: 1.0,
            }),
        };
        let twisted = Sdf::Twist {
            angle: 1.5,
            height: 30.0,
            child: Box::new(Sdf::Block {
                half: [6.0, 3.0, 15.0],
                round: 0.0,
            }),
        };
        let vase = lathe(&[[6.0, 0.0], [10.0, 8.0], [5.0, 20.0], [7.0, 26.0]]);
        let soft = soften(
            &Sdf::Block {
                half: [10.0, 10.0, 10.0],
                round: 0.0,
            },
            3.0,
            0.6,
        );
        for (name, f) in [
            ("tube", limb),
            ("bend", bent),
            ("twist", twisted),
            ("lathe", vase),
            ("soften", soft),
        ] {
            let (p, t) = mesh(
                &f,
                Mesher {
                    cells: 48,
                    budget: 2500,
                },
            )
            .unwrap_or_else(|| panic!("{name} made nothing"));
            assert!(closed(&p, &t), "{name} is not closed");
            assert!(volume(&p, &t) > 0.0, "{name} faces inward");
        }
        // A softened cube loses its corners but keeps its faces' middles.
        let soft = soften(
            &Sdf::Block {
                half: [10.0, 10.0, 10.0],
                round: 0.0,
            },
            3.0,
            0.5,
        );
        assert!(soft.eval([9.6, 9.6, 9.6]) > 0.0, "corner rounded away");
        assert!(soft.eval([9.7, 0.0, 0.0]) < 0.0, "face kept");
    }

    #[test]
    fn decimating_keeps_it_closed() {
        let f = Sdf::union(
            Sdf::Ellipsoid {
                r: [12.0, 8.0, 6.0],
            },
            Sdf::Torus {
                big: 10.0,
                tube: 2.0,
            },
            2.0,
        );
        for budget in [300, 800, 3000] {
            let (p, t) = mesh(&f, Mesher { cells: 56, budget }).unwrap();
            assert!(closed(&p, &t), "budget {budget}");
                        assert!(t.len() <= budget + 2, "{} over {budget}", t.len());
        }
    }
}

