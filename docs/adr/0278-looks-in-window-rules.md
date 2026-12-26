# 0278: Looks in window rules

Status: Accepted

## Context

A window rule (ADR 0271) decides how and where a window opens. The design of `bach-wm` (Dec 17 to 20, 2026) also decided that a rule can say how a window looks, "opacity and each effect", and that looks apply live while placement counts only when the window opens. ADR 0271 left the looks for later, because W5 was still building them. Now borders (ADR 0235, 0291), corners (ADR 0290), shadow and glow (ADR 0292), opacity and dimming (ADR 0293) and the blur behind windows (ADR 0295, 0297) are there, each set for all windows at once.

## Options considered

How a rule names a look:

- **Words of its own**, such as `border-width 4` or `no-shadow`. Short, but a second way to say what the file can say already. Rejected.
- **The same lines as at the top of the file.** One thing to learn, one reader, the same limits and the same mistakes. Chosen.

What a line in a rule does with the parts it leaves out:

- **They get the built-in values**, as at the top of the file. Then `border width=6` in a rule would take back the colours the person chose for all windows. Rejected.
- **They stay as they are** for this window. Chosen.

## Decision

1. **A `rule` block takes `border`, `corners`, `shadow`, `glow`, `opacity`, `dim` and `blur`**, written and checked as at the top of `wm.kdl`. The grammar has one function for each, used in both places.
2. **A rule starts from the looks of the whole file and changes only the parts it names.** All rules that fit are applied in the file's order, and for each part the later one wins. `opacity unfocused=80` leaves the focused opacity alone.
3. **Two parts belong together.** A colour without its `-to` makes the border plain, as at the top of the file, since a new colour that fades to an old one is rarely meant. A `shadow` or `glow` line for a window that has none starts from the usual one (20 wide, black at 40 percent, 4 down; 12 wide, blue at 60 percent), so `rule { match app-id="mpv"; glow color="#ff0000"; }` works while the file has no glow. `size=0` takes it away. In the same way a `blur` line gives the usual blur to a window that has none, unless it says `behind=nothing`; without `behind=` it shows the wallpaper then, and otherwise what it showed before.
4. **Looks follow the window while it is open.** When its title, its app id or its parent changes, or the file is saved, `bach-wm` works its look out again and asks Bach for what changed. A border of another width gives the window another size at once. What else the rule says, such as `float` or `workspace`, still counts only when a window opens.
5. **A fullscreen window has no looks**, whatever a rule says, as before.
6. **A border that is too wide for a tile gets narrower**, as before, each window by its own width.
7. **`at-startup=yes` holds as long as the window is open**, for looks too, also after a restart of `bach-wm` (ADR 0275).

## Consequences

- `bach-wm` keeps each window's look until something a rule asks about changes, so a round costs no pattern matching. The model's own check says when a kept look is not what the rules give.
- An app that changes its title many times a second makes the rules run once for each round, not for each title.
- The blur that an app asks for behind a part of itself (ADR 0296) goes by the whole file, whatever a rule says. A rule is about the window.
- An app can change its own look through its title, when a rule goes by the title. It can do nothing else with it.
- Tests: the reading, with the mistakes compared to those at the top of the file; the same lines giving the same look in both places; each part over a look that has it or not; tiles, floating, maximized and fullscreen windows; title, app id, dialog, X11 and start-up; a saved file; random steps with looks and titles; and Bach's real server, where an app is told its new size when its title changes.

## In plain words

A rule can now say how a window looks: "windows with *secret* in the title get a thick red border", or "mpv is never dimmed". You write the same lines as for all windows, inside the rule, and only what you name changes. The look follows the window: when a browser tab with that title comes to the front, the red border appears, and it goes when you change the tab.
