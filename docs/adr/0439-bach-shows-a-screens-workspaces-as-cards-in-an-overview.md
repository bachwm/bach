# 0439: Bach shows a screen's workspaces as cards in an overview

Status: Accepted

## Context

An overview, settled with a mockup, solves that: the picture zooms out until a screen shows its workspaces one above the other, each as a small screen with its live windows, and a workspace with the scrolling layout as its whole row. A key opens it, or four fingers that move up, and then the zoom follows the hand.

The window manager knows the workspaces and where their windows stand. Only Bach can draw the windows of an app small, and only Bach can follow a hand on every frame. So the two have to share the work. This record is about Bach's half. The keys, the swipe, the search and dragging in `bach-wm` follow in records of their own.

## Options considered

How the zoomed out picture comes about:

- **Bach arranges the workspaces and decides about the keys itself**, and `bach-wm` only says "open". Every other window manager would get the same overview, and Bach would have to learn what a workspace with a row is. Rejected.
- **`bach-wm` gives every window a place and a scale of its own.** That is a round with every window for every step of the hand, and the wallpapers and the edges of the workspaces would still be missing. Rejected.
- **`bach-wm` draws the overview as a window of its own, from pictures that it captures.** Every picture would be copied through the capture protocol, the zoom could not start from the screen as it is, and the window manager would need to draw. Rejected.
- **The window manager gives each workspace a place, a card, and says how far the picture is open. Bach draws everything between.** Chosen. The window manager answers only when something changes, and Bach moves the picture on its own frames, as it does with every motion (ADR 0330).

How keys and clicks arrive while the overview is open:

- **New events** for letters and clicks in `bach-wm-v1`. That is a second path for input next to the one every app has. Rejected.
- **No window hears the keys or, on that screen, the pointer. Bars and launchers do.** The window manager can then open a launcher of its own over the whole screen, through the same protocol as every other launcher, and hears letters and clicks there. Its key bindings work as always. Chosen.

## Decision

1. **A card for each workspace.** `set_card(x, y, width)` on a workspace says where it is seen in the overview of its screen. The height follows from the shape of the screen, so a card is always a small screen. `remove_card` leaves a workspace out. A card may lie beside the screen, for a column that is longer than the screen.
2. **The zoom.** Closed, the card of the active workspace fills the screen, and the screen looks as it always does. Open, every card is at its place. Between the two, all cards grow or shrink around one point, evenly for the eye: half of the way is the same factor at the start and at the end.
3. **How far it is open.** `hold_overview(by)` holds it, in thousandths of the way from where it was seen when the hand took hold. `let_go_of_overview(open, speed, duration, bounce)` lets it run open or closed with the speed of the hand. A key uses the second one alone. As in ADR 0317 a throw never makes it run too far.
4. **Cards that move.** A card that gets another place is seen there at once, which is what a hand needs. With `let_go_of_cards` in the same round the cards run there instead. When another workspace becomes the active one while the overview still opens or a hand holds it, nothing jumps.
5. **What is on a card.** The wallpaper of the screen, or a dark plain card when there is none, and the windows of the workspace, live, with their menus, borders, corners, shadows and blur, all as small as the card. The window with the keyboard keeps the full width of its border, so that it is found. A window is cut at the edge of its card. One that `keep_on_output` keeps on the screen (ADR 0430), which is how a row is marked, is cut only at the edge of the screen, so the whole row is seen. A window on no workspace, such as a pinned one, goes with the active card, and so does one kept on this screen whose workspace is on another. Windows that the window manager hides are seen too, on every card alike: only what is on no workspace stays out.
6. **Behind the cards** lies the wallpaper, blurred and darkened as `set_backdrop(blur, dimming)` says. Bars keep their place and size and lie over everything, also over a fullscreen window.
7. **Places stay.** As with every motion, only the picture is small. Each window stands where it stood for everything else, and no app is told another size. While a screen is zoomed out, no window of any screen reaches over onto the next one.
8. **Other motion.** Windows glide inside their cards. A change of the workspace shows no slide of its own there, because the cards show it. A window that closes is gone at once. An app whose window is seen on a card is asked for new pictures like any other on the screen.
9. **Without the graphics card, with motion off, or after a failed frame** the overview still opens, at once instead of slowly, and without blur. It is not only decoration, so it is not left out.
10. **When the window manager goes**, so does the overview. A screen whose active workspace has no card shows none either, and its windows hear the keys and the pointer as always, until the card is back.

## Consequences

- `bach-model`: `motion/overview.rs` holds the cards, the zoom and what a hand does to them, without any drawing. `Windows::typed_in` and `Windows::within_reach` say which windows hear the keys and the pointer.
- `bach-core`: `wayland/drawn.rs` makes every picture of a window as small as its card in one place (`Picture::shrinks`) and lays the cards. `Source::Shade` is a plain colour, for the dark layer and for a card without a wallpaper.
- The wallpaper is drawn once more for each card in view, from the same texture. The blur behind the cards is the one that windows already use (ADR 0295), made once and kept.
- A window drawn at a third of its size is sampled, not averaged, so small text in it looks rough. Averaging needs smaller copies of each picture. That is left until it bothers someone.
- The new requests come last in their interfaces, so a `bach-wm` that was built before them still works with this Bach.
- The random test that compares a screen drawn in parts with one drawn whole (ADR 0411) now also runs with an overview open.
- Nothing asks for an overview yet: `bach-wm` does in the next step.

## In plain words

Imagine you take three steps back from your screen. Now you see that it was only one of several, hanging one above the other, and on each you see your windows, small but alive: a film goes on playing, a terminal goes on scrolling. The bar stays where it is. This change teaches Bach to draw that and to step back exactly as far as your fingers say. The keys and the swipe that open it come next, in the window manager.
