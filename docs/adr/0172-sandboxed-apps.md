# 0172: Sandboxed apps

Status: Accepted

## Context

M6 step 9 asks that powerful features be refused to sandboxed apps (Flatpak) and allowed to the person's own programs. This rule was taken over a list of allowed programs in the settings file, as sway, niri and KDE do it.

A Wayland compositor cannot see by itself whether an app runs in a sandbox: every app connects as the same user. The protocol `wp_security_context_v1` gives it that knowledge. The sandbox tool (Flatpak, through `bwrap`) opens a listening socket of its own and hands it to the compositor together with a second descriptor that tells when the sandbox ends. Every app inside the sandbox connects through that socket, and the compositor knows that what comes through it is sandboxed. The tool also names the sandbox engine, the app and its instance.

Smithay carries the protocol out (`SecurityContextState`), but its listener accepts every waiting app in one turn, without a bound, and keeps the names of its contexts without a bound on how many listeners are open. Bach takes no app without bounds (ADR 0040: at most 8 new apps a turn, at most 256 in all).

Today the powerful features Bach has are few: the idle watch (`ext_idle_notifier_v1`, ADR 0170) tells an app when the person uses the seat and when not, which lets a sandboxed app watch the person's presence. The lock screen (step 8), the screen tools (step 10) and screenshots (later) will be the others.

## Decision

1. **Bach offers `wp_security_context_manager_v1` itself.** Its own code takes the listening socket and the end descriptor, checks that the first is a listening Unix stream socket (a TCP or packet socket cannot carry an app's files and messages as Wayland needs) and the second a pipe or a socket, and refuses each of the three names when it is given twice and a second commit, with the protocol's errors.
2. **An app that connects through a sandbox's socket is sandboxed for its whole life.** Its mark is set when Bach takes it and never changes. Bach takes at most 8 such apps from one sandbox in a turn, and every sandboxed app counts toward the 256 apps in all (ADR 0040). An accept that fails pauses that sandbox's socket for a second, as for Bach's own socket.
3. **A sandbox stays open until its end descriptor hangs up**, which is when the sandbox tool closes its other end, as the protocol says. A byte written to it ends nothing, and Bach does not wake for it. Then Bach stops taking apps through its socket; the apps already in stay. The end comes first: an app that waits at the socket when the sandbox has already ended is not taken, even when both are seen in one turn, and Bach looks for the end again before each of the 8 apps it may take in a turn. At most 64 sandboxes are open at once; one more is refused and Bach says so.
4. **A sandboxed app does not see the powerful globals.** It is not offered `wp_security_context_manager_v1` (so no sandbox makes another) nor `ext_idle_notifier_v1`; an app that binds one anyway is let go with a protocol error. Each powerful global that later steps add (lock, screen tools, screenshots) is hidden the same way. A sandboxed app keeps everything else, including holding the screens on while its video is drawn (ADR 0170).
5. **Bach keeps nothing of the names** of the engine, the app or the instance for now; nothing uses them yet.
6. **Each context an app makes counts as one of its devices, and the manager as a door** (ADR 0120).

## Consequences

- `crates/bach-core/src/wayland/sandbox.rs` holds the protocol, the open sandboxes, and `listen`, which a host calls for each new sandbox. `wayland::watch` hands each sandbox that a dispatch opened to the event loop, so every host gets sandboxes without code of its own. The server gains `accept_sandboxed`, which stays inside the Wayland module like the hand-over of new sandboxes, so that a host cannot take them away from `watch` (ADR 0130); each app's data gains its mark.
- The registry now offers `wp_security_context_manager_v1` to apps that are not sandboxed.
- Tests in `crates/bach-core/src/wayland/sandboxes.rs`: a sandboxed app sees neither global and is let go when it binds one; a listener must be a listening Unix stream socket, not a plain socket, a TCP one or a packet one; each name and the commit once; no more than 64 sandboxes; and, through a real event loop, an app that comes through a sandbox's socket is sandboxed, and none is taken once the sandbox ended; an app that waits when the sandbox ends is not taken, also when the end comes between two accepts; and a byte on the end pipe leaves the sandbox open until the pipe is closed. This is the roadmap's test T6.07 for what Bach has today; steps 8 and 10 add their globals to it.

## In plain words

Apps from Flatpak run in a sandbox. Flatpak now tells Bach which apps come from a sandbox, and Bach remembers it for as long as the app runs. Such an app can open windows, type and copy as any other, but it cannot do the powerful things: right now that is watching when you are at the computer; later it will be locking the screen, changing the screens and taking screenshots. Programs you start yourself can do all of them.
