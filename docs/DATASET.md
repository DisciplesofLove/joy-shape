# The examples dataset, and a plan for a small Joy Shape model

This is a plan only. Nothing has been trained, and nothing was downloaded to
write it.

## The dataset

`crates/joy-shape-maker/tests/dataset.rs` writes it. It is an ignored test;
set `JOY_DATASET_OUT` to a folder and run it:

    JOY_DATASET_OUT=/path/to/v2 cargo test --release -p joy-shape-maker --test dataset -- --ignored --nocapture

**Synthetic only.** Every example comes from the kits in this repository and
the maker's own rules: kits filled from words, close matches, stacks, poses,
and changes in words. Nothing is read from anyone's files, rooms or chats,
and nothing is fetched from the web.

| file | one line per |
|---|---|
| `examples.jsonl` | ask: `words`, the `recipe`, its Joy Shape `source`, `size_mm`, `parts`, `closed`, `looks_wrong`, and `how` (kit, or close match) |
| `changes.jsonl` | change said to an example: `change` ("taller", "make it sit"), `did` (what the maker said), Joy Shape `before` and `after`, and `closed` after |
| `SIZES.txt` | the counts |

One full run, on 8 threads of a desktop PC, took 105 minutes. It wrote **844
examples and 8,188 changes in words from the 64 kits**: 19 MB of JSON lines in
all. 68 asks didn't build and were left out; they are counted, not written.
Most of the time goes on the soft kits: every change rebuilds the whole thing.

It draws on:
- each kit's own word with 14 kinds of description (size, colour, material, pattern, lying down);
- 16 whole asks (stacks, poses, close matches);
- 14 changes tried on every example. Changes a thing can't take ("make it sit" for a table) are left out.

What it is good for:
- few-shot examples in a designer's prompt;
- a test set for any maker model ("does it come out solid, and the right size?");
- teaching the link between words and knobs;
- teaching changes in words.

What it can't teach yet is free design: every example starts from a kit. A
model trained only on this would learn to fill in kits, not to invent
shapes. See below for what would add that.

## A plan for a small model that writes Joy Shape

**Goal.** A small local model (1–4 B parameters) that turns words into Joy
Shape, and a change in words plus a recipe into the new recipe. It should be
good enough that the big designer model is needed only for unusual things.
It must run on this kind of PC with the GPU that is already there.

**Why small works here.** The output language is tiny: one page (`GUIDE`). It
is checked by the engine: every answer either builds as closed solids or
gets problems with line numbers. The maker already has a retry loop that
feeds those problems back.

1. **Data** (no downloads; all made here):
   - v2 above: the kits, stacks, poses and changes;
   - designer answers that passed the strict check **and** the look check, kept only where the owner says yes, with what was asked (never their rooms or chats);
   - hand-written designs for things no kit has (the close-match list in `words.rs` is a to-do list: owl, truck, castle, dolphin...);
   - counter-examples: answers with problems and their fixes, taken from the retry loop, to teach repair.
2. **Model.** The best candidate is one whose licence allows fine-tuning and local use, and which is already on the owner's PC or chosen by them. Which one is the owner's choice, made at that time, and downloading it needs their yes.
3. **Training.** LoRA on the candidate, on the owner's GPU, a few hours. The format is chat turns as the maker sends them: the system prompt from `how_for`, the user's words, and Joy Shape as the answer. Keep a held-out 10% of kits: examples from those kits are never trained on, to see whether it generalises rather than memorises.
4. **Measure**, each against today's designer on the same asks:
   - the share that builds strictly on the first answer;
   - the share with no look problems;
   - sizes within the usual range for the kind of thing;
   - seconds per answer;
   - the 60-phrase and 40-phrase suites already in use.
5. **Use.** The small model becomes the first designer in `make_quick`. The big model is asked only when the small one's answer fails the checks twice. Every result is still labelled with who wrote it.

**Not decided:**
- which base model to use;
- whether to keep designer answers at all; that is the owner's call, per answer.
