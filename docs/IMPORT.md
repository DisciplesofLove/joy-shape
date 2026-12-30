# Bringing in a model

```text
units mm
part bear
  mesh "teddy.stl" height 500
  simplify 3000
  subtract block 600 600 100 move 0 0 -250
  subtract cylinder radius 30 height 200 turn 90 0 0 move 0 0 50
```

![a model brought in, thinned, given a flat bottom and a hole](import/teddy-cut.png)

`mesh "file"` brings in an .stl (binary or text), an .obj or a .glb. Each
line after it is one change in words, so an app can undo a change by
taking its line away.

## What happens to the file

1. **Read.** STL and OBJ are read as millimetres (what printers and most
   modellers export); OBJ is turned from y-up to z-up. A .glb is read as
   glTF says: metres, y up, with every node's move, turn and scale, and
   mirrored nodes put the right way out. Most 400,000 triangles.
2. **Repair** (`import::repair`):
   * points closer than a millionth of the model's size are joined;
   * empty and doubled triangles are dropped;
   * triangles are turned to agree with their neighbours, then the whole
     model is turned right side out if it was inside out;
   * holes (loops of open edges) are filled with a fan.
   What was done comes back as a note (`Model::notes`), in plain words.
3. **Centre and size.** Like every shape it is centred on 0,0,0. One of
   `height`, `width`, `depth`, `size` (longest side) or `scale` sizes it,
   keeping its proportions.
4. **Change.** Move, turn, scale, mirror and colour always work. Cutting and
   joining need a closed model; a model brought in as several pieces that
   pass through each other is joined into one solid first. `simplify N`
   thins it to about N triangles (quadric edge collapse, as soft parts use).

## Marked imported

Every part made from a model brought in has `imported: true` (in
`Part` and in the report). An app should show that, and should not offer
such a part for sale as its owner's own design by default.

## The engine never opens files

`make` only records names. `files_needed(src)` lists them, and the caller
hands the bytes to `make_files` (models) and to the exporters (pictures).
The command-line program reads them from the shape file's folder. Web
addresses are refused.

## Limits

* The BSP booleans can leave a crack when cutting a dense curved model.
  The strict check catches it, and its hint says to simplify first (3,000
  triangles worked for the teddy above; 9,454 did not).
* Over 20,000 faces can't be cut or joined until simplified.
* Units inside STL and OBJ files aren't recorded; if a model comes in 1000
  times too big or small, size it with `height` or `scale`.
* Colours, textures and parts inside the file aren't kept: it comes in as
  one part in the material you give it.
