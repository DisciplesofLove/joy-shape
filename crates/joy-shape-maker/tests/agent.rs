//! A scripted agent drives the MCP server end to end, the way a model would:
//! it starts the session, reads the tools, makes ten things (eight from
//! words, two written in Joy Shape, one of them with a mistake it fixes from
//! the error text alone), looks at them, changes them, checks one for
//! printing, splits one, and exports every format.
//!
//! With JOY_SHAPE_TRANSCRIPT set to a file name, it writes what was said
//! both ways as Markdown (pictures left out).

use joy_shape_maker::mcp::Server;
use serde_json::{json, Value};

struct Agent {
    server: Server,
    id: u64,
    log: Vec<String>,
}

impl Agent {
    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let ask = json!({ "jsonrpc": "2.0", "id": self.id, "method": method, "params": params });
        let reply = self.server.handle(&ask).expect("a request is answered");
        assert_eq!(reply["id"], self.id);
        reply
    }

    /// Calls a tool: (is_error, its text, how many pictures).
    fn call(&mut self, tool: &str, args: Value) -> (bool, String, usize) {
        let r = self.rpc("tools/call", json!({ "name": tool, "arguments": args }));
        let res = &r["result"];
        let content = res["content"].as_array().cloned().unwrap_or_default();
        let text: String = content.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n");
        let pics = content.iter().filter(|c| c["type"] == "image").inspect(|c| {
            assert_eq!(c["mimeType"], "image/png");
            assert!(c["data"].as_str().unwrap().starts_with("iVBORw0KGgo"), "a PNG");
        }).count();
        let short: String = text.chars().take(900).collect();
        self.log.push(format!("**agent** `{tool}` {}\n\n**joy-shape**{}{}\n\n```\n{short}{}\n```\n", args, if res["isError"] == true { " (error)" } else { "" }, if pics > 0 { format!(" + {pics} picture(s)") } else { String::new() }, if text.len() > short.len() { "\n…" } else { "" }));
        (res["isError"] == true, text, pics)
    }

    fn ok(&mut self, tool: &str, args: Value) -> Value {
        let (err, text, _) = self.call(tool, args.clone());
        assert!(!err, "{tool} {args}: {text}");
        serde_json::from_str(&text).unwrap_or(Value::Null)
    }
}

#[test]
fn an_agent_makes_ten_things_looks_fixes_and_exports() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = Agent { server: Server::new(dir.path()).unwrap(), id: 0, log: vec![] };

    let init = a.rpc("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "script", "version": "1" } }));
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert!(a.server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let tools = a.rpc("tools/list", json!({}));
    let names: Vec<&str> = tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    for t in ["language", "kits", "make", "change", "inspect", "look", "compare", "import", "print_check", "split", "export"] {
        assert!(names.contains(&t), "{t} in {names:?}");
    }
    let (_, guide, _) = a.call("language", json!({}));
    assert!(guide.contains("JOY SHAPE"));

    // Eight from words, each a closed solid at once.
    let said = [
        ("shelf", "a shelf 2 metres wide with five shelves"),
        ("table", "a small oak table"),
        ("teddy", "a huge brown teddy bear with white spots, waving"),
        ("cat", "a white cat with black spots lying down"),
        ("lamp", "a tall lamp"),
        ("chair", "a red chair"),
        ("sign", "a sign that says Open Late"),
        ("snowman", "a snowman"),
    ];
    for (name, words) in said {
        let r = a.ok("make", json!({ "name": name, "words": words }));
        assert!(r["parts"].as_array().unwrap().iter().all(|p| p["watertight"] == true), "{name}: {r}");
    }

    // Two written in Joy Shape. The stool has a mistake: a material it never made.
    let mug = "units mm\nmaterial clay color #d9774b rough 0.6\npart body in clay\n  cylinder radius 40 height 95 move 0 0 47.5\n  subtract cylinder radius 35 height 95 move 0 0 52.6\npart handle in clay\n  torus radius 25 tube 6 turn 90 0 0 move 45 0 50\n";
    let r = a.ok("make", json!({ "name": "mug", "words": "a coffee mug", "source": mug }));
    assert_eq!(r["parts"].as_array().unwrap().len(), 2);
    let stool = "units mm\npart seat in walnut_dark\n  cylinder radius 180 height 40 move 0 0 470\npart legs in walnut_dark\n  cylinder radius 18 height 450 move 120 0 225\n  add cylinder radius 18 height 450 move -60 104 225\n  add cylinder radius 18 height 450 move -60 -104 225\n";
    let (err, why, _) = a.call("make", json!({ "name": "stool", "words": "a three-legged stool", "source": stool }));
    assert!(err, "{why}");
    // The fix is in the error: the line to add.
    let fix = why.split("Add a line above the part: ").nth(1).and_then(|s| s.split(['.', '\n']).next()).unwrap_or_else(|| panic!("no fix in: {why}"));
    assert!(fix.starts_with("material walnut_dark"), "{fix}");
    let fixed = stool.replacen("units mm\n", &format!("units mm\n{fix}\n"), 1);
    a.ok("make", json!({ "name": "stool", "words": "a three-legged stool", "source": fixed }));
    let list = a.ok("list", json!({}));
    assert_eq!(list["things"].as_array().unwrap().len(), 10, "{list}");

    // Look at each: a sheet of four views and the corner view large.
    for name in ["shelf", "table", "teddy", "cat", "lamp", "chair", "sign", "snowman", "mug", "stool"] {
        let (err, _, pics) = a.call("look", json!({ "name": name, "size": 256 }));
        assert!(!err && pics == 2, "{name}");
    }

    // Change by words, on a part, by knobs; undo.
    let before = a.ok("inspect", json!({ "name": "lamp" }))["size_mm"][2].as_f64().unwrap();
    let r = a.ok("change", json!({ "name": "lamp", "words": "make it taller" }));
    assert!(r["size_mm"][2].as_f64().unwrap() > before * 1.1, "{r}");
    // A part by the name inspect gives it.
    let parts = a.ok("inspect", json!({ "name": "mug" }))["parts"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(parts.len() >= 2, "{parts:?}");
    let part = parts.last().unwrap().clone();
    let r = a.ok("change", json!({ "name": "mug", "words": "make it black", "part": part }));
    assert!(r["recipe"]["paint"].to_string().contains(&part), "{r}");
    let r = a.ok("change", json!({ "name": "shelf", "knobs": { "shelves": 3 } }));
    assert!(r["recipe"]["knobs"].to_string().contains("\"shelves\",3"), "{r}");
    a.ok("change", json!({ "name": "teddy", "words": "give it black stripes" }));
    let r = a.ok("change", json!({ "name": "lamp", "undo": true }));
    assert!((r["size_mm"][2].as_f64().unwrap() - before).abs() < 1.0, "{r}");
    let (err, why, _) = a.call("change", json!({ "name": "lamp", "words": "make it cozy" }));
    assert!(err && why.contains("Joy Shape"), "{why}");
    a.call("compare", json!({ "a": "chair", "b": "stool" }));

    // Print: check, split to a small bed, every file format.
    let p = a.ok("print_check", json!({ "name": "mug" }));
    assert!(p["says"].as_str().is_some(), "{p}");
    let s = a.ok("split", json!({ "name": "table", "printer": "300x300x300" }));
    assert!(s["pieces"].as_array().unwrap().len() > 1, "{s}");
    for (name, format) in [("teddy", "glb"), ("mug", "stl"), ("chair", "3mf"), ("cat", "joy3d"), ("stool", "joyshape")] {
        let r = a.ok("export", json!({ "name": name, "format": format }));
        for f in r["wrote"].as_array().unwrap() {
            let f = f.as_str().unwrap();
            assert!(f.starts_with("exports/") && !f.contains(".."), "{f}");
            assert!(dir.path().join(f).metadata().unwrap().len() > 100, "{f}");
        }
    }

    // Bring in a model from inside the workspace; nothing from outside it.
    let stl = std::fs::read(dir.path().join("exports").join("mug.stl")).unwrap();
    std::fs::create_dir_all(dir.path().join("in")).unwrap();
    std::fs::write(dir.path().join("in").join("old-mug.stl"), stl).unwrap();
    let r = a.ok("import", json!({ "file": "in/old-mug.stl", "name": "old-mug" }));
    assert_eq!(r["parts"][0]["imported"], true, "{r}");
    a.ok("change", json!({ "name": "old-mug", "words": "paint it blue" }));
    for bad in ["../x.stl", "C:/Windows/win.ini", "/etc/passwd", "in/../../x.stl"] {
        let (err, why, _) = a.call("import", json!({ "file": bad }));
        assert!(err && (why.contains("inside the workspace") || why.contains("outside")), "{bad}: {why}");
    }
    let (err, why, _) = a.call("make", json!({ "name": "../evil", "words": "a chair" }));
    assert!(err && why.contains("can't be a name"), "{why}");

    if let Ok(out) = std::env::var("JOY_SHAPE_TRANSCRIPT") {
        let root = a.server.shown_root();
        let log = a.log.join("\n").replace(&root.replace('\\', "\\\\"), "<workspace>").replace(&root, "<workspace>");
        std::fs::write(out, format!("# A scripted agent session with joy-shape-mcp\n\nWritten by `cargo test -p joy-shape-maker --test agent` with JOY_SHAPE_TRANSCRIPT set. Long answers are cut at 900 characters; pictures are left out. The workspace folder is shown as `<workspace>`.\n\n{log}")).unwrap();
    }
}
