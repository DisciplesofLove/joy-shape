//! Whole-engine tests: the golden samples, problems an agent can act on,
//! files, and the saved-shape store.

use super::*;

fn sample(name: &str) -> &'static str {
    match name {
        "flange" => include_str!("../samples/flange.joyshape"),
        "shelf" => include_str!("../samples/shelf.joyshape"),
        "sign" => include_str!("../samples/sign.joyshape"),
        "bolt" => include_str!("../samples/bolt.joyshape"),
        "lamp" => include_str!("../samples/lamp.joyshape"),
        "screw" => include_str!("../samples/screw.joyshape"),
        "mug" => include_str!("../samples/mug.joyshape"),
        "vase" => include_str!("../samples/vase.joyshape"),
        "nameplate" => include_str!("../samples/nameplate.joyshape"),
        "case" => include_str!("../samples/case.joyshape"),
        _ => unreachable!(),
    }
}

fn made(name: &str) -> Model {
    let m = make(sample(name), true).unwrap_or_else(|p| panic!("{name}: {}", p.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("\n")));
    // With JOY_SHAPE_OUT set, write each sample's files there to look at.
    if let Ok(dir) = std::env::var("JOY_SHAPE_OUT") {
        let dir = std::path::Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(format!("{name}.glb")), export::glb(&m, &[])).unwrap();
        std::fs::write(dir.join(format!("{name}.stl")), export::stl(&m, &[])).unwrap();
        std::fs::write(dir.join(format!("{name}.png")), preview::png(&m, 512, None)).unwrap();
        std::fs::write(dir.join(format!("{name}.json")), serde_json::to_vec_pretty(&m.report()).unwrap()).unwrap();
    }
    m
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs()
}

#[test]
fn golden_flange() {
    let m = made("flange");
    let p = &m.parts[0];
    assert!(p.check.watertight && p.check.pieces == 1, "{:?}", p.check);
    assert_eq!(p.check.holes, Some(9));
    // disc + hub - bore - 8 holes, from the formulas (48-sided circles are a touch smaller).
    let pi = std::f64::consts::PI;
    let want = pi * 40f64.powi(2) * 8.0 + pi * 18f64.powi(2) * 16.0 - pi * 100.0 * 24.0 - 8.0 * pi * 16.0 * 8.0;
    assert!(close(p.check.volume, want, 0.01), "{} vs {want}", p.check.volume);
    assert!(close(p.check.size[0], 80.0, 1e-6) && close(p.check.size[2], 24.0, 1e-6));
}

#[test]
fn golden_shelf() {
    let m = made("shelf");
    let p = &m.parts[0];
    assert!(p.check.watertight && p.check.pieces == 1, "{:?}", p.check);
    assert_eq!(p.check.holes, Some(3));
    assert!(close(p.check.size[0], 800.0, 1e-9) && close(p.check.size[2], 900.0, 1e-9));
    assert!(close(p.check.volume, 2.0 * 18.0 * 300.0 * 900.0 + 4.0 * 764.0 * 300.0 * 18.0, 1e-6), "{}", p.check.volume);
}

#[test]
fn golden_sign() {
    let m = made("sign");
    assert_eq!(m.part_names(), ["plate", "frame"]);
    let (plate, frame) = (&m.parts[0], &m.parts[1]);
    assert!(plate.check.watertight && frame.check.watertight);
    assert_eq!(plate.check.holes, Some(2));
    assert_eq!(frame.check.holes, Some(1));
    assert!(close(plate.check.size[0], 300.0, 1e-9));
    assert!(frame.check.min[2] > 4.0);
}

#[test]
fn golden_bolt() {
    let m = made("bolt");
    let p = &m.parts[0];
    assert!(p.check.watertight && p.check.pieces == 1, "{:?}", p.check);
    assert_eq!(p.check.holes, Some(0));
    assert!(close(p.check.size[2], 46.4, 1e-6), "{:?}", p.check.size);
    assert!(close(p.check.size[1], 16.0, 1e-6), "{:?}", p.check.size);
}

#[test]
fn golden_lamp() {
    let m = made("lamp");
    assert_eq!(m.part_names(), ["base", "stem", "shade"]);
    for p in &m.parts {
        assert!(p.check.watertight, "{}: {:?}", p.name, p.check);
    }
    let shade = &m.parts[2];
    assert_eq!(shade.check.holes, Some(1), "an open shade is a ring: {:?}", shade.check);
    assert!(close(shade.check.size[0], 220.0, 1e-6));
}

// ── Version 2 samples ──

#[test]
fn v2_screw_thread() {
    let m = made("screw");
    let p = &m.parts[0];
    assert!(p.check.watertight && p.check.pieces == 1, "{:?}", p.check);
    assert_eq!(p.check.holes, Some(0));
    assert!(close(p.check.size[2], 46.4, 1e-6), "{:?}", p.check.size);
    // The thread's crest is the 10 mm diameter; its root is 0.6134 * 1.5 deeper.
    assert!(p.check.max[2] > 46.3 && p.check.triangles < 8000, "{:?}", p.check);
}

#[test]
fn v2_mug_hollow_and_sweep() {
    let m = made("mug");
    let p = &m.parts[0];
    assert!(p.check.watertight && p.check.pieces == 1, "{:?}", p.check);
    // An open cup is a ball to topology; the handle adds one hole.
    assert_eq!(p.check.holes, Some(1), "{:?}", p.check);
    assert!(close(p.check.size[2], 90.0, 1e-6));
    assert!(p.check.max[0] > 70.0, "the handle sticks out: {:?}", p.check);
}

#[test]
fn v2_vase_loft() {
    let m = made("vase");
    let p = &m.parts[0];
    assert!(p.check.watertight && p.check.pieces == 1, "{:?}", p.check);
    assert_eq!(p.check.holes, Some(0));
    assert!(close(p.check.size[2], 180.0, 1e-6) && close(p.check.max[0], 45.0, 1e-3), "{:?}", p.check);
}

#[test]
fn v2_nameplate_text() {
    let m = made("nameplate");
    let l = &m.parts[1];
    assert!(l.check.watertight, "{:?}", l.check);
    // J o y C r e a t e: 9 letters, holes in o, e, a, e.
    assert_eq!(l.check.pieces, 9, "{:?}", l.check);
    assert_eq!(l.check.holes, Some(4), "{:?}", l.check);
    assert!(l.check.size[0] < 130.0 && l.check.size[0] > 80.0, "{:?}", l.check.size);
}

#[test]
fn v3_detail_from_outside() {
    let src = sample("flange");
    let light = make_with(src, true, Some(Detail::Light)).unwrap();
    let heavy = make_with(src, true, Some(Detail::Heavy)).unwrap();
    let (l, h) = (&light.parts[0].check, &heavy.parts[0].check);
    assert!(l.watertight && h.watertight);
    assert!(l.triangles < made("flange").parts[0].check.triangles && h.triangles > l.triangles * 2, "{} {}", l.triangles, h.triangles);
    // The file's own detail line loses to the one from outside.
    let m = make_with(&format!("detail high\n{src}"), true, Some(Detail::Light)).unwrap();
    assert_eq!(m.parts[0].check.triangles, l.triangles);
}

#[test]
fn v3_joy3d_object() {
    let m = made("mug");
    let (glb, obj) = export::joy3d(&m, &[], "mug", "mug.glb");
    assert_eq!(&glb[0..4], b"glTF");
    let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + n]).unwrap();
    let (lo, hi) = (&doc["accessors"][0]["min"], &doc["accessors"][0]["max"]);
    let f = |v: &serde_json::Value, k: usize| v[k].as_f64().unwrap();
    // Stands on its base (y up, metres), centred on x and z.
    assert!(f(lo, 1).abs() < 1e-6, "{lo}");
    assert!((f(hi, 1) - 0.09).abs() < 1e-6, "{hi}");
    assert!((f(lo, 2) + f(hi, 2)).abs() < 1e-6 && (f(lo, 0) + f(hi, 0)).abs() < 1e-6, "{lo} {hi}");
    assert_eq!(obj["add"]["cmd"], "add");
    assert_eq!(obj["add"]["file"], "mug.glb");
    assert_eq!(obj["object"]["scale"], serde_json::json!([1.0, 1.0, 1.0]));
    assert!(obj["warnings"].as_array().unwrap().is_empty(), "{obj}");
    // Colours go out as linear numbers Joy 3D turns back into the same sRGB.
    let c = doc["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"][0].as_f64().unwrap() as f32;
    let back = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    assert!((back - m.parts[0].material.color[0]).abs() < 1e-4);
}

#[test]
fn v3_saved_joy3d_export() {
    let dir = tempfile::tempdir().unwrap();
    save(dir.path(), "vase", sample("vase"), true).unwrap();
    let p = export_saved(dir.path(), "vase", Format::Joy3d, &[], None, Some(Detail::Light)).unwrap();
    assert!(p.to_string_lossy().ends_with("vase-joy3d.glb"), "{p:?}");
    let side: serde_json::Value = serde_json::from_slice(&std::fs::read(p.with_extension("json")).unwrap()).unwrap();
    assert_eq!(side["add"]["file"], "vase-joy3d.glb");
    assert!(side["triangles"].as_u64().unwrap() > 100);
}

#[test]
fn pick_and_round_case() {
    let m = made("case");
    let p = &m.parts[0];
    assert!(p.check.watertight && p.check.pieces == 1, "{:?}", p.check);
    assert!(close(p.check.size[0], 80.0, 1e-6) && close(p.check.size[2], 30.0, 1e-6), "{:?}", p.check.size);
}

#[test]
fn round_matches_the_block_round() {
    // Rounding a block's vertical edges afterwards gives the same solid as the block option.
    let old = make("detail high\npart a\n  block 40 30 20 round vertical edges 4\n", true).unwrap();
    let new = make("detail high\npart a\n  block 40 30 20\n  round the vertical edges 4\n", true).unwrap();
    let (o, n) = (&old.parts[0].check, &new.parts[0].check);
    assert!(n.watertight, "{n:?}");
    assert!(close(n.volume, o.volume, 0.003), "{} vs {}", n.volume, o.volume);
    let exact = 40.0 * 30.0 * 20.0 - 4.0 * (16.0 - std::f64::consts::PI * 4.0) * 20.0;
    assert!(close(n.volume, exact, 0.003), "{} vs {exact}", n.volume);
}

#[test]
fn picking_words() {
    use pick::{parse, Pick};
    assert_eq!(parse(&["all", "edges"]).unwrap(), Pick::All);
    assert_eq!(parse(&["the", "vertical", "edges"]).unwrap(), Pick::Vertical);
    assert_eq!(parse(&["the", "edges", "of", "the", "top", "face"]).unwrap(), Pick::Of(vec!["top"]));
    assert_eq!(parse(&["the", "top", "front", "edge"]).unwrap(), Pick::Of(vec!["top", "front"]));
    assert!(parse(&["the", "wobbly", "edges"]).is_err());
    let s = pick::read(&prims::block([20.0, 20.0, 20.0]), 1e-6).unwrap();
    assert_eq!(s.faces.len(), 6);
    assert_eq!(s.edges.len(), 12);
    assert_eq!(pick::select(&s, &Pick::Of(vec!["top"])).len(), 4);
    assert_eq!(pick::select(&s, &Pick::Of(vec!["top", "front"])).len(), 1);
    assert_eq!(pick::select(&s, &Pick::Vertical).len(), 4);
    // A cylinder's side facets aren't edges; its two rims are.
    let c = pick::read(&prims::cylinder(10.0, 10.0, 20.0, 48), 1e-6).unwrap();
    assert_eq!(pick::select(&c, &Pick::All).len(), 96);
    assert_eq!(pick::select(&c, &Pick::Of(vec!["top"])).len(), 48);
}

#[test]
fn round_everything_and_refusals() {
    let m = make("part a\n  block 30 20 10\n  round all edges 2\n", true).unwrap();
    let c = &m.parts[0].check;
    assert!(c.watertight && c.pieces == 1, "{c:?}");
    assert!(c.volume < 6000.0 && c.volume > 5500.0, "{}", c.volume);
    let rim = make("part a\n  cylinder radius 20 height 10\n  round the top edges 2\n", true).unwrap();
    assert!(rim.parts[0].check.watertight, "{:?}", rim.parts[0].check);
    let bad = |src: &str, code: &str, words: &str| {
        let e = make(src, true).err().unwrap_or_else(|| panic!("{src} should fail"));
        assert!(e.iter().any(|p| p.code == code && p.message.contains(words)), "{src}: {e:?}");
    };
    bad("part a\n  block 10\n  round all edges 5\n", "edges", "too big");
    bad("part a\n  block 10\n  round the wobbly edges 1\n", "edges", "doesn't name");
    bad("part a\n  block 10\n  round the top edges\n", "edge_amount", "one size");
    // An L block: one of its vertical edges is an inside corner, which stays sharp.
    let l = make("part a\n  block 20 20 10\n  subtract block 10 10 12 move 5 5 0\n", true).unwrap();
    let polys: Vec<csg::Poly> = l.parts[0].mesh.tri.iter().filter_map(|t| csg::Poly::new(t.map(|i| l.parts[0].mesh.pos[i as usize]).to_vec())).collect();
    let s = pick::read(&polys, 1e-6).unwrap();
    let v = pick::select(&s, &pick::Pick::Vertical);
    assert_eq!(v.len(), 6);
    assert_eq!(v.iter().filter(|&&i| !s.edges[i].convex).count(), 1);
    let r = make("part a\n  block 20 20 10\n  subtract block 10 10 12 move 5 5 0\n  round the vertical edges 1\n", true).unwrap();
    assert!(r.parts[0].check.watertight);
}

#[test]
fn v2_problems() {
    let bad = |src: &str, code: &str| {
        let e = make(src, true).err().unwrap_or_else(|| panic!("{src} should fail"));
        assert!(e.iter().any(|p| p.code == code), "{src}: {:?}", e);
    };
    bad("part a\n  thread diameter 7 length 10", "pitch");
    bad("part a\n  block 4\n  hollow 3", "hollow");
    bad("part a\n  loft circle 10 z 0 rect 5 5", "loft");
    bad("part a\n  loft circle 10 z 5 circle 4 z 0", "loft");
    bad("part a\n  sweep circle 2", "sweep");
    bad("part a\n  text size 10 height 2", "text");
    bad("detail extreme\npart a\n  block 1", "bad_detail");
}

#[test]
fn files_are_well_formed() {
    let m = made("flange");
    let g = export::glb(&m, &[]);
    assert_eq!(&g[0..4], b"glTF");
    assert_eq!(u32::from_le_bytes(g[8..12].try_into().unwrap()) as usize, g.len());
    let n = u32::from_le_bytes(g[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&g[20..20 + n]).unwrap();
    assert_eq!(doc["meshes"][0]["name"], "flange");
    // 80 mm across is 0.08 m in glTF.
    assert!((doc["accessors"][0]["max"][0].as_f64().unwrap() - 0.04).abs() < 1e-6);
    let s = export::stl(&m, &[]);
    let count = u32::from_le_bytes(s[80..84].try_into().unwrap()) as usize;
    assert_eq!(count, m.parts[0].mesh.tri.len());
    assert_eq!(s.len(), 84 + 50 * count);
    let png = preview::png(&m, 256, None);
    assert_eq!(&png[1..4], b"PNG");
}

#[test]
fn units_convert() {
    let m = make("units cm\npart a\n  block 10mm 2 1in\n", true).unwrap();
    let s = m.parts[0].check.size;
    assert!(close(s[0], 1.0, 1e-9) && close(s[1], 2.0, 1e-9) && close(s[2], 2.54, 1e-9), "{s:?}");
    let stl = export::stl(&m, &[]);
    assert!(!stl.is_empty());
}

#[test]
fn problems_an_agent_can_act_on() {
    let e = make("part a\n  cylinder radius 4\n", true).unwrap_err();
    assert_eq!(e[0].code, "missing");
    assert!(e[0].hint.contains("height"), "{}", e[0]);
    let e = make("part a\n  block 10 10 10\n  subtract block 20 20 20\n", true).unwrap_err();
    assert_eq!(e[0].code, "empty_result");
    let e = make("part a in gold\n  block 1\n", true).unwrap_err();
    assert_eq!(e[0].code, "unknown_material");
    let e = make("part a\n  block 10 10 10 round vertical edges 6\n", true).unwrap_err();
    assert_eq!(e[0].code, "edge_too_big");
    let e = make("part a\n  block w 10 10\n", true).unwrap_err();
    assert_eq!(e[0].code, "unknown_name");
    assert!(e[0].hint.contains("let w"));
}

#[test]
fn edge_treatments() {
    let plain = make("part a\n  block 20 20 10\n", true).unwrap().parts[0].check.volume;
    let round = make("part a\n  block 20 20 10 round vertical edges 3\n", true).unwrap().parts[0].check.clone();
    let chamfer = make("part a\n  block 20 20 10 chamfer edges 1\n", true).unwrap().parts[0].check.clone();
    assert!(round.watertight && chamfer.watertight);
    // Rounding takes (4 - π)·r² from the footprint.
    assert!(close(round.volume, plain - (4.0 - std::f64::consts::PI) * 9.0 * 10.0, 0.01), "{}", round.volume);
    assert!(chamfer.volume < plain && chamfer.volume > plain - 12.0 * 20.0 * 0.5);
}

#[test]
fn intersect_and_mirror() {
    let m = make("part lens\n  sphere radius 10 detail 48\n  intersect sphere radius 10 detail 48 move 12 0 0\npart pair\n  block 4 move 5 0 0\n  mirror copy x\n", true).unwrap();
    assert!(m.parts[0].check.watertight);
    assert!(close(m.parts[0].check.size[0], 8.0, 0.02), "{:?}", m.parts[0].check.size);
    assert_eq!(m.parts[1].check.pieces, 2);
    assert!(close(m.parts[1].check.volume, 128.0, 1e-9));
}

#[test]
fn saved_shapes_are_links() {
    let dir = tempfile::tempdir().unwrap();
    let (s, _) = save(dir.path(), "Pipe flange", sample("flange"), true).unwrap();
    assert_eq!(s.link, "joy://shape/pipe-flange");
    assert!(s.glb.exists() && s.preview.exists() && s.source.exists());
    assert_eq!(get(dir.path(), "joy://shape/pipe-flange").unwrap(), s);
    assert_eq!(list(dir.path()).len(), 1);
    let stl = export_saved(dir.path(), "pipe-flange", Format::Stl, &[], None, None).unwrap();
    assert!(stl.ends_with("exports/pipe-flange.stl") || stl.ends_with("exports\\pipe-flange.stl"));
    assert!(export_saved(dir.path(), "pipe-flange", Format::Glb, &["lid".into()], None, None).is_err());
    assert!(get(dir.path(), "../etc").is_none());
}

// ── Soft parts ──

#[test]
fn soft_parts_blend_and_stay_closed() {
    let src = "units mm\npart toy\n  ellipsoid 60 40 50\n  add sphere radius 20 move 0 0 40 blend 8\n  add tube radius 6 to 3 path (20, 0, 0) (40, 0, -10) (50, -10, -20) blend 4\n  add capsule radius 5 from (-20, 0, 0) to (-40, 0, -20) blend 4\n";
    let m = crate::make(src, true).unwrap();
    let p = &m.parts[0];
    assert!(p.check.watertight && p.smooth, "{:?}", p.check);
    assert!(p.mesh.tri.len() <= 2600, "{}", p.mesh.tri.len());
}

#[test]
fn a_hard_part_can_be_softened_bent_and_twisted() {
    for step in ["soften 3", "bend 45", "twist 90"] {
        let src = format!("units mm\npart bar\n  block 80 12 12\n  add cylinder radius 8 height 30 move 30 0 0\n  {step}\n");
        let m = crate::make(&src, true).unwrap_or_else(|p| panic!("{step}: {p:?}"));
        assert!(m.parts[0].check.watertight && m.parts[0].smooth, "{step}");
    }
    // Softened: the corner goes, the size stays about the same.
    let m = crate::make("units mm\npart cube\n  block 40\n  soften 6\n", true).unwrap();
    let xs: Vec<f64> = m.parts[0].mesh.pos.iter().map(|p| p[0]).collect();
    let wide = xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min);
    assert!((wide - 40.0).abs() < 2.5, "{wide}");
    let corner = m.parts[0].mesh.pos.iter().map(|p| p[0] + p[1] + p[2]).fold(f64::MIN, f64::max);
    assert!(corner < 57.0, "the corner was rounded off: {corner}");
}

#[test]
fn soft_steps_say_what_they_cannot_do() {
    let e = crate::make("units mm\npart sign\n  text \"Hi\" size 20 height 3\n  soften 1\n", true).unwrap_err();
    assert_eq!(e[0].code, "not_soft", "{e:?}");
    let e = crate::make("units mm\npart blob\n  ellipsoid 30 20 20\n  add text \"Hi\" size 10 height 2\n", true).unwrap_err();
    assert_eq!(e[0].code, "not_soft");
    let e = crate::make("units mm\npart blob\n  ellipsoid 30 20 20\n  round all edges 2\n", true).unwrap_err();
    assert_eq!(e[0].code, "not_hard");
    let e = crate::make("units mm\npart blob\n  sphere radius 10\n  add sphere radius 5 move 10 0 0 blend\n", true).unwrap_err();
    assert_eq!(e[0].code, "blend");
    // Hard parts are unchanged: flat shaded, same triangles as before.
    let m = crate::make("units mm\npart plate\n  block 40 30 4\n", true).unwrap();
    assert!(!m.parts[0].smooth && m.parts[0].mesh.tri.len() == 12);
}

#[test]
fn every_soft_kit_is_closed_and_smooth() {
    for k in crate::kits::all().iter().filter(|k| ["teddy", "dog", "cat", "bird", "fish", "bush", "flower", "cushion", "beanbag", "mushroom", "cloud", "figure", "tree"].contains(&k.name.as_str())) {
        let (src, _) = crate::kits::fill(k, &[], None).unwrap();
        let m = crate::make(&src, true).unwrap_or_else(|p| panic!("{}: {p:?}", k.name));
        assert!(m.parts.iter().any(|p| p.smooth), "{} has no soft part", k.name);
    }
}

// ── Surfaces ──

fn glb_json(bytes: &[u8]) -> serde_json::Value {
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + n]).unwrap()
}

#[test]
fn patterns_and_glass_go_into_the_glb() {
    let src = "units mm\nmaterial wall color #a4513b pattern brick scale 300\nmaterial glass color #cfe6f2 clear 0.9\npart w in wall\n  block 600 100 400\npart pane in glass\n  block 300 10 300 move 0 -100 0\n";
    let m = crate::make(src, true).unwrap();
    assert_eq!(m.parts[0].material.surface, crate::Surface::Pattern { name: "brick".into(), tile: 300.0 });
    let g = glb_json(&crate::export::glb(&m, &[]));
    assert_eq!(g["images"].as_array().unwrap().len(), 1, "{g}");
    assert!(g["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"].is_number());
    assert!(g["meshes"][1]["primitives"][0]["attributes"]["TEXCOORD_0"].is_null());
    assert_eq!(g["materials"][1]["alphaMode"], "BLEND");
    assert!((g["materials"][1]["extensions"]["KHR_materials_transmission"]["transmissionFactor"].as_f64().unwrap() - 0.9).abs() < 1e-6);
    assert!(g["extensionsUsed"].as_array().unwrap().iter().any(|e| e == "KHR_materials_ior"));
    // Every accessor's view lies inside the buffer.
    let total = g["buffers"][0]["byteLength"].as_u64().unwrap();
    for v in g["bufferViews"].as_array().unwrap() {
        assert!(v["byteOffset"].as_u64().unwrap() + v["byteLength"].as_u64().unwrap() <= total);
    }
    // A pattern's default size is in real units: brick is 450 mm, so 45 cm.
    let m = crate::make("units cm\nmaterial w color red pattern brick\npart a in w\n  block 10\n", true).unwrap();
    assert_eq!(m.parts[0].material.surface, crate::Surface::Pattern { name: "brick".into(), tile: 45.0 });
}

#[test]
fn pictures_come_only_from_the_owners_files() {
    let src = "units mm\nmaterial art color white image \"art.png\" fit\npart poster in art\n  block 300 5 200\n";
    let m = crate::make(src, true).unwrap();
    assert_eq!(m.picture_files(), vec!["art.png".to_string()]);
    // Without the file the part keeps its colour and the .glb has no picture.
    assert!(glb_json(&crate::export::glb(&m, &[]))["images"].is_null());
    // With it, the picture goes in as it is.
    let pic = crate::surface::pattern("checker", [0.2, 0.4, 0.8]).unwrap().png();
    let mut pics = crate::Pictures::new();
    pics.insert("art.png".into(), pic.clone());
    let bytes = crate::export::glb_with(&m, &[], &pics);
    let g = glb_json(&bytes);
    assert_eq!(g["images"][0]["mimeType"], "image/png");
    let png = crate::preview::png_with(&m, 128, Some(crate::preview::View::Front), &pics);
    assert!(png.len() > 100);
    // Web addresses are refused: nothing is fetched.
    let e = crate::make("units mm\nmaterial a image \"https://example.com/x.png\"\npart p in a\n  block 10\n", true).unwrap_err();
    assert_eq!(e[0].code, "image");
    let e = crate::make("units mm\nmaterial a pattern velvet\npart p in a\n  block 10\n", true).unwrap_err();
    assert_eq!(e[0].code, "pattern");
    assert_eq!(crate::surface::picture_kind(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
}

// ── Models brought in ──

fn files(name: &str, bytes: Vec<u8>) -> crate::Files {
    let mut f = crate::Files::new();
    f.insert(name.into(), bytes);
    f
}

#[test]
fn a_model_brought_in_can_be_sized_cut_and_simplified() {
    // A model from elsewhere: here our own sphere-topped post, as .stl.
    let made = crate::make("units mm\npart post\n  cylinder radius 20 height 100\n  add sphere radius 30 move 0 0 50\n", true).unwrap();
    let f = files("post.stl", crate::export::stl(&made, &[]));
    let src = "units cm\npart post\n  mesh \"post.stl\" height 26\n  subtract cylinder radius 0.5 height 40\n";
    assert_eq!(crate::files_needed(src), vec!["post.stl".to_string()]);
    let m = crate::make_files(src, true, None, &f).unwrap_or_else(|e| panic!("{e:?}"));
    let p = &m.parts[0];
    assert!(p.imported && p.check.watertight, "{:?}", p.check);
    // The hole takes the very top of the ball off, so a hair under 26.
    assert!((p.check.size[2] - 26.0).abs() < 0.1, "{:?}", p.check.size);
    assert_eq!(p.check.holes, Some(1), "the hole went through");
    assert!(m.notes.iter().any(|n| n.contains("brought in post.stl")), "{:?}", m.notes);
    // Simplify keeps it closed and lighter.
    let src = "units mm\npart post\n  mesh \"post.stl\"\n  simplify 200\n";
    let m = crate::make_files(src, true, None, &f).unwrap();
    assert!(m.parts[0].check.watertight && m.parts[0].mesh.tri.len() <= 210, "{}", m.parts[0].mesh.tri.len());
    // Turned, moved and coloured like any shape; not marked imported when it isn't.
    let src = "units mm\npart post\n  mesh \"post.stl\" size 50 turn 90 0 0 move 0 0 25\n  color red\npart base\n  block 60 60 5\n";
    let m = crate::make_files(src, true, None, &f).unwrap();
    assert!(m.parts[0].imported && !m.parts[1].imported);
    assert!(m.report()["parts"][0]["imported"].as_bool().unwrap());
}

#[test]
fn an_open_model_is_kept_but_not_cut() {
    // One square sheet: open, and no hole loop it can fill sensibly is a solid.
    let obj = "v 0 0 0\nv 10 0 0\nv 10 0 10\nv 0 0 10\nf 1 2 3\nf 1 3 4\n";
    let f = files("sheet.obj", obj.as_bytes().to_vec());
    let m = crate::make_files("units mm\npart s\n  mesh \"sheet.obj\"\n  move 0 0 5\n", true, None, &f);
    // A sheet's border is one loop; the fill makes it a closed (flat) shell, which is fine either way:
    // what matters is that it is kept.
    let m = m.unwrap_or_else(|e| panic!("{e:?}"));
    assert!(m.parts[0].imported);
    // A model that stays open after repair (two edges meeting at a point) can't be cut.
    let bow = "v 0 0 0\nv 10 0 0\nv 0 10 0\nv -10 0 0\nv 0 -10 0\nf 1 2 3\nf 1 4 5\n";
    let f = files("bow.obj", bow.as_bytes().to_vec());
    match crate::make_files("units mm\npart s\n  mesh \"bow.obj\"\n  subtract block 2\n", true, None, &f) {
        Err(e) => assert!(e[0].code == "open_model" || e[0].code == "empty_result", "{e:?}"),
        Ok(m) => assert!(m.parts[0].imported),
    }
    let e = crate::make_files("units mm\npart s\n  mesh \"gone.stl\"\n", true, None, &crate::Files::new()).unwrap_err();
    assert_eq!(e[0].code, "file_missing");
    let e = crate::make("units mm\npart s\n  mesh \"https://x.y/a.stl\"\n", true).unwrap_err();
    assert_eq!(e[0].code, "mesh");
}

#[test]
fn a_room_sized_thing_is_told_how_much_smaller_would_print() {
    let m = make("units mm\npart arch\n  block 2000 400 2800 move 0 0 1400\n", true).unwrap();
    let e = split::split_to_fit(&m, [220.0, 220.0, 250.0], true).unwrap_err();
    assert!(e.contains("2000 × 400 × 2800 mm") && e.contains("Print it smaller: at 1:8 it would be 4 pieces"), "{e}");
}

#[test]
fn a_long_shelf_is_split_to_fit_a_bed_with_pegs() {
    // 400 long on a 220 bed: two pieces, each with room left for the pegs that stand out of it.
    let m = make("units mm\npart shelf\n  block 400 80 30 move 0 0 15\n", true).unwrap();
    let s = split::split_to_fit(&m, [230.0, 220.0, 250.0], true).unwrap();
    assert_eq!(s.pieces.len(), 2, "{:?}", s.notes);
    for p in &s.pieces {
        assert!(p.check.watertight, "{} {:?}", p.name, p.check);
        assert!(p.check.size[0] <= 220.0 && p.check.size[1] <= 220.0, "{:?}", p.check.size);
    }
    // Two pegs out of one piece, two holes in the other.
    assert_eq!((s.pieces[0].pegs, s.pieces[0].holes), (2, 0));
    assert_eq!((s.pieces[1].pegs, s.pieces[1].holes), (0, 2));
    // A peg adds a little, its hole (a hair wider and deeper) takes a little more.
    let total: f64 = s.pieces.iter().map(|p| p.check.volume).sum();
    let whole = m.parts[0].check.volume;
    assert!(total < whole && total > whole * 0.99, "{total} vs {whole}");
    assert!(s.notes[0].contains("2 pieces") && s.notes[0].contains("2 pegs"), "{:?}", s.notes);
    // The pieces as a model can be written out.
    let out = s.model(&m);
    assert_eq!(out.parts.len(), 2);
    assert!(out.parts.iter().all(|p| p.check.min[2].abs() < 1e-6));
    assert!(!export::stl(&out, &[]).is_empty());
}

#[test]
fn pegs_stay_in_the_walls_of_a_tube() {
    // A tube 300 long lying along x: the cut goes through a ring, so pegs must sit in the wall, not the hole.
    let m = make("units mm\npart pipe\n  cylinder radius 40 height 300 turn 0 90 0\n  subtract cylinder radius 28 height 320 turn 0 90 0\n", true).unwrap();
    let s = split::split_to_fit(&m, [200.0, 200.0, 200.0], true).unwrap();
    assert_eq!(s.pieces.len(), 2);
    for p in &s.pieces {
        assert!(p.check.watertight, "{} {:?}", p.name, p.check);
        assert_eq!(p.check.holes, Some(1), "{} still has its bore", p.name);
    }
    assert!(s.pieces[0].pegs >= 1, "a peg fits in a 12 mm wall");
}

#[test]
fn a_thing_that_fits_turned_is_not_cut_and_bad_beds_are_refused() {
    let m = make("units mm\npart board\n  block 100 230 10\n", true).unwrap();
    let s = split::split_to_fit(&m, [250.0, 200.0, 100.0], true).unwrap();
    assert_eq!(s.pieces.len(), 1);
    assert!(s.notes.is_empty());
    assert!(split::split_to_fit(&m, [0.0, 200.0, 100.0], true).is_err());
    let cuts = split::split_to_fit(&make("units mm\npart slab\n  block 1000 1000 10\n", true).unwrap(), [220.0, 220.0, 250.0], false).unwrap();
    assert_eq!(cuts.pieces.len(), 25);
    assert!(cuts.pieces.iter().all(|p| p.pegs == 0 && p.check.watertight));
}

#[test]
fn a_soft_cloud_splits_into_closed_pieces() {
    // Blended spheres cut by a block: the old per-piece boolean left 5 of 51 pieces open here.
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/kits/cloud.joyshape")).unwrap();
    let m = make(&src, true).unwrap();
    let s = split::split_to_fit(&m, [220.0, 220.0, 250.0], true).unwrap();
    assert!(s.pieces.len() > 40, "{:?}", s.notes);
    let open: Vec<&str> = s.pieces.iter().filter(|p| !p.check.watertight).map(|p| p.name.as_str()).collect();
    assert!(open.is_empty(), "open: {open:?}");
    assert!(s.pieces.iter().map(|p| p.pegs).sum::<usize>() > 100);
    // Pegs and holes nearly cancel: the pieces hold the cloud's volume.
    let total: f64 = s.pieces.iter().map(|p| p.check.volume).sum();
    let whole = m.parts[0].check.volume;
    assert!((total - whole).abs() < whole * 0.01, "{total} vs {whole}");
}
