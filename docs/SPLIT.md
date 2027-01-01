# Cutting a model to fit a printer

```text
joy-shape teddy.joyshape --split-for 220x220x250 --stl teddy-pieces.stl --png pieces.png
```

![a 600 mm teddy cut into 18 pieces for a 220 mm bed, and a shelf cut for a 256 mm bed, shown pulled apart](split/teddy-and-shelf.png)

`split::split_to_fit(&model, [w, d, h], pegs)` (and the CLI's `--split-for WxDxH`, `--no-pegs`) cuts every part bigger than the bed into pieces that fit, and puts pegs on the cut faces so the pieces line up when they are glued back together.

## How

1. **Fit first.** A part that fits as it is, or turned a quarter about its height, isn't cut. Bed sizes keep 4% clear of the edges.
2. **Fewest cuts.** Each side too long for the bed is cut into as few equal pieces as fit, leaving room along that side for the pegs (they stand out up to 12 mm). The cuts are flat planes. Each plane clips every triangle on its own, and a point where the plane crosses an edge is made once for both triangles beside it, so the cut has no cracks however dense the surface is. The cut is closed by a flat cap: the cross-section's outlines, with any holes joined to the outline around them, filled by ear clipping (D. Eberly, "Triangulation by Ear Clipping", 2002). See `slice.rs`.
3. **Pegs.** On each cut face, a 17 × 17 grid of spots is tried. A spot is kept when the solid is there on both sides of the cut, at four depths, all the way round the hole with at least 1.2 mm to spare, and clear of the piece's other cut faces.
   - The two spots farthest apart are used, because one peg can't stop a piece turning. A small face gets one.
   - The peg's radius is about a twelfth of the face's narrow side, from 1.5 to 5 mm. It shrinks until it fits.
   - The peg stands out of the lower piece's cut face. The other piece gets a hole 0.2 mm wider all round and deeper (`CLEARANCE`). Both are cut into the flat cap itself, as a circle in the cap with a tube on it, so no boolean is needed.
4. **Closed pieces.** A piece the plane cut can't close is cut the old way instead: a solid boolean against a block, with pegs added by booleans. That can leave hairline cracks on a dense curved surface (a soft part, a model brought in).
   - A cracked piece is mended the way a model brought in is repaired.
   - If a piece is still open, the cuts are tried again moved a hair off even spacing (up to four goes), and the best set is kept.
   - Whatever is still open is said in the notes.
5. **Out.** `Split::model` gives the pieces as a model, pulled a third of the way out from where they belong (an exploded view), standing on z = 0. Every exporter and the preview take it.

## Limits

- **Cuts are axis-aligned and evenly spaced.** They aren't placed to avoid thin features, and pieces aren't turned to lie flat or to print without supports.
- **Pieces can get small.** A shelf whose depth is a hair over the bed's gets cut along its depth too.
- **One file.** The STL holds all the pieces. Use the slicer's "split to objects" to place them one by one.
- **Only closed parts** can be cut.
