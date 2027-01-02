# 0762: The settings window gathers changes until Apply

Status: Accepted

## Context

Each click in the settings window went to Bach at once, and each was tried for 15 seconds with a question of its own. Whoever moves one monitor, turns another and scales a third answers three questions, and the screens may go black three times. `bach-control 1` takes many settings in one change already (ADR 0403).

## Decision

1. **What a person does to the monitors becomes a draft.** The window shows the monitors as they would stand, and nothing goes to Bach. This holds for resolution, scale, refresh rate, rotation, mirror, position, on and off, and the main screen.
2. **Apply sends the whole draft as one change,** so there is one trial and one question. Cancel forgets the draft. What Bach refuses stays in the draft, with the reason below.
3. **Apply and Cancel stand where the Profile field is, and only while there is a draft.** A profile can be neither saved nor switched then, because Bach would save the monitors as they are and not as they are drawn. A line at the bottom says that nothing has changed yet.
4. **A draft holds only what differs from Bach's state.** Each setting is in it once. Whoever goes back to how things were has no draft any more, and a main screen that is switched off in the draft is not named.
5. **A draft is laid over each state that Bach tells,** so it outlives dark screens. It ends when other monitors are here, when Bach moves or resizes one by itself, when another profile comes into use, when something goes on trial, and when Bach is gone: then it was drawn for something else.
6. **For the keyboard Cancel and Apply come last,** and Escape takes the focus away when there is nothing else to leave. So Escape, Up, Enter applies from anywhere.
7. **Profiles, the theme, power and the tablet work as before.** They are one choice each, or ask nothing.

## Considered

- **Apply at the bottom right.** The window has no room there. It would have to grow, and on a small laptop screen everything in it would be drawn smaller.
- **Keeping the draft after "Go back".** The window would then show something else than what was just asked for.

## Consequences

- Nothing in Bach and nothing in `docs/interfaces.md` changes.
- The window works out by itself what Bach will do. Where the settings give no positions, Bach arranges the monitors, and it can differ from the drawing. The same holds for the scale of a monitor that was dark and has none set: Bach guesses it, and the draft shows 100%. The question comes after the real change, so a person sees it before keeping it.
- Tests: wishes in random order, after each of which the monitors in the draft stand as Bach wants them and no setting is named twice; going back leaves no draft; the whole program against a stand-in for the socket; and in the VM test the keyboard alone drafts, applies, puts back and keeps a change.

## In plain words

You now arrange your screens in the window first: move them, turn them, change their size. Your real screens stay as they are. When you press Apply, everything changes at once, and Bach asks one time whether to keep it.
