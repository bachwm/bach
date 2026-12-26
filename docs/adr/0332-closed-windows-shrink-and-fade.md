# 0332: Closed windows shrink and fade

Status: Accepted, partly superseded by 0333 (rule 7, for a screen that changes its workspace: there the picture of a closed window ends at once)

## Context

ADR 0330 lets windows glide, ADR 0331 lets new ones open. This one adds the end of a window. It is different from the others: when a window closes, nothing is left to draw. Its app takes its surfaces and its pictures away, often before Bach draws the next frame, and the window rules know nothing of it any more.

## Options considered

Where the last picture of a closed window comes from:

- **The window is kept until the motion is over.** The app's `closed` and the new places of the other windows would wait, and every rule about windows would have to know one that is half gone. Rejected.
- **Bach takes a picture of each window that closes.** By then the app has often taken its buffers away. Rejected.
- **Bach takes a picture of every window in every frame**, in case it closes. That doubles the work of each frame. Rejected.
- **Bach keeps what it drew the window with.** The graphics card holds the pictures of each window already, uploaded or taken over for the last frame. Keeping them one frame longer costs nothing while no window closes. Chosen.

What happens to a picture that an app drew with the graphics card, whose memory belongs to the app:

- **Keep it as it is.** An app that hides its window and goes on would draw its next picture into it while it is still seen. Rejected.
- **Copy it in the first frame that shows the window closing.** The app has its memory back by then and may already draw something else into it. Rejected.
- **Copy it when the window closes, before the app gets it back.** One copy for each such picture, and the app hears `release` right after it. Chosen.

## Decision

1. **A new kind** in the enum `animation`: `close` (4), with a pace of its own. A new render wish `set_close_style(style, to)` (opcode 15) says how a window goes: `fade` only turns it from solid to clear, `pop` also shrinks it to its middle, to 0 to 100 percent of its size. The style `pop_in` of ADR 0331 is now called `pop`, because both requests use it; its number stays. A style that does not exist or a share over 100 is the error `invalid_animation`. The style starts as `fade`.
2. **The window is gone at once** for everything but the eye: `closed` is sent, the keyboard and the pointer go on, the other windows get their places and glide there. What is left is a picture that hears nothing and takes no room.
3. **The whole window goes along** as in ADR 0331: border, shadow, glow and blur turn clear with it and shrink with it. Its menus do not; they are gone at once.
4. **A window leaves a picture** when its app closes it or takes its content away while it is drawn. A window that is hidden leaves none, so a workspace switch does not close windows. Nor does one that covered its whole screen, that was seen on no screen, or that closes while windows jump by rule 7 of ADR 0330.
5. **It goes on from what is seen**: a window that closes while it opens or glides starts from the frame, the transparency and the colours it has at that moment, at rest. It is over when it is clear for the first time; a bounce never brings it back. That moment is worked out from the pace when the window closes, so it is the same however many frames are drawn.
6. **It lies where the window lay**: right above the last window or picture that was under it, with its menus, and else above the wallpaper and the panels under the windows. It is never above the bars.
7. **It ends at once** when windows jump by rule 7 of ADR 0330, when `close` is switched off, when the window manager goes, when a frame fails, when the window is shown again, and when a window that lies in the same spot is hidden or comes back into view, as in most workspace switches. A picture with no such window in its spot, as after the last window of a workspace closed, fades to its end also when another empty workspace is shown. A change of the pace or the style on the way changes only windows that close later.
8. **At most 16 windows** are closing at a time. The one that closed first gives way, wherever it lies. Of windows that close together the upper ones stay.
9. **Bach keeps the pieces of the last frame** of each window for each graphics card, only while `close` has a pace and the graphics card draws every screen. They are kept in the window's own measure, so any screen can draw them. When the window closes, a piece that lies in memory of the app, or that shows only a part of a bigger picture, is copied, and Bach lets the app's memory go. While `close` has a pace, a picture of the graphics card that is seen no more is given back to its app only after these copies are handed to the card, at the end of the same turn of Bach's loop, or before the first frame when one is drawn in that turn. A piece whose memory the app has back already is not read: its window is gone at once. So is one that came back and closed again before Bach drew it: the pieces of its earlier time are not shown for the later one. The copies count against the 32 million pixels that Bach allows for enlarged pictures. When the copies of a window do not fit or one fails, that window is gone at once and takes none of that room. The next frame after a copy that read memory of an app has the 12 seconds of ADR 0245, whatever that frame still shows.
10. **The pieces go** with the next frame that needs them no more. Bach also lets them go when an app frees a picture while no screen is lit, because then no such frame comes.
11. **Screenshots**: while the picture of a window hidden from capture is seen closing, `bachctl screenshot` is refused, as while the window itself is shown. A window that is gone at once by rule 9 holds back no later frame. A lock ends every closing picture before its first frame.
12. **`wm.kdl`** gets `close` in the `animations` block, with `style=pop-out|fade` and `to=`, the percentage. The default is a spring of 300 milliseconds without a bounce that shrinks to 80 percent. With `motion reduced` a closed window only fades.

## Consequences

- An app that draws with the graphics card, gives a new picture and closes its window before Bach has drawn that picture vanishes at once: the picture seen last is the app's again by then, and Bach never drew the new one. This is most likely for a window that changes in every frame.
- A closing picture lies over the windows that glide into its room, for about a third of a second.
- On a second graphics card each card copies for itself.

## In plain words

When you close a window, it now shrinks a little and fades away instead of vanishing. The other windows take its room at once, and the keyboard goes to the next one at once. Only the picture stays for a third of a second. If you write `motion reduced`, it only fades; `close off` lets it vanish as before.
