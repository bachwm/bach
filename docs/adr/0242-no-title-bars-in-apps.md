# 0242: Apps draw no title bar of their own

Status: Accepted

## Context

On Wayland an app draws its own title bar and borders unless the compositor says that it does so itself. Bach never said anything, so kitty drew its plain fallback title bar over every tiled window, and each app brought another look. With a tiling window manager a title bar only takes room: `bach-wm` shows which window has the keyboard with a border (ADR 0235), and windows are moved and closed by keys. sway, Hyprland and River tell apps the same.

Two protocols carry the answer. `xdg-decoration` is the common one: kitty, foot, Qt, SDL and Chromium ask through it. GTK asks through KDE's older `org_kde_kwin_server_decoration` only.

## Decision

1. Bach offers both protocols, with Smithay's code (`wayland/bare.rs`). No new dependency.
2. **The answer is "the compositor draws it".** Over `xdg-decoration`, where the compositor decides, an app that asks to draw its own title bar gets the same answer. There is no setting for it, and one answer keeps windows alike. The older protocol leaves the last word to the app: Bach offers "the compositor draws it" first and then says back whatever mode the app asks for. An app that insisted against another answer would go back and forth with Bach without an end.
3. **"The compositor draws it" means the window manager's border and nothing more.** Bach draws no title bar, with a window manager or without. Without one, a window has no border either.
4. The answer comes with the sizes and states a window is told, so it follows their rules: a new window hears it before its first picture, and an app that keeps asking gets no more than 8 answers it has not taken (ADR 0126).
5. **Each object an app makes for the answer is told it**, also when the app throws one away and makes the next before it commits. Smithay takes the second for the first and leaves it without a word, so Bach passes on that one request itself.
6. **A window that asks late is answered in both versions of `xdg-decoration`.** Version 1 calls it an error when an app asks for a window that already has a picture, or gives a picture before it heard the first answer; version 2 allows the first. Bach has a good answer for both, so it gives it and ends no app over this.
7. The objects are counted with an app's viewports and scales, at most 512 together (ADR 0241).

## Consequences

- kitty, foot, mpv and Qt apps show their content only, with `bach-wm`'s border around it.
- An app whose title bar holds its own buttons keeps it. Most GNOME apps do that, and Firefox and Chromium with their tabs in the title bar unless their settings say otherwise. GTK draws those bars whatever it is told.
- A window opened without a window manager has nothing to grab it by. Super+Shift+Q closes it and Super+Tab brings the next one up (ADR 0167).
- A window manager is not told which apps asked for their own title bar. The protocol can get that when one needs it.
- Looked at with real apps on Bach's server and `bach-wm` at a scale of 1.5: foot and kitty have no title bar; GTK 3's demo keeps the header bar it builds itself, and so does Chromium with its tabs.
- Tests: a new window hears the answer before its first picture; one that asks later, for its own bar or for no wish hears the same; an object made anew is told, with and without a commit between; an app that asks 200 times gets 8 answers; each wrong use is a protocol error and Bach goes on; the older protocol offers the same answer, says back what the app asks for and settles after one answer with an app that insists; an object that is dropped makes room for another while the app stays; and random orders of all of it leave nothing behind.

## In plain words

Many apps draw a title bar with a close button on top of their window, because on Wayland they have to unless the desktop says it takes care of that. Bach now says so, so kitty and similar apps no longer draw one, and the window is all content with the window manager's thin border around it. Apps that build their buttons into their title bar, such as most GNOME apps, keep theirs.
