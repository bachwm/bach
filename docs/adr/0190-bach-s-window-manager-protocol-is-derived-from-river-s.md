# 0190: Bach's window manager protocol is derived from River's

Status: Accepted

## Context

ADR 0014 splits Bach from its window manager and leaves the protocol between them to M7: start from River's `river-window-management-v1` and its key binding protocol, adopt them if they fit `bach-wm` and ADR 0014's rules, or derive Bach's own protocol from them. The roadmap names that choice RFC 0043. It was written as a proposal outside the repository, with one change since: compatibility with River is not a goal; Bach borrows River's ideas and improves on them. This ADR records the result.

What `bach-wm` needs from the protocol is the "wish list for M7" of the design talks for bach-wm (Dec 17 to 20): windows, screens, input, looks, animations, workspaces for bars, and screen sharing.

River 0.4 (March 2026) moved all window management into a separate program ([release][river04], [author's blog][river-blog]). Read on Dec 20 from the published protocol files ([window management][rwm], version 6; [key bindings][rxkb], version 3); River's own repository was not reachable:

- One window manager at a time; any other is told `unavailable`.
- The compositor starts every round. A manage round carries what needs an app's answer: sizes, fullscreen, keyboard focus, enabled bindings. A render round carries what the compositor applies alone: position, stacking, borders, decorations, hiding. The window manager answers inside the round and finishes it.
- A round's changes land in one frame. A new window is not shown before it has a size.
- A window that closed is inert: requests about it are ignored. A malformed request, such as an invalid size or border, is a protocol error, which disconnects the window manager.
- An `unresponsive` error exists; its deadline is left to the compositor.
- Keys are bound by keysym and modifiers, enabled and disabled inside a manage round, and the app never hears a bound key. The compositor waits for the manage round that follows a press before it handles more input. "Eat the next key" lets a window manager build modes. Mouse buttons are bound with modifiers, and a drag reports how far the pointer moved.
- The window manager can draw its own surfaces (bars, menus) and decorations above or below a window, and set solid-colour borders.
- It has no rounded corners, shadows, blur, opacity, animations, workspaces, monitor identity or hiding from screen capture.

River's protocol is River's own; it is not part of `wayland-protocols`, and no standard for an outside window manager exists.

Checked against ADR 0014, River differs in two places. ADR 0014 rule 3 rejects a whole round that holds an invalid request and asks again, where River disconnects. ADR 0014 rule 4 asks for deadlines and leaves their values to M7. River gives the window manager role to whoever asks first, where ADR 0014 gives it only to the connection Bach hands to the program it starts; Bach can keep that by offering the protocol only on that connection.

`bach-core` may start no program today (ADR 0032): the D-Bus library receives logind's sleep handle without close-on-exec, and a program started in that moment keeps it. Bach must start the window manager and the emergency terminal.

## Decision

1. **Bach defines its own window manager protocol, derived from River's.** Its starting point is `river-window-management-v1` (version 6) and `river-xkb-bindings-v1` (version 3): one window manager at a time, rounds that Bach starts, manage and render state, changes that land in one frame, bindings enabled inside a round. Bach renames it into its own namespace and changes it wherever ADR 0014, this ADR or `bach-wm`'s needs ask for something better. River's licence (MIT) is kept with the files. The protocol is offered only on the private connection of the window manager Bach started (ADR 0014 rule 4) or one handed out by rule 6; every other client never sees it. It is translated at the edge into Bach's own state, as ADR 0014 rule 2 says.
2. **What River lacks is part of Bach's protocol from the start,** as interfaces with their own versions that follow the same rounds:
   - **Windows, more**: urgency, an activation request with whether its token is valid, whether a window is X11, and which windows safe mode moved before the window manager connected.
   - **Screens, more**: each monitor's identity (maker, model, serial), its name from `config.kdl` (ADR 0147), and that a known monitor came back (ADR 0011); the area bars leave free.
   - **Workspaces**: the window manager tells Bach its workspaces, the monitor of each, which is shown, which is urgent, which windows are on it and hand-set names; Bach serves them to bars through the standard `ext-workspace-v1`.
   - **Sharing**: a window hidden from every screen capture, and which windows make up a workspace.
   - **Swipes**: a three-finger swipe reported as it moves.
   - **Looks and animations** are the two parts that need Bach to draw something new. They are not M7's: the bach-wm roadmap (`docs/bach-wm-roadmap.md`) holds them, with the drawing in `bach-core` that they need.
3. **A malformed request is a protocol error, as in River.** The window manager is disconnected, its open round is discarded, safe mode takes over at once (ADR 0014 rule 5) and Bach restarts it with backoff and a full snapshot (ADR 0014 rule 4). A request about a window that is already gone stays harmless and changes nothing else. This replaces the first point of ADR 0014 rule 3 ("If any request in it is invalid, the whole batch is rejected, and Bach starts a new sequence"); "a window manager that keeps sending invalid requests is treated as failed" in ADR 0014 rule 1 becomes "a window manager that sends one malformed request is treated as failed".
4. **A round has 1 second.** A window manager that has not finished a round 1 second after Bach started it is treated as unresponsive and failed, with the same steps as rule 3. Keys wait for the round that follows a bound key, so one bound key stalls the keyboard for at most 1 second; several bound keys in a row each have their own round, and their waits add up. Bach's own keys (ADR 0014 rule 6) never wait for a round.
5. **Programs are started with every extra handle closed.** Right before a program Bach starts runs, every open handle is closed except standard input, output and error and the handles meant for that program, such as the window manager's private connection. So no handle reaches a program, whatever a library forgot to mark. The means, and how it is tested, are decided in their own ADR, in the first step of M7, which also lifts the rule of ADR 0032 that `bach-core` starts no program.
6. **A window manager under development is started by hand.** `bachctl wm take` makes a one-time private connection for the next program started with it. While that program runs it is the window manager, under every rule above. When it ends while it is still the window manager, Bach starts the configured one again. When it is dropped first, by the emergency terminal key or under rule 3 or 4, the takeover ends at that moment: the program's later exit starts nothing, and safe mode stays in control until the restart key or `bachctl` starts a window manager.
7. **Compatibility with River is not a goal.** Bach borrows River's ideas and improves on them; a window manager written for River does not run on Bach unless it is changed, and no adapter is planned. CI tests Bach's own test window manager.
8. **`bach-core` may use `wayland-scanner` directly,** to turn the protocol files into Rust code. It is already in the build through Smithay (0.31.11). The step that first uses it edits `architecture/dependencies.toml`.
9. **M7 is the compositor side only.** `bach-wm` gets its own roadmap, `docs/bach-wm-roadmap.md`; M7 ends when a small test window manager controls Bach and its failure costs no app and no security, as the roadmap's exit criteria say.

## Consequences

- ADR 0014's status says that its rule 3's first point and the "keeps sending" sentence of rule 1 are replaced by this ADR's rule 3. ADR 0032 stays until the step of rule 5.
- The roadmap's M7 lists these steps: start programs safely; the window manager's rounds in the pure model; Bach's protocol, written from River's, in `bach-core`; keys and mouse, with M6's three safe-mode keys (ADR 0167) handed to the window manager while it is in control; the window manager's life and death (`config.kdl` line, restarts, the emergency terminal and restart keys, `bachctl wm`, the black box); a test window manager, `cargo xtask wayland-wm`, and the VM tests T7.01 to T7.08; the parts of rule 2.
- Tests that follow from rules 3, 4 and 6, beside ADR 0014's: a malformed request in the middle of a round disconnects the window manager and applies nothing of that round; a request about a closed window changes nothing; a round not finished after 1 second hands control to safe mode while apps keep drawing and keys reach apps again; a program started by `bachctl wm take` gets the protocol and an ordinary client does not; a taken-over window manager that exits after the emergency terminal key dropped it starts nothing, and the terminal stays shown with safe mode in control; no handle other than the intended ones is open in a program Bach starts.
- The roadmap's effort table and release table are unchanged for M7; looks and animations leave the M0 to M8 scope for good and appear in the bach-wm roadmap.

## In plain words

Bach gets its own language for talking to its window manager, written starting from River's. River is another compositor that already split itself from its window manager, so the hard design work is done and tested; Bach takes those ideas and improves on them, without promising that River's window managers run on Bach. River's language has nothing for rounded corners, shadows, animations, workspaces for bars or hiding a window from screen sharing, so Bach's language has those parts from the start.

A few rules are Bach's own. A window manager that sends nonsense, or takes longer than one second to answer, is dropped; the built-in safe mode takes over at once and Bach starts it again. Bach starts programs with every extra open file closed, so nothing private leaks into them. A window manager you are writing yourself can be started by hand with `bachctl wm take`.

M7 is only Bach's half. bach-wm, the window manager itself, gets its own roadmap, and the animations and looks live there.

[river04]: https://linuxiac.com/river-0-4-wayland-compositor-debuts-pluggable-window-managers/
[river-blog]: https://isaacfreund.com/blog/river-window-management/
[rwm]: https://wayland.app/protocols/river-window-management-v1
[rxkb]: https://wayland.app/protocols/river-xkb-bindings-v1
