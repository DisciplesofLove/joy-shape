# Sitting, stacks, pictures, examples dataset (#18)

- **Sitting:** the dog and the person figure have a `sit` knob. "A sitting
  dog", "make the dog sit", "sit down" and "stand up" work by words; "make
  it wave" / "stop waving" for the teddy and figure.
- **Things on things, many levels:** "a lamp on a crate on a table", "a
  table with a crate on it and a lamp on top", "a stack of three crates".
  Each thing stands centred on the one below, resting on the surface under
  it (a teddy on a chair sits on the seat), and keeps its own colour; the
  stack is one recipe and changes by words like anything else.
- **From a picture:** `picture::from_picture` makes a thing inspired by the
  owner's own photo or sketch. A model that can see (the caller's, such as
  a local one) says in words what the thing is, and those words are made as
  usual. The title says "inspired by your picture". The library sends the
  picture nowhere itself. With a local qwen3.5:27b, lit pictures of six
  kits came back as the same kind of thing 6 times out of 6, in 3–6 s each
  (`tests/picture_live.rs`).
- **Examples dataset:** `tests/dataset.rs` writes a synthetic examples set
  (asks, recipes, Joy Shape, and changes in words), all from the kits and the
  maker's rules. `docs/DATASET.md` has it, and a plan for a small Joy Shape
  model (not trained).
