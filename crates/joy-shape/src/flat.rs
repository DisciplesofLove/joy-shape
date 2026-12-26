//! Booleans cut big flat faces into many pieces. This pass finds each set
//! of triangles on one plane, traces the outline of their region (outer
//! edges and holes), and fills it again with as few triangles as possible.
//!
//! Only points already on the outline are used, so the edges the region
//! shares with its neighbours stay exactly as they were and the mesh stays
//! closed. Any region it can't redo cleanly (a pinched outline, an ear
//! clipping that gets stuck) keeps its old triangles.

use crate::geom::{cross, dot, norm, sub, V3};
use crate::mesh::TriMesh;
use std::collections::{HashMap, HashSet};

pub(crate) type P2 = [f64; 2];

fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

pub(crate) fn area(p: &[P2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

pub(crate) fn point_in(p: P2, poly: &[P2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
    }
    inside
}

/// True when segments p-q and a-b cross at a point inside both.
fn crosses(p: P2, q: P2, a: P2, b: P2) -> bool {
    let (d1, d2) = (orient(p, q, a), orient(p, q, b));
    let (d3, d4) = (orient(a, b, p), orient(a, b, q));
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// Ear clipping of one simple polygon that may repeat points (where holes are bridged in).
pub(crate) fn ear_clip(pts: &[P2], ids: &[u32], scale: f64) -> Option<Vec<[u32; 3]>> {
    let mut idx: Vec<usize> = (0..pts.len()).collect();
    let mut out = Vec::with_capacity(pts.len());
    let eps = 1e-14 * scale * scale;
    let mut misses = 0;
    let mut k = 0;
    while idx.len() > 3 {
        let n = idx.len();
        let (i, j, l) = (idx[(k + n - 1) % n], idx[k % n], idx[(k + 1) % n]);
        let (a, b, c) = (pts[i], pts[j], pts[l]);
        let mut ear = orient(a, b, c) > eps;
        if ear {
            for &q in &idx {
                if ids[q] == ids[i] || ids[q] == ids[j] || ids[q] == ids[l] {
                    continue;
                }
                let p = pts[q];
                if orient(a, b, p) >= -eps && orient(b, c, p) >= -eps && orient(c, a, p) >= -eps {
                    ear = false;
                    break;
                }
            }
        }
        if ear {
            out.push([ids[i], ids[j], ids[l]]);
            idx.remove(k % n);
            misses = 0;
            if k > 0 {
                k -= 1;
            }
        } else {
            k += 1;
            misses += 1;
            if misses > idx.len() {
                return None;
            }
        }
    }
    let (a, b, c) = (pts[idx[0]], pts[idx[1]], pts[idx[2]]);
    if orient(a, b, c) <= eps {
        return None;
    }
    out.push([ids[idx[0]], ids[idx[1]], ids[idx[2]]]);
    Some(out)
}

/// Joins holes into their outer loop with a bridge each, giving one polygon.
pub(crate) fn bridge(outer: (Vec<P2>, Vec<u32>), mut holes: Vec<(Vec<P2>, Vec<u32>)>) -> Option<(Vec<P2>, Vec<u32>)> {
    // Rightmost hole first, as usual.
    holes.sort_by(|a, b| {
        let ma = a.0.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
        let mb = b.0.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
        mb.total_cmp(&ma)
    });
    let (mut pts, mut ids) = outer;
    for hi in 0..holes.len() {
        let (hp, hid) = &holes[hi];
        let h = (0..hp.len()).max_by(|&a, &b| hp[a][0].total_cmp(&hp[b][0]))?;
        let hpt = hp[h];
        // Every edge the bridge must not cross: the polygon so far and the holes still to come.
        let mut edges: Vec<(P2, P2)> = (0..pts.len()).map(|i| (pts[i], pts[(i + 1) % pts.len()])).collect();
        for (op, _) in &holes[hi..] {
            edges.extend((0..op.len()).map(|i| (op[i], op[(i + 1) % op.len()])));
        }
        let mut best: Option<(f64, usize)> = None;
        for (oi, &o) in pts.iter().enumerate() {
            let d = (o[0] - hpt[0]).powi(2) + (o[1] - hpt[1]).powi(2);
            if best.is_some_and(|(bd, _)| d >= bd) {
                continue;
            }
            if edges.iter().any(|&(a, b)| crosses(hpt, o, a, b)) {
                continue;
            }
            // The bridge must leave o into the polygon's inside.
            let n = pts.len();
            let (prev, next) = (pts[(oi + n - 1) % n], pts[(oi + 1) % n]);
            let convex = orient(prev, o, next) >= 0.0;
            let ok = if convex { orient(prev, o, hpt) >= 0.0 && orient(o, next, hpt) >= 0.0 } else { !(orient(prev, o, hpt) < 0.0 && orient(o, next, hpt) < 0.0) };
            if ok {
                best = Some((d, oi));
            }
        }
        let (_, oi) = best?;
        let mut np = Vec::with_capacity(pts.len() + hp.len() + 2);
        let mut ni = Vec::with_capacity(np.capacity());
        np.extend_from_slice(&pts[..=oi]);
        ni.extend_from_slice(&ids[..=oi]);
        for s in 0..=hp.len() {
            let t = (h + s) % hp.len();
            np.push(hp[t]);
            ni.push(hid[t]);
        }
        np.push(pts[oi]);
        ni.push(ids[oi]);
        np.extend_from_slice(&pts[oi + 1..]);
        ni.extend_from_slice(&ids[oi + 1..]);
        pts = np;
        ids = ni;
    }
    Some((pts, ids))
}

/// One flat region's outline loops (counter-clockwise outer, clockwise holes, seen from outside).
struct Region {
    n: V3,
    loops: Vec<Vec<u32>>,
}

/// Traces the outline of one flat region; `None` keeps its old triangles.
fn outline(m: &TriMesh, tris: &[usize], n: V3) -> Option<Region> {
    let mut dir: HashSet<(u32, u32)> = HashSet::new();
    for &t in tris {
        let f = m.tri[t];
        for k in 0..3 {
            dir.insert((f[k], f[(k + 1) % 3]));
        }
    }
    let mut next: HashMap<u32, u32> = HashMap::new();
    for &(a, b) in &dir {
        if !dir.contains(&(b, a)) && next.insert(a, b).is_some() {
            return None; // pinched outline
        }
    }
    if next.is_empty() {
        return None;
    }
    let mut seen: HashSet<u32> = HashSet::new();
    let mut loops = vec![];
    let mut starts: Vec<u32> = next.keys().copied().collect();
    starts.sort_unstable();
    for s in starts {
        if seen.contains(&s) {
            continue;
        }
        let mut ids = vec![];
        let mut at = s;
        loop {
            if !seen.insert(at) {
                return None;
            }
            ids.push(at);
            at = *next.get(&at)?;
            if at == s {
                break;
            }
            if ids.len() > next.len() {
                return None;
            }
        }
        loops.push(ids);
    }
    Some(Region { n, loops })
}

/// Fills a region's loops with triangles using only the loops' points.
fn fill(m: &TriMesh, r: &Region) -> Option<Vec<[u32; 3]>> {
    let n = r.n;
    let u = norm(if n[0].abs() < 0.9 { cross(n, [1.0, 0.0, 0.0]) } else { cross(n, [0.0, 1.0, 0.0]) });
    let v = cross(n, u);
    let flat = |i: u32| -> P2 {
        let p = m.pos[i as usize];
        [dot(p, u), dot(p, v)]
    };
    let loops: Vec<(Vec<P2>, Vec<u32>)> = r.loops.iter().filter(|l| l.len() >= 3).map(|ids| (ids.iter().map(|&i| flat(i)).collect(), ids.clone())).collect();
    let (mut outers, mut holes): (Vec<_>, Vec<_>) = loops.into_iter().partition(|l| area(&l.0) > 0.0);
    // Holes go to the smallest outer loop around them.
    let mut groups: Vec<Vec<(Vec<P2>, Vec<u32>)>> = vec![vec![]; outers.len()];
    for h in holes.drain(..) {
        let at = (0..outers.len()).filter(|&o| point_in(h.0[0], &outers[o].0)).min_by(|&a, &b| area(&outers[a].0).total_cmp(&area(&outers[b].0)))?;
        groups[at].push(h);
    }
    let scale = outers.iter().flat_map(|o| o.0.iter()).fold(0.0f64, |s, p| s.max(p[0].abs()).max(p[1].abs())).max(1e-12);
    let mut out = vec![];
    for (o, hs) in outers.drain(..).zip(groups) {
        let (pts, ids) = bridge(o, hs)?;
        out.extend(ear_clip(&pts, &ids, scale)?);
    }
    Some(out)
}

/// Points left in the middle of a straight edge by booleans: on every
/// outline that uses them they sit on one line between the same two
/// neighbours. Taking them out of every outline at once keeps the mesh closed.
fn straight_points(m: &TriMesh, regions: &[Region], locked: &HashSet<u32>) -> HashSet<u32> {
    let mut nbrs: HashMap<u32, (HashSet<u32>, bool)> = HashMap::new();
    for r in regions {
        for l in &r.loops {
            let k = l.len();
            for i in 0..k {
                let (a, b, c) = (l[(i + k - 1) % k], l[i], l[(i + 1) % k]);
                let (pa, pb, pc) = (m.pos[a as usize], m.pos[b as usize], m.pos[c as usize]);
                let (d1, d2) = (sub(pb, pa), sub(pc, pb));
                let straight = crate::geom::len(cross(d1, d2)) <= 1e-9 * crate::geom::len(d1) * crate::geom::len(d2) && dot(d1, d2) > 0.0;
                let e = nbrs.entry(b).or_insert_with(|| (HashSet::new(), true));
                e.0.insert(a);
                e.0.insert(c);
                e.1 &= straight;
            }
        }
    }
    nbrs.into_iter().filter(|(v, (ns, straight))| *straight && ns.len() == 2 && !locked.contains(v)).map(|(v, _)| v).collect()
}

fn merge_regions(m: &TriMesh, keys: &[([i64; 3], i64)], groups: &HashMap<([i64; 3], i64), Vec<usize>>, planes: &[(V3, f64)], straighten: bool) -> Option<Vec<[u32; 3]>> {
    let mut regions = vec![];
    let mut kept: Vec<[u32; 3]> = vec![];
    for key in keys {
        let tris = &groups[key];
        match (tris.len() > 1).then(|| outline(m, tris, planes[tris[0]].0)).flatten() {
            Some(r) => regions.push((r, tris)),
            None => kept.extend(tris.iter().map(|&t| m.tri[t])),
        }
    }
    if straighten {
        let locked: HashSet<u32> = kept.iter().flatten().copied().collect();
        let rs: Vec<Region> = regions.iter().map(|(r, _)| Region { n: r.n, loops: r.loops.clone() }).collect();
        let drop = straight_points(m, &rs, &locked);
        let mut out = kept;
        for (r, _) in &regions {
            let r = Region { n: r.n, loops: r.loops.iter().map(|l| l.iter().copied().filter(|v| !drop.contains(v)).collect()).collect() };
            // A region that can't be filled after the points go fails the whole pass.
            out.extend(fill(m, &r)?);
        }
        return Some(out);
    }
    let mut out = kept;
    for (r, tris) in &regions {
        match fill(m, r) {
            Some(t) => out.extend(t),
            None => out.extend(tris.iter().map(|&t| m.tri[t])),
        }
    }
    Some(out)
}

/// Fewer, larger triangles on every flat region. `planes` gives each
/// triangle's plane; `tol` says how close planes count as one.
pub fn merge(m: &TriMesh, planes: &[(V3, f64)], tol: f64) -> TriMesh {
    let mut groups: HashMap<([i64; 3], i64), Vec<usize>> = HashMap::new();
    for (t, (n, w)) in planes.iter().enumerate() {
        let key = (n.map(|x| (x * 1e7).round() as i64), (w / tol.max(1e-12)).round() as i64);
        groups.entry(key).or_default().push(t);
    }
    let mut keys: Vec<_> = groups.keys().copied().collect();
    keys.sort_unstable();
    let tri = merge_regions(m, &keys, &groups, planes, true).or_else(|| merge_regions(m, &keys, &groups, planes, false)).unwrap_or_else(|| m.tri.clone());
    compact(TriMesh { pos: m.pos.clone(), tri })
}

/// Drops points nothing uses any more.
pub fn compact(mut out: TriMesh) -> TriMesh {
    let mut map = vec![u32::MAX; out.pos.len()];
    let mut pos = vec![];
    for t in &mut out.tri {
        for i in t.iter_mut() {
            if map[*i as usize] == u32::MAX {
                map[*i as usize] = pos.len() as u32;
                pos.push(out.pos[*i as usize]);
            }
            *i = map[*i as usize];
        }
    }
    out.pos = pos;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{csg, mesh, prims};

    #[test]
    fn plate_with_holes_stays_closed_and_shrinks() {
        let plate = prims::block([40.0, 40.0, 4.0]);
        let mut b = plate;
        for (x, y) in [(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (-10.0, 10.0), (0.0, 0.0)] {
            let pin: Vec<_> = prims::cylinder(3.0, 3.0, 6.0, 32).iter().filter_map(|p| p.transformed(&crate::geom::Xf::move_by([x, y, 0.0]))).collect();
            b = csg::subtract(b, pin, 1e-9);
        }
        let (m, planes) = mesh::weld_planes(&b, 1e-7);
        let merged = merge(&m, &planes, 1e-7);
        let (c0, c1) = (mesh::check(&m), mesh::check(&merged));
        assert!(c0.watertight && c1.watertight, "{c1:?}");
        assert_eq!(c1.holes, Some(5));
        assert!((c0.volume - c1.volume).abs() < 1e-6 * c0.volume);
        assert!(merged.tri.len() * 2 < m.tri.len(), "{} -> {}", m.tri.len(), merged.tri.len());
    }
}

