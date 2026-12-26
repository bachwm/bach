# 0376: Clipboard helpers need no window

Status: Accepted

## Context

The terminal jerked at each paste in Neovim: its window shrank to half and grew back at once. Neovim with `clipboard=unnamedplus` does not talk to Bach itself. It runs `wl-copy` for each yank and `wl-paste` for each paste.

ADR 0171 lets only the app with the keyboard set or read a clipboard. A helper like `wl-paste` has no window, so in Bach it opened a tiny one to get the keyboard, read the clipboard and closed it again. `bach-wm` made room for that window as for any other. A run of Bach's server with `bach-wm`, `foot`, Neovim and `wl-clipboard` 2.2.1 showed it: a yank made the terminal go from 1256 to 624 units wide.

For such helpers there are two Wayland protocols that need no window: `ext-data-control-v1`, and the older `wlr-data-control-unstable-v1`, the only one that `wl-clipboard` 2.2.1 knows. Hyprland and sway offer them. A program that uses one of them hears of each copy, can read it and can make one, at any time.

Rule 1 of ADR 0171 kept programs in the background from doing that. Against a program outside a sandbox it was no real wall: such a program could open a window for a moment, as `wl-paste` did, or capture the screen (ADR 0351).

Ways that keep the rule were looked at. Bach could let only programs through that were started from the app with the keyboard, but in `tmux` its server starts them, and that belongs to no window. The window manager could leave tiny windows out, but the helper would still take the keyboard from the editor.

## Decision

1. **Bach offers both protocols,** `ext_data_control_manager_v1` version 1 and `zwlr_data_control_manager_v1` version 2, for the clipboard and the primary selection.
2. **Apps from a sandbox are not told of them** and are let go when they bind one all the same, as with the other powerful globals (ADR 0172). For them rule 1 of ADR 0171 holds as before.
3. **Neither is a lock program that Bach starts, or that `bachctl lock take` brings in.** It needs no clipboard, and the contract of RFC 0055 promises it none.
4. **For programs that do not use these protocols nothing changes:** one that copies through the ordinary clipboard needs the keyboard, and only the app with the keyboard is offered what was copied, also when a helper copied it.
5. **The limits of ADR 0171 hold here too:** 64 kinds of data in one copy, 256 bytes for each name, each copy and each clipboard device counted as one of the program's devices, each manager as a door, and at most 4,096 offers kept.
6. **A copy names its kinds of data before it is set.** A helper that names one more afterwards is let go with `invalid_offer`, as both protocols ask. Smithay does not look at that.
7. **An offer stays readable until the helper destroys it,** as with the ordinary clipboard (ADR 0171). The protocol calls it valid until the helper hears of the next copy, and Bach cannot see when that is. So a read that crosses with a new copy still goes to the program that copied before.

## Consequences

- `crates/bach-core/src/wayland/helpers.rs` offers both, on Smithay's code, and `docs/interfaces.md` lists them.
- Clipboard histories such as `cliphist` work now.
- Any program outside a sandbox can read what is copied without being seen, a password from a password manager included.
- An app with the keyboard that reads nothing while a helper makes more than 4,096 copies is let go by the limit on offers. Before, only its own copies could do that. No ordinary helper copies that often.
- While the session is locked, helpers can still read and copy. Rule 5 of RFC 0055, that nobody is offered a clipboard then, is not built yet; whoever builds it has these protocols to think of too.
- Tests in `wayland/clipboard.rs` with both protocols and both clipboards: a helper without a window reads what was copied before and after it came, and the app that copied is asked for it; what a helper copies is offered to the app with the keyboard and to no other app, and is taken back when the helper goes; the limits; a kind of data named too late; the lock program is told of neither. `wayland/sandboxes.rs` checks the same for sandboxed apps.
- The same run as above, with this change: nothing but the terminal opened, its size never changed, and both pastes arrived.

## In plain words

Neovim does not read the clipboard itself. It asks a small helper program, and Bach gave the clipboard only to a program with a window. So with each paste the helper opened a tiny window for a moment, and the terminal made room for it. Now such helpers get the clipboard without a window, and the terminal stands still. The price is that any normal program of yours can read what you copied without you seeing it, as in Hyprland. Flatpak apps still cannot.
