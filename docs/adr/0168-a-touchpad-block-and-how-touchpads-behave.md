# 0168: A touchpad block, and how touchpads behave

Status: Accepted

## Context

M6 step 5 asks that a laptop's touchpad works as people expect: a tap is a click, two fingers scroll, scrolling can go the "natural" way, and the touchpad rests while you type so that a palm does not move the pointer. libinput, which reads every input device for Bach, does all of this itself, but it starts with tapping off, and each of these is a setting of the device that the compositor sets. Smithay leaves it to the compositor.

The settings file has one form for each setting and refuses what it does not know (ADR 0012, 0043). The keyboard block (ADR 0161) left mice, touchpads and touch screens to their own blocks.

## Decision

1. **One `touchpad` block, with no value of its own, and four settings, each once:**

   ```kdl
   touchpad {
       tap yes
       natural-scroll no
       scroll two-finger
       off-while-typing yes
   }
   ```

   `tap`, `natural-scroll` and `off-while-typing` take the words `yes` and `no`, as `flipped` does (ADR 0146). `scroll` takes `two-finger`, `edge` or `off`. Anything else is refused with the form that is wanted, and so is a second block.
2. **What is left out is Bach's choice: tap yes, natural-scroll no, scroll two-finger, off-while-typing yes.** Tapping is on because most people expect it on a laptop and libinput's own default is off; the other three are libinput's own defaults.
3. **A touchpad is a device that can tap** (libinput gives it one or more tap fingers). Bach sets the four settings on each touchpad when it comes, also when it comes back after a console switch, and on every touchpad again when a saved settings file changes the block (ADR 0088). Mice, keyboards and touch screens are left alone.
4. **A setting the touchpad does not offer is not set.** `natural-scroll` and `off-while-typing` are set only where the touchpad has them. A touchpad that cannot scroll the way the file asks scrolls the other way it can (two fingers or the edge); `scroll off` is always obeyed. What libinput refuses is left as it was, without a word: it is no fault of Bach's or of the file.
5. **Bach keeps at most 64 touchpads** to set again when the file changes, as many devices as the input rules count (ADR 0160).

## Consequences

- `bach_config::Settings` gains `touchpad: Option<Touchpad>`; tests in `crates/bach-config/src/tests.rs` read the block whole and refuse each wrong form.
- `crates/bach-core/src/backend/touchpad.rs` decides what to set from the block and what the device offers (`changes`, tested on its own) and sets it through libinput; `tty.rs` hands it each device that comes and goes, and the settings when they are read again.
- The nested window does not read devices, so the block counts only with `--tty`. No VM test: the VM has no touchpad. A run on a laptop will show it.
- Touch screens follow as step 5b.

## In plain words

On a laptop, tapping the touchpad now clicks, two fingers scroll, and the touchpad ignores your palm while you type. A `touchpad` block in the settings file can turn each of these off or change it, for example `natural-scroll yes` to scroll like on a phone. A change in the file takes effect as soon as you save it.
