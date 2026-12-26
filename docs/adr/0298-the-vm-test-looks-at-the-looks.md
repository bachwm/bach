# 0298: The VM test looks at the looks

Status: Accepted; point 5 superseded by 0335

## Context

The tests of W5 draw each effect with Mesa's software renderer and compare the pixels. They call the drawing code directly. None of them shows that a line in `wm.kdl` ends as a picture on a screen: read by `bach-wm`, sent to Bach, drawn by the loop that lights real screens. W5's plan asks for one such picture from the VM test.

## Decision

1. **One more run in `--managed`.** Bach is started with `--draw gpu`, and `bach-wm` runs with a `wm.kdl` that asks for corners, a border that fades, a shadow and a blur, all bigger than anyone would want, so that they are easy to find and cannot be mistaken for `bach-wm`'s own defaults.
2. **The scene.** `cargo xtask wayland-scene` shows a wallpaper, white on the left and black on the right, and a see-through green window. Each look then changes a colour that nothing else changes.
3. **What is checked.** `bachctl screenshot` writes the picture. Eleven points of it must have the colour that the look there gives, within a range: the shadow, both ends and the middle of the border, a cut corner, the ring around it, and the wallpaper through the window, sharp far from its edge and soft near it. Then the window goes fullscreen, and six points must show it plain. Then the looks must be back.
4. **Points and not a stored picture.** A stored picture breaks with every small change of a shader or of Mesa, and a failure says only that something differs. A point says which look is missing.
5. **It may take a moment.** The run looks again for up to 15 seconds. The software renderer can be late, and Bach then leaves effects out and brings them back one step at a time, each after at least 10 calm seconds (ADR 0294). So while `bachctl status` says that effects are left out, the 15 seconds start anew, for at most 60 seconds in all.
6. **A new dependency of `xtask`: `png`.** `bachctl` already uses it (ADR 0240). It reads the picture back.

## Consequences

- The run uses `bach-wm`, its settings file, `bach-wm msg`, the protocol, the drawing with the graphics card and the screenshot together. When it fails, the smaller tests say where.
- Glow, opacity, dimming and real blur have only their pixel tests.
- The software renderer says nothing about speed. That stays for a run on a laptop.
- One planted bug that leaves out blur, shadow and glow in every frame checks that the run notices.

## In plain words

The automatic test in the virtual machine now takes a screenshot of a window with round corners, a coloured frame, a shadow and a blurred background, and checks that each of them is really there. It also checks that a fullscreen window has none of them.
