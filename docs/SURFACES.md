# Surfaces: patterns, pictures and glass

A material can carry more than a colour.

```text
material bricks color #a4513b pattern brick
material floor color #b07a45 pattern planks scale 900
material glass color #cfe6f2 clear 0.85 rough 0.05
material art color white image "sunset.png" fit
```

![a room with patterns, a picture and glass](surfaces/room.png)

## Patterns

`pattern P [scale S]`: wood, planks, brick, tiles, marble, stone, grass,
fabric, checker, stripes, drawn in the material's colour. Each is drawn in
code (256 pixels square) and repeats with no seam, which a test checks
by sampling one repeat past each edge. `scale S` is how big one repeat is
in the file's units. The defaults are real sizes: a brick repeat (two
bricks by six courses) is 450 mm, tiles 300 mm, planks 800 mm.

![the ten patterns](surfaces/swatches.png)

## Pictures

`image "file.png" [fit | scale S]` lays one of the owner's own pictures
(PNG or JPEG) on the part. `fit` (the default) stretches it once over each
side the part faces (front and back, left and right, top and bottom);
`scale S` repeats it every S units. For a poster, a label or a screen, make
a thin block part in that material.

The engine never opens a file or the network. `make` only records the
file name; the caller hands the bytes to `export::glb_with`,
`export::joy3d_with` and `preview::png_with` (`Model::picture_files` lists
the names). The command-line program reads them from the shape file's
folder. A web address is refused, and a missing picture leaves the part in
its colour with a note. PNG pictures show in the preview; a JPEG goes into
the .glb as it is but previews as the plain colour.

## Glass

`clear T` from 0 (solid) to 1 (clear). The .glb material gets
`KHR_materials_transmission` (transmission T) and `KHR_materials_ior`
(1.5), so viewers that know them show real glass, plus alpha blending
(opacity 1 - 0.7 T) for those that don't. The preview draws glass parts
after solid ones and lets what is behind show through.

## How surfaces are laid on

Each triangle is laid flat along the axis it faces most (a box
projection), with up on walls up in the picture and the front reading left
to right from the front. Corners are not shared between sides, so a
pattern can show a join along an edge of a curved part.

## In the .glb

Parts with a surface get `TEXCOORD_0`, an embedded image (PNG for
patterns, the picture's own bytes for pictures), a texture and one
repeating sampler. `.stl` files have no surfaces.
