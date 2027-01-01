# Split by plane cuts with flat caps (#17)

- **Cleaner cuts for printing:** `split` cuts by clipping triangles against
  flat planes and capping the cut (new `slice` module), with pegs and holes
  cut into the cap, instead of solid booleans per piece. The cloud kit
  split for a 220 × 220 × 250 mm bed used to leave 5 of its 51 pieces open
  and took 73 s; now all 51 are closed, in 11 s. Other kits come out the
  same, and faster (teddy 7.9 → 2.4 s, dog 14.7 → 6.9 s on a 120 mm bed).
