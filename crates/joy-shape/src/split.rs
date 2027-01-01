//! Cutting a model into pieces that fit a printer's bed, with pegs and
//! holes so the pieces line up when they are glued back together.
//!
//! Each part too big for the bed is cut by flat planes into a grid of
//! pieces, as few as fit. On every cut face, pegs go where the solid is
//! thick enough on both sides: a peg stands out of one piece, and the other
//! piece has a hole a little wider and deeper for it (`CLEARANCE`).

use crate::csg::{self, Poly};
use crate::geom::{add, cross, dot, sub, V3};
use crate::mesh::{self, Check, TriMesh};
use crate::{prims, soft, Model, Part};

/// How much wider (all round) and deeper a hole is than its peg, in mm:
/// enough for most printers to push the pieces together by hand.
pub const CLEARANCE: f64 = 0.2;
/// The most pieces one model may be cut into.
pub const MAX_PIECES: usize = 64;
/// The longest a peg stands out of its piece, in mm.
const PEG_LONG: f64 = 12.0;
/// Room left between a piece and the bed's edge, as a share of the bed.
const MARGIN: f64 = 0.04;

/// One piece to print.
#[derive(Clone, Debug)]
pub struct Piece {
    /// "<part> 1", "<part> 2", … or the part's own name when it wasn't cut.
    pub name: String,
    pub part: String,
    pub mesh: TriMesh,
    pub check: Check,
    /// Pegs standing out of it, and holes for other pieces' pegs.
    pub pegs: usize,
    pub holes: usize,
}

/// A model cut to fit.
#[derive(Clone, Debug)]
pub struct Split {
    pub pieces: Vec<Piece>,
    /// What happened, in plain words ("the top was cut in 2 along its width").
    pub notes: Vec<String>,
}

impl Split {
    /// The pieces as a model, pulled apart from where they belong (an
    /// exploded view, so it shows how they go together), standing on z = 0,
    /// for the exporters (`export::stl` and the rest) and the preview.
    pub fn model(&self, from: &Model) -> Model {
        let centre = |lo: V3, hi: V3| mid(lo, hi);
        let mut parts = vec![];
        for p in &self.pieces {
            let whole = from.parts.iter().find(|q| q.name == p.part);
            let material = whole.map(|q| q.material.clone()).unwrap_or_default();
            let (smooth, imported) = (whole.is_some_and(|q| q.smooth), whole.is_some_and(|q| q.imported));
            // Out from the middle of the part it came from, by a third of how far its middle is.
            let shift = match whole {
                Some(q) if p.name != q.name => sub(centre(p.check.min, p.check.max), centre(q.check.min, q.check.max)).map(|d| d * 0.35),
                _ => [0.0; 3],
            };
            let pos = p.mesh.pos.iter().map(|v| add(*v, shift)).collect();
            let mesh = TriMesh { pos, tri: p.mesh.tri.clone() };
            let check = mesh::check(&mesh);
            parts.push(Part { name: p.name.clone(), material, mesh, check, line: 0, smooth, imported });
        }
        let floor = parts.iter().map(|p| p.check.min[2]).fold(f64::MAX, f64::min);
        if floor.is_finite() {
            for p in &mut parts {
                for v in &mut p.mesh.pos {
                    v[2] -= floor;
                }
                p.check = mesh::check(&p.mesh);
            }
        }
        Model { unit: from.unit, parts, warnings: vec![], notes: self.notes.clone(), millis: 0.0 }
    }
}

/// Cuts every part bigger than `bed` (width, depth, height in mm) into
/// pieces that fit, with pegs when `pegs` is on. A part that fits once
/// turned a quarter about its height is turned rather than cut.
pub fn split_to_fit(model: &Model, bed: V3, pegs: bool) -> Result<Split, String> {
    let k = model.unit.mm();
    if bed.iter().any(|b| !(*b >= 10.0)) {
        return Err("Give the bed's width, depth and height in millimetres, each at least 10.".into());
    }
    let bed_u = bed.map(|b| b * (1.0 - MARGIN) / k);
    // Along a side that is cut, pegs stand out of a piece by up to PEG_LONG: leave room for them.
    let pegged_u = bed.map(|b| (b * (1.0 - MARGIN) - if pegs { PEG_LONG } else { 0.0 }).max(5.0) / k);
    let (mut pieces, mut notes) = (vec![], vec![]);
    for part in &model.parts {
        if !part.check.watertight {
            return Err(format!("The {} isn't a closed solid, so it can't be cut into pieces.", part.name));
        }
        let size = part.check.size;
        let fits = |s: V3| (0..3).all(|i| s[i] <= bed_u[i]);
        if fits(size) || fits([size[1], size[0], size[2]]) {
            pieces.push(Piece { name: part.name.clone(), part: part.name.clone(), mesh: part.mesh.clone(), check: part.check.clone(), pegs: 0, holes: 0 });
            continue;
        }
        // As few cuts as fit, along each side.
        let n: [usize; 3] = std::array::from_fn(|i| if size[i] <= bed_u[i] { 1 } else { (size[i] / pegged_u[i]).ceil().max(2.0) as usize });
        if n[0] * n[1] * n[2] + pieces.len() > MAX_PIECES {
            // Room-sized things: say how much smaller would print, in a handful of pieces.
            let count = |by: f64| -> usize { (0..3).map(|i| if size[i] / by <= bed_u[i] { 1 } else { (size[i] / by / pegged_u[i]).ceil().max(2.0) as usize }).product() };
            let smaller = [2.0, 3.0, 4.0, 5.0, 8.0, 10.0, 15.0, 20.0, 25.0, 50.0, 100.0].into_iter().find(|by| count(*by) <= 8);
            let mm = |v: f64| format!("{:.0}", v * k);
            let hint = match smaller {
                Some(by) => format!(" Print it smaller: at 1:{by} it would be {} piece{}. Or use a bigger bed.", count(by), if count(by) == 1 { "" } else { "s" }),
                None => " Print it smaller, or use a bigger bed.".to_string(),
            };
            return Err(format!("The {} is {} × {} × {} mm and would need {} pieces for this bed; the most is {MAX_PIECES}.{hint}", part.name, mm(size[0]), mm(size[1]), mm(size[2]), n[0] * n[1] * n[2]));
        }
        // Cuts a hair off even spacing can miss a crack the even ones hit: try a few, keep the best.
        let mut best: Option<(Vec<Piece>, usize, usize)> = None;
        for shift in [0.0, 0.011, -0.017, 0.019] {
            let tried = cut_part(part, n, shift, pegs, k);
            let open = tried.0.iter().filter(|p| !p.check.watertight).count();
            let better = best.as_ref().is_none_or(|b| open < b.0.iter().filter(|p| !p.check.watertight).count());
            if better {
                best = Some(tried);
            }
            if open == 0 {
                break;
            }
        }
        let (cut, mended, pegged) = best.unwrap_or_default();
        let open = cut.iter().filter(|p| !p.check.watertight).count();
        let sides: Vec<String> = [("its width", n[0]), ("its depth", n[1]), ("its height", n[2])].iter().filter(|(_, c)| *c > 1).map(|(w, c)| format!("{c} along {w}")).collect();
        notes.push(format!(
            "Cut the {} into {} pieces ({}){}.",
            part.name,
            cut.len(),
            sides.join(", "),
            if pegs { format!(", with {pegged} peg{} to line them up", if pegged == 1 { "" } else { "s" }) } else { String::new() }
        ));
        if mended > 0 {
            notes.push(format!("{mended} piece{} of the {} had hairline cracks from the cut, now closed.", if mended == 1 { "" } else { "s" }, part.name));
        }
        if open > 0 {
            notes.push(format!("{open} piece{} of the {} didn't come out closed; try a slightly different bed size, or simplify it first.", if open == 1 { "" } else { "s" }, part.name));
        }
        pieces.extend(cut);
    }
    Ok(Split { pieces, notes })
}

/// One go at cutting `part` into the `n` grid, each inner cut moved by
/// `shift` of a cell from even spacing. Returns the pieces, how many had
/// cracks closed, and how many pegs.
fn cut_part(part: &Part, n: [usize; 3], shift: f64, pegs: bool, k: f64) -> (Vec<Piece>, usize, usize) {
    let size = part.check.size;
    let (lo, hi) = (part.check.min, part.check.max);
    // The same tolerance the engine's own booleans use.
    let eps = 1e-5 / k;
    let cut_at = |axis: usize, i: usize| lo[axis] + size[axis] * (i as f64 + if i > 0 && i < n[axis] { shift } else { 0.0 }) / n[axis] as f64;
    let cells_all: Vec<[usize; 3]> = (0..n[0]).flat_map(|x| (0..n[1]).flat_map(move |y| (0..n[2]).map(move |z| [x, y, z]))).collect();
    // Pegs first: on each inner cut, between each pair of neighbouring cells,
    // out of the lower cell (below the cut) into a hole in the upper one.
    struct Peg {
        axis: usize,
        lower: [usize; 3],
        at: V3,
        r: f64,
        len: f64,
    }
    let mut plan: Vec<Peg> = vec![];
    if pegs {
        for axis in 0..3 {
            for &ia in cells_all.iter().filter(|c| c[axis] + 1 < n[axis]) {
                let at = cut_at(axis, ia[axis] + 1);
                let span: [(f64, f64); 3] = std::array::from_fn(|i| (cut_at(i, ia[i]).max(lo[i]), cut_at(i, ia[i] + 1).min(hi[i])));
                let (r, spots) = peg_spots(&part.mesh, axis, at, span, k);
                for p in spots {
                    plan.push(Peg { axis, lower: ia, at: p, r, len: (3.0 * r).min(PEG_LONG / k) });
                }
            }
        }
    }
    let upper = |p: &Peg| {
        let mut u = p.lower;
        u[p.axis] += 1;
        u
    };
    // Slabs along x, then y, then z: each cut clips every triangle once and
    // caps the cut flat, with its pegs and holes (see `slice`), so dense
    // curved surfaces come out without cracks. `fixed` holds the cell
    // numbers already chosen along the earlier axes.
    let slabs = |m: &TriMesh, axis: usize, fixed: &[usize]| -> Vec<TriMesh> {
        let ours = |p: &&Peg, cell: [usize; 3]| p.axis == axis && (0..axis).all(|a| cell[a] == fixed[a]);
        (0..n[axis])
            .map(|i| {
                let mut s = m.clone();
                if i > 0 {
                    // Holes for the pegs of the cell below this cut.
                    let tubes: Vec<crate::slice::Tube> = plan.iter().filter(|p| ours(p, upper(p)) && upper(p)[axis] == i).map(|p| crate::slice::Tube { mid: p.at, r: p.r + CLEARANCE / k, len: p.len + CLEARANCE / k }).collect();
                    s = crate::slice::cut_with(&s, axis, cut_at(axis, i), false, &tubes);
                }
                if i + 1 < n[axis] {
                    let tubes: Vec<crate::slice::Tube> = plan.iter().filter(|p| ours(p, p.lower) && p.lower[axis] == i).map(|p| crate::slice::Tube { mid: p.at, r: p.r, len: p.len }).collect();
                    s = crate::slice::cut_with(&s, axis, cut_at(axis, i + 1), true, &tubes);
                }
                s
            })
            .collect()
    };
    let whole = TriMesh { pos: part.mesh.pos.clone(), tri: part.mesh.tri.clone() };
    let mut sliced: Vec<([usize; 3], TriMesh)> = vec![];
    for (ix, sx) in slabs(&whole, 0, &[]).iter().enumerate() {
        for (iy, sy) in slabs(sx, 1, &[ix]).iter().enumerate() {
            for (iz, sz) in slabs(sy, 2, &[ix, iy]).into_iter().enumerate() {
                sliced.push(([ix, iy, iz], compact(&sz)));
            }
        }
    }
    let tol = eps * 10.0;
    let polys = soft::polys(&part.mesh.pos, &part.mesh.tri);
    let (mut out, mut mended) = (vec![], 0);
    let mut peg_total = 0;
    for (idx, m) in sliced {
        let mut check = mesh::check(&m);
        let mut m = m;
        if check.volume.abs() <= 1e-9 * size[0] * size[1] * size[2] {
            continue;
        }
        let (pegs_out, holes_in) = (plan.iter().filter(|p| p.lower == idx).count(), plan.iter().filter(|p| upper(p) == idx).count());
        if !check.watertight {
            // The old way for this cell: a solid boolean against a block, pegs
            // added with booleans, and cracks mended as a model brought in is.
            let (a, b): (V3, V3) = (
                std::array::from_fn(|i| if idx[i] == 0 { lo[i] - size[i] } else { cut_at(i, idx[i]) }),
                std::array::from_fn(|i| if idx[i] + 1 == n[i] { hi[i] + size[i] } else { cut_at(i, idx[i] + 1) }),
            );
            let mut cell = csg::intersect(polys.clone(), moved(prims::block(sub(b, a)), mid(a, b)), eps);
            for p in plan.iter().filter(|p| p.lower == idx) {
                cell = csg::union(cell, peg_polys(p.axis, p.at, p.r, 2.0 * p.len), eps);
            }
            for p in plan.iter().filter(|p| upper(p) == idx) {
                cell = csg::subtract(cell, peg_polys(p.axis, p.at, p.r + CLEARANCE / k, 2.0 * p.len + 2.0 * CLEARANCE / k), eps);
            }
            m = mesh::weld(&cell, tol);
            check = mesh::check(&m);
            if !check.watertight {
                let (fixed, _) = crate::import::repair(crate::import::Mesh { pts: m.pos.clone(), tris: m.tri.clone() });
                let again = TriMesh { pos: fixed.pts, tri: fixed.tris };
                let c = mesh::check(&again);
                if c.watertight {
                    mended += 1;
                    m = again;
                    check = c;
                }
            }
        }
        peg_total += pegs_out;
        let i = out.len();
        out.push(Piece { name: format!("{} {}", part.name, i + 1), part: part.name.clone(), mesh: m, check, pegs: pegs_out, holes: holes_in });
    }
    (out, mended, peg_total)
}

/// The mesh with only the corners its triangles use.
fn compact(m: &TriMesh) -> TriMesh {
    let mut map = vec![u32::MAX; m.pos.len()];
    let mut pos = vec![];
    let tri = m
        .tri
        .iter()
        .map(|t| {
            t.map(|i| {
                if map[i as usize] == u32::MAX {
                    map[i as usize] = pos.len() as u32;
                    pos.push(m.pos[i as usize]);
                }
                map[i as usize]
            })
        })
        .collect();
    TriMesh { pos, tri }
}

fn mid(a: V3, b: V3) -> V3 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0]
}

fn moved(polys: Vec<Poly>, by: V3) -> Vec<Poly> {
    polys.into_iter().filter_map(|p| Poly::new(p.v.iter().map(|v| add(*v, by)).collect())).collect()
}

/// A round peg along `axis` (0 x, 1 y, 2 z), centred at `at`.
fn peg_polys(axis: usize, at: V3, r: f64, len: f64) -> Vec<Poly> {
    let c = prims::cylinder(r, r, len, 16);
    // A cyclic swap of axes is a turn, so faces stay facing out.
    let turn = |v: &V3| -> V3 {
        match axis {
            0 => [v[2], v[0], v[1]],
            1 => [v[1], v[2], v[0]],
            _ => *v,
        }
    };
    c.into_iter().filter_map(|p| Poly::new(p.v.iter().map(|v| add(turn(v), at)).collect())).collect()
}

/// Where pegs fit on the cut at `at` across `axis`, between cell `cell` and
/// the next: up to two spots, far apart, where the solid is thick enough
/// all round and deep enough on both sides. Also the peg radius.
fn peg_spots(m: &TriMesh, axis: usize, at: f64, span: [(f64, f64); 3], k: f64) -> (f64, Vec<V3>) {
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let ((u0, u1), (v0, v1)) = (span[u], span[v]);
    // A peg about a twelfth of the cut's narrow side, at most 5 mm across the
    // radius; thinner where the solid is thin, down to 1.5 mm.
    let biggest = ((u1 - u0).min(v1 - v0) / 12.0).clamp(1.5 / k, 5.0 / k);
    let mut r = biggest;
    let mut good = vec![];
    const N: usize = 17;
    while good.is_empty() && r >= 1.5 / k - 1e-12 {
        let len = (3.0 * r).min(PEG_LONG / k);
        // At least 1.2 mm of solid round the peg's hole.
        let ring = r + CLEARANCE / k + (1.2 / k).max(0.4 * r);
        for i in 0..N {
            for j in 0..N {
                let (a, b) = (u0 + (u1 - u0) * (i as f64 + 0.5) / N as f64, v0 + (v1 - v0) * (j as f64 + 0.5) / N as f64);
                // Clear of the piece's other cut faces too, or the hole would open onto them.
                if a - ring < u0 || a + ring > u1 || b - ring < v0 || b + ring > v1 {
                    continue;
                }
                let at_ = |du: f64, dv: f64, dw: f64| {
                    let mut p = [0.0; 3];
                    p[axis] = at + dw;
                    p[u] = a + du;
                    p[v] = b + dv;
                    p
                };
                let d = ring * std::f64::consts::FRAC_1_SQRT_2;
                let round = [(ring, 0.0), (-ring, 0.0), (0.0, ring), (0.0, -ring), (d, d), (-d, d), (d, -d), (-d, -d)];
                let ok = [-1.15 * len, -0.5 * len, 0.5 * len, 1.15 * len].iter().all(|&dw| inside(m, at_(0.0, 0.0, dw)) && round.iter().all(|&(du, dv)| inside(m, at_(du, dv, dw))));
                if ok {
                    good.push(at_(0.0, 0.0, 0.0));
                }
            }
        }
        if good.is_empty() {
            r *= 0.7;
        }
    }
    if good.len() <= 1 {
        return (r, good);
    }
    // The two farthest apart (one peg can't stop a piece turning).
    let mut best = (0, 1, -1.0);
    for i in 0..good.len() {
        for j in i + 1..good.len() {
            let d = sub(good[i], good[j]);
            let d = dot(d, d);
            if d > best.2 {
                best = (i, j, d);
            }
        }
    }
    if best.2.sqrt() < 4.0 * r {
        return (r, vec![good[best.0]]);
    }
    (r, vec![good[best.0], good[best.1]])
}

/// Whether `p` is inside the closed mesh: a ray along a slightly tilted
/// direction crosses its surface an odd number of times.
pub fn inside(m: &TriMesh, p: V3) -> bool {
    let d = [1.0, 0.000_731, 0.000_419];
    let mut hits = 0;
    for t in &m.tri {
        let [a, b, c] = t.map(|i| m.pos[i as usize]);
        let (e1, e2) = (sub(b, a), sub(c, a));
        let h = cross(d, e2);
        let det = dot(e1, h);
        if det.abs() < 1e-15 {
            continue;
        }
        let f = 1.0 / det;
        let s = sub(p, a);
        let uu = f * dot(s, h);
        if !(0.0..=1.0).contains(&uu) {
            continue;
        }
        let q = cross(s, e1);
        let vv = f * dot(d, q);
        if vv < 0.0 || uu + vv > 1.0 {
            continue;
        }
        if f * dot(e2, q) > 0.0 {
            hits += 1;
        }
    }
    hits % 2 == 1
}
