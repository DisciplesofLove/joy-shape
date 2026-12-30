//! Bringing in a model someone already has: .stl, .obj or .glb bytes become
//! triangles, repaired so they can be changed by words.
//!
//! The engine never opens a file: callers hand over the bytes by the name
//! the shape uses (see [`crate::make_files`]). Sizes come back in
//! millimetres: STL and OBJ files are read as millimetres (what printers
//! and most modellers export), glTF as metres with y up, as its spec says.

use crate::geom::{add, cross, dot, len, mul, sub, V3};
use std::collections::HashMap;

/// Most triangles an imported model may have.
pub const MAX_TRIANGLES: usize = 400_000;

/// Triangles read from a file, in millimetres, z up.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub pts: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
}

/// What [`repair`] did, in words an owner can read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Repair {
    pub welded: usize,
    pub dropped: usize,
    pub flipped: usize,
    pub holes_filled: usize,
    pub open_edges_left: usize,
    pub turned_inside_out: bool,
}

impl Repair {
    pub fn words(&self) -> String {
        let mut v = vec![];
        if self.welded > 0 {
            v.push(format!("joined {} loose points", self.welded));
        }
        if self.dropped > 0 {
            v.push(format!("dropped {} empty or doubled triangles", self.dropped));
        }
        if self.flipped > 0 {
            v.push(format!("turned {} triangles to face out like their neighbours", self.flipped));
        }
        if self.turned_inside_out {
            v.push("turned it right side out".to_string());
        }
        if self.holes_filled > 0 {
            v.push(format!("filled {} holes", self.holes_filled));
        }
        if self.open_edges_left > 0 {
            v.push(format!("{} open edges are left (it can be moved, turned, scaled and coloured, not cut or joined)", self.open_edges_left));
        }
        if v.is_empty() {
            "it was already a clean closed solid".to_string()
        } else {
            v.join(", ")
        }
    }
}

/// Reads a model by its file name's ending (.stl, .obj, .glb), or by its
/// first bytes when the name doesn't say.
pub fn read(name: &str, bytes: &[u8]) -> Result<Mesh, String> {
    let lower = name.to_lowercase();
    let m = if bytes.starts_with(b"glTF") || lower.ends_with(".glb") {
        glb(bytes)?
    } else if lower.ends_with(".obj") {
        obj(bytes)?
    } else if lower.ends_with(".stl") || bytes.len() >= 84 {
        stl(bytes)?
    } else {
        return Err(format!("{name} is not an .stl, .obj or .glb model"));
    };
    if m.tris.is_empty() {
        return Err(format!("{name} has no triangles"));
    }
    if m.tris.len() > MAX_TRIANGLES {
        return Err(format!("{name} has {} triangles; the most is {MAX_TRIANGLES}. Save a lighter copy.", m.tris.len()));
    }
    if m.pts.iter().flatten().any(|v| !v.is_finite()) {
        return Err(format!("{name} has points that are not numbers"));
    }
    Ok(m)
}

/// Binary or text STL.
pub fn stl(bytes: &[u8]) -> Result<Mesh, String> {
    let text_like = bytes.starts_with(b"solid") && std::str::from_utf8(&bytes[..bytes.len().min(2000)]).map(|t| t.contains("facet")).unwrap_or(false);
    let mut corners: Vec<V3> = vec![];
    if text_like {
        let t = String::from_utf8_lossy(bytes);
        for l in t.lines() {
            let mut w = l.split_whitespace();
            if w.next() == Some("vertex") {
                let v: Vec<f64> = w.take(3).filter_map(|x| x.parse().ok()).collect();
                if v.len() != 3 {
                    return Err("a vertex line in the STL doesn't have three numbers".into());
                }
                corners.push([v[0], v[1], v[2]]);
            }
        }
    } else {
        if bytes.len() < 84 {
            return Err("the STL is too short".into());
        }
        let n = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
        if n > MAX_TRIANGLES || bytes.len() < 84 + n * 50 {
            return Err("the STL says it has more triangles than it holds".into());
        }
        for i in 0..n {
            let at = 84 + i * 50 + 12;
            for k in 0..3 {
                let f = |j: usize| f32::from_le_bytes(bytes[at + k * 12 + j * 4..at + k * 12 + j * 4 + 4].try_into().unwrap()) as f64;
                corners.push([f(0), f(1), f(2)]);
            }
        }
    }
    let tris = (0..corners.len() / 3).map(|i| [(i * 3) as u32, (i * 3 + 1) as u32, (i * 3 + 2) as u32]).collect();
    corners.truncate(corners.len() / 3 * 3);
    Ok(Mesh { pts: corners, tris })
}

/// Wavefront OBJ: points and faces (any polygon is cut into a fan); the
/// rest (textures, normals, groups) is ignored.
pub fn obj(bytes: &[u8]) -> Result<Mesh, String> {
    let t = String::from_utf8_lossy(bytes);
    let (mut pts, mut tris) = (vec![], vec![]);
    for l in t.lines() {
        let mut w = l.split_whitespace();
        match w.next() {
            Some("v") => {
                let v: Vec<f64> = w.take(3).filter_map(|x| x.parse().ok()).collect();
                if v.len() != 3 {
                    return Err("a v line in the OBJ doesn't have three numbers".into());
                }
                pts.push([v[0], v[1], v[2]]);
            }
            Some("f") => {
                let n = pts.len() as i64;
                let ids: Result<Vec<u32>, String> = w
                    .map(|x| {
                        let i: i64 = x.split('/').next().unwrap_or("").parse().map_err(|_| format!("'{x}' is not a point number"))?;
                        let i = if i < 0 { n + i } else { i - 1 };
                        if i < 0 || i >= n {
                            return Err(format!("face point {x} is not in the file"));
                        }
                        Ok(i as u32)
                    })
                    .collect();
                let ids = ids?;
                for k in 1..ids.len().saturating_sub(1) {
                    tris.push([ids[0], ids[k], ids[k + 1]]);
                }
                if tris.len() > MAX_TRIANGLES {
                    break;
                }
            }
            _ => {}
        }
    }
    // OBJ is y up by custom; turn it z up.
    let pts = pts.into_iter().map(|p: V3| [p[0], -p[2], p[1]]).collect();
    Ok(Mesh { pts, tris })
}

/// Binary glTF: every triangle mesh under the scene, with its nodes' moves,
/// turned from metres y-up into millimetres z-up.
pub fn glb(bytes: &[u8]) -> Result<Mesh, String> {
    use serde_json::Value;
    let bad = || "the .glb is damaged or not a binary glTF".to_string();
    if bytes.len() < 20 || !bytes.starts_with(b"glTF") {
        return Err(bad());
    }
    let (mut json, mut bin): (Option<&[u8]>, &[u8]) = (None, &[]);
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let n = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let kind = &bytes[at + 4..at + 8];
        let body = bytes.get(at + 8..at + 8 + n).ok_or_else(bad)?;
        if kind == b"JSON" {
            json = Some(body);
        } else if kind == b"BIN\0" && bin.is_empty() {
            bin = body;
        }
        at += 8 + n;
    }
    let doc: Value = serde_json::from_slice(json.ok_or_else(bad)?).map_err(|_| bad())?;
    let read = |i: u64| -> Result<(Vec<f64>, usize), String> {
        let a = &doc["accessors"][i as usize];
        let width = match a["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            _ => return Err(bad()),
        };
        let count = a["count"].as_u64().ok_or_else(bad)? as usize;
        let v = &doc["bufferViews"][a["bufferView"].as_u64().ok_or("a model accessor has no data (sparse or empty accessors aren't read)")? as usize];
        if v["buffer"].as_u64().unwrap_or(0) != 0 {
            return Err("the .glb keeps data in a second file".into());
        }
        let (kind, size) = match a["componentType"].as_u64() {
            Some(5126) => (0, 4),
            Some(5125) => (1, 4),
            Some(5123) => (2, 2),
            Some(5121) => (3, 1),
            _ => return Err("the .glb uses a number type that isn't read".into()),
        };
        let start = v["byteOffset"].as_u64().unwrap_or(0) as usize + a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = v["byteStride"].as_u64().map(|s| s as usize).unwrap_or(width * size);
        let mut out = Vec::with_capacity(count * width);
        for i in 0..count {
            for k in 0..width {
                let o = start + i * stride + k * size;
                let b = bin.get(o..o + size).ok_or_else(bad)?;
                out.push(match kind {
                    0 => f32::from_le_bytes(b.try_into().unwrap()) as f64,
                    1 => u32::from_le_bytes(b.try_into().unwrap()) as f64,
                    2 => u16::from_le_bytes(b.try_into().unwrap()) as f64,
                    _ => b[0] as f64,
                });
            }
        }
        Ok((out, width))
    };
    type M4 = [f64; 16];
    const ONE: M4 = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    let times = |a: &M4, b: &M4| -> M4 {
        let mut r = [0.0; 16];
        for c in 0..4 {
            for rr in 0..4 {
                r[c * 4 + rr] = (0..4).map(|k| a[k * 4 + rr] * b[c * 4 + k]).sum();
            }
        }
        r
    };
    let local = |n: &Value| -> M4 {
        if let Some(m) = n["matrix"].as_array().filter(|m| m.len() == 16) {
            let mut r = [0.0; 16];
            for (i, x) in m.iter().enumerate() {
                r[i] = x.as_f64().unwrap_or(0.0);
            }
            return r;
        }
        let f = |k: &str, d: &[f64]| n[k].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect::<Vec<_>>()).filter(|a| a.len() == d.len()).unwrap_or(d.to_vec());
        let (t, q, s) = (f("translation", &[0., 0., 0.]), f("rotation", &[0., 0., 0., 1.]), f("scale", &[1., 1., 1.]));
        let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
        let rot = [
            1. - 2. * (y * y + z * z), 2. * (x * y + z * w), 2. * (x * z - y * w),
            2. * (x * y - z * w), 1. - 2. * (x * x + z * z), 2. * (y * z + x * w),
            2. * (x * z + y * w), 2. * (y * z - x * w), 1. - 2. * (x * x + y * y),
        ];
        [
            rot[0] * s[0], rot[1] * s[0], rot[2] * s[0], 0.,
            rot[3] * s[1], rot[4] * s[1], rot[5] * s[1], 0.,
            rot[6] * s[2], rot[7] * s[2], rot[8] * s[2], 0.,
            t[0], t[1], t[2], 1.,
        ]
    };
    let nodes = doc["nodes"].as_array().cloned().unwrap_or_default();
    let scene = doc["scene"].as_u64().unwrap_or(0) as usize;
    let mut roots: Vec<usize> = doc["scenes"][scene]["nodes"].as_array().map(|a| a.iter().filter_map(|v| v.as_u64().map(|i| i as usize)).collect()).unwrap_or_default();
    if roots.is_empty() {
        let kids: std::collections::HashSet<u64> = nodes.iter().flat_map(|n| n["children"].as_array().cloned().unwrap_or_default()).filter_map(|v| v.as_u64()).collect();
        roots = (0..nodes.len()).filter(|i| !kids.contains(&(*i as u64))).collect();
    }
    let mut out = Mesh::default();
    let mut todo: Vec<(usize, M4, usize)> = roots.into_iter().map(|i| (i, ONE, 0)).collect();
    let mut seen = 0;
    while let Some((i, parent, depth)) = todo.pop() {
        seen += 1;
        if depth > 64 || seen > 20_000 {
            return Err(bad());
        }
        let Some(node) = nodes.get(i) else { continue };
        let world = times(&parent, &local(node));
        for c in node["children"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()) {
            todo.push((c as usize, world, depth + 1));
        }
        let Some(mesh) = node["mesh"].as_u64().and_then(|k| doc["meshes"].get(k as usize)) else { continue };
        for prim in mesh["primitives"].as_array().into_iter().flatten() {
            if prim["mode"].as_u64().unwrap_or(4) != 4 {
                continue;
            }
            let Some(p) = prim["attributes"]["POSITION"].as_u64() else { continue };
            let (pos, w) = read(p)?;
            if w != 3 {
                return Err(bad());
            }
            let first = out.pts.len() as u32;
            let count = pos.len() / 3;
            for k in 0..count {
                let v = [pos[k * 3], pos[k * 3 + 1], pos[k * 3 + 2]];
                let q = [0, 1, 2].map(|r| world[r] * v[0] + world[4 + r] * v[1] + world[8 + r] * v[2] + world[12 + r]);
                // metres y-up to millimetres z-up
                out.pts.push([q[0] * 1000.0, -q[2] * 1000.0, q[1] * 1000.0]);
            }
            let idx: Vec<u32> = match prim["indices"].as_u64() {
                Some(ix) => read(ix)?.0.iter().map(|v| *v as u32).collect(),
                None => (0..count as u32).collect(),
            };
            if idx.iter().any(|i| *i as usize >= count) {
                return Err(bad());
            }
            // A mirroring node turns triangles inside out; put them back.
            let det = world[0] * (world[5] * world[10] - world[9] * world[6]) - world[4] * (world[1] * world[10] - world[9] * world[2]) + world[8] * (world[1] * world[6] - world[5] * world[2]);
            for t in idx.chunks_exact(3) {
                let t = [first + t[0], first + t[1], first + t[2]];
                out.tris.push(if det < 0.0 { [t[0], t[2], t[1]] } else { t });
            }
            if out.tris.len() > MAX_TRIANGLES {
                return Err(format!("the .glb has over {MAX_TRIANGLES} triangles; save a lighter copy"));
            }
        }
    }
    Ok(out)
}

/// Makes a read model fit to change: points closer than a millionth of its
/// size are joined, empty and doubled triangles go, triangles are turned to
/// agree with their neighbours and to face out, and holes (loops of open
/// edges) are filled with a fan.
pub fn repair(m: Mesh) -> (Mesh, Repair) {
    let mut r = Repair::default();
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &m.pts {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let tol = len(sub(hi, lo)).max(1e-9) * 1e-6;
    // Join points on a grid of cells `tol` wide (looking in the neighbouring cells too).
    let key = |p: V3| [0, 1, 2].map(|k| (p[k] / tol).floor() as i64);
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut pts: Vec<V3> = vec![];
    let mut map = vec![0u32; m.pts.len()];
    for (i, p) in m.pts.iter().enumerate() {
        let c = key(*p);
        let mut found = None;
        'look: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                        if let Some(&j) = list.iter().find(|&&j| len(sub(pts[j as usize], *p)) <= tol) {
                            found = Some(j);
                            break 'look;
                        }
                    }
                }
            }
        }
        map[i] = match found {
            Some(j) => j,
            None => {
                pts.push(*p);
                grid.entry(c).or_default().push(pts.len() as u32 - 1);
                pts.len() as u32 - 1
            }
        };
    }
    r.welded = m.pts.len() - pts.len();
    // Empty and doubled triangles.
    let mut seen = std::collections::HashSet::new();
    let mut tris: Vec<[u32; 3]> = vec![];
    for t in &m.tris {
        let t = t.map(|i| map[i as usize]);
        let area = len(cross(sub(pts[t[1] as usize], pts[t[0] as usize]), sub(pts[t[2] as usize], pts[t[0] as usize])));
        let mut s = t;
        s.sort();
        if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] || area <= tol * tol || !seen.insert(s) {
            r.dropped += 1;
            continue;
        }
        tris.push(t);
    }
    // Agree with neighbours: walk across shared edges; a neighbour that runs
    // a shared edge the same way is turned over.
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (f, t) in tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            by_edge.entry((a.min(b), a.max(b))).or_default().push(f);
        }
    }
    let mut done = vec![false; tris.len()];
    let mut pieces: Vec<Vec<usize>> = vec![];
    for start in 0..tris.len() {
        if done[start] {
            continue;
        }
        done[start] = true;
        let mut piece = vec![start];
        let mut stack = vec![start];
        while let Some(f) = stack.pop() {
            let t = tris[f];
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let shared = &by_edge[&(a.min(b), a.max(b))];
                if shared.len() != 2 {
                    continue;
                }
                let g = if shared[0] == f { shared[1] } else { shared[0] };
                if done[g] {
                    continue;
                }
                let u = tris[g];
                let same_way = (0..3).any(|j| u[j] == a && u[(j + 1) % 3] == b);
                if same_way {
                    tris[g] = [u[0], u[2], u[1]];
                    r.flipped += 1;
                }
                done[g] = true;
                piece.push(g);
                stack.push(g);
            }
        }
        pieces.push(piece);
    }
    // Fill holes: loops of edges with one triangle.
    let mut open: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut count: HashMap<(u32, u32), i32> = HashMap::new();
    for t in &tris {
        for k in 0..3 {
            *count.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
        }
    }
    for (&(a, b), _) in count.iter().filter(|(&(a, b), _)| !count.contains_key(&(b, a))) {
        // The hole's edge runs b -> a around the filling.
        open.entry(b).or_default().push(a);
    }
    let mut used: std::collections::HashSet<(u32, u32)> = Default::default();
    let starts: Vec<u32> = open.keys().copied().collect();
    for s in starts {
        loop {
            let Some(&n) = open.get(&s).and_then(|v| v.iter().find(|&&n| !used.contains(&(s, n)))) else { break };
            let mut ring = vec![s];
            let mut cur = n;
            used.insert((s, n));
            let mut ok = true;
            while cur != s {
                ring.push(cur);
                let Some(&next) = open.get(&cur).and_then(|v| v.iter().find(|&&x| !used.contains(&(cur, x)))) else {
                    ok = false;
                    break;
                };
                used.insert((cur, next));
                cur = next;
                if ring.len() > 100_000 {
                    ok = false;
                    break;
                }
            }
            if !ok || ring.len() < 3 {
                continue;
            }
            let mid = mul(ring.iter().fold([0.0; 3], |a, &i| add(a, pts[i as usize])), 1.0 / ring.len() as f64);
            if ring.len() == 3 {
                tris.push([ring[0], ring[1], ring[2]]);
            } else {
                pts.push(mid);
                let c = pts.len() as u32 - 1;
                for k in 0..ring.len() {
                    tris.push([ring[k], ring[(k + 1) % ring.len()], c]);
                }
            }
            r.holes_filled += 1;
        }
    }
    // Face out: a closed piece with negative volume is inside out.
    let vol: f64 = tris.iter().map(|t| dot(pts[t[0] as usize], cross(pts[t[1] as usize], pts[t[2] as usize])) / 6.0).sum();
    if vol < 0.0 {
        for t in tris.iter_mut() {
            *t = [t[0], t[2], t[1]];
        }
        r.turned_inside_out = true;
    }
    let mut ec: HashMap<(u32, u32), i32> = HashMap::new();
    for t in &tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *ec.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    r.open_edges_left = ec.values().filter(|&&c| c == 1).count();
    let _ = pieces;
    (Mesh { pts, tris }, r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube_stl(binary: bool) -> Vec<u8> {
        let p = |i: usize| [((i & 1) * 10) as f32, (((i >> 1) & 1) * 10) as f32, (((i >> 2) & 1) * 10) as f32];
        // 12 triangles of a 10 mm cube, some wound the wrong way on purpose.
        let tris = [[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
        if binary {
            let mut b = vec![0u8; 80];
            b.extend((tris.len() as u32).to_le_bytes());
            for t in tris {
                b.extend([0u8; 12]);
                for i in t {
                    for c in p(i) {
                        b.extend(c.to_le_bytes());
                    }
                }
                b.extend([0u8; 2]);
            }
            b
        } else {
            let mut s = String::from("solid cube\n");
            for t in tris {
                s += " facet normal 0 0 0\n  outer loop\n";
                for i in t {
                    let v = p(i);
                    s += &format!("   vertex {} {} {}\n", v[0], v[1], v[2]);
                }
                s += "  endloop\n endfacet\n";
            }
            s += "endsolid cube\n";
            s.into_bytes()
        }
    }

    fn volume(m: &Mesh) -> f64 {
        m.tris.iter().map(|t| dot(m.pts[t[0] as usize], cross(m.pts[t[1] as usize], m.pts[t[2] as usize])) / 6.0).sum()
    }

    #[test]
    fn stl_both_kinds_read_and_repair_to_a_closed_cube() {
        for binary in [true, false] {
            let m = read("cube.stl", &cube_stl(binary)).unwrap();
            assert_eq!((m.pts.len(), m.tris.len()), (36, 12));
            let (m, r) = repair(m);
            assert_eq!(m.pts.len(), 8, "{r:?}");
            assert_eq!(r.open_edges_left, 0, "{r:?}");
            assert!((volume(&m) - 1000.0).abs() < 1e-6, "{}", volume(&m));
        }
    }

    #[test]
    fn a_hole_is_filled_and_obj_turns_z_up() {
        // A cube with its top missing, as OBJ quads (y up).
        let obj_text = "v 0 0 0\nv 10 0 0\nv 10 0 10\nv 0 0 10\nv 0 10 0\nv 10 10 0\nv 10 10 10\nv 0 10 10\n\
f 1 4 3 2\nf 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf 4 1 5 8\n";
        let m = read("box.obj", obj_text.as_bytes()).unwrap();
        // OBJ y (0..10) became z.
        assert!(m.pts.iter().all(|p| p[2] >= 0.0 && p[2] <= 10.0));
        let (m, r) = repair(m);
        assert_eq!((r.holes_filled, r.open_edges_left), (1, 0), "{r:?}");
        assert!((volume(&m).abs() - 1000.0).abs() < 1e-6);
        assert!(volume(&m) > 0.0);
    }

    #[test]
    fn our_own_glb_comes_back_the_same_size() {
        let model = crate::make("units mm\npart a\n  block 40 20 10\n  subtract cylinder radius 4 height 12\n", true).unwrap();
        let bytes = crate::export::glb(&model, &[]);
        let (m, r) = repair(read("a.glb", &bytes).unwrap());
        assert_eq!(r.open_edges_left, 0, "{r:?}");
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in &m.pts {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let size = sub(hi, lo);
        assert!((size[0] - 40.0).abs() < 1e-3 && (size[1] - 20.0).abs() < 1e-3 && (size[2] - 10.0).abs() < 1e-3, "{size:?}");
        assert!(read("x.glb", b"glTF\x02\0\0\0garbage").is_err());
        assert!(read("x.stl", &[0u8; 10]).is_err());
    }
}
