# 0170: Apps keep the screens on while shown, and idle tools hear when nobody uses the seat

Status: Accepted; 0252 adds bars and other panels, which hold the screens on also under a window that covers them

## Context

ADR 0169 switches the screens off when nobody used the seat for a while. Two kinds of programs take part in that on other desktops, each through a Wayland protocol:

- A video player, or a slide show, asks that the screens stay on while it shows its window (`zwp_idle_inhibit_manager_v1`, "idle inhibit"). The M6 plan says: only while that video is visible.
- An idle tool such as `swayidle` asks to hear when nobody used the seat for a time it names, and when someone does again (`ext_idle_notifier_v1`, "idle notify"), so that it can start a lock screen (locking is the lock tool's job, ADR 0169). Version 2 also offers a notice that counts input only and ignores the video players.

Smithay offers idle inhibit as it is. Its idle notify keeps a timer of its own for each notice in an event loop whose state is the Wayland server, which Bach's server is not (the loop's state is the backend's), so Bach answers idle notify itself, from the same once-a-second look as ADR 0169.

## Decision

1. **A surface holds the screens on only while its window or popup is drawn on a screen that is lit.** Bach looks at the spots of the desktop whose screen, or a mirror of it, is lit at that moment: a spot kept on the desktop for a monitor that went dark, for example after a failed mode change, shows nothing, and a window that stands only there holds nothing. A subsurface counts through the window it belongs to, and only while it and every surface between it and the window show a picture. A window under another one still counts as drawn. A surface that is hidden or has no picture holds nothing, and no hold counts while the screens are asked off (`bachctl screens off`, ADR 0110, or rule 4 of ADR 0169), so a video player in the background of another console cannot keep the screens on.
2. **While something holds the screens on, the clock of ADR 0169 starts over every second;** when the hold ends, the clock starts over once more at the next look, so the full time has to pass again from the end of the hold, for ADR 0169's clock and for every ordinary notice. A hold does not light screens that are already off: only use does (ADR 0169 rule 4).
3. **Idle notify, versions 1 and 2.** A notice's time counts from when the app asked for it. A notice says "idle" once its time has passed with no use of the seat and, for an ordinary notice, no hold either: an ordinary notice never says "idle" while a hold counts, not even one whose time is 0. It says "resumed" at the next use. A notice of version 2's input kind counts use only. The time is looked at once a second, so a notice may come up to a second late. Times are the app's own, from 0 to about 49 days.
4. **Each notice and each hold counts as one of the app's devices** (ADR 0120, 0162), and the notifier and the hold manager each as a door, so that no app can make Bach keep more than its allowance. That also bounds them in all: at most 32 devices for each of at most 256 apps, 8,192. Bach sets no lower limit of its own for holds: a limit for all apps together would let one app use it up and leave a video player of another without its hold.
5. **The clock, the holds and the notices live in `--tty` only.** The nested window has no screens to switch off and tells idle tools nothing: it does not offer the two protocols at all, so an app there sees that they are missing and does not wait for notices that never come.

## Consequences

- `crates/bach-core/src/wayland/idle.rs` answers both protocols: `Server::offers_idle` (called by `tty.rs` once, after the server is made), `Server::stirred` (each use) and `Server::idle_check` (each second, told which spots of the desktop a lit screen shows, none while the screens are asked off, and answering whether the clock of ADR 0169 starts over). `tty.rs` calls them beside the clock of ADR 0169.
- With `--tty` the registry now offers `ext_idle_notifier_v1` and `zwp_idle_inhibit_manager_v1`; the nested window offers neither.
- Tests in `crates/bach-core/src/wayland/idling.rs` with a real app: a notice that comes, resumes and goes; a hold on a shown window that keeps ordinary notices waiting and not the input kind; and a hold that counts only while its window is drawn; a notice whose time counts from when it was asked for; a hold that counts only while the screens are lit; a hold that counts only while a lit screen shows its window, with two spots on the desktop and only one shown; a hold on a subsurface that counts only while the subsurface shows a picture; ordinary notices with a time of 0 that wait while a hold counts; and the clock starting over when a hold ends.

## In plain words

A video player can now keep the screens from going dark while you watch, but only while its window is on a screen: a player hidden in the background cannot. Tools like `swayidle` can hear when you have been away for a while, so they can lock the screen for you.
