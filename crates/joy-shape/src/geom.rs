//! Small vector maths in f64. Kept here so the engine needs no maths crate.

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

pub fn norm(a: V3) -> V3 {
    let l = len(a);
    if l > 0.0 {
        mul(a, 1.0 / l)
    } else {
        [0.0, 0.0, 0.0]
    }
}

pub fn lerp(a: V3, b: V3, t: f64) -> V3 {
    add(a, mul(sub(b, a), t))
}

/// A 3x4 affine transform, rows of [m00 m01 m02 tx].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xf(pub [[f64; 4]; 3]);

impl Xf {
    pub const ID: Xf = Xf([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]);

    pub fn move_by(d: V3) -> Xf {
        let mut m = Xf::ID;
        for (k, row) in m.0.iter_mut().enumerate() {
            row[3] = d[k];
        }
        m
    }

    pub fn scale(s: V3) -> Xf {
        Xf([[s[0], 0.0, 0.0, 0.0], [0.0, s[1], 0.0, 0.0], [0.0, 0.0, s[2], 0.0]])
    }

    /// Turns by degrees about x, then y, then z.
    pub fn turn(deg: V3) -> Xf {
        let r = |a: f64| a.to_radians();
        let (sx, cx) = r(deg[0]).sin_cos();
        let (sy, cy) = r(deg[1]).sin_cos();
        let (sz, cz) = r(deg[2]).sin_cos();
        let rx = Xf([[1.0, 0.0, 0.0, 0.0], [0.0, cx, -sx, 0.0], [0.0, sx, cx, 0.0]]);
        let ry = Xf([[cy, 0.0, sy, 0.0], [0.0, 1.0, 0.0, 0.0], [-sy, 0.0, cy, 0.0]]);
        let rz = Xf([[cz, -sz, 0.0, 0.0], [sz, cz, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]);
        rz.then_after(ry.then_after(rx))
    }

    /// `self ∘ inner`: apply `inner` first, then `self`.
    pub fn then_after(self, inner: Xf) -> Xf {
        let a = self.0;
        let b = inner.0;
        let mut out = [[0.0; 4]; 3];
        for i in 0..3 {
            for j in 0..4 {
                let mut s = if j == 3 { a[i][3] } else { 0.0 };
                for k in 0..3 {
                    s += a[i][k] * b[k][j];
                }
                out[i][j] = s;
            }
        }
        Xf(out)
    }

    /// The transform that undoes this one (the identity when it flattens space).
    pub fn inverse(&self) -> Xf {
        let m = self.0;
        let a = [[m[0][0], m[0][1], m[0][2]], [m[1][0], m[1][1], m[1][2]], [m[2][0], m[2][1], m[2][2]]];
        let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0]) + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
        if det.abs() < 1e-300 {
            return Xf::ID;
        }
        let c = |r: usize, k: usize| {
            let (r1, r2) = ((r + 1) % 3, (r + 2) % 3);
            let (k1, k2) = ((k + 1) % 3, (k + 2) % 3);
            a[r1][k1] * a[r2][k2] - a[r1][k2] * a[r2][k1]
        };
        let mut inv = [[0.0; 4]; 3];
        for i in 0..3 {
            for j in 0..3 {
                inv[i][j] = c(j, i) / det;
            }
        }
        for i in 0..3 {
            inv[i][3] = -(0..3).map(|j| inv[i][j] * m[j][3]).sum::<f64>();
        }
        Xf(inv)
    }

    pub fn point(&self, p: V3) -> V3 {
        let m = &self.0;
        [
            m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
            m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
            m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
        ]
    }

    /// The sign of the linear part's determinant: a mirror turns faces inside out.
    pub fn flips(&self) -> bool {
        let m = &self.0;
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        det < 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turn_z_quarter() {
        let p = Xf::turn([0.0, 0.0, 90.0]).point([1.0, 0.0, 0.0]);
        assert!((p[0]).abs() < 1e-12 && (p[1] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn compose_order() {
        let m = Xf::move_by([5.0, 0.0, 0.0]).then_after(Xf::scale([2.0, 2.0, 2.0]));
        assert_eq!(m.point([1.0, 0.0, 0.0]), [7.0, 0.0, 0.0]);
        assert!(Xf::scale([-1.0, 1.0, 1.0]).flips());
    }
}
