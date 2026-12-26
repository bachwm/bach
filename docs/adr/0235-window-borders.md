# 0235: Window borders, asked by the window manager and drawn by Bach

Status: Accepted; since 0252 no border has the focused colour while a bar or launcher has the keyboard, and since 0290 the border of a window with round corners is one ring; 0291 adds colours that fade

## Context

The design of `bach-wm` (Dec 17 to 20, 2026) asked for i3-like borders: a thin coloured line around every window, brighter around the one you type into. `bach-wm-v1` (ADR 0193) had no way to ask for one, and a window manager cannot draw it itself without a surface of its own for every window, which the protocol does not give it yet. River leaves borders to its window managers' own decoration surfaces; Bach keeps it simpler for now. The plan doc's W1b section (Dec 21) chose that Bach draws the border in the room the window manager leaves for it, with the focused colour following Bach's own keyboard, so the colour is right in the very frame the keys move.

## Decision

1. **The request.** `bach_wm_window_v1.set_border(width, focused, other)` (opcode 16) asks for a border `width` units wide around the window's geometry, outside it. `focused` and `other` are colours written `0xAARRGGBB`, not premultiplied. Width 0 means no border.
2. **A render wish.** Like a position, it is a render wish: sent outside a render round it drops the window manager, and it takes effect in the frame that shows its round. A border wider than 32 units drops the window manager with the new error `invalid_border` (10).
3. **The colour.** Bach draws the border in `focused` while the window has the keyboard and in `other` otherwise, deciding each frame from its own keyboard, so a locked session or an app's activation changes it without a round.
4. **Where it is drawn.** Under the window and its popups, in the window's place in the stacking order, as four plain rectangles, scaled with the screen like the window. Bach clips nothing: a window manager that wants borders not to overlap its neighbours leaves room for them.
5. **Who keeps it.** The border belongs to the window manager's layout: a new window manager starts with none, and safe mode draws none. A closed window's border goes with it.
6. **bach-wm.** `wm.kdl` gets `border width=N focused="#rrggbb" other="#rrggbb"`, each part optional, width 0 to 32 (ADR 0233). Left out, the border is i3's: 2 units, `#4c7899` focused, `#333333` other. bach-wm shrinks each tile by the border's width on every side, narrowing the border for a tile too small for it so that at least one unit of the window is left, so the border lies inside the tile and the gaps stay as wide as written; a floating window keeps its size with the border around it, and a fullscreen window has none. It asks again only when a window's width changes.

## Consequences

- `bach-model`'s rounds carry `Wish::Border` and `Laid.border`; `Windows::border` says what to draw. `bach-core`'s drawing gains plain-colour pictures beside surfaces and the cursor.
- Title bars, rounded corners and per-window colours are not part of this; they wait for bach-wm's looks (W5), which may give window managers surfaces of their own.
- A border is drawn only where its window is drawn; a hidden window's border is hidden with it.

## In plain words

Every window now has a thin coloured frame. The window you are typing into gets the bright colour, the others a dark one. bach-wm says how wide the frame is and which two colours to use, and Bach does the drawing, so the bright frame moves the instant the keyboard moves. You can change it in wm.kdl, for example `border width=3 focused="#ff8800"`, or switch it off with `border width=0`.
