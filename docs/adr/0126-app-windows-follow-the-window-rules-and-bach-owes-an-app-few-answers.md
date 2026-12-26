# 0126: App windows follow the window rules, and Bach owes an app few answers

Status: Accepted, partly superseded by 0336 (rule 3: the part an app names is cut to the picture anew until a picture holds it whole)

## Context

Until now an app could give Bach pictures (surfaces), and nothing said which of them is a window. The window protocol, xdg-shell, does: the app calls a surface a "toplevel" (a window) or a popup, Bach answers with a `configure` (the size it asks for, and how much room there is), the app says it has taken the answer (`ack_configure`) and then gives the picture. ADR 0124 and 0125 wrote where windows and popups stand as pure rules in `bach-model`. This step lets real apps drive those rules.

Smithay has the protocol's machinery. Reading it for what an app can make Bach hold found two things. It keeps every `configure` Bach sent until the app acknowledges it, with no limit; and when an app asks to be maximized or made fullscreen, Smithay's ready-made answer sends one more `configure` each time. An app that asks a million times and never acknowledges would make Bach hold a million answers.

## Options considered

- **Let the app that does not answer go.** Simple, but an app that is stopped for a moment (in a debugger, or by a slow disk) while the monitors change would lose its connection. That is the opposite of what Bach is for.
- **Send every answer and count on apps to behave.** Unbounded, which the project's rules forbid.
- **Owe at most a few answers, and the newest one after that.** Chosen.

## Decision

1. **Bach offers `xdg_wm_base`** through Smithay's xdg-shell (`crates/bach-core/src/wayland/shell.rs`).
2. **Every window an app makes is a window of the rules** (`bach_model::Windows`), under a number Bach gives it. It gets its place when it has a picture, as ADR 0124 says, and is closed in the rules when the app destroys the window or its surface, or leaves.
3. **How big a window is:** the size of its picture, divided by the picture's scale and turned as the picture is turned; when the app names a part of it as the window (`set_window_geometry`), the part of that rectangle that lies on the picture at the first commit with a picture after the app named it, as the protocol says. That part stays the window, whatever pictures follow, until the app names a part again, even the same one. Subsurfaces do not make it bigger for now.
4. **The first answer leaves the size to the app** (0 by 0 in the protocol's words) and tells the room: the size of the screen the window will stand on, or of the last screen there was, or 1280 by 720 when there never was one. Later answers carry the size the rules ask for, which they do only when the window does not fit (ADR 0124 rule 5), and the room again when it changed.
5. **Bach owes one window at most 8 answers.** While 8 answers wait for the app's acknowledgement, Bach sends this window nothing more and remembers that it owes one. When the app acknowledges, Bach sends one answer with what holds at that moment. So an app that is silent for an hour while the screens change a hundred times gets 8 answers and then, when it is back, the newest one. The first answer after a window is made or shown again is always sent, however many old ones wait: the app waits for it, and it can come only once until the app acknowledges it, which clears every older one. So a window shown again can have 9 answers waiting for that moment, and none once the app acknowledges the first.
6. **A wish to be maximized or fullscreen, or no longer so, is answered through the same door** and changes nothing yet: the answer repeats the size that stands. The protocol wants an answer to each wish; an app that sends wishes faster than it takes answers gets them at the pace of rule 5. A wish made before the window's first answer gets no answer of its own: the first answer comes with the app's first commit. Maximized and fullscreen windows themselves are left for later.
7. **Taking the picture away starts the window over.** The rules forget its place, its parent and its smallest and largest size (Bach also clears the two sizes inside Smithay, which keeps them). The window's next commit gets a first answer again.
8. **A window's smallest and largest size are read when it commits, and its parent when the app sets it,** and given to the rules. A parent that is no window of Bach's, and sizes the rules refuse, change nothing. When a parent's picture is taken away or the parent goes, its children take its parent (ADR 0124); Bach keeps that until the app sets a parent again, and does not take the gone parent back from the protocol's record at the child's next commit. Bach writes the parents of the rules into Smithay's record of the protocol whenever they change there (a picture taken away, a window gone, a parent set, the state built again), also when the rules take no parent because the one asked for has no picture. Smithay checks a new parent against that record, so an app may give the old parent a child that was its own child before, as wlroots allows.
9. **What an app may hold:** each window, popup, the surface role under them and each positioner counts as one object, 1,024 for one app (ADR 0120's allowance; the app that goes over is told why and let go). All apps together may have 4,096 windows, the rules' own limit; the app whose window would be one too many is let go with that reason.
10. **A popup is dismissed at once** in this step. The protocol allows that at any time; the next step places popups by ADR 0125.
11. **Bach checks the window rules after every step** (`Windows::broken`). If it finds a fault of its own, it says so once, throws the rules' state away and builds it again from the windows that are there, in both debug and release builds: first every window, then each picture with its smallest and largest size, then the parents the old state held, and only then the answers that follow.
12. **Nothing tells the rules about screens yet outside tests.** Bach's Wayland server runs only in `--tty` mode, whose files other work is changing; so there every window fits itself to 1280 by 720 for now. The nested window (step 5) and the work that tells apps about screens will call `Server::screens`.

## Consequences

- An app can open a window on Bach and is answered by the protocol's rules; nothing is drawn yet (step 5).
- What Bach holds for one window is bounded whatever the app does: 8 answers in Smithay (9 for a moment after it is shown again), one flag and the part the app named in Bach.
- An answer to a wish (rule 6) can be late by as long as the app takes to acknowledge. That is the app's own pace.
- Finding a window by its surface is a walk over at most 4,096 windows at each commit of a surface.
- CLAUDE.md gets its sentence when step 4 is complete.
- Tests, in `crates/bach-core/src/wayland/toplevels.rs`, speak the protocol byte by byte like the other tests of the server:
  - Seventeen cases: the first answer and the room; a picture before the first answer; a window bigger than the screen asked to fit once; an app that never acknowledges while the screen changes 40 times; 200 wishes to be maximized and fullscreen; each kind of wish, and one before the first answer; a window shown again while 8 old answers wait; a picture taken away and given again; parents, closing and leaving; a child whose parent's picture goes; a surface destroyed before its window, and 1,032 windows and positioners made and given back in turn; the size from the picture, scaled, turned and cut to the part the app names; the state built again, also from rules that lost the parents; a family turned around after the parent's picture went, a parent with no picture asked for, and a parent that goes; the named part kept through a wider picture and a new scale until it is named again, also after the picture is taken away; a popup; the 4,097th window.
  - A random test plays an app with up to six windows for 600 steps from two seeds (new window, picture, sizes, wishes, parents, taking the picture away, acknowledging, destroying, screens that change and go) and checks after every step that no protocol error came, Bach said nothing, the rules are whole, each window is in the rules with the size the app stated exactly when it has a picture, Smithay's record has the parent of the rules, and no window is owed more than 9 answers.
  - 45 deliberate breaks of the new code each fail a test.
- Not checked: no real toolkit has talked to this yet; step 4's last part lets the VM test's app open a window, and step 5 shows real apps. Whether 8 is the right number is a guess.

## In plain words

Apps can now open windows on Bach. Nothing is drawn yet, but Bach and the app go through the whole conversation: the app says "this is a window", Bach answers "there is this much room, pick your size", the app shows its picture, and Bach's window rules give it a place.

For example, an editor opens a window of 3000 by 1000 on a screen that is 1920 wide. Bach asks it once to be 1920 wide. If the editor is frozen for a minute and you plug monitors in and out meanwhile, Bach does not pile up a message for every change: it sends at most 8, and when the editor wakes up it gets one more with the size that is right by then.
