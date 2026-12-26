# 0262: An app may hold the pointer while it has the keyboard

Status: Accepted

## Context

In a shooter the mouse turns the head of the player. The game hides the arrow, wants it to stay where it is, and wants to hear how far the mouse went, however far that is. A strategy game wants the arrow to stay inside its window, so that the edge of the window scrolls the map. A virtual machine and a 3D program that turns a model need one or the other too. Under Bach the arrow left such a window after a few centimetres, and the next click landed in another app.

Wayland has two protocols for this, and `Xwayland` needs both to do the same for X11 apps. With `zwp_pointer_constraints_v1` an app asks for its surface that the pointer is locked, which means it stands still, or confined, which means it stays in an area. With `zwp_relative_pointer_v1` it hears each movement of the mouse by itself. An app that holds the pointer can also be a nuisance or a trap, so when it may do so matters more than how. The protocol leaves that to the compositor. sway lets only the surface with the keyboard hold the pointer.

Smithay can keep the wishes and leave it to Bach to begin and end them and to hold the pointer. But it reads a new area or a new place for the arrow from what the app has said so far, at the moment when any commit of that surface takes effect. An app may say these things now and mean them only with its next commit, so this is too early in two cases: for a subsurface, whose commit waits for the window around it (ADR 0123), and for a commit that waits for its picture (ADR 0244).

## Decision

1. **Only what hears the pointer and has the keyboard may hold the pointer.** That is the surface under the pointer, in the window or launcher that has the keyboard, and only when Bach has a keyboard that works. Without one nobody could use the keys of rule 3 to get away. The rule is in `bach-model` (`Input::keep`, `Keep::Still` and `Keep::Inside`), beside the other rules for the pointer. The first aim at which everything fits begins the hold, and the app is told.
2. **The hold ends as soon as that no longer fits:** the keyboard goes to another window, the window closes, is hidden or moves away from under the pointer, a menu opens, a drag of an app or of the window manager begins, the session locks, or the app takes its wish or the area away. A lock goes on when a tooltip or a subsurface of the same app comes up under the pointer. A pointer that only stays in an area is free then, because the app wants to hear about the tooltip or the subsurface when that listens; while a button is held in the surface, only once the button is let go. A lasting wish counts again when everything fits again; one meant for one time is gone. Bach looks at this whenever a commit takes effect, once all surfaces that belong to it have changed, and not only when all that the app sent is read. So an area that fits no more ends the hold, also when the app takes it back in the same breath.
3. **The person can always leave.** The keys that Bach or the window manager binds work as ever, so bringing up another window with the keyboard frees the pointer. No app hears those keys. There is no key of its own for it.
4. **A locked pointer does not move at all, and all else about the mouse goes on:** clicks and scrolling reach the surface that holds it. When the surface moves under the locked pointer, the app hears where the pointer is on it only once the lock ends. When the app ends its lock, it may say where it drew an arrow of its own. The pointer then goes there without the app being told, but only to a place inside the window and on a lit screen. Any other place counts as none given.
5. **A confined pointer goes to the point of its area that is nearest to where the mouse wants it**, in the rectangle where it is and those joined to it, edge to edge, and never in a part that is not joined to them. So a long movement ends where many short ones could have taken it. In an area bent like a C it can go from one arm to the other in one step. The area is what the app asks for, cut to where its surface listens and to the window as Bach draws it, because the surface of many windows is larger than the window by its shadow. The area of a launcher or another panel ends with its screen, as the panel does.
6. **An area is limited:** one of more than 64 rectangles holds no pointer. ADR 0251 lets such an input region count as none given, but here that would let the app hold the pointer where it did not ask for it, and the protocol promises that the pointer is in the area. An area in so many pieces that Bach would have to compare more than 256 pairs of them with the pieces where the surface listens holds no pointer either. Each lock, confinement and listener for movements counts among the 32 devices an app may have (ADR 0120).
7. **Each movement is told to the surface that has the pointer, held or not**, in the same frame as the place the pointer went to, so that `Xwayland` can join the two. The movement is what libinput gives, with and without the acceleration of the mouse. A mouse that says where it is instead of how far it went, as in Bach's nested window, is told from its second word on as the difference to its own word before, and starts anew after a console switch, when the nested window loses the focus, and when the screens are arranged anew, because the same spot on such a device then means another place. At most 64 such devices are remembered. While input waits for the window manager (ADR 0196), movements are added up and none is lost, because the difference is taken before the waiting.
8. **X11 apps hear a movement as large as their window is drawn** (ADR 0260): `xwayland-satellite` multiplies it by the common scale, and leaves the one without acceleration as it is, as KWin does. This is patch 07.
9. **Bach speaks `zwp_pointer_constraints_v1` with its own code** (`wayland/wishes.rs`). It keeps one wish for each surface, and refuses a second one with the error of the protocol. A new area and the place of the app's arrow lie with everything else that a commit of the surface sets, so they wait where the commit waits and count when it counts. What an app said for a wish that is over does not count for its next one. `zwp_relative_pointer_v1` has nothing of that kind, and stays with Smithay.

## Not in it

- A sandboxed app may hold the pointer too. A game from Flatpak needs it, and rule 3 holds for it as well.
- `Xwayland` never names an area when it confines the pointer, so `xwayland-satellite` still passes an area on at once and not with the surface's next commit.
- In the nested window the host keeps its own pointer, so a lock there works only until the host's pointer reaches an edge.
- Touch and drawing tablets.

## Consequences

- `bach-model`: `Input::keep`, `keeps_no_more`, `kept`, `stands_still`, `moved_within` and `lands`, one more check in `Input::broken`, and five more steps in its random test. `bach-core`: `wayland/kept.rs` and `wayland/wishes.rs`; `backend/tty.rs` hands on the raw movement and the time of each.
- Games, virtual machines and 3D programs work with the mouse, as Wayland apps and through `Xwayland`. `Xwayland` also needs a lock to move the pointer for an X11 app that asks for it.
- Tests: 33 in `crates/bach-core/src/wayland/keeping.rs`, over the wire, and 10 in `bach-model`. One in the patch.
- Tried on Bach's server with `bach-wm` at scale 1.5 and a window beside it: Chrome with a page that asks for the lock, as a Wayland app and as an X11 app, counted exactly how far the mouse went, 1,600 by 900 units, the other window heard nothing, and after Escape the arrow stood where it had been. A small X11 program that confines the pointer kept it to its window.

## In plain words

Games can now hold on to the mouse. In a shooter you turn your head by moving the mouse, and you can go on turning forever: the arrow no longer slips out of the game onto the other monitor. In a strategy game the arrow stops at the edge of the game's window. The same goes for a virtual machine, or a web page that asks for it.

A game can do that only while it is the window you type into and the mouse is over it. If you press the keys that switch to another window, the mouse is free at once. When you come back, the game has it again. So no app can trap you.
