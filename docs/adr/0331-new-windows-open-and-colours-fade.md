# 0331: New windows open and colours fade

Status: Accepted; the style `pop_in` is now called `pop` (0332)

## Context

ADR 0330 gives every motion its springs, its curves and its rules, and lets windows glide. This one adds three of the kinds it left out: a new window that opens, a window whose opacity, dimming or glow changes, and a border that changes its colour. It also adds the switch for people whom moving things make unwell.

## Options considered

When a window counts as new:

- **When its app maps it.** The window manager may keep it hidden for a while, and the motion would run where nobody sees it.
- **Each time it comes into view.** A workspace switch would then open every window on it again. Rejected; the switch gets a motion of its own.
- **The first time it is drawn.** Chosen.

How a see-through window is drawn while it opens:

- **Each of its pictures see-through by itself.** The parts of a window lie on each other and would show through. Rejected.
- **All of its pictures joined into one first**, as ADR 0293 does for windows that stay see-through. Chosen. When a blur lies behind the window, the window is laid over its blur first, as see-through as it is to be in the end, and the two then turn solid as one picture. Turning each solid by itself would let the blur shine through a window that is solid in the end.

What reduced motion means:

- **Nothing moves and nothing fades.** That is `off` already.
- **Nothing travels or grows, and light and colours still change slowly.** This is what other systems do under that name. Chosen.

## Decision

1. **Three more kinds** in the enum `animation`: `open` (1), `fade` (2) and `border_color` (3). Each has a pace of its own. A new render wish `set_open_style(style, from)` (opcode 14) says how a window opens: `fade` only turns it from clear to solid, `pop_in` also grows it from its middle, from 0 to 100 percent of its size. A style that does not exist or a share over 100 is the error `invalid_animation`. The style starts as `fade`.
2. **A window opens once**, the first time it is drawn while the window manager asks for this motion. A window that was there when that began does not open, nor one that was hidden and is shown again. One that covers its whole screen is there at once, and so is one that comes while windows jump by rule 7 of ADR 0330.
3. **The whole window comes along**: border, shadow, glow and blur turn solid with it and grow with it. Its menus go along as in ADR 0330.
4. **A window that is moved or changes its size while it opens** goes on from what is seen and turns solid meanwhile. When windows jump by rule 7 of ADR 0330, a window that is opening is there at once, with its full size and solid. It stays solid when it comes back from there. A motion that goes on at another pace, such as a window that is moved while it opens, starts from what is seen but without its speed: a speed made for a fast spring would carry a slow one far too far. And rule 7's limit of twice the size holds in each frame of a motion, not only where it starts.
5. **Fade** covers how light a window is, how solid it is and how strongly it glows: the glow's own transparency for the window with the keyboard, and nothing for any other or when it has no glow. A glow that is taken away keeps its size and colour until it has faded. These follow the keyboard and what the window manager asks. They are changed together at one pace. `border_color` covers both colours of a border, mixed as they are drawn, with their transparency worked in. A border that appears is there at once.
6. **Light and colours never leave their bounds**, whatever the bounce, and no colour gets brighter than its transparency lets it be. A change that comes on the way starts from what is seen, not from beyond the bound, and without the old speed when its pace is another, as in rule 4.
7. **Fades do not jump with the pointer**: a drag takes only the moves and the opening away, because a colour that changes does not get in the way of the hand. They end with everything else when a frame fails, when the CPU draws and when Bach gives way under load, and they count as motion there.
8. **`wm.kdl`** gets `open`, `fade` and `border-color` in the `animations` block. `open` also takes `style=pop-in|fade` and `from=`, the percentage. The defaults are a spring of 300 milliseconds with a small bounce that pops in from 80 percent, a fade of 300 and a border of 500 milliseconds without a bounce.
9. **`motion reduced`**: windows do not glide, a new one only fades in, and light and colours change as set. `motion off` still stops all of it.
10. **A kind that is switched off ends at once**, also on its way: each window stands, or has the light and colours, that it was going to. The other kinds go on. A window that grows as it opens belongs to `open`, not to `move`, until it is moved. A window that was given a new size stays in its old frame until its round is shown, also when it then jumps because only `move` is off.

## Consequences

- A window that opens is joined into one picture for some hundredths of a second, which costs the graphics card a little. The motion goes first when the card is busy.
- A window is there for clicks and keys before it can be seen well.
- Sliding in from the edge of the screen is not a style yet. It needs pictures cut at the edge of a screen, which comes with the workspace switch.
- Closing still happens at once.

## In plain words

A new window now grows a little and turns solid instead of being there at once. When you go to another window, the colour of the border, the glow and the dimming change softly. If you do not like things that move, write `motion reduced` into `wm.kdl`: windows then stay in place and only light and colours change slowly. `motion off` stops everything.
