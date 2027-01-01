//! The maker's behaviour, kept the same as where it came from (Joy Create's
//! Joy Space), plus the stand-alone pieces: finish, dressed, change, make.

use crate::design::*;
#[allow(unused_imports)]
use crate::pattern::*;
use crate::recipe::*;
use crate::words::*;
use crate::*;
use joy_shape::kits;

fn ask(t: &str) -> KitAsk {
kit_ask(t).unwrap_or_else(|| panic!("no kit for {t}"))
}
fn knob(k: &KitAsk, n: &str) -> Option<f64> {
k.knobs.iter().find(|x| x.0 == n).map(|x| x.1)
}

#[test]
fn spoken_words_are_read_as_meant() {
    // Found by the end-to-end test: words as people say them.
    assert_eq!(tidy("um, make it a bit wider"), "make it a bit wider");
    assert_eq!(tidy("no, smaller"), "smaller");
    assert_eq!(tidy("uh can you make me like a little birdhouse"), "can you make me a little birdhouse");
    assert_eq!(tidy("a lamp that's about knee high"), "a lamp that's about 50 cm tall");
    assert_eq!(tidy("I'd like a lamp"), "I'd like a lamp");
    assert_eq!(change_of(&tidy("um, make it a bit wider")), Some(Change::Stretch([1.1, 1.0, 1.0])));
    assert_eq!(change_of(&tidy("no, smaller")), Some(Change::Stretch([0.8, 0.8, 0.8])));
    assert_eq!(spell("build a tabel"), "build a table");
    assert_eq!(spell("a chiar"), "a chair");
    assert_eq!(spell("a cable"), "a cable", "a changed letter is another word");
    assert_eq!(ask("a tabel").kit, "table");
    assert_eq!(ask("a small round table").kit, "table");
    assert_eq!(ask("a coffee mug with a handle").kit, ask("a mug").kit);
    assert_eq!(ask("a lamp that's about 50 cm tall").knobs.iter().find(|k| k.0 == "tall").map(|k| k.1), Some(500.0));
        }

#[test]
fn materials_look_like_what_they_are() {
    let oak = look_of("oak").unwrap();
    assert_eq!(oak.grain, Grain::Wood);
    let chrome = look_of("chrome").unwrap();
    assert!(chrome.metal > 0.5 && chrome.rough < 0.1);
    assert_eq!(look_of("marble").unwrap().grain, Grain::Stone);
    assert_eq!(look_of("velvet").unwrap().grain, Grain::Fabric);
    assert!(look_of("glass").unwrap().rough < 0.05);
    // Plain colours still work, and the words people say reach a material.
    assert_eq!(look_of("red").unwrap().grain, Grain::Plain);
    for (said, is) in [("wooden", "oak"), ("mahogany", "cherry"), ("cloth", "fabric"), ("cement", "concrete"), ("chromed", "chrome")] {
        assert_eq!(colour_word(said), Some(is), "{said}");
        assert!(look_of(is).is_some(), "{is}");
    }
    // The grain rides in the gloss and comes back out whole.
    let g = gloss_with_grain(0.42, Grain::Stone);
    assert_eq!((g * 0.5 + 0.001).floor(), 2.0);
    assert!((g - 4.0 - 0.42).abs() < 1e-6);
}

#[test]
fn characters_get_patterns_poses_and_sizes_from_words() {
    // Patterns, with the colour said just before them.
    let k = ask("a white cat with black spots");
    assert_eq!((k.kit.as_str(), k.paint.as_deref(), k.pattern.clone()), ("cat", Some("white"), Some(("spots".to_string(), Some("black".to_string())))));
    assert_eq!(ask("a striped cat").pattern, Some(("stripes".into(), None)));
    assert_eq!(ask("a brown dog with patches").pattern.map(|p| p.0), Some("patches".into()));
    assert_eq!(ask("a brown dog with patches").paint.as_deref(), Some("brown"));
    // Sizes: a giant teddy is big indeed, within what the kit allows.
    let g = knob(&ask("a giant teddy"), "tall").unwrap();
    assert!(g >= 1000.0, "{g}");
    assert!(knob(&ask("a tiny dog"), "long").unwrap() < 300.0);
    // Poses.
    assert!(ask("a teddy bear lying down").lying);
    assert!(!ask("a sitting teddy bear").lying);
    if kits::find("teddy").is_some_and(|t| t.knobs.iter().any(|n| n.name == "wave")) {
        assert_eq!(knob(&ask("a teddy bear waving"), "wave"), Some(1.0));
    } else {
        assert!(kit_ask("a teddy bear waving").is_some());
    }
    let r = kit_recipe("a white cat with black spots lying down", &ask("a white cat with black spots lying down"), "kit");
    assert_eq!((r.pattern.as_str(), r.pattern_colour.as_str(), r.lying), ("spots", "black", true));
    // Changes in words.
    assert_eq!(change_of("give it spots"), Some(Change::Pattern("spots".into(), String::new())));
    assert_eq!(change_of("add black stripes"), Some(Change::Pattern("stripes".into(), "black".into())));
    assert_eq!(change_of("no more spots"), Some(Change::Pattern(String::new(), String::new())));
    assert_eq!(change_of("make it lie down"), Some(Change::Lie(true)));
    assert_eq!(change_of("stand it up"), Some(Change::Lie(false)));
}

#[test]
fn kit_requests_fill_knobs_from_words() {
    let k = ask("a shelf 2 metres wide with five shelves");
    assert_eq!((k.kit.as_str(), knob(&k, "wide"), knob(&k, "shelves")), ("bookcase", Some(2000.0), Some(5.0)));
    let k = ask("build a table 1.5m long and 80 cm deep");
    assert_eq!((k.kit.as_str(), knob(&k, "wide"), knob(&k, "deep")), ("table", Some(1500.0), Some(800.0)));
    let k = ask("a small oak table");
    assert_eq!(k.paint.as_deref(), Some("oak"));
    assert!(knob(&k, "wide").unwrap() < 1200.0);
    let k = ask("make a sign that says Open Late");
    assert_eq!((k.kit.as_str(), k.text.as_deref()), ("sign", Some("Open Late")));
    let k = ask("a sign saying \"Welcome Home\"");
    assert_eq!(k.text.as_deref(), Some("Welcome Home"));
    assert_eq!(ask("a red chair").paint.as_deref(), Some("red"));
    assert_eq!(ask("a tall lamp").kit, "lamp");
    assert_eq!(ask("a picture frame").kit, "frame");
    assert_eq!(ask("a wooden crate").kit, "crate");
    assert_eq!(ask("a planter").kit, "planter");
    assert_eq!(ask("a mug").kit, "cup");
    assert_eq!(ask("a bookcase with 4 shelves 1.8 m tall").kit, "bookcase");
    // More than a kit can say: a model is asked.
    for t in ["a table shaped like a dragon", "a rocket", "a chair for a giant robot cat", "a lamp in the style of a jellyfish"] {
        assert!(kit_ask(t).is_none(), "{t}");
    }
}

#[test]
fn changes_are_understood_without_a_model() {
    assert_eq!(change_of("bigger"), Some(Change::Stretch([1.25; 3])));
    assert_eq!(change_of("make it a lot smaller"), Some(Change::Stretch([1.0 / 1.6; 3])));
    assert_eq!(change_of("taller"), Some(Change::Stretch([1.0, 1.0, 1.25])));
    assert_eq!(change_of("make it a bit wider"), Some(Change::Stretch([1.1, 1.0, 1.0])));
    assert_eq!(change_of("make it 25% smaller"), Some(Change::Stretch([0.75; 3])));
    assert_eq!(change_of("make it 50 percent bigger"), Some(Change::Stretch([1.5; 3])));
    assert_eq!(change_of("move it left"), Some(Change::Move([-0.6, 0.0, 0.0])));
    assert_eq!(change_of("closer"), Some(Change::Move([0.0, 0.0, 0.6])));
    assert_eq!(change_of("turn it around"), Some(Change::Turn(180.0)));
    assert_eq!(change_of("rotate it 30 degrees left"), Some(Change::Turn(30.0)));
    assert_eq!(change_of("make it red"), Some(Change::Paint(String::new(), "red".into())));
    assert_eq!(change_of("make the shade blue"), Some(Change::Paint("shade".into(), "blue".into())));
    assert_eq!(change_of("paint it all white"), Some(Change::Paint("*".into(), "white".into())));
    assert_eq!(change_of("oak"), Some(Change::Paint(String::new(), "oak".into())));
    assert_eq!(change_of("copy it 3 times"), Some(Change::Copies(3)));
    assert_eq!(change_of("make two more"), Some(Change::Copies(2)));
    assert_eq!(change_of("delete it"), Some(Change::Delete));
    assert_eq!(change_of("round the corners"), Some(Change::RoundCorners));
    assert_eq!(change_of("add a hole in the middle"), Some(Change::HoleInMiddle));
    assert_eq!(change_of("undo"), Some(Change::Undo));
    for t in ["make it cozy", "play some music", "build a rocket", "turn the music off", "what is this"] {
        assert_eq!(change_of(t), None, "{t}");
    }
}

#[test]
fn moving_parts_are_read_from_words() {
    assert_eq!(moving_of("make the lid open"), Some(Change::Moving("lid".into(), "hinge".into(), String::new())));
    assert_eq!(moving_of("the door swings on the right"), Some(Change::Moving("door".into(), "hinge".into(), "right".into())));
    assert_eq!(moving_of("make the drawer slide out"), Some(Change::Moving("drawer".into(), "slide".into(), String::new())));
    assert_eq!(moving_of("make the drawer open"), Some(Change::Moving("drawer".into(), "slide".into(), String::new())), "a drawer opens by sliding");
    assert_eq!(moving_of("open the lid"), Some(Change::Open("lid".into(), true)));
    assert_eq!(moving_of("close it"), Some(Change::Open(String::new(), false)));
    assert_eq!(moving_of("open it"), Some(Change::Open(String::new(), true)));
    assert_eq!(moving_of("lift it up"), None);
    assert_eq!(moving_of("make it red"), None);
    assert_eq!(moving_of("build a sign that says Open Late"), None);
    assert_eq!(moving_of("a sign that says the shop is open"), None);
    assert_eq!(change_of("shut the door"), Some(Change::Open("door".into(), false)));
            }

#[test]
fn model_answers_are_read_as_kits_or_joy_shape() {
    assert_eq!(clean("<think>hmm</think>\n```\nunits mm\npart a\n  block 10\n```"), "units mm\npart a\n  block 10\n");
    assert_eq!(clean("units mm\npart a\nblock 10\ncolor red\n\npart a\nsphere radius 5\n"), "units mm\npart a\n  block 10\n  color red\npart a2\n  sphere radius 5\n");
    assert_eq!(clean("units mm\npart wheel\n  cylinder radius 15 height 30\npart front\n  add wheel move -35 0 -10\n  add wheel move 35 0 -10\n"), "units mm\npart wheel\n  cylinder radius 15 height 30\npart front_part\n  cylinder radius 15 height 30 move -35 0 -10\n  add cylinder radius 15 height 30 move 35 0 -10\n");
    assert_eq!(clean("units mm\npart a\n  block 10\nunits mm\npart a\n  block 10\n"), "units mm\npart a\n  block 10\n");
    assert_eq!(clean("units mm\npart top\n  block 10\n"), "units mm\npart top_part\n  block 10\n");
    assert_eq!(clean("units mm\npart a\n  block 10  # the body\n  color brown #8B4513  # brown\npart b\n  block 5\n  color #00FF00\npart c\n  block 5\n  color sparkly\n"), "units mm\npart a\n  block 10\n  color #8b5a2b\npart b\n  block 5\n  color #00ff00\npart c\n  block 5\n");
    let k = kit_answer("kit bookcase wide=1600 shelves=6").unwrap();
    assert_eq!((k.kit.as_str(), k.knobs.len()), ("bookcase", 2));
    assert_eq!(kit_answer("kit sign wide=800 text=\"OPEN\"").unwrap().text.as_deref(), Some("OPEN"));
    assert!(kit_answer("kit spaceship").is_none());
    assert!(how().contains("bookcase") && how().contains("FORMAT"));
}

#[test]
fn placing_words_become_moves() {
    let src = place_words("units mm\npart base\n  block 100 100 20\n  on the floor\npart post\n  cylinder radius 10 height 200\n  on top of base\npart lamp\n  sphere radius 30\n  on top of post\n  move 0 0 -10\npart side\n  block 20 20 20\n  next to base right\n");
    let m = joy_shape::make(&src, true).unwrap();
    let bb = |n: &str| {
        let p = m.parts.iter().find(|p| p.name == n).unwrap();
        let z: Vec<f64> = p.mesh.pos.iter().map(|v| v[2]).collect();
        let x: Vec<f64> = p.mesh.pos.iter().map(|v| v[0]).collect();
        (z.iter().cloned().fold(f64::MAX, f64::min), z.iter().cloned().fold(f64::MIN, f64::max), x.iter().cloned().fold(f64::MAX, f64::min))
    };
    assert!((bb("base").0).abs() < 1e-6, "{src}");
    assert!((bb("post").0 - 20.0).abs() < 1e-6, "{src}");
    assert!((bb("lamp").0 - 210.0).abs() < 1e-3, "{src}");
    assert!((bb("side").2 - 50.0).abs() < 1e-6 && bb("side").0.abs() < 1e-6, "{src}");
}

#[test]
fn every_worked_example_builds_and_looks_right() {
    for (keys, ex) in EXAMPLES {
        let body: String = ex.lines().skip(1).collect::<Vec<_>>().join("\n");
        let src = place_words(&clean(&body));
        let m = joy_shape::make(&src, true).unwrap_or_else(|e| panic!("{}: {e:?}\n{src}", keys[0]));
        let looks = look_problems(ex.lines().next().unwrap().trim_start_matches("EXAMPLE: "), &m);
        assert!(looks.is_empty(), "{}: {looks:?}\n{src}", keys[0]);
    }
    assert!(examples_for("a coffee mug with a big handle")[0].contains("coffee mug"));
    assert!(examples_for("a dog kennel").iter().any(|e| e.contains("small house")));
    assert_eq!(examples_for("a thing").len(), 2);
}

#[test]
fn built_things_are_checked_for_how_they_look() {
    let m = |src: &str| joy_shape::make(src, true).unwrap();
    // A floating ball, a thing below the floor, a mug the size of a house.
    let float = look_problems("a lamp", &m("units mm\npart post\n  cylinder radius 20 height 500 move 0 0 250\npart ball\n  sphere radius 60 move 0 0 900\n"));
    assert!(float.iter().any(|p| p.contains("ball") && p.contains("floats")), "{float:?}");
    // On the eye of a head, not inside it: fine.
    let eye = look_problems("a head", &m("units mm\npart head\n  sphere radius 100 move 0 0 100\npart eye\n  sphere radius 15 move 0 -95 130\n"));
    assert!(eye.is_empty(), "{eye:?}");
    let huge = look_problems("a coffee mug", &m("units mm\npart a\n  cylinder radius 400 height 900 move 0 0 450\n"));
    assert!(huge.iter().any(|p| p.contains("usually")), "{huge:?}");
    let hidden = look_problems("a box", &m("units mm\npart a\n  block 200 200 200 move 0 0 100\npart b\n  block 20 20 20 move 0 0 100\n"));
    assert!(hidden.iter().any(|p| p.contains("hidden inside")), "{hidden:?}");
    let lean = look_problems("a vase", &m("units mm\npart a\n  cylinder radius 60 height 300 move 0 0 150\n  add block 300 40 40 move 150 0 280\n"));
    assert!(lean.iter().any(|p| p.contains("halves")), "{lean:?}");
    // A good one passes.
    let good = look_problems("a table", &m("units mm\npart tabletop\n  block 1200 700 40 move 0 0 730\npart legs\n  block 50 50 730 move -550 -300 365\n  add block 50 50 730 move 550 -300 365\n  add block 50 50 730 move -550 300 365\n  add block 50 50 730 move 550 300 365\n"));
    assert!(good.is_empty(), "{good:?}");
}

#[test]
fn words_make_a_checked_solid_with_no_model() {
    let m = make("a shelf 2 metres wide with five shelves", None, 1).unwrap();
    assert_eq!(m.recipe.kit, "bookcase");
    assert!(m.model.parts.iter().all(|p| p.check.watertight), "{:?}", m.model.report());
    let size = size_mm(&m.model, &[1.0; 3]);
    assert!((size[0] - 2000.0).abs() < 1.0, "{size:?}");
    // No kit and no designer: it says what to do instead.
    let e = make("a chair for a giant robot cat", None, 1).unwrap_err().to_string();
    assert!(e.contains("Joy Shape") && e.contains("bookcase"), "{e}");
}

#[test]
fn changes_said_in_words_change_the_recipe() {
    let r = from_words("a lamp").unwrap();
    let before = size_mm(&finish(&r, true).unwrap(), &[1.0; 3]);
    let (taller, did) = change(&r, "make it taller", None).unwrap();
    assert!(did.contains("taller"), "{did}");
    let after = size_mm(&finish(&taller, true).unwrap(), &[1.0; 3]);
    assert!(after[2] > before[2] * 1.1, "{before:?} then {after:?}");
    // A part by name: only it is painted.
    let parts = finish(&r, true).unwrap().part_names();
    let last = parts.last().unwrap().clone();
    let (red, _) = change(&r, "make it red", Some(&last)).unwrap();
    let m = finish(&red, true).unwrap();
    let red_rgb = look_of("red").unwrap().rgb;
    assert_eq!(m.parts.iter().find(|p| p.name == last).unwrap().material.color, red_rgb);
    assert_ne!(m.parts[0].material.color, red_rgb);
    // Turned and lying things stay closed solids.
    let (turned, _) = change(&r, "turn it 30 degrees left", None).unwrap();
    let (lying, _) = change(&turned, "make it lie down", None).unwrap();
    assert!(finish(&lying, true).unwrap().parts.iter().all(|p| p.check.watertight));
    // What it can't do says what to do instead, and nothing changes.
    let e = change(&r, "make it cozy", None).unwrap_err();
    assert!(e.contains("Joy Shape"), "{e}");
    assert!(change(&r, "move it left", None).unwrap_err().contains("where the thing stands"));
    assert!(change(&r, "make it red", Some("wing")).is_err());
}

#[test]
fn a_pattern_is_drawn_for_pictures_and_kept_off_the_print() {
    let r = from_words("a white cat with black spots").unwrap();
    let solid = finish(&r, true).unwrap();
    let dressed = dressed(&solid, &r);
    assert_eq!(dressed.parts.len(), solid.parts.len() + 1);
    assert!(dressed.parts[1].name.ends_with("-spots"), "{:?}", dressed.part_names());
    assert!(dressed.parts[1].material.color[0] < 0.3);
    let (report, words) = print_check(&solid, "cat", "");
    assert!(report.open_parts.is_empty(), "{words}");
}

#[test]
fn a_designer_is_asked_again_from_its_problems() {
    let mut answers = vec!["units mm\npart a\n  blok 10\n".to_string(), "units mm\npart a\n  block 100 100 100 move 0 0 50\n  color red\n".to_string()];
    let mut seen = vec![];
    let mut designer = |turns: Vec<serde_json::Value>| -> anyhow::Result<String> {
        seen.push(turns.len());
        Ok(answers.remove(0))
    };
    let m = make("a red box shaped like a dragon", Some(&mut designer), 3).unwrap();
    assert!(m.how.contains("2 answers"), "{}", m.how);
    assert_eq!(seen, vec![2, 4]);
    assert!(m.model.parts[0].check.watertight);
    let w = design("a bookcase", "test", 2, |_| Ok("kit bookcase shelves=4".to_string())).unwrap();
    assert_eq!(w.recipe.kit, "bookcase");
    assert!(design("a thing", "test", 2, |_| Ok("hello there".to_string())).is_err());
}

#[test]
fn a_colour_3mf_has_a_colour_per_part() {
    let r = from_words("a red chair").unwrap();
    let m = finish(&r, true).unwrap();
    let file = print::three_mf(&print::solids(&m), "Red chair");
    let files = crate::zip::read(&file).unwrap();
    let body = String::from_utf8(files.into_iter().find(|f| f.0 == "3D/3dmodel.model").unwrap().1).unwrap();
    assert_eq!(body.matches("<base ").count(), m.parts.len());
    assert_eq!(body.matches("<object ").count(), m.parts.len());

}

#[test]
fn an_agent_can_ask_for_a_lit_picture() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = crate::mcp::Server::new(dir.path()).unwrap();
    s.call("make", &serde_json::json!({ "name": "lamp", "words": "a lamp" })).unwrap();
    let got = s.call("look", &serde_json::json!({ "name": "lamp", "style": "lit", "angle": "front", "size": 160 })).unwrap();
    assert_eq!(got.len(), 2);
    assert_eq!(got[1]["type"], "image");
    assert!(s.call("look", &serde_json::json!({ "name": "lamp", "style": "lit", "angle": "sideways" })).is_err());
}

#[test]
fn something_no_kit_has_gets_the_closest_kit_at_once() {
    let (r, how) = close("a big brown owl").unwrap();
    assert_eq!(r.kit, "bird");
    assert!(how.contains("bird kit") && how.contains("owl"), "{how}");
    assert!(r.title.to_lowercase().contains("owl"), "{}", r.title);
    assert!(finish(&r, true).is_ok());
    let (r, _) = close("a polar bear").unwrap();
    assert_eq!(r.kit, "teddy");
    assert!(close("a shelf").is_none(), "a kit fits, so no close match");
    assert!(close("a quantum flux capacitor").is_none());
    // make with no designer: the first look, said so.
    let m = make("a wolf", None, 1).unwrap();
    assert_eq!(m.recipe.kit, "dog");
    assert!(m.how.contains("closest"), "{}", m.how);
}

#[test]
fn one_part_grows_moves_and_turns_with_no_designer() {
    let r = from_words("a lamp").unwrap();
    let before = finish(&r, true).unwrap();
    let names = before.part_names();
    let part = names.last().unwrap().clone();
    let bbox = |m: &joy_shape::Model, n: &str| m.parts.iter().find(|p| p.name == n).map(|p| (p.check.min, p.check.max)).unwrap();
    let (lo0, hi0) = bbox(&before, &part);
    let (bigger, did) = change(&r, "bigger", Some(&part)).unwrap();
    assert!(did.contains(&part) && did.contains("bigger"), "{did}");
    let after = finish(&bigger, true).unwrap();
    let (lo1, hi1) = bbox(&after, &part);
    assert!(hi1[0] - lo1[0] > (hi0[0] - lo0[0]) * 1.05, "{:?} {:?}", (lo0, hi0), (lo1, hi1));
    // Grown about its own middle.
    assert!(((lo1[2] + hi1[2]) - (lo0[2] + hi0[2])).abs() < 1e-3 * (hi0[2] - lo0[2]).max(1.0) + 1e-6);
    // The other parts are as they were.
    for other in names.iter().filter(|n| **n != part) {
        assert_eq!(bbox(&before, other), bbox(&after, other), "{other}");
    }
    let (up, did) = change(&r, "move it up", Some(&part)).unwrap();
    assert!(did.contains("up"), "{did}");
    assert!(bbox(&finish(&up, true).unwrap(), &part).0[2] > lo0[2]);
    let (turned, _) = change(&r, "turn it", Some(&part)).unwrap();
    assert!(finish(&turned, true).is_ok());
    let (longer, did) = change(&r, "longer", Some(&part)).unwrap();
    assert!(did.contains("longer"), "{did}");
    assert!(finish(&longer, true).is_ok());
    assert!(change(&r, "bigger", Some("nothing-like-this")).is_err());
}

#[test]
fn a_first_look_shows_while_the_designer_works_and_its_answer_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut asked = 0;
    let mut designer = |_: Vec<serde_json::Value>| -> anyhow::Result<String> {
        asked += 1;
        Ok("units mm\npart owl\n  ellipsoid 60 50 80 move 0 0 80\n  color brown\n".to_string())
    };
    let mut looks = vec![];
    let m = make_quick("a brown owl", Some(&mut designer), 2, Some(dir.path()), &mut |r: &Made| looks.push(r.recipe.kit.clone())).unwrap();
    assert_eq!(looks, vec!["bird".to_string()], "the bird kit showed first");
    assert!(m.how.contains("designer"), "{}", m.how);
    // The same ask again, said differently: no designer, no wait.
    let mut never = |_: Vec<serde_json::Value>| -> anyhow::Result<String> { panic!("asked again") };
    let again = make_quick("Make me a brown owl please", Some(&mut never), 2, Some(dir.path()), &mut |_: &Made| panic!("no first look needed")).unwrap();
    assert!(again.how.contains("earlier"), "{}", again.how);
    assert_eq!(again.model.part_names(), m.model.part_names());
    assert_eq!(asked, 1);
    assert_eq!(ask_key("Make me a brown owl please"), ask_key("a brown owl"));
}

#[test]
fn parts_keep_moving_in_the_file() {
    assert_eq!(moving_of("make the wheels spin"), Some(Change::Moving("wheels".into(), "spin".into(), String::new())));
    assert_eq!(moving_of("make the tail wag"), Some(Change::Moving("tail".into(), "wag".into(), String::new())));
    assert_eq!(moving_of("make the fan turn"), Some(Change::Moving("fan".into(), "spin".into(), String::new())));
    assert_eq!(moving_of("make the wings flap"), Some(Change::Moving("wings".into(), "wave".into(), String::new())));
    assert_eq!(moving_of("stop the wheels"), Some(Change::Moving("wheels".into(), "still".into(), String::new())));
    assert!(!matches!(change_of("turn the lamp around"), Some(Change::Moving(..))), "a whole turn is not a spinning part");
    assert_eq!(change_of("make the lid open"), Some(Change::Moving("lid".into(), "hinge".into(), String::new())));
    let glb_doc = |glb: &[u8]| -> serde_json::Value {
        let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        serde_json::from_slice(&glb[20..20 + n]).unwrap()
    };
    // A car's four wheels are one part: each spins about its own axle.
    let r = from_words("a red car").unwrap();
    let (spun, did) = change(&r, "make the wheels spin", None).unwrap();
    assert!(did.contains("spinning"), "{did}");
    let m = finish(&spun, true).unwrap();
    assert_eq!(crate::size_mm(&m, &[1.0; 3]), crate::size_mm(&finish(&r, true).unwrap(), &[1.0; 3]), "the still shape is as it was");
    let (mm, anims) = moving(&spun, &m);
    assert_eq!(anims.len(), 4, "{anims:?}");
    assert!(mm.parts.iter().filter(|p| p.name.starts_with("wheels ")).all(|p| p.check.watertight));
    let pivots: Vec<_> = anims.iter().map(|a| a.pivot).collect();
    assert!(pivots.windows(2).all(|w| w[0] != w[1]), "each wheel about its own middle");
    let doc = glb_doc(&joy_shape::export::glb_animated(&mm, &[], &joy_shape::Pictures::new(), &anims));
    let chans = doc["animations"][0]["channels"].as_array().unwrap();
    assert_eq!(chans.len(), 4);
    assert_eq!(chans[0]["target"]["path"], "rotation");
    let (still, _) = change(&spun, "stop the wheels", None).unwrap();
    assert!(moving(&still, &finish(&still, true).unwrap()).1.is_empty());
    // A plane's propeller (the kit's prop part also holds its three wheels, which spin too), a clock's hands, a bird's wings.
    for (w, said, n) in [("a plane", "make the prop spin", 4), ("a clock", "make the hands turn", 0), ("a bird", "make the wings flap", 2)] {
        let r = from_words(w).unwrap();
        let (next, did) = change(&r, said, None).unwrap_or_else(|e| panic!("{w}: {e}"));
        let (_, a) = moving(&next, &finish(&next, true).unwrap());
        assert!(!a.is_empty(), "{w}: {did}");
        if n > 0 {
            assert_eq!(a.len(), n, "{w}: {a:?}");
        }
        if w == "a plane" {
            let prop = a.iter().max_by(|x, y| x.pivot[0].total_cmp(&y.pivot[0])).unwrap();
            assert_eq!(prop.axis, [1.0, 0.0, 0.0], "the propeller at the nose spins about the plane's length");
            assert!(a.iter().filter(|x| x.axis == [0.0, 1.0, 0.0]).count() == 3, "the wheels roll about their axles");
        }
    }
    assert!(change(&from_words("a table").unwrap(), "make the wheels spin", None).is_err(), "no wheels on a table");
    // A dog's and a cat's tails are their own part, so they wag about where they join.
    for w in ["a dog", "a cat", "a sitting dog"] {
        let r = from_words(w).unwrap();
        let (next, did) = change(&r, "make the tail wag", None).unwrap_or_else(|e| panic!("{w}: {e}"));
        let m = finish(&next, true).unwrap();
        assert!(m.parts.iter().all(|p| p.check.watertight), "{w}");
        let (_, a) = moving(&next, &m);
        assert_eq!(a.len(), 1, "{w}: {did} {a:?}");
        assert_eq!(a[0].axis, [0.0, 0.0, 1.0], "{w}");
    }
}

#[test]
fn a_dog_sits_and_stands_and_a_person_sits_on_the_floor() {
    assert_eq!(change_of("make the dog sit"), Some(Change::Pose("sit".into(), 1.0)));
    assert_eq!(change_of("sit down"), Some(Change::Pose("sit".into(), 1.0)));
    assert_eq!(change_of("make it wave"), Some(Change::Pose("wave".into(), 1.0)));
    assert_eq!(change_of("sit it up"), Some(Change::Lie(false)), "sitting up from lying is not a pose");
    assert_ne!(change_of("make the flag wave"), Some(Change::Pose("wave".into(), 1.0)), "a flag keeps waving instead");
    let size = |r: &Recipe| crate::size_mm(&finish(r, true).unwrap(), &[1.0; 3]);
    // Said at the start.
    let sitting = from_words("a sitting dog").unwrap();
    assert!(sitting.knobs.iter().any(|k| k.0 == "sit" && k.1 == 1.0), "{:?}", sitting.knobs);
    // Changed by words.
    let dog = from_words("a dog").unwrap();
    let (sat, did) = change(&dog, "make the dog sit", None).unwrap();
    assert!(did.contains("Sat"), "{did}");
    let (a, b) = (size(&dog), size(&sat));
    assert!(b[2] > a[2], "a sitting dog holds its head higher: {a:?} {b:?}");
    let m = finish(&sat, true).unwrap();
    assert!(m.parts.iter().all(|p| p.check.watertight));
    // It still touches the floor and nothing floats off.
    let low = m.parts.iter().map(|p| p.check.min[2]).fold(f64::MAX, f64::min);
    assert!(low.abs() < 30.0, "lowest point {low}");
    assert!(look("a sitting dog", &m).iter().all(|w| !w.contains("float")), "{:?}", look("a sitting dog", &m));
    let (up, _) = change(&sat, "stand up", None).unwrap();
    assert_eq!(size(&up), a);
    // A person sits on the floor, legs out in front.
    let (person, _) = change(&from_words("a person").unwrap(), "sit down", None).unwrap();
    let pm = finish(&person, true).unwrap();
    assert!(pm.parts.iter().all(|p| p.check.watertight));
    let s = crate::size_mm(&pm, &[1.0; 3]);
    assert!(s[2] < 1200.0 && s[1] > 700.0, "sitting person {s:?}");
    // A table has no poses: said so, with the kits that do.
    let err = change(&from_words("a table").unwrap(), "sit down", None).unwrap_err();
    assert!(err.contains("dog"), "{err}");
}

#[test]
fn things_stack_more_than_one_level_on_the_floor() {
    let levels = |w: &str| crate::stack::stack_of(w).map(|v| v.into_iter().map(|a| a.kit).collect::<Vec<_>>());
    assert_eq!(levels("a lamp on a crate on a table"), Some(vec!["table".to_string(), "crate".into(), "lamp".into()]));
    assert_eq!(levels("a table with a crate on it and a lamp on top"), Some(vec!["table".to_string(), "crate".into(), "lamp".into()]));
    assert_eq!(levels("a stack of three crates"), Some(vec!["crate".to_string(); 3]));
    assert_eq!(levels("a teddy bear on a chair"), Some(vec!["chair".to_string(), "teddy".into()]));
    assert_eq!(levels("a lamp"), None);
    assert_eq!(levels("a cat on the moon"), None, "nothing to stand on");
    let r = from_words("a lamp on a crate on a table").unwrap();
    let m = finish(&r, true).unwrap();
    assert!(m.parts.iter().all(|p| p.check.watertight));
    // Bottom on the floor, each level standing on the one below (no gaps, no sinking in).
    let span = |pre: &str| {
        let ps: Vec<_> = m.parts.iter().filter(|p| p.name.starts_with(pre)).collect();
        (ps.iter().map(|p| p.check.min[2]).fold(f64::MAX, f64::min), ps.iter().map(|p| p.check.max[2]).fold(f64::MIN, f64::max))
    };
    let (t, c, l) = (span("s0_"), span("s1_"), span("s2_"));
    assert!(t.0.abs() < 1e-3, "table on the floor: {t:?}");
    assert!((c.0 - t.1).abs() < 1e-3, "the crate on the table top: {t:?} {c:?}");
    assert!((l.0 - c.1).abs() < 1.0, "a lamp on an open crate rests on its rim: {c:?} {l:?}");
    // "In" the crate stands it on the crate's floor.
    let m = finish(&from_words("a lamp in a crate on a table").unwrap(), true).unwrap();
    let span = |pre: &str| {
        let ps: Vec<_> = m.parts.iter().filter(|p| p.name.starts_with(pre)).collect();
        (ps.iter().map(|p| p.check.min[2]).fold(f64::MAX, f64::min), ps.iter().map(|p| p.check.max[2]).fold(f64::MIN, f64::max))
    };
    let (c, l) = (span("s1_"), span("s2_"));
    assert!(l.0 > c.0 && l.0 < c.0 + 60.0, "a lamp in a crate stands on its floor: {c:?} {l:?}");
    assert_eq!(stack::insides("a lamp in a crate on a table"), vec![false, false, true]);
    assert_eq!(stack::insides("a table with a crate on it and a ball in it"), vec![false, false, true]);
    assert!(r.title.to_lowercase().contains("lamp on"), "{}", r.title);
    // A teddy on a chair sits on the seat, not on top of the back.
    let m = finish(&from_words("a teddy bear on a chair").unwrap(), true).unwrap();
    let chair_top = m.parts.iter().filter(|p| p.name.starts_with("s0_")).map(|p| p.check.max[2]).fold(f64::MIN, f64::max);
    let teddy_low = m.parts.iter().filter(|p| p.name.starts_with("s1_")).map(|p| p.check.min[2]).fold(f64::MAX, f64::min);
    assert!(teddy_low < chair_top * 0.7, "teddy bottom {teddy_low}, chair top {chair_top}");
    let (stacked, _) = change(&r, "make it taller", None).unwrap();
    assert!(finish(&stacked, true).is_ok(), "a stack changes like anything else");
    let three = finish(&from_words("a stack of three crates").unwrap(), true).unwrap();
    assert_eq!(three.parts.iter().filter(|p| p.name.starts_with("s2_")).count() > 0, true);
}

#[test]
fn a_picture_becomes_a_thing_inspired_by_it() {
    let png = joy_shape::preview::png(&finish(&from_words("a red chair").unwrap(), true).unwrap(), 128, Some(joy_shape::preview::View::Corner));
    let mut seen = vec![];
    let mut see = |turns: Vec<serde_json::Value>| -> anyhow::Result<String> {
        seen.push(turns[0]["images"][0].as_str().unwrap().len());
        Ok("<think>it is a chair</think>\n\"A red wooden chair with four legs.\"".to_string())
    };
    let made = crate::picture::from_picture(&png, "", &mut see, None, 1).unwrap();
    assert_eq!(made.recipe.kit, "chair");
    assert!(made.recipe.title.ends_with("inspired by your picture"), "{}", made.recipe.title);
    assert!(made.how.contains("the model saw \"A red wooden chair with four legs\""), "{}", made.how);
    assert!(seen[0] > 100, "the picture went to the model");
    let mut blind = |_: Vec<serde_json::Value>| -> anyhow::Result<String> { Ok("NONE".into()) };
    assert!(crate::picture::from_picture(&png, "", &mut blind, None, 1).is_err());
    let mut any = |_: Vec<serde_json::Value>| -> anyhow::Result<String> { Ok("a chair".into()) };
    assert!(crate::picture::from_picture(b"not a picture", "", &mut any, None, 1).is_err());
    assert_eq!(crate::picture::tidy("Sure! Here it is: a blue teapot with a round lid."), Some("a blue teapot with a round lid".into()));
    // What a real seeing model said for pictures of the lamp and the car kits.
    for (said, kit) in [("a white lampshade on a gray stand with a round base, casting a soft shadow", "lamp"), ("a blue toy truck with a dark gray cargo box on top and black wheels", "car")] {
        let mut see = |_: Vec<serde_json::Value>| -> anyhow::Result<String> { Ok(said.to_string()) };
        let made = crate::picture::from_picture(&png, "", &mut see, None, 1).unwrap_or_else(|e| panic!("{said}: {e}"));
        assert_eq!(made.recipe.kit, kit, "{said}");
    }
}
