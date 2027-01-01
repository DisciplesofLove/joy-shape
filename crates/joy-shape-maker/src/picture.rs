//! A thing made from the owner's own picture (a photo or a sketch), with a
//! model that can see. The model says in plain words what the thing in the
//! picture is and how it looks; those words are then made like any other
//! ask: a kit when one fits, or written by the designer. The result is
//! always called "inspired by your picture": it is a new model in the same
//! spirit, not a copy or a scan.
//!
//! The maker opens no network and sends the picture nowhere itself: the
//! caller's `see` function does, to a model the owner chose (in Joy Create,
//! a local one).

use crate::{finish, look, name_of, Designer, Made};
use anyhow::{bail, Result};
use serde_json::{json, Value};

/// What a model that sees is asked about the picture.
pub const SEE: &str = "Look at the picture. It shows one thing someone wants as a 3D object. \
Say what the main thing is and how it looks, as one short request someone would say to a maker, \
under 40 words, starting with \"a\" or \"an\": the kind of thing first, then its colours, its main parts, \
and rough sizes if you can tell (\"a round wooden table about 1 m wide with one thick leg\"). \
No brand names, no people's names, no text from the picture unless it is a sign's words. \
If there is no clear single thing, answer exactly: NONE";

/// Standard base64 of some bytes.
fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The chat turns that ask a seeing model about a picture (PNG or JPEG
/// bytes), with the owner's own words if they gave any ("make this but
/// blue"). Pictures go in the Ollama way (`images`, base64) and, for other
/// chat servers, as an OpenAI-style image part; a caller uses whichever its
/// server reads.
pub fn see_turns(picture: &[u8], said: &str) -> Vec<Value> {
    let b64 = base64(picture);
    let mime = if picture.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" };
    let mut ask = SEE.to_string();
    if !said.trim().is_empty() {
        ask.push_str(&format!(" The owner also said: \"{}\" — follow that.", said.trim().chars().take(200).collect::<String>()));
    }
    vec![json!({ "role": "user", "content": ask, "images": [b64.clone()], "parts": [{ "type": "text", "text": ask }, { "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{b64}") } }] })]
}

/// The request a seeing model gave, tidied: one line, no quotes, "a ..." first.
pub fn tidy(answer: &str) -> Option<String> {
    // A model that thinks out loud: keep what follows its thinking.
    let a = answer.rsplit("</think>").next().unwrap_or(answer);
    let line = a.lines().map(str::trim).find(|l| !l.is_empty())?;
    let line = line.trim_matches(|c: char| c == '"' || c == '\'' || c == '*' || c == '`').trim();
    if line.eq_ignore_ascii_case("none") || line.len() < 3 {
        return None;
    }
    let low = line.to_lowercase();
    let start = ["a ", "an "].iter().filter_map(|s| low.find(s)).min().unwrap_or(0);
    let words: String = line[start..].split_whitespace().take(45).collect::<Vec<_>>().join(" ");
    Some(words.trim_end_matches('.').to_string())
}

/// Makes a thing inspired by a picture: `see` is a model that can see (it
/// gets [`see_turns`]), `designer` writes shapes when no kit fits. The
/// recipe's title ends "inspired by your picture", and `how` says what the
/// model saw.
pub fn from_picture(picture: &[u8], said: &str, see: Designer, designer: Option<Designer>, tries: usize) -> Result<Made> {
    if !(picture.starts_with(b"\x89PNG") || picture.starts_with(&[0xFF, 0xD8])) {
        bail!("Give a PNG or JPEG picture.");
    }
    if picture.len() > 20 << 20 {
        bail!("That picture is over 20 MB; make it smaller first.");
    }
    let answer = see(see_turns(picture, said))?;
    let Some(words) = tidy(&answer) else {
        bail!("The model couldn't see one clear thing in that picture. Try a picture of just the thing, or say what it is.");
    };
    // A seeing model says more than a kit reads ("with four legs"): the words
    // up to the first "with" or comma are tried for a kit too.
    let low = words.to_lowercase();
    let cut = [" with ", " that ", " which ", ", ", " and ", " on ", " in ", " sitting", " standing", " resembling", " featuring", " casting", " made of "].iter().filter_map(|c| low.find(c)).min().unwrap_or(low.len());
    let simple = words[..cut].trim().to_string();
    // Then the thing itself, with the word before it ("a blue toy truck" → "a blue truck", "a truck").
    let w: Vec<&str> = simple.split_whitespace().filter(|x| !matches!(x.to_lowercase().as_str(), "a" | "an" | "the")).collect();
    let mut tries_words = vec![words.clone(), simple.clone()];
    if let Some(last) = w.last() {
        if w.len() > 2 {
            tries_words.push(format!("a {} {last}", w[0]));
        }
        tries_words.push(format!("a {last}"));
    }
    let kit_words = tries_words.iter().find(|t| crate::from_words(t).is_some()).cloned();
    let mut made = match kit_words {
        Some(t) => crate::make(&t, None, 1)?,
        None => match crate::make(&words, designer, tries) {
            Ok(m) => m,
            Err(e) => tries_words[1..].iter().find_map(|t| crate::make(t, None, 1).ok()).ok_or(e)?,
        },
    };
    let title = name_of(&words);
    made.recipe.title = format!("{title}, inspired by your picture").chars().take(70).collect();
    made.recipe.words = format!("{words} (from a picture)");
    made.how = format!("inspired by your picture: the model saw \"{words}\"; {}", made.how);
    // Look again with the words the model gave, so checks know what it is.
    if let Ok(m) = finish(&made.recipe, false) {
        made.looks = look(&words, &m);
    }
    Ok(made)
}
