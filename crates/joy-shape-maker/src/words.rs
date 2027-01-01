//! Reading what someone asked for: a kit with its knobs filled from the
//! words ("a shelf 2 metres wide with five shelves"), colours, patterns,
//! poses and sizes, and changes said in words ("taller", "give it spots",
//! "paint the legs black"). No model is needed for any of it.

use crate::recipe::Move;
use joy_shape::kits;

fn number(w: &str) -> Option<f64> {
    const WORDS: [(&str, f64); 16] = [("one", 1.0), ("two", 2.0), ("three", 3.0), ("four", 4.0), ("five", 5.0), ("six", 6.0), ("seven", 7.0), ("eight", 8.0), ("nine", 9.0), ("ten", 10.0), ("eleven", 11.0), ("twelve", 12.0), ("half", 0.5), ("a", 1.0), ("an", 1.0), ("couple", 2.0)];
    WORDS.iter().find(|n| n.0 == w).map(|n| n.1).or_else(|| w.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0))
}

/// Millimetres in one of a unit word.
fn unit(w: &str) -> Option<f64> {
    Some(match w {
        "mm" | "millimetre" | "millimetres" | "millimeter" | "millimeters" => 1.0,
        "cm" | "centimetre" | "centimetres" | "centimeter" | "centimeters" => 10.0,
        "m" | "metre" | "metres" | "meter" | "meters" => 1000.0,
        "in" | "inch" | "inches" => 25.4,
        "ft" | "foot" | "feet" => 304.8,
        _ => return None,
    })
}

/// Splits words, keeping decimals, and parting a number from its unit ("2m" -> "2", "m").
fn tokens(text: &str) -> Vec<String> {
    let mut out = vec![];
    for raw in text.to_lowercase().replace('’', "'").split(|c: char| !(c.is_alphanumeric() || c == '.')) {
        let w = raw.trim_matches('.');
        if w.is_empty() {
            continue;
        }
        let digits = w.chars().take_while(|c| c.is_ascii_digit() || *c == '.').count();
        if digits > 0 && digits < w.len() && unit(&w[digits..]).is_some() {
            out.push(w[..digits].to_string());
            out.push(w[digits..].to_string());
        } else {
            out.push(w.to_string());
        }
    }
    out
}

pub fn singular(w: &str) -> String {
    if w.ends_with("ves") && w.len() > 4 {
        format!("{}f", &w[..w.len() - 3])
    } else if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") {
        w[..w.len() - 1].to_string()
    } else {
        w.to_string()
    }
}

/// Which knob a word names, for a kit with these knobs.
fn knob_word(w: &str, knobs: &[String]) -> Option<String> {
    // The knobs a word may mean, best first: "long" is a bed's length but a bench's width.
    let ks: &[&str] = match w {
        "long" | "length" => &["long", "wide"],
        "wide" | "width" | "across" => &["wide"],
        "deep" | "depth" => &["deep"],
        "tall" | "high" | "height" => &["tall", "seat"],
        "shelf" | "shelves" => &["shelves"],
        "post" | "posts" => &["posts"],
        "thick" | "thickness" => &["thick"],
        "seat" => &["seat"],
        "back" | "backrest" => &["backrest"],
        "rim" | "border" => &["rim"],
        "letter" | "letters" => &["letter"],
        "shade" => &["shade"],
        "roof" => &["roof"],
        _ => return None,
    };
    ks.iter().find(|k| knobs.iter().any(|n| n == *k)).map(|k| k.to_string())
}

/// Words that ask for a colour or a finish, as Joy Shape colour names.
pub fn colour_word(w: &str) -> Option<&'static str> {
    Some(match w {
        "white" => "white",
        "black" => "black",
        "grey" | "gray" | "silver" => "grey",
        "steel" | "metal" | "metallic" => "steel",
        "aluminium" | "aluminum" => "aluminium",
        "brass" => "brass",
        "copper" => "copper",
        "gold" | "golden" => "gold",
        "oak" | "wood" | "wooden" | "pine" => "oak",
        "walnut" | "dark wood" => "walnut",
        // Materials: each has its own colour, polish and grain (see [`look_of`]).
        "cherry" | "mahogany" => "cherry",
        "maple" | "birch" | "ash" | "light wood" => "maple",
        "bamboo" => "bamboo",
        "chrome" | "chromed" => "chrome",
        "iron" | "cast iron" | "wrought iron" => "iron",
        "glass" | "glassy" => "glass",
        "frosted" => "frosted glass",
        "stone" | "stony" => "stone",
        "marble" => "marble",
        "granite" => "granite",
        "concrete" | "cement" => "concrete",
        "slate" => "slate",
        "terracotta" | "clay" => "terracotta",
        "brick" => "brick",
        "fabric" | "cloth" => "fabric",
        "linen" | "cotton" => "linen",
        "velvet" => "velvet",
        "denim" => "denim",
        "wool" | "woollen" | "felt" => "wool",
        "leather" => "leather",
        "red" => "red",
        "orange" => "orange",
        "yellow" => "yellow",
        "green" => "green",
        "blue" => "blue",
        "navy" => "navy",
        "purple" | "violet" => "purple",
        "pink" => "pink",
        // Coat and skin colours for animals and characters.
        "brown" => "brown",
        "tan" => "tan",
        "cream" => "cream",
        "beige" => "beige",
        "ginger" => "ginger",
        "chocolate" => "chocolate",
        "caramel" => "caramel",
        _ => return None,
    })
}

/// How a surface looks: its colour, how rough it is (0 polished .. 1 matt),
/// whether it is metal, and the grain the renderer draws on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub rgb: [f32; 3],
    pub rough: f32,
    pub metal: f32,
    pub grain: Grain,
}

/// A pattern drawn on a surface by the renderer, with no picture needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grain {
    Plain = 0,
    Wood = 1,
    Stone = 2,
    Fabric = 3,
}

/// Material presets: (name, colour, rough, metal, grain).
const MATERIALS: &[(&str, &str, f32, f32, Grain)] = &[
    ("oak", "b88c5a", 0.6, 0.0, Grain::Wood),
    ("walnut", "6b4a33", 0.55, 0.0, Grain::Wood),
    ("cherry", "8e4a32", 0.5, 0.0, Grain::Wood),
    ("maple", "d9b98a", 0.6, 0.0, Grain::Wood),
    ("bamboo", "cdb979", 0.55, 0.0, Grain::Wood),
    ("steel", "9aa0a6", 0.3, 1.0, Grain::Plain),
    ("aluminium", "c4c8cc", 0.35, 1.0, Grain::Plain),
    ("chrome", "dfe3e6", 0.05, 1.0, Grain::Plain),
    ("brass", "c9a54a", 0.3, 1.0, Grain::Plain),
    ("copper", "b8734a", 0.3, 1.0, Grain::Plain),
    ("gold", "e6c04d", 0.2, 1.0, Grain::Plain),
    ("iron", "4a4b4f", 0.7, 1.0, Grain::Plain),
    ("glass", "bfe3ee", 0.02, 0.0, Grain::Plain),
    ("frosted glass", "dfeef2", 0.45, 0.0, Grain::Plain),
    ("stone", "8f8c85", 0.9, 0.0, Grain::Stone),
    ("marble", "ebe8e1", 0.2, 0.0, Grain::Stone),
    ("granite", "5d5c5f", 0.5, 0.0, Grain::Stone),
    ("concrete", "9c9a95", 0.95, 0.0, Grain::Stone),
    ("slate", "4f5560", 0.8, 0.0, Grain::Stone),
    ("terracotta", "c1653f", 0.9, 0.0, Grain::Stone),
    ("brick", "a3492f", 0.95, 0.0, Grain::Stone),
    ("fabric", "6f7391", 1.0, 0.0, Grain::Fabric),
    ("linen", "d8cfbc", 1.0, 0.0, Grain::Fabric),
    ("velvet", "5a1e3a", 0.9, 0.0, Grain::Fabric),
    ("denim", "3b5583", 1.0, 0.0, Grain::Fabric),
    ("wool", "cfc6b4", 1.0, 0.0, Grain::Fabric),
    ("leather", "6b3f22", 0.5, 0.0, Grain::Plain),
    ("brown", "8b5a2b", 0.85, 0.0, Grain::Plain),
    ("tan", "c9a26b", 0.85, 0.0, Grain::Plain),
    ("cream", "efe2c4", 0.85, 0.0, Grain::Plain),
    ("beige", "d8c8a8", 0.85, 0.0, Grain::Plain),
    ("ginger", "c8692a", 0.85, 0.0, Grain::Plain),
    ("chocolate", "5a3520", 0.8, 0.0, Grain::Plain),
    ("caramel", "b8763a", 0.8, 0.0, Grain::Plain),
];

/// The look a colour or material word gives: a material preset, or a plain colour.
pub fn look_of(name: &str) -> Option<Look> {
    let name = name.trim().to_lowercase();
    if let Some((_, hex, rough, metal, grain)) = MATERIALS.iter().find(|m| m.0 == name) {
        return Some(Look { rgb: joy_shape::eval::hex_color(hex)?, rough: *rough, metal: *metal, grain: *grain });
    }
    joy_shape::eval::named_color(&name).map(|rgb| Look { rgb, rough: 0.6, metal: 0.0, grain: Grain::Plain })
}

/// The grain a kit's own material gets, from its name ("wood", "stone").
pub fn grain_of_material(name: &str) -> Grain {
    let n = name.to_lowercase();
    if ["wood", "oak", "walnut", "pine", "timber", "plank", "board"].iter().any(|w| n.contains(w)) {
        Grain::Wood
    } else if ["stone", "slate", "clay", "rock", "marble", "granite", "concrete", "brick", "terracotta"].iter().any(|w| n.contains(w)) {
        Grain::Stone
    } else if ["fabric", "cloth", "cushion", "linen", "wool", "felt", "upholster"].iter().any(|w| n.contains(w)) {
        Grain::Fabric
    } else {
        Grain::Plain
    }
}

/// A vertex's polish with its grain carried along for the renderer: the
/// renderer reads `floor(gloss / 2)` as the grain and the rest as polish.
pub fn gloss_with_grain(gloss: f32, grain: Grain) -> f32 {
    gloss.clamp(0.0, 1.0) + 2.0 * grain as u8 as f32
}

/// A kit asked for in so many words, with its knobs filled from them:
/// "a shelf 2 metres wide with five shelves", "a small oak table",
/// "a sign that says OPEN". `None` when the words say more than a kit can
/// be sure of ("a table shaped like a dragon"): then a model is asked.
/// Things no kit is made for, and the kit closest to each: shown at once as
/// a first look (and said so), while a designer may write a truer one.
pub const CLOSE: &[(&str, &[&str])] = &[
    ("bird", &["owl", "parrot", "penguin", "duck", "duckling", "chicken", "hen", "rooster", "pigeon", "crow", "raven", "flamingo", "toucan", "peacock", "ostrich", "swan", "goose", "turkey", "chick"]),
    ("cat", &["lion", "lioness", "tiger", "leopard", "cheetah", "panther", "jaguar", "lynx", "cougar"]),
    ("dog", &["wolf", "fox", "coyote", "jackal", "hyena", "dingo", "husky", "poodle", "labrador", "terrier", "corgi", "beagle", "dachshund"]),
    ("horse", &["donkey", "zebra", "unicorn", "deer", "reindeer", "goat", "llama", "alpaca", "camel", "moose", "elk", "antelope", "cow", "bull", "calf"]),
    ("fish", &["whale", "dolphin", "shark", "salmon", "tuna", "orca", "seal"]),
    ("rabbit", &["mouse", "hamster", "squirrel", "guinea", "chipmunk", "rat", "kangaroo"]),
    ("elephant", &["rhino", "rhinoceros", "hippo", "hippopotamus", "tapir"]),
    ("dinosaur", &["lizard", "crocodile", "alligator", "iguana", "gecko", "t-rex", "trex", "stegosaurus", "triceratops", "raptor"]),
    ("butterfly", &["bee", "dragonfly", "ladybug", "ladybird", "moth", "wasp"]),
    ("teddy", &["panda", "koala", "grizzly", "polar-bear"]),
    ("lamp", &["lampshade", "lantern", "torch", "candle", "candlestick"]),
    ("car", &["truck", "van", "bus", "jeep", "taxi", "cab", "lorry", "pickup", "minivan", "suv", "racecar", "race-car"]),
    ("boat", &["canoe", "kayak", "raft", "submarine", "ferry", "rowboat", "gondola", "tugboat"]),
    ("plane", &["helicopter", "glider", "drone", "biplane", "spaceship", "rocket"]),
    ("house", &["mansion", "villa", "barn", "shed", "bungalow", "castle", "church", "chapel", "cabin", "shack", "birdhouse", "kennel", "doghouse"]),
    ("tree", &["willow", "birch", "cherry", "apple-tree", "elm", "beech", "sycamore", "baobab"]),
    ("pine", &["spruce", "cedar", "redwood", "sequoia", "larch", "yew"]),
    ("flower", &["tulip", "sunflower", "lily", "poppy", "orchid", "daffodil", "lotus", "dandelion"]),
    ("chair", &["armchair", "recliner", "throne", "rocking-chair", "highchair"]),
    ("stool", &["ottoman", "footstool", "pouf", "hassock"]),
    ("sofa", &["futon", "chaise", "daybed"]),
    ("cabinet", &["nightstand", "bedside-table", "drawers", "chest-of-drawers", "locker", "hutch"]),
    ("vase", &["jar", "jug", "pitcher", "pot-vase", "carafe"]),
    ("cup", &["teacup", "tumbler", "glass", "beaker"]),
    ("lamp", &["lantern", "torch", "streetlight", "street-lamp", "lamppost"]),
    ("guitar", &["violin", "banjo", "cello", "mandolin", "lute"]),
    ("figure", &["statue", "sculpture", "knight", "soldier", "doll", "king", "queen", "boy", "girl", "child", "kid"]),
    ("rock", &["pebble", "stones", "crystal", "meteor"]),
    ("table", &["coffee-table", "side-table", "end-table", "picnic-table"]),
];

/// The kit closest to something no kit is made for ("owl" → bird), and the word that picked it.
pub fn close_kit(text: &str) -> Option<(&'static str, String)> {
    let toks = tokens(text);
    let joined: Vec<String> = toks.windows(2).map(|w| w.join("-")).chain(toks.iter().cloned()).collect();
    for t in &joined {
        let w = singular(t);
        if let Some((kit, _)) = CLOSE.iter().find(|(_, ws)| ws.iter().any(|x| *x == w || *x == t.as_str())) {
            return Some((kit, t.clone()));
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
pub struct KitAsk {
    pub kit: String,
    pub knobs: Vec<(String, f64)>,
    pub text: Option<String>,
    pub paint: Option<String>,
    /// A pattern and its colour ("spots", Some("black")).
    pub pattern: Option<(String, Option<String>)>,
    pub lying: bool,
}

const FILLER: [&str; 39] = ["a", "an", "the", "me", "us", "make", "build", "create", "add", "put", "place", "stand", "give", "with", "and", "of", "that", "which", "is", "its", "it", "please", "here", "in", "on", "by", "about", "x", "some", "new", "nice", "simple", "plain", "made", "says", "saying", "reads", "reading", "written"];
const SAYS: [&str; 8] = ["says", "saying", "say", "reads", "reading", "read", "words", "word"];

/// Spoken words tidied up the way a listener would: "um", "uh" and a
/// leading "no," or "actually" dropped, "make me like a birdhouse" read as
/// "make me a birdhouse", heights by the body ("knee high") in centimetres.
/// Capitals stay as they were said, for a sign's words.
pub fn tidy(text: &str) -> String {
    const NOISE: [&str; 9] = ["um", "umm", "uh", "uhh", "uhm", "er", "erm", "hmm", "ah"];
    const OPENERS: [&str; 9] = ["no", "nope", "actually", "oh", "well", "so", "yeah", "hey", "wait"];
    let plain = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out: Vec<String> = vec![];
    let mut opening = true;
    for (i, w) in words.iter().enumerate() {
        let p = plain(w);
        if NOISE.contains(&p.as_str()) || (opening && OPENERS.contains(&p.as_str())) {
            continue;
        }
        // "make me like a little birdhouse": that "like" means nothing.
        if p == "like" && out.last().is_some_and(|l| matches!(plain(l).as_str(), "me" | "make" | "build" | "want" | "need" | "maybe")) && words.get(i + 1).is_some_and(|n| matches!(plain(n).as_str(), "a" | "an" | "some" | "the")) {
            continue;
        }
        opening = false;
        out.push(w.to_string());
    }
    let mut t = out.join(" ").trim_start_matches([',', ' ']).to_string();
    for (said, cm) in [("ankle high", "10"), ("knee high", "50"), ("knee height", "50"), ("waist high", "90"), ("waist height", "90"), ("table height", "75"), ("chest high", "120"), ("shoulder high", "140"), ("head high", "175"), ("as tall as me", "175"), ("as tall as a person", "175")] {
        for form in [said.to_string(), said.replace(' ', "-")] {
            if let Some(at) = t.to_lowercase().find(&form).filter(|_| t.is_ascii()) {
                t.replace_range(at..at + form.len(), &format!("{cm} cm tall"));
            }
        }
    }
    t
}

/// Reads a kit request from `text` (as the owner wrote it, capitals and all).
/// A pattern asked for: spots, stripes or patches.
pub fn pattern_word(w: &str) -> Option<&'static str> {
    Some(match w {
        "spots" | "spot" | "spotted" | "spotty" | "dots" | "dotted" | "polka" | "speckled" | "freckles" => "spots",
        "stripes" | "stripe" | "striped" | "stripy" | "stripey" | "tiger" | "zebra" => "stripes",
        "patches" | "patch" | "patchy" | "patched" | "splotches" | "splotchy" | "markings" => "patches",
        _ => return None,
    })
}

pub fn kit_ask(text: &str) -> Option<KitAsk> {
    // A sign's words: everything after "says" (or in quotes), as written.
    let (body, sign_text) = sign_words(text);
    let toks = spelled(tokens(&body));
    // Two requests in one ("a lamp and add a rug") are not one kit.
    if toks.len() > 30 || toks.iter().skip(1).any(|t| matches!(t.as_str(), "make" | "build" | "create" | "add" | "put" | "place" | "play")) {
        return None;
    }
    let all = kits::all();
    // Words a kit knows as one ("palm tree", "teddy bear", "bird in flight") are read as one.
    let toks = {
        let joined: std::collections::HashSet<String> = all.iter().flat_map(|k| k.words.iter().filter(|w| w.contains('-')).map(|w| w.to_string())).collect();
        let mut out: Vec<String> = vec![];
        let mut i = 0;
        while i < toks.len() {
            let take = [4usize, 3, 2].into_iter().find(|n| i + n <= toks.len() && joined.contains(&toks[i..i + n].join("-")));
            match take {
                Some(n) => {
                    out.push(toks[i..i + n].join("-"));
                    i += n;
                }
                None => {
                    out.push(toks[i].clone());
                    i += 1;
                }
            }
        }
        out
    };
    // The kit: the one most of whose words are here.
    let mut best: Option<(usize, &kits::Kit)> = None;
    for k in &all {
        let hits = toks.iter().filter(|t| k.words.iter().any(|w| *w == singular(t) || *w == **t) || k.name == singular(t)).count();
        if hits > 0 && best.is_none_or(|b| hits > b.0) {
            best = Some((hits, k));
        }
    }
    let kit = best?.1;
    let knob_names: Vec<String> = kit.knobs.iter().map(|k| k.name.clone()).collect();
    let mut knobs: Vec<(String, f64)> = vec![];
    let mut paint = None;
    let mut size = 1.0;
    // Colours by where they were said, so "black spots" colours the spots.
    let mut colours: Vec<(usize, String)> = vec![];
    let mut pattern: Option<(usize, String)> = None;
    let lying = toks.iter().any(|t| matches!(t.as_str(), "lying" | "laying" | "lies" | "asleep" | "sleeping"));
    let mut used = vec![false; toks.len()];
    let mut i = 0;
    while i < toks.len() {
        let t = toks[i].as_str();
        if kit.words.iter().any(|w| *w == singular(t) || *w == t) || kit.name == singular(t) {
            used[i] = true;
        } else if FILLER.contains(&t) {
            used[i] = true;
        } else if let Some(c) = colour_word(t) {
            colours.push((i, c.to_string()));
            used[i] = true;
        } else if let Some(kind) = pattern_word(t) {
            pattern = Some((i, kind.to_string()));
            used[i] = true;
        } else if let Some(v) = number(t).filter(|_| !matches!(t, "a" | "an")) {
            // "2 metres wide", "five shelves", "80 cm tall", "2 m"
            let mut j = i + 1;
            let mut mm = None;
            if let Some(u) = toks.get(j).and_then(|u| unit(u)) {
                mm = Some(v * u);
                j += 1;
            }
            if let Some(k) = toks.get(j).and_then(|w| knob_word(w, &knob_names)) {
                let value = if matches!(k.as_str(), "shelves" | "posts") { v } else { mm.unwrap_or_else(|| guess_mm(v)) };
                knobs.retain(|x| x.0 != k);
                knobs.push((k, value));
                used[i..=j].iter_mut().for_each(|u| *u = true);
                i = j + 1;
                continue;
            }
            return None;
        } else if let Some(k) = knob_word(t, &knob_names) {
            // "width 2 m", "height of 80 cm"
            let mut j = i + 1;
            if toks.get(j).is_some_and(|w| w == "of") {
                j += 1;
            }
            if let Some(v) = toks.get(j).and_then(|w| number(w)) {
                let mut value = if matches!(k.as_str(), "shelves" | "posts") { v } else { guess_mm(v) };
                if let Some(u) = toks.get(j + 1).and_then(|u| unit(u)) {
                    value = v * u;
                    j += 1;
                }
                knobs.retain(|x| x.0 != k);
                knobs.push((k, value));
                used[i..=j].iter_mut().for_each(|u| *u = true);
                i = j + 1;
                continue;
            }
            // "a tall bookcase": a size word on its own.
            if matches!(t, "tall" | "high" | "wide" | "long" | "deep") {
                knobs.push((k.clone(), kit.knobs.iter().find(|n| n.name == k).map(|n| n.value * 1.3).unwrap_or(0.0)));
                used[i] = true;
            } else {
                return None;
            }
        } else {
            match t {
                "small" | "little" | "mini" => size = 0.7,
                "tiny" => size = 0.4,
                "big" | "large" => size = 1.3,
                "huge" => size = 2.5,
                "giant" | "massive" | "enormous" | "gigantic" => size = 4.0,
                // Poses: waving lifts a paw where the kit can; sitting and standing are how most already are.
                "waving" | "waves" | "wave" | "hello" | "hi" => {
                    if knob_names.iter().any(|k| k == "wave") {
                        knobs.retain(|x| x.0 != "wave");
                        knobs.push(("wave".into(), 1.0));
                    }
                }
                "sitting" | "sits" | "seated" | "sit" => {
                    if knob_names.iter().any(|k| k == "sit") {
                        knobs.retain(|x| x.0 != "sit");
                        knobs.push(("sit".into(), 1.0));
                    }
                }
                "standing" | "stands" | "pose" | "posed" => {}
                // Character words that don't change the kit.
                "friendly" | "cute" | "happy" | "smiling" | "fluffy" | "cuddly" | "soft" | "furry" | "sweet" | "funny" | "cheerful" | "adorable" | "stuffed" => {}
                "baby" | "young" => size = 0.5,
                "lying" | "laying" | "lies" | "asleep" | "sleeping" => {}
                "down" | "back" | "its" if lying => {}
                "low" | "short" => knobs.push(("tall".into(), kit.knobs.iter().find(|n| n.name == "tall").map(|n| n.value * 0.7).unwrap_or(0.0))),
                "narrow" | "slim" => knobs.push(("wide".into(), kit.knobs.iter().find(|n| n.name == "wide").map(|n| n.value * 0.7).unwrap_or(0.0))),
                "picture" | "photo" | "door" | "side" | "coffee" | "dining" | "kitchen" | "flower" | "plant" | "wall" | "floor" | "desk" | "table" if kit.name != "table" || t != "table" => {}
                // Words that describe it without changing the kit: "a round table", "a mug with a handle".
                "round" | "square" | "cozy" | "cosy" | "comfy" | "comfortable" | "reading" | "like" | "kind" | "sort" | "style" | "handle" | "handles" | "lid" | "legs" | "leg" | "drawer" | "drawers" | "arms" | "armrests" | "cushion" | "cushions" | "spout" | "thats" | "s" | "around" | "roughly" | "approximately" | "just" | "really" | "very" | "pretty" | "quite" => {}
                _ => return None,
            }
            used[i] = true;
        }
        i += 1;
    }
    if !used.iter().all(|u| *u) {
        return None;
    }
    knobs.retain(|k| k.1 > 0.0 && knob_names.contains(&k.0));
    if size != 1.0 {
        for k in &kit.knobs {
            if matches!(k.name.as_str(), "wide" | "deep" | "tall" | "long" | "seat" | "backrest" | "shade") && !knobs.iter().any(|x| x.0 == k.name) {
                knobs.push((k.name.clone(), (k.value * size).clamp(k.min, k.max)));
            }
        }
    }
    let text = sign_text.filter(|_| kit.text.is_some());
    // A colour said just before the pattern is the pattern's ("a white cat with black spots").
    let pattern = pattern.map(|(at, kind)| {
        let own = colours.iter().position(|(ci, _)| *ci + 1 == at).map(|n| colours.remove(n).1);
        (kind, own)
    });
    paint = colours.pop().map(|c| c.1).or(paint);
    Some(KitAsk { kit: kit.name.clone(), knobs, text, paint, pattern, lying })
}

/// Two words one slip of a finger apart: one letter added or dropped, or two
/// side by side swapped ("tabel", "chiar", "bookcse"). A changed letter
/// doesn't count: "cable" is a word of its own, not a table.
fn one_slip(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a == b {
        return true;
    }
    match a.len() as i64 - b.len() as i64 {
        0 => {
            let diff: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
            diff.len() == 2 && diff[1] == diff[0] + 1 && a[diff[0]] == b[diff[1]] && a[diff[1]] == b[diff[0]]
        }
        1 | -1 => {
            let (long, short) = if a.len() > b.len() { (&a, &b) } else { (&b, &a) };
            let i = (0..short.len()).find(|&i| long[i] != short[i]).unwrap_or(short.len());
            long[i + 1..] == short[i..]
        }
        _ => false,
    }
}

/// Words a kit knows: their names and the words that ask for them.
fn kit_vocabulary() -> Vec<String> {
    let mut v: Vec<String> = kits::all().iter().flat_map(|k| std::iter::once(k.name.clone()).chain(k.words.iter().map(|w| w.to_string()))).collect();
    v.sort();
    v.dedup();
    v
}

/// The words with a mistyped kit word put right: "a tabel" is a table.
/// Only words of five letters or more that are no word Joy knows, and only
/// when one kit word is a slip away.
fn spelled(toks: Vec<String>) -> Vec<String> {
    let vocab = kit_vocabulary();
    // Words inside a joined kit word ("flight" in bird-in-flight) are known too, not slips.
    let inside: std::collections::HashSet<&str> = vocab.iter().filter(|v| v.contains('-')).flat_map(|v| v.split('-')).collect();
    toks.into_iter()
        .map(|t| {
            let known = t.len() < 5 || inside.contains(t.as_str()) || vocab.contains(&t) || vocab.contains(&singular(&t)) || FILLER.contains(&t.as_str()) || colour_word(&t).is_some() || pattern_word(&t).is_some() || number(&t).is_some() || unit(&t).is_some();
            if known {
                return t;
            }
            let near: Vec<&String> = vocab.iter().filter(|v| v.len() >= 4 && (one_slip(&t, v) || one_slip(&singular(&t), v))).collect();
            if near.len() == 1 { near[0].clone() } else { t }
        })
        .collect()
}

/// The words as the owner meant them: a mistyped kit word put right, as written otherwise.
pub fn spell(text: &str) -> String {
    let vocab = kit_vocabulary();
    text.split(' ')
        .map(|w| {
            let core = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            let fixed = spelled(vec![core.clone()]).remove(0);
            if fixed != core && vocab.contains(&fixed) { w.to_lowercase().replace(&core, &fixed) } else { w.to_string() }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A bare number with no unit: small numbers are metres, middling ones centimetres.
fn guess_mm(v: f64) -> f64 {
    if v <= 10.0 {
        v * 1000.0
    } else if v <= 400.0 {
        v * 10.0
    } else {
        v
    }
}

/// Splits off a sign's words: `a sign that says "Open late"` -> ("a sign that", Some("Open late")).
fn sign_words(text: &str) -> (String, Option<String>) {
    if let (Some(a), Some(b)) = (text.find(['"', '“']), text.rfind(['"', '”'])) {
        if b > a {
            let inner: String = text[a..b].trim_start_matches(['"', '“']).to_string();
            let inner = inner.trim().to_string();
            if !inner.is_empty() {
                return (format!("{} {}", &text[..a], &text[b..].trim_start_matches(['"', '”'])), Some(inner));
            }
        }
    }
    let low = text.to_lowercase();
    for s in SAYS {
        let key = format!(" {s} ");
        if let Some(at) = low.find(&key) {
            let words = text[at + key.len()..].trim().trim_end_matches(['.', '!']).trim();
            if !words.is_empty() && s != "read" && s != "say" {
                return (text[..at].to_string(), Some(words.to_string()));
            }
        }
    }
    (text.to_string(), None)
}

/// A change said in words, worked out with no model.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// Times as big along x, y, z.
    Stretch([f64; 3]),
    /// Move in the room: right, up, towards the owner (units).
    Move([f32; 3]),
    Turn(f64),
    /// A colour for a part ("" = the main part, "*" = all of it).
    Paint(String, String),
    Copies(usize),
    Delete,
    RoundCorners,
    HoleInMiddle,
    Undo,
    /// A part moves: (part, "hinge"/"slide", side); empty kind and side for its usual way.
    Moving(String, String, String),
    /// Open (true) or shut a moving part ("" = every moving part).
    Open(String, bool),
    /// A pattern on it: (kind, colour word); an empty kind takes it off.
    Pattern(String, String),
    /// Lying down (true) or back up.
    Lie(bool),
    /// Stand it on the floor (true), or back up at its card's height.
    Floor(bool),
    /// Keep it slowly turning where it stands (true), or still.
    Turning(bool),
    /// A pose where the kit has one: ("sit", 1) sits down, ("sit", 0) stands up, ("wave", 1) waves.
    Pose(String, f64),
    /// Anything else: asked of a model with the recipe.
    Ask(String),
}

/// What a change in words means. `None` for words that aren't a change of a made thing.
/// A percentage in words: "23%", "23 %", "23 percent".
fn percent_of(text: &str) -> Option<f64> {
    let low = text.to_lowercase().replace(" percent", "%").replace(" %", "%");
    let at = low.find('%')?;
    let digits: String = low[..at].chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse::<f64>().ok().filter(|p| *p > 0.0 && *p <= 400.0)
}

pub fn change_of(text: &str) -> Option<Change> {
    if let Some(m) = moving_of(text) {
        return Some(m);
    }
    let t = tokens(text);
    let mut w: Vec<&str> = t.iter().map(String::as_str).filter(|w| !matches!(*w, "please" | "can" | "you" | "could" | "make" | "it" | "this" | "that" | "the" | "thing" | "one" | "a" | "bit" | "little" | "lot" | "much" | "way" | "slightly" | "now" | "go" | "ok" | "okay" | "atom")).collect();
    let much = t.iter().any(|x| x == "much" || x == "lot" || x == "way");
    let bit = t.iter().any(|x| x == "bit" || x == "little" || x == "slightly");
    let k = if much { 1.6 } else if bit { 1.1 } else { 1.25 };
    let joined = t.join(" ");
    // Patterns: "give it spots", "make it striped", "add black stripes", "no more spots".
    if let Some(kind) = t.iter().find_map(|x| pattern_word(x)) {
        let off = t.iter().any(|x| matches!(x.as_str(), "no" | "remove" | "without" | "off" | "plain"));
        let short = t.len() <= 7 && t.iter().all(|x| pattern_word(x).is_some() || colour_word(x).is_some() || matches!(x.as_str(), "give" | "it" | "make" | "add" | "some" | "with" | "put" | "on" | "paint" | "the" | "please" | "a" | "few" | "more" | "big" | "little" | "no" | "remove" | "take" | "off" | "without" | "plain" | "all" | "over" | "lots" | "of" | "and" | "its" | "fur" | "coat" | "body" | "skin"));
        if short {
            let at = t.iter().position(|x| pattern_word(x).is_some()).unwrap_or(0);
            let colour = at.checked_sub(1).and_then(|i| colour_word(&t[i])).unwrap_or("").to_string();
            return Some(if off { Change::Pattern(String::new(), String::new()) } else { Change::Pattern(kind.into(), colour) });
        }
    }
    if ["lie down", "lie it down", "lay it down", "make it lie down", "put it on its back", "lay it on its side", "lie on its side", "lie on its back", "have it lie down", "let it lie down"].iter().any(|p| joined == *p || joined == format!("please {p}")) {
        return Some(Change::Lie(true));
    }
    // Poses: "make the dog sit", "sit down", "make it wave".
    {
        let w: Vec<&str> = t.iter().map(String::as_str).filter(|x| !matches!(*x, "please" | "make" | "let" | "it" | "him" | "her" | "them" | "the" | "a" | "can" | "you" | "now")).collect();
        let pose_of = |x: &str| match x {
            "sit" | "sits" | "sitting" | "seated" => Some(("sit", 1.0)),
            "wave" | "waves" | "waving" => Some(("wave", 1.0)),
            _ => None,
        };
        // The pose word is the last word, or "down" follows a sit ("sit down", "sit the dog down").
        let last = w.iter().rev().find(|x| **x != "down").copied().unwrap_or("");
        // Waving is a pose for someone; "make the flag wave" or "the wings wave" keep moving instead.
        let someone = |x: &&str| matches!(*x, "teddy" | "bear" | "person" | "figure" | "man" | "woman" | "boy" | "girl" | "kid" | "child" | "he" | "she" | "hand" | "paw" | "wave" | "waves" | "waving" | "hello" | "hi" | "to" | "me" | "us");
        if !w.is_empty() && w.len() <= 4 && (pose_of(last).is_some() || pose_of(w[0]).is_some()) {
            let (k, v) = pose_of(last).or_else(|| pose_of(w[0])).unwrap();
            if !(k == "sit" && w.contains(&"up")) && (k != "wave" || w.iter().all(someone)) {
                return Some(Change::Pose(k.into(), v));
            }
        }
        if matches!(w.as_slice(), ["stop", "waving"] | ["stop", "wave"] | ["hand", "down"] | ["put", "hand", "down"] | ["put", "its", "hand", "down"]) {
            return Some(Change::Pose("wave".into(), 0.0));
        }
    }
    if ["sit it up", "sit up", "stand it up", "make it sit up", "make it stand up", "get up", "stand up"].iter().any(|p| joined == *p || joined == format!("please {p}")) {
        return Some(Change::Lie(false));
    }
    if matches!(joined.as_str(), "undo" | "undo that" | "undo it" | "undo the last change" | "take that back" | "undo the change") {
        return Some(Change::Undo);
    }
    if ["delete it", "delete this", "delete that", "remove it", "remove this", "get rid of it", "get rid of this", "throw it away", "bin it", "trash it"].iter().any(|p| joined == *p || joined == format!("please {p}")) {
        return Some(Change::Delete);
    }
    if ["put it on the floor", "stand it on the floor", "set it on the floor", "on the floor", "put it down", "set it down", "stand it on the ground", "put it on the ground"].iter().any(|p| joined == *p || joined == format!("please {p}")) {
        return Some(Change::Floor(true));
    }
    if ["make it turn", "make it spin", "let it turn", "let it spin", "keep it turning", "keep it spinning", "turn it slowly", "spin it slowly", "make it go round"].iter().any(|p| joined == *p || joined == format!("please {p}")) {
        return Some(Change::Turning(true));
    }
    if ["stop turning", "stop spinning", "stop it turning", "stop it spinning", "hold still", "keep it still", "make it stand still", "stand still"].iter().any(|p| joined == *p || joined == format!("please {p}")) {
        return Some(Change::Turning(false));
    }
    if ["lift it up", "float it", "make it float", "put it back up", "take it off the floor", "pick it up off the floor"].iter().any(|p| joined == *p || joined == format!("please {p}")) {
        return Some(Change::Floor(false));
    }
    if joined.contains("round the corners") || joined.contains("round the edges") || joined.contains("rounded corners") || joined.contains("round off") || joined.contains("soften the edges") || joined.contains("rounder") {
        return Some(Change::RoundCorners);
    }
    if (joined.contains("hole in the middle") || joined.contains("hole through the middle") || joined.contains("hole in the centre") || joined.contains("hole in the center")) && (joined.contains("add") || joined.contains("cut") || joined.contains("put") || joined.contains("make") || joined.contains("drill")) {
        return Some(Change::HoleInMiddle);
    }
    // "copy it 3 times", "make 3 more", "duplicate it"
    if let Some(at) = t.iter().position(|x| matches!(x.as_str(), "copy" | "copies" | "duplicate" | "more")) {
        let n = t.iter().filter_map(|x| number(x).filter(|_| !matches!(x.as_str(), "a" | "an"))).next().unwrap_or(1.0) as usize;
        let ok = matches!(t[at].as_str(), "copy" | "duplicate") || (t[at] == "more" && t.iter().any(|x| x == "make" || x == "add")) || t[at] == "copies";
        if ok && (1..=12).contains(&n) && t.len() <= 6 {
            return Some(Change::Copies(n));
        }
    }
    w.retain(|x| !matches!(*x, "and" | "even" | "more" | "bit"));
    if w.is_empty() {
        return None;
    }
    let one = |s: [f64; 3]| Some(Change::Stretch(s));
    // "make it 23% smaller", "30 percent bigger": what the print check suggests.
    if let Some(pc) = percent_of(text) {
        if w.contains(&"smaller") && pc < 95.0 {
            return one([1.0 - pc / 100.0; 3]);
        }
        if w.contains(&"bigger") || w.contains(&"larger") {
            return one([1.0 + pc / 100.0; 3]);
        }
    }
    match w.as_slice() {
        ["bigger" | "larger"] => return one([k; 3]),
        ["smaller"] => return one([1.0 / k; 3]),
        ["twice" | "double", ..] if w.contains(&"big") || w.contains(&"size") || w.len() == 1 => return one([2.0; 3]),
        ["half", ..] if w.contains(&"size") || w.contains(&"big") => return one([0.5; 3]),
        ["taller" | "higher"] => return one([1.0, 1.0, k]),
        ["shorter" | "lower"] => return one([1.0, 1.0, 1.0 / k]),
        ["wider" | "longer" | "broader"] => return one([k, 1.0, 1.0]),
        ["narrower" | "thinner" | "skinnier"] => return one([1.0 / k, 1.0, 1.0]),
        ["deeper"] => return one([1.0, k, 1.0]),
        ["shallower"] => return one([1.0, 1.0 / k, 1.0]),
        _ => {}
    }
    // Moves: "move it left a bit", "closer", "further away"
    let step = if much { 1.5 } else if bit { 0.25 } else { 0.6 };
    let dir = |x: &str| -> Option<[f32; 3]> {
        Some(match x {
            "left" => [-1.0, 0.0, 0.0],
            "right" => [1.0, 0.0, 0.0],
            "closer" | "nearer" | "forward" | "forwards" => [0.0, 0.0, 1.0],
            "back" | "backward" | "backwards" | "further" | "farther" | "away" => [0.0, 0.0, -1.0],
            "up" | "higher" => [0.0, 1.0, 0.0],
            "down" | "lower" => [0.0, -1.0, 0.0],
            _ => return None,
        })
    };
    if matches!(w[0], "move" | "put" | "push" | "slide" | "bring" | "shift") || (w.len() <= 2 && w.iter().all(|x| dir(x).is_some() || *x == "to" || *x == "the")) && !matches!(w[0], "higher" | "lower") {
        if let Some(d) = w.iter().find_map(|x| dir(x)) {
            return Some(Change::Move(d.map(|v| v * step as f32)));
        }
    }
    // Turns: "turn it around", "turn it left", "rotate it 45 degrees", "spin it"
    if matches!(w[0], "turn" | "rotate" | "spin" | "face") {
        let deg = t.iter().filter_map(|x| number(x).filter(|v| *v > 1.0)).next();
        let a = match (deg, w.iter().any(|x| *x == "around" || *x == "round"), w.iter().any(|x| *x == "left")) {
            (Some(d), _, left) => if left { d } else { -d },
            (None, true, _) => 180.0,
            (None, false, true) => 45.0,
            (None, false, false) => -45.0,
        };
        if !w.iter().any(|x| matches!(*x, "on" | "off" | "music" | "light" | "lights")) {
            return Some(Change::Turn(a));
        }
    }
    // Colours: "red", "make it red", "paint it oak", "make the shade blue", "all white"
    let colours: Vec<&str> = w.iter().filter_map(|x| colour_word(x)).collect();
    if colours.len() == 1 {
        let rest: Vec<&str> = w.iter().copied().filter(|x| colour_word(x).is_none() && !matches!(*x, "paint" | "colour" | "color" | "turn" | "in" | "all" | "of" | "whole" | "everything" | "to")).collect();
        let part = if w.iter().any(|x| matches!(*x, "all" | "whole" | "everything")) { "*".to_string() } else { rest.first().map(|p| singular(p)).unwrap_or_default() };
        if rest.len() <= 1 {
            return Some(Change::Paint(part, colours[0].to_string()));
        }
    }
    None
}

/// Which of Joy Shape's axes a size is along: width x, depth y, height z.
pub fn size_axis(name: &str) -> Option<usize> {
    match name {
        "width" => Some(0),
        "depth" => Some(1),
        "height" => Some(2),
        _ => None,
    }
}



/// A change said while pointing at one named part ("make this part oak"):
/// what it means for that part. `Ok` for a change made here, `Err` with the
/// words to ask a model for one only a model can make.
pub fn on_part(c: Option<Change>, part: &str, words: &str) -> std::result::Result<Change, String> {
    match c {
        Some(Change::Paint(p, colour)) if p.is_empty() => Ok(Change::Paint(part.into(), colour)),
        Some(Change::Moving(p, kind, side)) if p.is_empty() => Ok(Change::Moving(part.into(), kind, side)),
        Some(Change::Open(p, open)) if p.is_empty() => Ok(Change::Open(part.into(), open)),
        Some(c @ (Change::Undo | Change::Paint(..) | Change::Moving(..) | Change::Open(..) | Change::Pose(..))) => Ok(c),
        Some(Change::Delete) => Err(format!("Take off the part named \"{part}\" and keep everything else as it is.")),
        _ => Err(format!("{words} (only the part named \"{part}\": leave every other part as it is)")),
    }
}

/// The thing lying down: a tall thing on its back, face up; a long one on
pub fn asks_a_change(text: &str) -> bool {
    let low = text.trim().to_lowercase();
    ["give it ", "add a ", "add an ", "add some ", "make it look ", "make it more ", "make it less ", "change it ", "change the ", "put a ", "put some ", "take off ", "remove the ", "make the ", "replace the "].iter().any(|s| low.starts_with(s))
}

/// Ways a part keeps moving, by the word for it.
pub fn keep_word(w: &str) -> Option<&'static str> {
    Some(match w {
        "spin" | "spins" | "spinning" | "turn" | "turns" | "turning" | "rotate" | "rotates" | "rotating" | "whirl" | "whirls" | "roll" | "rolls" | "rolling" => "spin",
        "wag" | "wags" | "wagging" | "swish" | "swishes" | "swishing" | "sway" | "sways" | "swaying" => "wag",
        "wave" | "waves" | "waving" | "flutter" | "flutters" | "fluttering" | "flap" | "flaps" | "flapping" | "beat" | "beating" => "wave",
        "bob" | "bobs" | "bobbing" | "bounce" | "bounces" | "bouncing" | "float" | "floats" | "floating" => "bob",
        _ => return None,
    })
}

/// True for a moving part that keeps moving (spin, wag, wave, bob) rather than opening.
pub fn keeps_moving(kind: &str) -> bool {
    matches!(kind, "spin" | "wag" | "wave" | "bob")
}

pub fn moving_of(text: &str) -> Option<Change> {
    let t = tokens(text);
    let w: Vec<&str> = t.iter().map(String::as_str).filter(|w| !matches!(*w, "please" | "can" | "you" | "make" | "let" | "the" | "a" | "its" | "it's" | "so" | "that" | "to" | "and")).collect();
    let side = ["left", "right", "back", "front", "up"].into_iter().find(|s| w.contains(s)).unwrap_or("").to_string();
    // Open or shut.
    if let Some(first) = w.first() {
        let open = match *first {
            "open" => Some(true),
            "close" | "shut" => Some(false),
            _ => None,
        };
        if let Some(open) = open {
            let part = w.iter().skip(1).find(|x| !matches!(**x, "it" | "this" | "up" | "all" | "again" | "now")).map(|s| s.to_string()).unwrap_or_default();
            if w.len() <= 3 {
                return Some(Change::Open(part, open));
            }
        }
    }
    // A part that moves: "the lid", "its door"; never a sign's words ("a sign that says Open Late").
    if !t.iter().any(|x| x == "the" || x == "its") || t.iter().any(|x| matches!(x.as_str(), "says" | "say" | "saying" | "reads" | "written")) {
        return None;
    }
    // Parts that keep moving: "make the wheels spin", "make the tail wag", "stop the fan".
    // The part comes first ("the fan turn"): "turn the lamp around" turns the whole thing instead.
    let keep = w.iter().skip(1).find_map(|x| keep_word(x));
    let stop = w.first() == Some(&"stop") || w.iter().any(|x| matches!(*x, "still" | "stops"));
    if keep.is_some() || (stop && w.len() <= 4) {
        let part = w.iter().find(|x| keep_word(x).is_none() && !matches!(**x, "stop" | "stops" | "still" | "keep" | "all" | "time" | "round" | "around" | "slowly" | "fast" | "quickly" | "it" | "this" | "be" | "go" | "goes" | "and" | "forth" | "from" | "side" | "up" | "down" | "moving" | "move" | "moves")).map(|s| s.to_string())?;
        let kind = if stop { "still" } else { keep.unwrap_or("still") };
        return Some(Change::Moving(part, kind.to_string(), String::new()));
    }
    let kind = if w.iter().any(|x| matches!(*x, "slide" | "slides" | "sliding" | "pull" | "pulls")) {
        "slide"
    } else if w.iter().any(|x| matches!(*x, "hinge" | "hinged" | "hinges" | "swing" | "swings" | "flip" | "flips" | "lift" | "lifts" | "open" | "opens" | "opening")) {
        "hinge"
    } else {
        return None;
    };
    const NOT_A_PART: [&str; 27] = ["slide", "slides", "sliding", "pull", "pulls", "out", "hinge", "hinged", "hinges", "swing", "swings", "flip", "flips", "lift", "lifts", "open", "opens", "opening", "on", "at", "left", "right", "back", "front", "up", "it", "this"];
    let part = w.iter().find(|x| !NOT_A_PART.contains(x) && !matches!(**x, "be" | "should" | "side" | "like" | "way" | "of")).map(|s| s.to_string())?;
    let usual = Move::usual(&part);
    let kind = if kind == "hinge" && usual.kind == "slide" && !w.iter().any(|x| x.starts_with("hinge") || x.starts_with("swing")) { "slide" } else { kind };
    Some(Change::Moving(part, kind.to_string(), side))
}
