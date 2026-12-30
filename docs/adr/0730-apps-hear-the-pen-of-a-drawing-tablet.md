# 0730: Apps hear the pen of a drawing tablet

Status: Accepted

## Context

A drawing tablet is a board with a pen. The board feels where the pen is while it still hangs a little above it, how hard it presses, how it leans and which button on the pen is down. libinput tells Bach all of that, and Bach dropped it: a pen moved nothing. ADR 0160 (rule 11) left tablets for later. Wayland has a protocol for pens, `zwp_tablet_manager_v2`, which drawing apps and the toolkits GTK and Qt speak. Smithay brings its part for the pens, and none for the buttons, rings and strips of the tablet itself.

The protocol leaves open what an app hears that knows no pens, how the pen and the mouse get on with each other, and which part of the desktop the tablet covers.

## Decision

1. **Bach offers every app `zwp_tablet_manager_v2`, version 1**, sandboxed apps too: an app hears a pen only over its own surface. Each tablet seat that an app asks for counts as a device in its allowance (ADR 0120), also after the app gave it back: the tablets and pens it was told of may outlive the seat, so Bach could otherwise be made to hold any number of them.
2. **The pen moves Bach's one pointer.** An app that asked for tablets hears the pen itself: pressure, tilt, distance, rotation, slider, which end of the pen it is and the buttons on it. Everything else hears a mouse: the tip is the left button, the lower button on the pen the right one, the upper button the middle one. Nobody hears both at once. Pressure and tilt are told before the place they belong to: GTK 4 takes them as they stand when the place comes, and would otherwise draw every point with the pressure of the point before. The place where the pen lifts is told before the lift, so a stroke ends there, and an app it ends over hears nothing of it.
3. **The newest one leads.** A pen that lies on the tablet trembles, so after the mouse moved the pen takes the pointer back only when it touches, when a button on it goes down, or when it went 2 % of the tablet's side. During a stroke in an app that hears the pen, movements, clicks, scrolls and gestures of everything else are dropped, the swipes of the window manager too. One that runs when the pen touches ends.
4. **The tablet covers the monitor in use**, the one on which a launcher would open (`Windows::active_screen`). It is asked at each movement, but not while the tip or a button is down, so no stroke jumps to another monitor.
5. **The proportions stay.** A way across the tablet is as long on the monitor as the same way down. The tablet is laid over the middle of the monitor, just large enough that the pen reaches all of it; where the two have different shapes, a strip along two edges of the tablet does nothing. A tablet that does not say its size covers the monitor exactly.
6. **Only a touch counts as a click.** A pen in the air passes over other windows on its way. The window manager is told that the pointer came onto them, but not that a hand moved it there, so a focus that follows the mouse does not follow a pen in the air.
7. **A touch is a press like any other** where an app must name one: to open a menu, to carry something, to move a window.
8. **A lock ends the stroke**: the app is told that the pen lifted and left. The lock program hears a mouse, even when it knows pens, so no lock needs code for them. While the session is locked an app can learn that a tablet or a new pen came, and nothing else.
9. **Unplugging the tablet and a console switch end the stroke too**, because libinput's own end may then never come.
10. **An app may give its pen a picture**, such as the outline of a brush, also by the name of a shape. It goes when the pen leaves the surface.
11. **Bach remembers at most 16 pens.** Some pens have a number of their own, and what sends them could make up new ones without end. At the seventeenth all others are forgotten, and apps are told.
12. **A pen waits like the mouse while the window manager answers a key** (ADR 0196): movements that wait are joined into the last one.
13. **Use of the seat** (ADR 0169) is a pen that comes near, touches, presses, or moves with pressure. One that only hovers is none: a pen left lying on the tablet would keep the session from ever locking.

A second pointer for the pen was the other choice, and the protocol would allow it. Menus, drags, the protocol of the window manager and the lock would each have to learn about two. A pen that is only a mouse would need no protocol, and has no pressure.

## Consequences

- `crates/bach-model/src/tablets.rs` lays the tablet over a monitor. `crates/bach-core/src/wayland/pens.rs` holds the other rules, `wayland/penned.rs` their tests on the wire, and `backend/tty.rs` hands on what libinput reports. The random test of the locked session uses a pen too.
- The VM test makes up a tablet with a pen and lets it tap at the lock, whose program must hear a mouse.
- A shape for a tablet tool, which ADR 0164 says cannot be asked for, now can.
- A device that gives places and is no pen tablet, such as the pointer of a virtual machine, is laid over all monitors as before (ADR 0163, rule 6).
- X11 apps can hear pens through `xwayland-satellite`, which speaks the protocol. That has not been tried.
- Left out: the tablet's own buttons, rings and strips; mice and lenses made for tablets; two pens at once, of which the newest leads; opening a menu with the pen and choosing in it without lifting; the pen for an app while a game holds the pointer; pens in the nested window; an area smaller than a monitor.

## In plain words

A pen on a drawing tablet now works in Bach. Apps that know pens, such as drawing programs, hear how hard it presses and how it leans, and can tell its two ends apart. All other apps take the pen for a mouse. The tablet covers the monitor you are working on, and what you draw keeps its shape. The buttons on the tablet itself do nothing yet.
