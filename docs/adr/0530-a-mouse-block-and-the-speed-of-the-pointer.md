# 0530: A mouse block, and the speed of the pointer

Status: Accepted

## Context

The settings file has a `touchpad` block (ADR 0168) and nothing for a mouse. Whoever finds the pointer too slow or too fast, holds the mouse in the left hand, or wants its wheel to scroll the other way can change none of that in Bach. The touchpad has no speed either.

libinput, which reads every input device for Bach, does all of this itself, as settings of each device. It has no setting for how far one notch of the wheel scrolls.

## Decision

1. **One `mouse` block, with no value of its own, and four settings, each at most once:**

   ```kdl
   mouse {
       speed 20
       acceleration yes
       left-handed no
       natural-scroll no
   }
   ```

   `acceleration`, `left-handed` and `natural-scroll` take the words `yes` and `no`. Anything else is refused with the form that is wanted, and so is a second block.
2. **`speed` is a whole number from -100, the slowest, to 100, the fastest.** 0 is libinput's middle, the speed most devices start with. It is libinput's own scale from -1 to 1 in hundredths, so that no fraction has to be written or compared.
3. **`acceleration no` moves the pointer the same way for each step of the mouse, however fast the hand is** (libinput's flat profile). With `yes`, a quick movement goes further than a slow one over the same way (its adaptive profile). `speed` counts with both.
4. **The `touchpad` block gets the same `speed`.** It gets no `acceleration`: on so small a surface a pointer without it hardly crosses a screen, and nobody asked.
5. **What the `mouse` block leaves out, and the touchpad's speed when it is left out, is what libinput chose for that very device.** Bach asks for that value and sets it, so taking a line out of the file brings the device back to it. This differs from the other touchpad settings, where Bach has choices of its own (ADR 0168): libinput knows some mice by name, and Bach has no reason to know better.
6. **A mouse is a device that moves the pointer and cannot tap.** That takes in trackballs and the stick between the keys of a ThinkPad (TrackPoint), so all of these share one block. Blocks for single devices can follow when someone needs them.
7. **The settings are given to each mouse when it comes, also after a console switch, and to every mouse again when a saved file changes the block** (ADR 0088). A setting the device does not offer is not set, and what libinput refuses stays as it was, as with touchpads. Bach keeps at most 64 mice to set again (ADR 0160). libinput changes the hand only once no button is held, so no app is left with a button that never comes up.
8. **No setting for how far the wheel scrolls.** Bach would have to change the events itself, also the fine steps that apps count. That is a decision of its own.

## Consequences

- `bach_config::Settings` gains `mouse: Option<Mouse>`, and `Touchpad` gains `speed: Option<i32>`. A settings window can use the names above as they are.
- `crates/bach-core/src/backend/mouse.rs` decides what to set from the block and what the device offers, tested on its own, and sets it through libinput.
- Games that ask for the raw movement of the mouse (`zwp_relative_pointer_v1`) are told it as before, without speed or acceleration, beside the changed one.
- The VM test plugs in a made-up mouse with `left-handed yes`: its left button must reach the lock program as the right one, and as the left one again once the block is gone. How a speed feels only a hand can tell; the guide `scripts/hands-on.md` has a step for it.
- The nested window reads no devices, so the blocks count only with `--tty`.

## In plain words

You can now set how fast the mouse moves the pointer, whether quick movements go further, which hand holds it, and which way its wheel scrolls. The touchpad can be made faster or slower too. You write this into `config.kdl`, and it counts as soon as you save the file. Leave a line out and the device behaves as it does today.
