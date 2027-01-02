# 0263: The screen the mouse goes to has the focus

Status: Accepted; 0761 lets launchers and new windows follow the mouse also with `focus click`, which rule 8 left out

## Context

`bach-wm` opens a new window, and a launcher that names no screen, on the screen that has the focus (ADR 0231, 0254). The focus follows the mouse from window to window (ADR 0312). But a window manager is told only which window is under the pointer. When the person moves the mouse to a monitor with no window on it, `bach-wm` hears that the pointer left the last window and nothing more, so the focus stays on the other monitor, and the next terminal opens there. The same happens on a monitor with windows while the pointer rests on its bar or in a gap.

sway and Hyprland give the focus to the monitor in both cases.

## Options considered

- **Tell the window manager where the pointer is, in numbers.** It would have to be told at every move, each time with a round. Rejected.
- **Bach moves the focus by itself.** Where the focus is belongs to the window manager (ADR 0194). Rejected.
- **Tell it once when the person moves the pointer onto a bare part of a screen.** Chosen.

## Decision

In the protocol:

1. **A new event `pointer_output(output)` of the seat.** The person moved the pointer onto a part of this screen where no window is: the wallpaper, a gap, a border or a bar. It comes again only after the pointer was on a window or on another screen. When several of these moves happen before a round can tell them, only the last counts, and none when the pointer went on to a window.
2. **Moved by the person** means the same as in ADR 0312 rule 2. When a window closes or a screen goes away and leaves the pointer on a bare part, nothing is told until the first move there. A screen whose monitor went away and is held for the grace period (ADR 0206) does not count. One that the window manager was not told about yet, or still takes for held, counts from the first move after it was told.
3. **It keeps its place among moves and clicks**, and is told right before a binding that is heard first (ADR 0312 rule 4). So Super+Enter right after the move opens the terminal on the new monitor.
4. **It waits** while an app holds a button, while a menu is open and while something is carried, unless the move came before that. Giving the focus away would close a menu that the person may still want.
5. **A move does not count** during a drag of the window manager or while the session is locked; the first one after it does, when the pointer is then on another screen or came off a window. A lock alone does not make the pointer arrive again on the screen where it was.
6. **The protocol stays at version 1** (ADR 0254), and the event is the last one of its interface.

In `bach-wm`:

7. **The screen gets the focus** when it is not the one that has it already. Monitors that came or went a moment ago are taken in first, whichever screen the mouse goes to: a new monitor gets its workspace, and workspaces go home (ADR 0246), so the mouse decides last. The window used last on its workspace gets the keyboard, or none when the workspace is empty. New windows and launchers then open there. A launcher asks Bach, not `bach-wm`, where to open. So a program that a key starts right after the move waits until Bach knows the new screen: `bach-wm` can tell it only in the next manage round, and asks with `wl_display.sync` when Bach has read that. Each program waits only for the answer after its own round, also when the mouse goes on to yet another screen meanwhile.
8. **Not** with `focus click`, during a drag, while Alt+Tab runs, or on a screen that is held for the grace period.
9. **A window that got the keyboard only by rule 7 does not count as used** for Alt+Tab (ADR 0313). That ends when the person points at it, clicks it, uses a key of `bach-wm` or asks for its workspace in a bar. The note keeps it over a restart, as a line `passing`. When the window closes, the one that gets the keyboard after it takes its place in this rule. When another window gets the keyboard in any other way, for example one that opens there, that one counts as used. `bach-wm` compares only who had the keyboard and who has it once a round is worked out, so what happens in between does not matter. Without this rule each way from one monitor to another through the gap at its edge would put a window in between that the person never wanted.

## Consequences

- Moving the mouse from a window into the gap beside it changes nothing while that screen has the focus. When the keys took the focus to another screen, it brings the focus back.
- Who types into a window that got the keyboard by rule 7 and then points at another one does not find the first at the top of Alt+Tab. `bach-wm` does not hear what is typed.
- With `focus click`, a click on an empty screen still does not give it the focus, because a click is told only when it reaches a window.

## In plain words

Until now a new window opened on the monitor with the last window you used, even when you had already moved the mouse to an empty monitor. Now the monitor you move the mouse to is the one that counts: press Super+Enter there and the terminal opens there. This also works when the mouse is on a bar or between two windows.
