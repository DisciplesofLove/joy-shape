//! Asking a model to design a thing: the language guide and worked
//! examples it is shown, tidying its answer, reading a kit line, checking
//! how the result looks, and asking again from the problems found.
//! The model is any function that takes chat turns and gives an answer:
//! this crate never opens the network itself.

use crate::recipe::{kit_recipe, plain, Recipe};
use crate::words::KitAsk;
use anyhow::{bail, Result};
use joy_shape::kits;

pub const EXAMPLES: &[(&[&str], &str)] = &[
    (&["lamp", "light", "post", "pole", "lantern", "sign"], "EXAMPLE: a street lamp
units mm
part base
  cylinder radius 160 height 40
  color black
part post
  cylinder radius 40 height 2000
  on top of base
  color black
part arm
  cylinder radius 20 height 400 turn 0 90 0
  next to post right
  move -20 0 1900
  color black
part light
  sphere radius 110
  under arm
  move 150 0 40
  color yellow"),
    (&["boat", "ship", "car", "truck", "bus", "train", "plane", "vehicle", "toy", "wagon"], "EXAMPLE: a toy truck
units mm
part body
  block 260 110 70
  move 0 0 45
  color red
part cab
  block 90 100 80
  on top of body
  move 75 0 -5
  color red
part window
  block 4 80 40
  next to cab right
  move -2 0 10
  color #9fd3ff
part wheels
  cylinder radius 28 height 124 turn 90 0 0 move -80 0 28
  add cylinder radius 28 height 124 turn 90 0 0 move 80 0 28
  color black"),
    (&["mug", "cup", "glass", "jar", "pot", "vase", "bottle", "bowl", "kettle", "teapot", "handle", "bucket", "can"], "EXAMPLE: a coffee mug
units mm
part body
  cylinder radius 42 height 100
  subtract cylinder radius 36 height 100 move 0 0 8
  on the floor
  color white
part handle
  torus radius 30 tube 7 turn 90 0 0
  next to body right
  move -14 0 50
  color white"),
    (&["table", "desk", "bench", "stool", "shelf", "counter", "furniture", "sofa", "couch", "bed", "cabinet", "podium", "stand", "fence", "gate"], "EXAMPLE: a small table
units mm
part legs
  block 50 50 700 move -500 -250 350
  add block 50 50 700 move 500 -250 350
  add block 50 50 700 move -500 250 350
  add block 50 50 700 move 500 250 350
  color oak
part tabletop
  block 1100 600 40
  on top of legs
  color oak"),
    (&["chair", "seat", "throne", "armchair", "sofa", "couch", "bench"], "EXAMPLE: a chair
units mm
part legs
  block 40 40 450 move -200 -200 225
  add block 40 40 450 move 200 -200 225
  add block 40 40 450 move -200 200 225
  add block 40 40 450 move 200 200 225
  color walnut
part seat
  block 460 460 40
  on top of legs
  color walnut
part backrest
  block 460 40 450
  on top of seat
  move 0 210 0
  color walnut"),
    (&["bear", "teddy", "animal", "dog", "puppy", "cat", "kitten", "rabbit", "bunny", "pet", "plush", "toy", "pig", "mouse", "frog", "duck", "penguin", "monkey", "lion", "horse", "cow", "sheep", "fox", "creature", "doll", "figure", "person", "man", "woman", "character"], "EXAMPLE: a teddy bear
units mm
part bear
  ellipsoid 150 120 170 move 0 0 95
  add sphere radius 62 move 0 0 225 blend 25
  add sphere radius 22 move 45 0 275 blend 8
  add sphere radius 22 move -45 0 275 blend 8
  add capsule radius 24 from (55, 0, 140) to (95, -20, 80) blend 15
  add capsule radius 24 from (-55, 0, 140) to (-95, -20, 80) blend 15
  add capsule radius 28 from (40, -10, 40) to (55, -60, 28) blend 15
  add capsule radius 28 from (-40, -10, 40) to (-55, -60, 28) blend 15
  on the floor
  color #a8773f
part muzzle
  ellipsoid 50 34 38
  centred on bear
  move 0 -55 60
  color #e2c391
part eyes
  sphere radius 7 move -22 0 0
  add sphere radius 7 move 22 0 0
  centred on bear
  move 0 -54 90
  color black"),
    (&["fish", "whale", "dolphin", "shark", "snake", "worm", "snail", "octopus", "bird", "fruit", "pear", "apple", "banana", "egg", "cloud", "pillow", "cushion", "beanbag", "blob"], "EXAMPLE: a fish
units mm
part body
  ellipsoid 220 70 110
  add tube radius 32 to 12 path (-40, 0, 0) (-90, 0, 0) (-110, 0, 0) blend 25
  add cone radius 50 top 2 height 10 turn 0 90 0 move -125 0 0 blend 10
  on the floor
  color orange
part eyes
  sphere radius 8 move 0 -30 0
  add sphere radius 8 move 0 30 0
  centred on body
  move 75 0 18
  color black"),
    (&["snowman", "figure", "person", "doll", "statue", "pawn", "chess", "man", "woman", "character"], "EXAMPLE: a snowman
units mm
part bottom
  sphere radius 300
  on the floor
  color white
part middle
  sphere radius 220
  on top of bottom
  move 0 0 -60
  color white
part head
  sphere radius 150
  on top of middle
  move 0 0 -40
  color white
part nose
  cone radius 25 top 0 height 120 turn 90 0 0
  next to head front
  move 0 30 0
  color orange"),
    (&["tree", "plant", "bush", "flower", "mushroom", "cactus", "palm", "forest", "garden", "oak", "leafy"], "EXAMPLE: a leafy tree
units mm
part trunk
  tube radius 160 to 100 path (0, 0, 0) (0, 0, 900) (40, 0, 1500)
  add tube radius 90 to 40 path (0, 0, 1100) (350, 100, 1500) (550, 150, 1750) blend 60
  on the floor
  color #6b4a2e
part canopy
  ellipsoid 1500 1500 1250
  add sphere radius 520 move 580 150 -250 blend 250
  add sphere radius 480 move -600 -120 -220 blend 250
  add sphere radius 420 move 120 100 450 blend 250
  on top of trunk
  move 0 0 -500
  color #4f8a3c"),
    (&["pine", "fir", "christmas", "conifer", "spruce"], "EXAMPLE: a pine tree
units mm
part trunk
  cylinder radius 80 height 600
  on the floor
  color #6b4423
part leaves
  cone radius 600 top 0 height 1400
  add cone radius 450 top 0 height 1000 move 0 0 600
  on top of trunk
  move 0 0 -100
  color green"),
    (&["trophy", "award", "cup", "medal", "prize", "goblet", "chalice", "pawn"], "EXAMPLE: a trophy
units mm
part base
  block 120 120 40
  on the floor
  color walnut
part stem
  cylinder radius 12 height 140
  on top of base
  color gold
part bowl
  cone radius 25 top 70 height 110
  subtract cone radius 19 top 64 height 110 move 0 0 8
  on top of stem
  color gold"),
    (&["robot", "android", "machine", "toy", "alien", "monster", "figure"], "EXAMPLE: a robot
units mm
part legs
  block 50 60 300 move -50 0 150
  add block 50 60 300 move 50 0 150
  color grey
part body
  block 220 140 260
  on top of legs
  color steel
part head
  block 140 120 120
  on top of body
  color steel
part eyes
  sphere radius 14 move -35 0 0
  add sphere radius 14 move 35 0 0
  next to head front
  move 0 8 10
  color blue
part arms
  block 40 50 220 move -128 0 0
  add block 40 50 220 move 128 0 0
  centred on body
  color grey"),
    (&["house", "hut", "cabin", "shed", "building", "tower", "castle", "lighthouse", "birdhouse", "kennel", "doghouse"], "EXAMPLE: a small house
units mm
part walls
  block 3000 2400 2400
  on the floor
  color #e8dcc8
part roof
  cone radius 2300 top 0 height 1400 turn 0 0 45
  on top of walls
  color #9c3b2e
part door
  block 900 40 2000
  next to walls front
  move 0 20 0
  color walnut"),
];

/// The two examples that suit `words` best (the street lamp and the small
/// table when nothing does).
pub fn examples_for(words: &str) -> Vec<&'static str> {
    let w: Vec<String> = words.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).map(String::from).collect();
    let mut scored: Vec<(usize, usize)> = EXAMPLES.iter().enumerate().map(|(i, (keys, _))| (keys.iter().filter(|k| w.iter().any(|x| x == *k || x.trim_end_matches('s') == **k)).count(), i)).collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut pick: Vec<usize> = scored.iter().filter(|s| s.0 > 0).map(|s| s.1).take(2).collect();
    for fallback in [0, 3] {
        if pick.len() < 2 && !pick.contains(&fallback) {
            pick.push(fallback);
        }
    }
    pick.into_iter().map(|i| EXAMPLES[i].1).collect()
}

/// What the model is told: a small part of the language that local models
/// keep to, placement words so it needn't work out heights, the kits, and
/// two worked examples that suit the request. (The whole language,
/// `joy_shape::GUIDE`, made models on this PC reach for steps they then got
/// wrong.)
pub fn how() -> String {
    how_for("")
}

/// `how`, with examples picked for `words`.
pub fn how_for(words: &str) -> String {
    let kit_lines: Vec<String> = kits::all().iter().map(|k| format!("  {} ({}): {}", k.name, k.knobs.iter().map(|n| format!("{}={}..{}", n.name, n.min, n.max)).collect::<Vec<_>>().join(" "), k.about)).collect();
    format!(
        "You design 3D things for a room, written in Joy Shape. Answer with Joy Shape lines only: no talk, no code fences.\n\
\n\
FIRST plan in comment lines that start with //: name each part, its real size in mm, and what it sits on. Then write the parts.\n\
\n\
FORMAT\n\
units mm\n\
part NAME                      (one part per piece or colour; its lines are indented two spaces. A lid, door, drawer or flap is its own part named lid, door, drawer or flap, so it can open)\n\
  SHAPE [turn X Y Z] [move X Y Z]   (the part's first shape)\n\
  add SHAPE [turn X Y Z] [move X Y Z]       (joins another shape onto the part)\n\
  subtract SHAPE [turn X Y Z] [move X Y Z]  (cuts it away; make it longer than what it cuts)\n\
  color NAME                   (white black grey steel brass copper gold oak walnut red orange yellow green blue navy purple pink, or #rrggbb)\n\
\n\
SHAPES (each is centred on 0 0 0 until moved; z is up; every size in millimetres)\n\
  block W D H\n\
  cylinder radius R height H\n\
  cone radius R top R2 height H     (top 0 makes a point)\n\
  sphere radius R\n\
  torus radius R tube T             (a ring lying flat)\n\
turn X Y Z is degrees about x, then y, then z: turn 90 0 0 lays a cylinder on its side along y.\n\
\n\
SOFT SHAPES (for animals, people, plants, fruit, cushions, clouds: anything living, rounded or soft)\n\
  ellipsoid W D H                   (an egg shape: bodies, heads, fruit)\n\
  capsule radius R from (X, Y, Z) to (X, Y, Z)   (a rounded rod between two points: legs, arms, ears)\n\
  tube radius R to R2 path (X, Y, Z) (X, Y, Z) (X, Y, Z)   (bends smoothly through the points and thins to R2: tails, necks, stems, branches, snakes)\n\
  ... blend K                       (at the end of an add line: melts it into the part over K mm, so a head grows out of a body)\n\
Build a living thing as ONE part: its body first, then add head, legs, tail with blend. Eyes and a nose are their own small parts.\n\
In from/to/path points, X Y Z are where the ends are, in the part's own space, before any placing line.\n\
\n\
PLACING A WHOLE PART (one line under the part, after its shapes; no arithmetic needed)\n\
  on the floor                 (its lowest point at z 0)\n\
  on top of PART               (sits on PART, centred on it)\n\
  under PART                   (hangs under PART, centred on it)\n\
  next to PART left|right|front|back   (touching that side of PART, same floor level)\n\
  centred on PART              (same middle as PART)\n\
  move X Y Z                   (after a placing line: nudges the whole part)\n\
\n\
RULES\n\
- Real sizes. The thing stands on the floor. Its front faces -y; left is -x.\n\
- 1 to 8 parts. Every part touches another part or the floor: nothing floats.\n\
- Plain numbers only: no names, no sums. Use only the words above. Part names can't be top, bottom, front, back, left, right, edges, faces.\n\
\n\
KITS: when the thing is plainly one of these, answer ONE line instead: kit NAME knob=value knob=value (millimetres; a sign may add text=\"WORDS\").\n{}\n\n{}\n",
        kit_lines.join("\n"),
        examples_for(words).join("\n\n")
    )
}

/// Placement words under a part (`on the floor`, `on top of P`, `under P`,
/// `next to P left|right|front|back`, `centred on P`) turned into a `move` of
/// the whole part, so a model needn't work out heights. A part placed against
/// a part that is itself placed waits for it; unknown parts are left alone.
pub fn place_words(src: &str) -> String {
    // Top lines (units, let, material, comments) and part blocks.
    let mut head: Vec<String> = vec![];
    let mut blocks: Vec<(String, Vec<String>)> = vec![];
    for l in src.lines() {
        let t = l.trim();
        if let Some(name) = t.strip_prefix("part ") {
            blocks.push((name.split_whitespace().next().unwrap_or("").to_string(), vec![l.to_string()]));
        } else if l.starts_with(' ') || l.starts_with('\t') {
            if let Some(b) = blocks.last_mut() {
                b.1.push(l.to_string());
            } else {
                head.push(l.to_string());
            }
        } else {
            head.push(l.to_string());
        }
    }
    #[derive(Clone)]
    enum Place {
        Floor,
        OnTop(String),
        Under(String),
        Beside(String, char),
        Centred(String),
    }
    fn place_of(line: &str) -> Option<Place> {
        let t = line.trim().to_lowercase();
        let w: Vec<&str> = t.split_whitespace().collect();
        match w.as_slice() {
            ["on", "the", "floor"] | ["on", "floor"] | ["on", "the", "ground"] => Some(Place::Floor),
            ["on", "top", "of", p] | ["on", p] | ["above", p] => Some(Place::OnTop(p.to_string())),
            ["under", p] | ["below", p] | ["beneath", p] => Some(Place::Under(p.to_string())),
            ["next", "to", p, side] | ["beside", p, side] => {
                let c = match *side {
                    "left" => 'l',
                    "right" => 'r',
                    "front" => 'f',
                    "back" | "behind" => 'b',
                    _ => return None,
                };
                Some(Place::Beside(p.to_string(), c))
            }
            ["left", "of", p] => Some(Place::Beside(p.to_string(), 'l')),
            ["right", "of", p] => Some(Place::Beside(p.to_string(), 'r')),
            ["in", "front", "of", p] => Some(Place::Beside(p.to_string(), 'f')),
            ["behind", p] => Some(Place::Beside(p.to_string(), 'b')),
            ["centred", "on", p] | ["centered", "on", p] => Some(Place::Centred(p.to_string())),
            _ => None,
        }
    }
    let head_src = head.iter().filter(|l| !l.trim().starts_with("//")).cloned().collect::<Vec<_>>().join("\n");
    let bbox = |lines: &[String]| -> Option<([f64; 3], [f64; 3])> {
        let m = joy_shape::make(&format!("{head_src}\n{}\n", lines.join("\n")), false).ok()?;
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in &m.parts {
            for v in &p.mesh.pos {
                for k in 0..3 {
                    lo[k] = lo[k].min(v[k]);
                    hi[k] = hi[k].max(v[k]);
                }
            }
        }
        (lo[0] <= hi[0]).then_some((lo, hi))
    };
    // Each part's placing line, taken out; where the placing went in.
    let mut places: Vec<Option<(usize, Place)>> = vec![];
    for b in blocks.iter_mut() {
        let at = b.1.iter().position(|l| place_of(l).is_some());
        places.push(at.map(|i| {
            let p = place_of(&b.1[i]).unwrap();
            b.1[i] = String::new();
            (i, p)
        }));
    }
    let mut done: Vec<bool> = places.iter().map(|p| p.is_none()).collect();
    for _ in 0..blocks.len() {
        for i in 0..blocks.len() {
            if done[i] {
                continue;
            }
            let (at, place) = places[i].clone().unwrap();
            let target = match &place {
                Place::Floor => None,
                Place::OnTop(t) | Place::Under(t) | Place::Beside(t, _) | Place::Centred(t) => Some(t.clone()),
            };
            // A part named with a word of the language was renamed NAME_part by `clean`.
            let other = target.as_ref().map(|t| blocks.iter().position(|b| &b.0 == t).or_else(|| blocks.iter().position(|b| b.0 == format!("{t}_part"))));
            if let Some(o) = other {
                match o {
                    Some(o) if o != i && done[o] => {}
                    Some(o) if o != i => continue,
                    _ => {
                        // Not a part here: drop the line.
                        done[i] = true;
                        continue;
                    }
                }
            }
            // This part's box without its own nudges after the placing line.
            let mine: Vec<String> = blocks[i].1[..at].iter().filter(|l| !l.is_empty()).cloned().collect();
            let Some((lo, hi)) = bbox(&mine) else {
                done[i] = true;
                continue;
            };
            let (tlo, thi) = match other.flatten() {
                Some(o) => match bbox(&blocks[o].1.iter().filter(|l| !l.is_empty()).cloned().collect::<Vec<_>>()) {
                    Some(b) => b,
                    None => {
                        done[i] = true;
                        continue;
                    }
                },
                None => ([0.0; 3], [0.0; 3]),
            };
            let mid = |l: [f64; 3], h: [f64; 3], k: usize| (l[k] + h[k]) / 2.0;
            let (cx, cy) = (mid(tlo, thi, 0) - mid(lo, hi, 0), mid(tlo, thi, 1) - mid(lo, hi, 1));
            let d = match place {
                Place::Floor => [0.0, 0.0, -lo[2]],
                Place::OnTop(_) => [cx, cy, thi[2] - lo[2]],
                Place::Under(_) => [cx, cy, tlo[2] - hi[2]],
                Place::Centred(_) => [cx, cy, mid(tlo, thi, 2) - mid(lo, hi, 2)],
                Place::Beside(_, side) => match side {
                    'l' => [tlo[0] - hi[0], cy, tlo[2] - lo[2]],
                    'r' => [thi[0] - lo[0], cy, tlo[2] - lo[2]],
                    'f' => [cx, tlo[1] - hi[1], tlo[2] - lo[2]],
                    _ => [cx, thi[1] - lo[1], tlo[2] - lo[2]],
                },
            };
            let r = |v: f64| (v * 1000.0).round() / 1000.0;
            blocks[i].1[at] = format!("  move {} {} {}", r(d[0]), r(d[1]), r(d[2]));
            done[i] = true;
        }
    }
    let mut out = head;
    for (_, lines) in blocks {
        out.extend(lines.into_iter().filter(|l| !l.is_empty()));
    }
    out.join("\n") + "\n"
}

/// What a model wrote, cleaned: no thinking, no fences.
pub fn clean(answer: &str) -> String {
    let mut a = answer.to_string();
    while let (Some(s), Some(e)) = (a.find("<think>"), a.find("</think>")) {
        if e < s {
            break;
        }
        a.replace_range(s..e + "</think>".len(), "");
    }
    // Models on this PC often drop the indent under a part, and repeat a
    // part's name: both are put right here rather than sent back.
    // They also reuse an earlier part as if it were a shape ("add wheel
    // move 35 0 -10"): its first shape stands in for its name, when that
    // shape isn't moved or turned itself.
    const SHAPES: [&str; 15] = ["block", "cylinder", "cone", "sphere", "torus", "prism", "revolve", "thread", "loft", "sweep", "text", "ellipsoid", "capsule", "tube", "lathe"];
    let mut names: Vec<String> = vec![];
    let mut shape_of: Vec<(String, String)> = vec![];
    let mut out: Vec<String> = vec![];
    let mut fresh_part = false;
    for l in a.lines().filter(|l| !l.trim_start().starts_with("```")) {
        // A note after the line ("color #8b4513  # brown") goes; a colour's own # stays.
        let l = [" # ", " // ", "\t# ", "  #"].iter().fold(l, |l, c| l.find(c).map(|i| &l[..i]).unwrap_or(l));
        let mut t = l.trim().to_string();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        // Colours by names the language doesn't have become their nearest hex.
        if let Some(rest) = t.strip_prefix("color ").or_else(|| t.strip_prefix("colour ")) {
            let picked = rest.split_whitespace().find_map(|w| {
                let w = w.trim_matches([',', '.', ';']).to_lowercase();
                if w.len() == 7 && w.starts_with('#') && w[1..].chars().all(|c| c.is_ascii_hexdigit()) || joy_shape::eval::named_color(&w).is_some() {
                    return Some(w);
                }
                Some(match w.as_str() {
                    "brown" | "wood" | "wooden" => "#8b5a2b",
                    "darkbrown" => "#5c3a1e",
                    "tan" | "beige" | "sand" => "#d8c39a",
                    "cream" | "ivory" => "#f3ead2",
                    "silver" | "gray" => "grey",
                    "cyan" | "teal" | "turquoise" => "#2fb7b0",
                    "darkgreen" | "olive" => "#2f6b3a",
                    "lightgreen" | "lime" => "#8fd16a",
                    "lightblue" | "skyblue" | "sky" => "#8fbfe8",
                    "darkblue" => "#1f3f8a",
                    "maroon" | "burgundy" => "#7a1f2b",
                    "lightgrey" | "lightgray" => "#c8cbcf",
                    "darkgrey" | "darkgray" | "charcoal" => "#4a4d52",
                    "glass" | "clear" => "#cfe6f2",
                    "stone" | "concrete" => "#9a958c",
                    "brick" => "#a4513b",
                    _ => return None,
                }
                .to_string())
            });
            match picked {
                Some(c) => t = format!("color {c}"),
                None => continue,
            }
        }
        let mut words: Vec<&str> = t.split_whitespace().collect();
        // A model stuck in a loop writes the thing again and again: the first one is kept.
        if (words[0] == "units" && out.iter().any(|o| o.starts_with("units"))) || (words[0] == "part" && names.len() >= 12) {
            break;
        }
        let verb = matches!(words[0], "add" | "subtract" | "intersect");
        let at = usize::from(verb);
        if let Some(shape) = words.get(at).and_then(|w| shape_of.iter().find(|s| s.0 == *w)).map(|s| s.1.clone()) {
            let rest = words[at + 1..].join(" ");
            t = format!("{}{shape}{}{rest}", if verb { format!("{} ", words[0]) } else { String::new() }, if rest.is_empty() { "" } else { " " });
            words = t.split_whitespace().collect();
        }
        // A part can't begin by adding.
        if fresh_part && words[0] == "add" && words.len() > 1 {
            t = words[1..].join(" ");
            words = t.split_whitespace().collect();
        }
        let first = words[0];
        if SHAPES.contains(&first) && fresh_part {
            if let Some(name) = names.last() {
                if !words.iter().any(|w| matches!(*w, "move" | "turn" | "around" | "grid" | "at")) {
                    shape_of.push((name.clone(), t.clone()));
                }
            }
        }
        if first != "part" && !matches!(first, "color" | "colour" | "material") {
            fresh_part = false;
        }
        let t = t.as_str();
        if first == "part" {
            fresh_part = true;
            let mut words: Vec<String> = t.split_whitespace().map(String::from).collect();
            if let Some(mut name) = words.get(1).cloned() {
                // "part top" or "part edges": words of the language can't name a part.
                if joy_shape::lang::WORDS.contains(&name.as_str()) {
                    name = format!("{name}_part");
                }
                let mut fresh = name.clone();
                let mut n = 2;
                while names.contains(&fresh) {
                    fresh = format!("{name}{n}");
                    n += 1;
                }
                names.push(fresh.clone());
                words[1] = fresh;
            }
            out.push(words.join(" "));
        } else if matches!(first, "units" | "detail" | "let" | "material") || t.starts_with("//") || names.is_empty() {
            out.push(t.to_string());
        } else {
            out.push(format!("  {t}"));
        }
    }
    out.join("\n") + "\n"
}

/// A `kit NAME knob=value ...` answer.
pub fn kit_answer(answer: &str) -> Option<KitAsk> {
    let line = answer.lines().map(str::trim).find(|l| l.starts_with("kit "))?;
    let mut words = line.split_whitespace().skip(1);
    let name = words.next()?.to_lowercase();
    let kit = kits::all().into_iter().find(|k| k.name == name || k.words.iter().any(|w| *w == name))?;
    let mut knobs = vec![];
    let text = line.find("text=").map(|at| line[at + 5..].trim().trim_matches(['"', '“', '”']).to_string()).filter(|t| !t.is_empty() && kit.text.is_some());
    for w in line[..line.find("text=").unwrap_or(line.len())].split_whitespace().skip(2) {
        if let Some((k, v)) = w.split_once('=') {
            if let (true, Ok(v)) = (kit.knobs.iter().any(|x| x.name == k), v.trim_end_matches("mm").parse::<f64>()) {
                knobs.push((k.to_string(), v));
            }
        }
    }
    Some(KitAsk { kit: kit.name.clone(), knobs, text, paint: None, pattern: None, lying: false })
}

/// Usual sizes of everyday things in millimetres: (words, smallest, largest,
/// which measure: 'h' height, 'l' longest side).
const USUAL: &[(&[&str], f64, f64, char)] = &[
    (&["mug", "cup"], 60.0, 180.0, 'h'),
    (&["wine glass", "glass"], 100.0, 300.0, 'h'),
    (&["bottle"], 150.0, 450.0, 'h'),
    (&["vase"], 120.0, 900.0, 'h'),
    (&["bowl"], 40.0, 250.0, 'h'),
    (&["chess pawn", "pawn", "chess"], 25.0, 150.0, 'h'),
    (&["trophy"], 100.0, 900.0, 'h'),
    (&["mushroom"], 30.0, 500.0, 'h'),
    (&["traffic cone"], 300.0, 1000.0, 'h'),
    (&["fire hydrant", "hydrant"], 450.0, 1200.0, 'h'),
    (&["sofa", "couch"], 1300.0, 3200.0, 'l'),
    (&["park bench", "bench"], 900.0, 2600.0, 'l'),
    (&["desk lamp"], 250.0, 900.0, 'h'),
    (&["floor lamp", "street lamp"], 1200.0, 6000.0, 'h'),
    (&["tree"], 1500.0, 20000.0, 'h'),
    (&["podium", "lectern"], 900.0, 1400.0, 'h'),
    (&["birdhouse"], 120.0, 600.0, 'h'),
    (&["snowman"], 400.0, 2500.0, 'h'),
    (&["fence"], 600.0, 3000.0, 'l'),
    (&["chair"], 700.0, 1200.0, 'h'),
    (&["stool"], 400.0, 900.0, 'h'),
    (&["desk"], 650.0, 800.0, 'h'),
    (&["bed"], 1800.0, 2400.0, 'l'),
    (&["door"], 1900.0, 2600.0, 'h'),
    (&["toy car"], 40.0, 400.0, 'l'),
    (&["car"], 3200.0, 5800.0, 'l'),
    (&["bicycle", "bike"], 1500.0, 2000.0, 'l'),
    (&["guitar"], 850.0, 1100.0, 'l'),
    (&["lighthouse"], 2000.0, 80000.0, 'h'),
    (&["house"], 2500.0, 15000.0, 'h'),
    (&["teapot"], 100.0, 300.0, 'h'),
    (&["clock"], 150.0, 2200.0, 'l'),
    (&["piano"], 1000.0, 2800.0, 'l'),
];

/// Things that look wrong unless their left and right halves match.
const EVEN: &[&str] = &["vase", "glass", "bottle", "bowl", "pawn", "trophy", "cone", "hydrant", "table", "chair", "sofa", "couch", "bench", "robot", "snowman", "mushroom", "rocket", "podium", "lectern", "house", "lighthouse", "stool", "bed", "fountain", "tower", "column", "arch", "gate", "car"];

/// What a built thing looks wrong for, worked out from its shape alone (no
/// picture): pieces floating in the air, pieces hidden inside others, pieces
/// thinner than paper, a size far from the usual one for that thing, and left
/// and right halves that should match but
/// don't. Each is a plain sentence a model can act on.
pub fn look_problems(words: &str, m: &joy_shape::Model) -> Vec<String> {
    use std::collections::HashMap;
    let mm = m.unit.mm();
    // Each separate piece of each part: its part and its box.
    struct Piece {
        part: String,
        lo: [f64; 3],
        hi: [f64; 3],
    }
    let mut pieces: Vec<Piece> = vec![];
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &m.parts {
        for v in &p.mesh.pos {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
    }
    if m.parts.iter().all(|p| p.mesh.tri.is_empty()) {
        return vec![];
    }
    let size = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max).max(1e-9);
    let snap = size * 1e-6;
    for p in &m.parts {
        // Join triangles that share a corner (by position: corners may be repeated).
        let n = p.mesh.pos.len();
        let mut up: Vec<usize> = (0..n).collect();
        fn top(up: &mut [usize], mut i: usize) -> usize {
            while up[i] != i {
                up[i] = up[up[i]];
                i = up[i];
            }
            i
        }
        let mut seen: HashMap<(i64, i64, i64), usize> = HashMap::new();
        for (i, v) in p.mesh.pos.iter().enumerate() {
            let key = ((v[0] / snap).round() as i64, (v[1] / snap).round() as i64, (v[2] / snap).round() as i64);
            let j = *seen.entry(key).or_insert(i);
            let (a, b) = (top(&mut up, i), top(&mut up, j));
            up[a] = b;
        }
        for t in &p.mesh.tri {
            let a = top(&mut up, t[0] as usize);
            for c in [t[1], t[2]] {
                let b = top(&mut up, c as usize);
                up[b] = a;
            }
        }
        let mut boxes: HashMap<usize, ([f64; 3], [f64; 3])> = HashMap::new();
        for t in &p.mesh.tri {
            let r = top(&mut up, t[0] as usize);
            let e = boxes.entry(r).or_insert(([f64::MAX; 3], [f64::MIN; 3]));
            for c in t {
                let v = p.mesh.pos[*c as usize];
                for k in 0..3 {
                    e.0[k] = e.0[k].min(v[k]);
                    e.1[k] = e.1[k].max(v[k]);
                }
            }
        }
        for (_, (l, h)) in boxes {
            pieces.push(Piece { part: p.name.clone(), lo: l, hi: h });
        }
    }
    let tol = (size * 0.01).max(0.5 / mm);
    let at = |v: f64| (v * mm).round();
    let mut out = vec![];

    // Floating: pieces not joined, box to box, to anything standing on the floor.
    let touch = |a: &Piece, b: &Piece| (0..3).all(|k| a.lo[k] <= b.hi[k] + tol && b.lo[k] <= a.hi[k] + tol);
    let mut held: Vec<bool> = pieces.iter().map(|p| p.lo[2] <= lo[2] + tol).collect();
    loop {
        let mut more = false;
        for i in 0..pieces.len() {
            if !held[i] && (0..pieces.len()).any(|j| held[j] && touch(&pieces[i], &pieces[j])) {
                held[i] = true;
                more = true;
            }
        }
        if !more {
            break;
        }
    }
    for (p, _) in pieces.iter().zip(&held).filter(|(_, h)| !**h).take(3) {
        let c = |k: usize| at((p.lo[k] + p.hi[k]) / 2.0);
        out.push(format!("a piece of part {} (around x {} y {} z {} mm) floats in the air touching nothing: move it so it rests on or overlaps the rest", p.part, c(0), c(1), c(2)));
    }

    // Hidden: every corner of a part inside another part (counted by a ray's crossings).
    fn inside(q: [f64; 3], mesh: &joy_shape::mesh::TriMesh) -> bool {
        // A ray from q along a slightly tilted +x, so it doesn't run along edges.
        let d = [1.0, 0.000_123_7, 0.000_071_3];
        let mut n = 0;
        for t in &mesh.tri {
            let [a, b, c] = t.map(|i| mesh.pos[i as usize]);
            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let pv = [d[1] * e2[2] - d[2] * e2[1], d[2] * e2[0] - d[0] * e2[2], d[0] * e2[1] - d[1] * e2[0]];
            let det = e1[0] * pv[0] + e1[1] * pv[1] + e1[2] * pv[2];
            if det.abs() < 1e-12 {
                continue;
            }
            let tv = [q[0] - a[0], q[1] - a[1], q[2] - a[2]];
            let u = (tv[0] * pv[0] + tv[1] * pv[1] + tv[2] * pv[2]) / det;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let qv = [tv[1] * e1[2] - tv[2] * e1[1], tv[2] * e1[0] - tv[0] * e1[2], tv[0] * e1[1] - tv[1] * e1[0]];
            let v = (d[0] * qv[0] + d[1] * qv[1] + d[2] * qv[2]) / det;
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            if (e2[0] * qv[0] + e2[1] * qv[1] + e2[2] * qv[2]) / det > 0.0 {
                n += 1;
            }
        }
        n % 2 == 1
    }
    for a in m.parts.iter().filter(|p| !p.mesh.pos.is_empty()) {
        // Its corners and the middles of its faces: a disc of soil whose rim
        // sits in a pot's wall still shows its middle.
        let step = (a.mesh.pos.len() / 60).max(1);
        let tstep = (a.mesh.tri.len() / 60).max(1);
        let mids = a.mesh.tri.iter().step_by(tstep).map(|t| {
            let [p, q, r] = t.map(|i| a.mesh.pos[i as usize]);
            [(p[0] + q[0] + r[0]) / 3.0, (p[1] + q[1] + r[1]) / 3.0, (p[2] + q[2] + r[2]) / 3.0]
        });
        let samples: Vec<[f64; 3]> = a.mesh.pos.iter().step_by(step).copied().chain(mids).collect();
        if let Some(b) = m.parts.iter().find(|b| b.name != a.name && !b.mesh.tri.is_empty() && samples.iter().all(|q| inside(*q, &b.mesh))) {
            out.push(format!("part {} is hidden inside part {}: move it out to the surface or make it bigger", a.name, b.name));
        }
    }

    // Thinner than paper.
    for p in pieces.iter().filter(|p| (0..3).map(|k| p.hi[k] - p.lo[k]).fold(f64::MAX, f64::min) < size * 0.004).take(2) {
        out.push(format!("part {} is thinner than paper: make it at least {} mm thick", p.part, at(size * 0.01).max(2.0)));
    }

    // Usual size.
    let w = words.to_lowercase();
    let has = |k: &str| w.split(|c: char| !c.is_alphanumeric()).collect::<Vec<_>>().windows(k.split(' ').count()).any(|x| x.join(" ") == k);
    let toy = has("toy") || has("model") || has("miniature") || has("tiny");
    if let Some((names, small, large, how)) = USUAL.iter().find(|u| u.0.iter().any(|k| has(k))) {
        let got = if *how == 'h' { (hi[2] - lo[2]) * mm } else { size * mm };
        let what = if *how == 'h' { "tall" } else { "long" };
        if !(toy && got < *small) && (got < small * 0.5 || got > large * 2.0) {
            out.push(format!("a real {} is usually {}-{} mm {what}, and this one is {} mm: use real millimetre sizes", names[0], small, large, got.round()));
        }
    }

    // Left and right halves.
    if EVEN.iter().any(|k| has(k)) && !has("leaning") {
        let (mut area, mut cx) = (0.0, 0.0);
        for p in &m.parts {
            for t in &p.mesh.tri {
                let [a, b, c] = t.map(|i| p.mesh.pos[i as usize]);
                let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let s = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.0;
                area += s;
                cx += s * (a[0] + b[0] + c[0]) / 3.0;
            }
        }
        let width = hi[0] - lo[0];
        if area > 0.0 && width > 0.0 && ((cx / area) - (lo[0] + hi[0]) / 2.0).abs() > width * 0.12 {
            out.push("its left and right halves don't match, so it leans to one side: mirror the parts so the thing is even about its middle".into());
        }
    }
    out
}

/// How a model's design went.
#[derive(Debug, Clone)]
pub struct Written {
    pub recipe: Recipe,
    /// How many answers it took.
    pub tries: usize,
    /// Whether the last answer made closed solids (else it was kept as a look only).
    pub strict: bool,
    /// What still looks wrong about it (floating pieces, sizes...), from `look_problems`.
    pub looks: Vec<String>,
}

/// Asks a model (by `ask`, one chat turn list in, one answer out) to design
/// `words`, checking each answer and asking again from its problems, up to
/// `tries` times. Each answer is either Joy Shape or a kit line.
pub fn design<F>(words: &str, by: &str, tries: usize, mut ask: F) -> Result<Written>
where
    F: FnMut(Vec<serde_json::Value>) -> Result<String>,
{
    let mut turns = vec![serde_json::json!({ "role": "system", "content": how_for(words) }), serde_json::json!({ "role": "user", "content": format!("Design this: {}", words.chars().take(300).collect::<String>()) })];
    let title = crate::name_of(words);
    let mut last_err = String::new();
    let mut loose: Option<Recipe> = None;
    let mut best: Option<Written> = None;
    for n in 1..=tries.max(1) {
        let answer = place_words(&clean(&ask(turns.clone())?));
        if let Some(k) = kit_answer(&answer) {
            let mut r = kit_recipe(words, &k, &format!("kit, picked by {by}"));
            r.title = title.clone();
            if r.make(true).is_ok() {
                return Ok(Written { recipe: r, tries: n, strict: true, looks: vec![] });
            }
        }
        let r = Recipe { words: words.into(), title: title.clone(), written: answer.clone(), stretch: [1.0; 3], by: by.into(), ..Default::default() };
        match r.make(true) {
            Ok(m) => {
                let looks = look_problems(words, &m);
                if best.as_ref().is_none_or(|b: &Written| looks.len() < b.looks.len()) {
                    best = Some(Written { recipe: r, tries: n, strict: true, looks: looks.clone() });
                }
                if looks.is_empty() || n == tries.max(1) {
                    break;
                }
                turns.push(serde_json::json!({ "role": "assistant", "content": answer }));
                turns.push(serde_json::json!({ "role": "user", "content": format!("That builds as a solid, but it looks wrong:\n- {}\nWrite the whole thing again with these fixed. Joy Shape lines only.", looks.join("\n- ")) }));
            }
            Err(problems) => {
                if joy_shape::make(&answer, false).is_ok_and(|m| !m.parts.is_empty()) {
                    loose = Some(r);
                }
                let lines: Vec<&str> = answer.lines().collect();
                let list: Vec<String> = problems.iter().take(6).map(|p| format!("line {} `{}`: {} ({})", p.line, lines.get(p.line.wrapping_sub(1)).map(|l| l.trim()).unwrap_or(""), p.message, p.hint)).collect();
                last_err = plain(&problems);
                turns.push(serde_json::json!({ "role": "assistant", "content": answer }));
                turns.push(serde_json::json!({ "role": "user", "content": format!("That has problems:\n{}\nWrite the whole thing again with these fixed. Joy Shape lines only.", list.join("\n")) }));
            }
        }
    }
    if let Some(mut w) = best {
        w.tries = w.tries.max(1);
        return Ok(w);
    }
    if let Some(r) = loose {
        return Ok(Written { recipe: r, tries: tries.max(1), strict: false, looks: vec![] });
    }
    bail!("The AI model couldn't design that as a solid thing ({last_err}). Try other words, or one of the kits: {}.", kits::all().iter().map(|k| k.name.clone()).collect::<Vec<_>>().join(", "))
}

pub fn kits_words() -> String {
    kits::all().iter().map(|k| format!("{}: {} (knobs: {}{})", k.name, k.about, k.knobs.iter().map(|n| format!("{} {}..{} mm", n.name, n.min, n.max).replace("shelves 2..12 mm", "shelves 2..12")).collect::<Vec<_>>().join(", "), if k.text.is_some() { "; and its words" } else { "" })).collect::<Vec<_>>().join("\n")
}

