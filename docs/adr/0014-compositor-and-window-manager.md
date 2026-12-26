# 0014: Compositor and window manager

Status: Accepted; rule 9 decided, and the first point of rule 3 and the "keeps sending invalid requests" sentence of rule 1 replaced, by ADR 0190

## Context

AD-02 in the roadmap puts desktop policy in an external window manager, and the roadmap's scope keeps tiling, workspaces and animations out of `bach-core`. M5 places windows with a built-in test policy, M7 adds the external window management protocol and asks to evaluate River's protocol directly, deciding the boundary in M0 so earlier work does not rule it out. INV-13 says a locked session never exposes the desktop, and INV-14 that a window manager failure cannot destroy client connections. ADR 0013 gives window manager failure to this ADR.

River already splits the compositor from the window manager ([River][river], [blog][river-blog]). Its protocol, `river-window-management-v1`, is stable and MIT-licensed ([protocol][rwm]):
- Only one window manager is active at a time; any other is told `unavailable`.
- The compositor starts every exchange. A manage sequence carries window management state, such as sizes, fullscreen and focus. A render sequence carries what the compositor can apply alone: position, stacking and decorations. The window manager answers inside the sequence and finishes it, and is idle otherwise.
- State is double-buffered, so a change to many windows lands in one frame.
- A new window is not shown until the window manager has given it a size.
- The protocol has an `unresponsive` error, but leaves its deadline to the compositor.
- River can swap window managers without restarting the compositor or its applications, and several independent window managers use the protocol.

What River does not settle for Bach is what happens when no window manager is in control, and how the boundary follows Bach's security and recovery rules.

## Decision

1. **Bach owns the session; the window manager owns policy.**
   - Bach owns the authoritative state of windows, outputs and seats, rendering and presentation, input routing, protocol validation, the session lock, every security decision, and recovery.
   - The window manager owns where windows go and how big they are, focus, stacking, which window is fullscreen, its own key and pointer bindings, decorations, workspaces and layouts.
   - The window manager proposes; Bach validates and applies. A request about a window that is gone, an impossible size or an unknown object is rejected without affecting anything else (roadmap T7.04). A window manager that keeps sending invalid requests is treated as failed.
   - The window manager is a client with extra rights, never a trusted part of Bach. Bach never waits on it without a deadline (ADR 0003).

2. **Bach's internals follow River's model.**
   - Window state has two kinds: management state, which needs the application's answer (size, fullscreen, focus), and render state, which Bach applies alone (position, stacking, visibility, decorations).
   - Bach starts every sequence when something has changed; the window manager answers inside it.
   - One window manager controls the session at a time.
   - A new window is shown only once it has a size, from the window manager or from safe mode.
   - River's wire protocol is not Bach's internal model. Whatever protocol the window manager speaks is translated and validated at the boundary into Bach's own state, so the choice in rule 9 changes only that adapter.

3. **Window manager changes are transactions.**
   - Everything the window manager sends in one sequence is applied together or not at all. If any request in it is invalid, the whole batch is rejected, and Bach starts a new sequence from the current state so the window manager can plan again.
   - Bach does not change what the window manager sees while a sequence is open. An output that arrives, or that leaves once its grace period ends (ADR 0011), is published when the sequence commits or misses its deadline, and the next sequence carries it, so a batch is never cut in half by a monitor (T7.05, INV-08).
   - A window destroyed during a sequence is the one change that cannot wait, because the application has already gone. The batch's changes to that window are dropped, the rest applies, focus meant for it goes to no window, and Bach starts a new sequence at once (T7.06, INV-05).
   - A window manager that disconnects in the middle of a sequence leaves the last committed layout; its uncommitted changes are discarded.
   - A size already sent to an application cannot be recalled. Bach treats it like any resize the application makes, and the next committed layout, from the window manager or safe mode, settles it.
   - Every sequence has deadlines. A window manager that misses its deadline is treated as unresponsive and failed. An application that is late with a buffer at its new size is shown with its old buffer at the new layout, so a slow application never holds the others back; frame-perfect changes give way to availability (ADR 0013, priorities 3 and 6). The values are set in M7.
   - What the window manager may queue is bounded like any client's (ADR 0013).

4. **Bach launches and restarts the window manager.**
   - Bach starts the window manager command named in its configuration (ADR 0012) and hands it a private connection. Only that connection may control windows, which settles authorization without asking every client. Other ways to authorize one, such as a window manager started from a terminal while developing it, are for M7.
   - When the window manager crashes, hangs past its deadline or is treated as failed, safe mode takes over at once and Bach restarts it with backoff, a bounded number of times within a time window. After that, safe mode stays in control and says so until the user restarts or replaces the window manager. Restarts never disturb applications (T7.08).
   - A window manager that connects, reconnects or replaces another gets a full snapshot: every window with its committed state, the outputs with their monitor identities and layout, the seats, the lock state, and which windows safe mode placed, moved or showed (T7.01, T7.03). It never receives changes from before it connected.
   - It sees the outputs the session layer publishes. A held output stays in its snapshot until its grace period ends, and it receives monitor identities and the signal that a known monitor has returned (ADR 0011).

5. **Safe mode runs whenever no window manager is in control.** It is built into Bach and deliberately primitive. It is in control before the first window manager connects, between restarts, after Bach gives up restarting, and when no window manager is configured.
   - Existing windows keep their positions. Focus stays on its window if that window is visible, otherwise it moves to the topmost visible window.
   - Windows the window manager had hidden, such as those on another workspace or minimized, stay hidden, so a crash does not pour every workspace onto one screen. Safe mode's window switcher lists every window, hidden or not, and switching to one shows it on a lit screen, centred if it has no place there.
   - A new window opens centred on a lit screen, at the size it asks for within that screen and its own constraints.
   - Windows on a screen that is gone, once its grace period ends, are moved to a lit screen. With no lit screen at all (INV-01), windows keep their state with no screen, and a new window gets the size it asks for, within the last screen's size, or within a bounded default size if Bach has never had a screen, and waits unplaced; when a screen lights, every window without a place is fitted to it and centred on it.
   - Basic keyboard switching, focus and closing of windows work.
   - The user can restart or replace the window manager.
   - An indicator shows that safe mode is in control.
   - It has no tiling, workspaces, rules, animations or scripting, and it follows the same security rules as the rest of Bach.
   - It is also the window policy of M5 and M6, before the window management protocol exists, and replaces M5's built-in test policy. Its keys arrive with M6's input.

6. **A few keys belong to Bach.** No window manager can take or block them: VT switching, opening an emergency terminal, and restarting the window manager. The terminal command and these keys are set in Bach's configuration, with defaults. While the session is locked, only the keys that cannot show the desktop work: VT switching and restarting the window manager.
   - The emergency terminal never depends on the window manager, which may be connected and answering but broken. The key first treats the window manager as failed and disconnects it, without restarting it: an open sequence is discarded like at any disconnect, so nothing it sent can commit later. Safe mode takes control, and the terminal opens centred and focused on a lit screen. The user brings the window manager back with the restart key or `bachctl`, which starts it afresh with a snapshot.

7. **Security stays in Bach.** The session lock (`ext-session-lock-v1`), input isolation while locked, the authorization of the window manager and of privileged protocols, and emergency recovery belong to Bach, never to the window manager or the locker.
   - While the session is locked, the window manager hears that it is locked but cannot show, focus or send input to any window; Bach draws only the lock surfaces or an opaque colour. A window manager crash while locked changes nothing on screen.
   - Locking fails closed. From the moment a lock is requested, input reaches no application except the locker. Bach tells the locker the session is locked only once every enabled screen has confirmed a locked frame, a lock surface or an opaque colour, or is confirmed off, as the protocol requires ([ext-session-lock-v1][lock]). Direct scanout of application buffers stops before that frame (ADR 0011). A completion from before the lock never counts as its confirmation (ADR 0008 rule 5). A screen that lights or resumes while locked shows a locked frame in its first commit.
   - If a screen's locked frame fails or its completion is unknown, Bach switches that screen off and waits for the confirmed switch-off; if that cannot be confirmed, it resets the GPU under ADR 0013. Until every screen is safe, input stays with the lock and the locker is not told the session is locked. Nothing that rendered the desktop is shown again until the session is unlocked.
   - If the locker crashes, the screens stay locked and black. Bach restarts a trusted locker named in its configuration, a bounded number of times, and never unlocks because a locker died (INV-13, roadmap M6).

8. **Animations come later, as intentions.** They are out of scope now. When they come, the window manager declares an intention, such as moving a window from one place to another over 200 ms along a given curve, and Bach draws it on its own frames without a round trip per frame. An animated position is never authoritative state: the committed layout is the destination, and on any failure, missed deadline or window manager loss Bach jumps to it. Animations are the first thing dropped under load (ADR 0013, priority 6).

9. **River compatibility is decided in M7.** Until then Bach promises no River compatibility and uses no River code. M7 starts from `river-window-management-v1` and River's key binding protocol. If they fit `bach-wm` and the rules above, possibly with Bach extensions, Bach adopts them, so existing River window managers work with it. Otherwise Bach defines its own protocol derived from them, and writes a River adapter only if users ask for one. RFC 0043 in the roadmap makes that choice.

## Consequences

- `bach-core` gives a usable, if primitive, session with no window manager at all, so it does not depend on `bach-wm` (roadmap section 1).
- M5 brings safe mode's placement: keep, centre, rescue windows from gone screens after their grace period, and place windows opened with no screen once one lights. M6 brings its keys and switcher, Bach's own keys, and the lock taking precedence over the window manager and safe mode, with tests where a locked frame's commit fails or is late on a screen showing an application by direct scanout, and where a screen is plugged in while locking.
- M7 brings the protocol, transactions, deadlines, the lifecycle and snapshots, and the black box records every transaction (ADR 0013). Tests: a window manager that crashes after 3 of 5 changes in a sequence leaves the previous layout with safe mode in control; a batch with one valid and one invalid request applies nothing and starts a new sequence; a monitor removed during a sequence is published only after it; a window destroyed during a sequence drops only its own changes; a window on a hidden workspace stays reachable through safe mode's switcher across a window manager crash, the loss of the only monitor and its return, and a window opened with no screen, including in a session that started with none, is placed when one lights, both reported in the next snapshot; the emergency terminal opens focused while a connected window manager answers sequences but hides or refuses to size it, and pressing it in the middle of a sequence discards that sequence; a restarted window manager gets a snapshot equal to Bach's state; a window manager that misses its deadline is dropped while applications keep drawing; an application that misses a resize deadline is shown with its old buffer while the others move; the emergency terminal opens while the window manager crash-loops; locking during safe mode and a window manager crash while locked show nothing; 1,000 restarts leave no leaks (T7.08).
- Bach's configuration gains the window manager command, the emergency terminal, Bach's own keys and the locker command, each with its milestone and under ADR 0012's rules.

## In plain words

Bach and the window manager are two separate programs. Bach keeps the apps, the screens, the keyboard and the lock. The window manager only decides where windows go, how big they are and which one has focus. Bach checks every request first, and applies a batch of changes all at once or not at all. If the window manager crashes, nothing is lost: windows stay where they were, a small built-in safe mode takes over at once, and Bach restarts the window manager a few times. Safe mode is basic on purpose. It centres new windows, rescues windows from unplugged screens, lets you switch and close windows, and always lets you open a terminal. Inside, Bach works the way River does; in M7 we decide whether to speak River's protocol, so existing River window managers just work, or our own protocol built from it.

[river]: https://github.com/riverwm/river
[river-blog]: https://isaacfreund.com/blog/river-window-management/
[rwm]: https://wayland.app/protocols/river-window-management-v1
[lock]: https://wayland.app/protocols/ext-session-lock-v1
