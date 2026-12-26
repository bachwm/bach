# 0127: App popups are placed in the room the rules give, and ended when they cannot stay

Status: Accepted; since 0253 a popup made with no parent waits for a panel to take it, instead of rule 2

## Context

ADR 0126 let apps open windows on Bach and dismissed every popup at once. ADR 0125 wrote where popups stand as pure rules in `bach-model`: the model keeps the tree of popups and decides when they go, and Smithay's arithmetic (`PositionerState::get_unconstrained_geometry`) fits the app's placement rules into the room the model gives. This step joins the two for real apps.

The protocol (xdg-shell) has three things a popup can ask for beyond being placed: to be placed anew (`reposition`), to take the keyboard and the mouse (`grab`), and a reply to each of those. Like a window's answers, every popup answer Smithay sends waits in Smithay until the app acknowledges it, with no limit. And Bach has no seat yet (no keyboard, no mouse), so it cannot grant a grab.

## Options considered

- **Keep dismissing every popup until M6 brings input.** Apps work, but every menu closes the moment it opens, and the rules of ADR 0125 stay unused.
- **Place popups, and owe a popup that asks to be placed anew, as ADR 0126 does for windows.** The newest place would wait for the app's acknowledgement. Bounded, but a second piece of bookkeeping for something an app does rarely and that the protocol lets Bach end at any time.
- **Place popups, and end a popup that piles up answers.** Chosen: a menu whose app does not answer is of no use anyway, and ending it is always allowed.

## Decision

1. **A popup the app opens on one of Bach's windows, or on one of its popups, is a popup of the rules** (`crates/bach-core/src/wayland/shell.rs`), under a number from the same counter as windows. Its room is `Windows::within` of its parent, and Smithay fits the app's placement rules into that room; the rules are told the result.
2. **A popup that cannot stand is ended at once** with `popup_done`: it was opened with no parent (the protocol allows naming the parent later, through another protocol Bach does not offer), its parent is not Bach's, the rules refuse it (its window has no picture, or waits because no screen is lit, ADR 0125 rule 2), all apps together already have 4,096 popups, or a number of its room lies beyond 16,777,216 (2 to the 24th) either way, which a chain of popups far apart can reach.
3. **A placement with a number beyond 2 to the 24th is a protocol error** (`xdg_positioner.invalid_input`, the app is let go with that reason): a size, the anchor rectangle, the offset or the parent's size. Smithay's arithmetic adds those numbers in 32 bits without checking, and does so already when the popup is made, before Bach is asked; a number near the largest 32-bit one would overflow there. Below the bound a dozen of them still add up safely, and no screen comes near it, so no app that draws real menus meets it.
4. **A popup's first answer comes with its first commit,** with the place worked out when it was opened, as the protocol wants. A popup put elsewhere before that commit is placed anew at once in the rules, and the commit's answer carries the newest place together with the app's token for it (`repositioned`): never an answer before the first commit.
5. **A popup put elsewhere by its app** is placed again in the room of its parent and answered with `repositioned` and a new answer. While 8 answers wait for the app's acknowledgement, or when its parent has no room any more, the popup is ended instead, with the popups on it. So a popup holds at most 8 answers in Smithay, as a window does (ADR 0126 rule 5).
6. **A popup that loses its picture is ended,** with the popups on it, and gets no further answer. Smithay forgets the popup's parent when it loses its picture, and the protocol has no way to give one back, so the popup could never be shown again; an answer would only be one more for the app to acknowledge.
7. **A popup that asks for a grab is ended.** The protocol says a popup whose grab is refused is dismissed. Bach offers no seat yet, so no app can even name one: the request fails as a protocol error before it reaches Bach. Grabs are M6's, with the input.
8. **Whatever the rules dismiss is ended in the protocol:** the popups of a window that moves, loses its picture or goes, and the popups above one that closes (ADR 0125 rules 6, 7). A popup the app destroys is closed in the rules.
9. **When Bach builds the rules again after a fault of its own** (ADR 0126 rule 11), it ends every popup first and then builds the windows. A menu is opened again in a moment; placing it anew from state Bach found faulty is not worth the risk.
10. **What an app may hold is unchanged:** each popup counts as one of the 1,024 shell objects of ADR 0126 rule 9.

## Consequences

- Menus and tooltips stay open on Bach and slide or flip to fit the screen as the app's rules allow; nothing is drawn yet (step 5).
- A popup's place is never worked out again when only its screen changes size (ADR 0125 rule 9); the app or the rules close it.
- Finding a popup by its surface is a walk over at most 4,096 popups.
- Tests, in `crates/bach-core/src/wayland/toplevels.rs`, speak the protocol byte by byte:
  - Nine cases: a menu that would hang over the screen slides back when its rules allow and stays put when they do not; a submenu placed on its menu, both ended when the window loses its picture; a menu the app closes is forgotten and a window that goes ends its menus; a menu with nowhere to stand (on a window with no picture, with no parent, in the dark) is ended at once, and one that stands is ended when every screen goes; a menu put elsewhere is told its new place, and one that never answers is ended after 8; the 4,097th popup is ended; a menu put elsewhere twice before its first commit is told nothing before it and the newest place with the newest token at it; a menu that loses its picture with 8 answers waiting is ended with its submenu and told no ninth; a size, an anchor rectangle near the largest number, an offset and a parent size beyond the bound or just past it each cost the app its connection with that error while another app goes on, a menu just at the bound stands, and a submenu whose room lies beyond it is ended. The rebuild case also ends a menu.
  - The random test now opens menus on windows and on menus, puts them elsewhere, closes the topmost and acknowledges, for 1,000 steps from two seeds, and checks after every step that the menus Bach keeps are exactly the rules' popups and no popup holds more than 8 answers.
- Not checked: no real toolkit has opened a menu on Bach yet; step 4's last part lets the VM test's app open a window.

## In plain words

Menus now stay open on Bach. Before, every menu closed the moment it opened.

For example, you right-click near the right edge of a 1920-wide screen and the app opens a 300-wide menu there. The app says "slide it if it does not fit", so Bach places the menu so that it ends at the edge, and tells the app where. If the app is frozen and keeps asking for its menu to move, Bach closes the menu after 8 unanswered moves instead of piling up messages.

Not yet: closing a menu by clicking elsewhere, which needs the mouse (M6).
