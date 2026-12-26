# 0255: Dragging things between apps

Status: Accepted

## Context

People drag files from one app to another. ADR 0171 rule 4 refused every drag, because Bach has to draw the small picture that shows what is dragged, has to keep the mouse for the drag, and has to stand between the two apps while they agree: it offers the names of the data to the app under the pointer, passes on what each app says, and hands the receiving app a pipe to the other one, so the data never passes through Bach.

Smithay has code for that talk (`DnDGrab` and its `DndFocus` for a surface). At the pinned revision it gets several cases wrong. It passes on "finished" before anything is dropped, on which an app that moves a file deletes the original. It takes an app that has no way to hear of a drag, or that named no kind of data, for one that accepts. It sends the drop to an app that has just refused. It lets nothing be dropped that an app with version 2 of the protocol drags. It never tells the app that drags whether the other one takes the data. And it tells other apps the movements of a drag that an app keeps for itself.

Bach's input rules (`bach-model`, ADR 0160) hold the pointer to the window in which a button went down until the button is let go. A drag needs the opposite: whatever is under the pointer must hear of it.

## Options considered

- **Let Smithay start the drag.** It wants a pointer grab of its own from the press. Bach ends that grab while an app's menu is open (ADR 0165), so nothing could be dragged out of a menu, and Bach's rules would go on holding the pointer to the first window. Rejected.
- **The input rules know that something is carried, and Bach starts Smithay's grab by hand.** This was built first. The cases above are inside Smithay's grab and its offers, where Bach cannot correct them from outside. Rejected.
- **The input rules know that something is carried, and Bach talks to the two apps with its own code.** Chosen, as for pictures of the graphics card (ADR 0244). The clipboard stays with Smithay.

## Decision

1. **An app may start a drag only while the person holds a button that went down in that app.** It must name that press and the surface that heard it. A press that the app could not hear, because it gave up its pointer, a press that is over, a key, or another surface of the same app does not count. Any other drag is cancelled at once, also every drag while the session is locked. An app gives the actions it allows once, before the drag starts; giving them again breaks the protocol and costs it its connection, and so does dragging the same data source a second time. When the drag starts, the app hears that the pointer left it, and no movement before that.
2. **While something is carried, only what is under the pointer hears of it,** through the messages for a drag. No app hears the pointer or a button. This holds for windows, menus, bars and launchers alike.
3. **The drag ends when the last button that was down at its start is let go,** each on the mouse it was pressed on. If the app under the pointer takes the data, it is dropped there; otherwise the drag is cancelled. A button pressed during the drag, on any mouse, is heard by nobody, starts no binding of the window manager and changes nothing.
4. **The drag is cancelled, and nothing is dropped, when** the person presses Escape, the session locks, the console switches, one of the mice whose button was down at its start is unplugged, the window manager starts a drag of its own, or the app takes the data back or goes away.
5. **It goes on when the window it came from closes,** as long as the app and its data are there. A drag without data belongs to the surface it started on, is told only to its own app, and ends with that surface.
6. **Bach takes Escape for itself during a drag.** No app hears that key press, and a window manager's binding for Escape does not run.
7. **An open menu stays open during a drag and keeps nothing from it:** a thing can be dragged out of a menu onto another app. For that, the window manager is told that the pointer is still on the window the drag came from, or on none once that window is gone, so a focus that follows the pointer moves only after the drop.
8. **The picture the app gives is drawn at the pointer, under the arrow, on every screen it reaches,** and follows the offsets the app gives. It has no limit on its size, unlike a cursor (ADR 0164): it is there only while the person holds the button. A surface that already is a window, a cursor or anything else cannot be such a picture; the app breaks the protocol and loses its connection.
9. **Bach tells the app that drags whether what is under the pointer takes the data,** and with which action, whenever that changes, and that nothing takes it when the drag moves on to something else. It says "no action" too when the two find none in common. An app that uses an older version of the protocol hears nothing that this version does not know. That includes `cancelled`, which versions 1 and 2 know only for the clipboard, so such an app is not told when its drag comes to nothing.
10. **An app takes the data only when it said which kind it wants and the two agree on copy, move or ask.** An app with version 2 of the protocol or older can say neither, so it always takes a copy, if the other app allows one, and an app with that version that drags always offers a copy. An app that has no `wl_data_device` takes nothing. When an app has several, the drop goes only to the last one that spoke among those that take the data, and the app that drags is told what that one says. One that the app releases during the drag counts no more.
11. **An app may say that it is finished only after the drop, once, and with a kind and with copy or move chosen.** Saying it during the drag, or after it refused the data, breaks the protocol and costs that app its connection, as in Weston, and the app that drags never hears of it. After "finished" the app may only let go of the offer. The action agreed before the drop stands after it, unless the app under the pointer said that it asks the person. Then it says after the drop what was chosen, and the other app hears that right before "finished". Bach never puts another action in place of that choice: one the other app does not offer breaks the protocol, and so does, at any time, a preferred action that is not among those the app gives with it.
12. **When the app that got the drop lets go of the offer, or goes away, without finishing, the app that dragged is told `cancelled`.** It is told `finished` instead when the other has version 2 or older, which cannot say so itself. An app that dragged with such a version hears neither (rule 9). Bach keeps one small note for each dropped offer until the app lets go of it. Offers count towards the 4,096 objects an app may keep (ADR 0171).

Rules 1 to 12 replace ADR 0171 rule 4.

Not part of this:

- dragging with a finger, since Bach has no touch input yet;
- choosing between copy and move with Ctrl or Shift; the two apps agree on it by themselves;
- a cursor that shows whether the app under the pointer takes the data;
- `xdg-toplevel-drag`, with which a browser tab that is torn off moves as a window;
- dragging between X11 and Wayland apps, which follows with the X11 apps.

## Consequences

- `bach-model`: `Input::carry` starts it, `Input::carries_no_more` cancels it, and `Released::carried` says how it ended.
- `bach-core`: `wayland/carried.rs` answers an app's request, holds the picture and follows the pointer; `wayland/handed.rs` makes the offers and passes on what the two apps say. Every place that lets buttons go now goes through `Server::lets_go`.
- Tests: 7 for the rules in `input/tests.rs`, whose random test now carries things too, 41 in `wayland/carrying.rs` with real Wayland messages, and 1 in `wayland/wm_keys.rs` for Escape. 11 bugs planted on purpose are added to `crates/bach-test/planted-bugs.toml`, and 4 of the old ones follow the code they name; each is caught.
- Tried by hand on Bach's server with a screen at scale 1.5 and `bach-wm`: a flower dragged from one window of `weston-dnd` into another. That is no test in the repository.

## In plain words

You can drag things from one app to another.

For example, you take a file in your file manager, move it over a terminal and let go: the terminal gets the file's name. A small picture of the file follows the mouse on the way. Press Escape while you still hold the button, and nothing happens to the file.
