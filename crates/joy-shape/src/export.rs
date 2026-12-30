//! Files out: binary glTF (.glb) for Joy Space, the web and 3D tools, and
//! binary STL for slicers.
//!
//! The .glb writer follows the same layout as Avatar Studio's (one node and
//! material per part under a root node), so Joy Space opens both alike.

use crate::geom::{cross, norm, sub};
use crate::Model;
use serde_json::json;

/// The model (or the named parts) as a binary glTF 2.0 file, in metres.
/// Hard parts are flat-shaded (each triangle carries its own normal); soft
/// parts share normals across gentle bends, so they look smooth.
pub fn glb(model: &Model, only: &[String]) -> Vec<u8> {
    glb_moved(model, only, [0.0; 3])
}

/// sRGB colour (as written in a shape) to the linear numbers glTF stores.
/// Joy 3D turns them back with the exact inverse, so colours round-trip.
fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// [`glb`] with every point moved by `by` (file units, z up) first.
fn glb_moved(model: &Model, only: &[String], by: crate::geom::V3) -> Vec<u8> {
    let to_m = model.unit.mm() / 1000.0;
    let lin = linear;
    let mut bin: Vec<u8> = vec![];
    let (mut views, mut accessors, mut materials, mut meshes, mut nodes) = (vec![], vec![], vec![], vec![], vec![]);
    for p in model.parts.iter().filter(|p| only.is_empty() || only.contains(&p.name)) {
        let mut pos: Vec<f32> = Vec::with_capacity(p.mesh.tri.len() * 9);
        let mut nrm: Vec<f32> = Vec::with_capacity(p.mesh.tri.len() * 9);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        let corners = crate::mesh::corner_normals(&p.mesh, p.smooth, 60.0);
        for (t, cn) in p.mesh.tri.iter().zip(&corners) {
            let [a, b, c] = t.map(|i| crate::geom::add(p.mesh.pos[i as usize], by));
            for (v, n) in [a, b, c].into_iter().zip(cn) {
                // glTF is y-up; Joy Shape is z-up.
                let q = [(v[0] * to_m) as f32, (v[2] * to_m) as f32, (-v[1] * to_m) as f32];
                for k in 0..3 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
                pos.extend(q);
                nrm.extend([n[0] as f32, n[2] as f32, -n[1] as f32]);
            }
        }
        if pos.is_empty() {
            continue;
        }
        let mut view = |bytes: Vec<u8>, bin: &mut Vec<u8>| {
            while bin.len() % 4 != 0 {
                bin.push(0);
            }
            views.push(json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len(), "target": 34962 }));
            bin.extend(bytes);
            views.len() - 1
        };
        let bytes = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
        let pv = view(bytes(&pos), &mut bin);
        let nv = view(bytes(&nrm), &mut bin);
        let first = accessors.len();
        accessors.push(json!({ "bufferView": pv, "componentType": 5126, "count": pos.len() / 3, "type": "VEC3", "min": lo, "max": hi }));
        accessors.push(json!({ "bufferView": nv, "componentType": 5126, "count": nrm.len() / 3, "type": "VEC3" }));
        let c = p.material.color.map(lin);
        let g = p.material.glow;
        materials.push(json!({
            "name": p.material.name,
            "pbrMetallicRoughness": { "baseColorFactor": [c[0], c[1], c[2], 1.0], "metallicFactor": p.material.metal, "roughnessFactor": p.material.rough },
            "emissiveFactor": [c[0] * g, c[1] * g, c[2] * g],
        }));
        let i = meshes.len();
        meshes.push(json!({ "name": p.name, "primitives": [{ "attributes": { "POSITION": first, "NORMAL": first + 1 }, "material": i }] }));
        nodes.push(json!({ "name": p.name, "mesh": i }));
    }
    let root = nodes.len();
    nodes.push(json!({ "name": "joy-shape", "children": (0..root).collect::<Vec<_>>() }));
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let doc = json!({
        "asset": { "version": "2.0", "generator": "Joy Create Joy Shape", "extras": { "joy_shape": 1, "units": model.unit.name() } },
        "scene": 0,
        "scenes": [{ "nodes": [root] }],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{ "byteLength": bin.len() }],
    });
    let mut text = serde_json::to_vec(&doc).unwrap_or_default();
    while text.len() % 4 != 0 {
        text.push(b' ');
    }
    let total = 12 + 8 + text.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend(b"glTF");
    out.extend(2u32.to_le_bytes());
    out.extend((total as u32).to_le_bytes());
    out.extend((text.len() as u32).to_le_bytes());
    out.extend(b"JSON");
    out.extend(text);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(bin);
    out
}

/// Triangles above this make a Joy 3D world noticeably slower to draw on
/// the CPU (it draws every frame on the processor, no GPU yet).
pub const JOY3D_HEAVY: usize = 20_000;

/// A Joy 3D world object: the .glb (metres, y up, standing on its base with
/// its middle at 0,0,0, so `position` is where it stands) and the command
/// that adds it to a world. `file` is the .glb's name as the world will see
/// it, relative to the world's folder.
///
/// Made to match how Joy 3D loads glTF (checked against its loader, not in
/// a running Joy OS): it reads glTF y-up in metres with no scaling, takes baseColorFactor as linear,
/// metallic/roughness/emissive factors and our flat normals, and makes the
/// object's collider from the mesh's own box.
pub fn joy3d(model: &Model, only: &[String], name: &str, file: &str) -> (Vec<u8>, serde_json::Value) {
    let parts: Vec<&crate::Part> = model.parts.iter().filter(|p| only.is_empty() || only.contains(&p.name)).collect();
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &parts {
        for k in 0..3 {
            lo[k] = lo[k].min(p.check.min[k]);
            hi[k] = hi[k].max(p.check.max[k]);
        }
    }
    let by = [-(lo[0] + hi[0]) / 2.0, -(lo[1] + hi[1]) / 2.0, -lo[2]];
    let glb = glb_moved(model, only, by);
    let to_m = model.unit.mm() / 1000.0;
    let size = [(hi[0] - lo[0]) * to_m, (hi[2] - lo[2]) * to_m, (hi[1] - lo[1]) * to_m];
    let triangles: usize = parts.iter().map(|p| p.mesh.tri.len()).sum();
    let mut warnings = vec![];
    if triangles > JOY3D_HEAVY {
        warnings.push(format!("{triangles} triangles is heavy for a Joy 3D world drawn on the CPU; export with detail light"));
    }
    if size.iter().any(|s| *s < 0.01) {
        warnings.push("smaller than 1 cm in a world measured in metres: did the shape use the right units?".to_string());
    }
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let obj = json!({
        "add": { "cmd": "add", "name": name, "file": file, "position": [0.0, 0.0, 0.0] },
        "object": { "name": name, "file": file, "position": [0.0, 0.0, 0.0], "rotation": [0.0, 0.0, 0.0], "scale": [1.0, 1.0, 1.0] },
        "size_m": size.map(round),
        "triangles": triangles,
        "stands_on": "its base, at the object's position (y up, metres)",
        "warnings": warnings,
        "note": "Send \"add\" to a Joy 3D world, or put \"object\" in a scene file's objects. Keep the .glb next to the world's scene, or give file as a full path."
    });
    (glb, obj)
}

/// The model (or the named parts) as binary STL in millimetres, z up, as slicers expect.
pub fn stl(model: &Model, only: &[String]) -> Vec<u8> {
    let to_mm = model.unit.mm();
    let parts: Vec<_> = model.parts.iter().filter(|p| only.is_empty() || only.contains(&p.name)).collect();
    let count: usize = parts.iter().map(|p| p.mesh.tri.len()).sum();
    let mut out = Vec::with_capacity(84 + count * 50);
    let mut head = [0u8; 80];
    let label = b"Joy Shape, millimetres";
    head[..label.len()].copy_from_slice(label);
    out.extend(head);
    out.extend((count as u32).to_le_bytes());
    for p in parts {
        for t in &p.mesh.tri {
            let [a, b, c] = t.map(|i| p.mesh.pos[i as usize]);
            let n = norm(cross(sub(b, a), sub(c, a)));
            for f in n {
                out.extend((f as f32).to_le_bytes());
            }
            for v in [a, b, c] {
                for f in v {
                    out.extend(((f * to_mm) as f32).to_le_bytes());
                }
            }
            out.extend([0u8, 0u8]);
        }
    }
    out
}
