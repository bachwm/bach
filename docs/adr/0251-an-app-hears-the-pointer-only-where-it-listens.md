# 0251: An app hears the pointer only where it listens

Status: Accepted

## Context

An app can say on which part of its picture it wants to hear the pointer, with an input region: a list of rectangles, each added or cut out. ADR 0162 rule 3 left that out, because Bach kept no rectangles of an app's regions, so that no app could make it hold an endless list. It was to come with the cursor step and did not.

Two kinds of apps need it:

- Some apps lay a surface over their own window to show a picture, and give it an empty region so that the clicks go to the window under it. Firefox does so for the content of a page, as far as we know from its source. Bach gave the clicks to the surface on top, which ignores them.
- Notifications, wallpapers and overlays (ADR 0250 rule 9) often span more of the screen than what they show, and let the clicks through elsewhere.

## Decision

1. **A surface hears the pointer only where its input region says,** and everywhere on its picture when it gave none. This holds for every surface: windows, menus, subsurfaces and the lock's. Within one window the pointer goes to the topmost surface that listens there.
2. **Where no surface of a window listens, nobody hears the pointer,** and not the window under it either. The rules said that this window is on top there (ADR 0162 rule 3), and that stays.
3. **While a button is down, the surface that heard the press keeps the pointer,** wherever it listens (ADR 0162 rule 4). A menu that the press opened hears the pointer all the same, as ADR 0166 rule 4 says.
4. **At most 64 rectangles of a region count,** added or cut out; an empty one is no rectangle. A region that has more counts as listening everywhere. Bach keeps its 65th rectangle to know that, and ignores what comes after it. So an app with a finely cut shape hears a little too much, and none goes deaf or is let go.

This replaces the end of ADR 0162 rule 3, from "Input regions are not applied yet" on.

## Consequences

- `wayland/regions.rs` holds both rules, and the hit test of `wayland/seat.rs` asks it.
- An app may hold 256 regions (ADR 0120), so at most 16,640 rectangles, about 330 kB. Each surface and each waiting commit holds a copy of its own.
- Tests in `wayland/hands.rs`: a subsurface that listens nowhere lets its window hear, a window with a hole hears around it and nothing under it hears in it, a region of 64 rectangles is obeyed to its last one, a hole, and one of 65 or 1,000 listens everywhere while Bach keeps no more than 65.

## In plain words

An app can now say where on its picture a click counts.

For example, a notification program covers the whole right side of the screen with an invisible picture and shows a small box in it. It says: only the box listens. With the bars and notifications that come next, a click beside the box reaches the window behind it. Today it already helps apps that lay one picture over another: the click goes to the one that wants it.
