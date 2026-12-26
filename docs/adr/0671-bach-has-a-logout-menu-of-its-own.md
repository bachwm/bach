# 0671: Bach has a logout menu of its own

Status: Accepted

## Context

After ADR 0670 any program can log a person out and let the apps save first. The installed desktop still has no menu for it, and menus made for every compositor cannot show which app holds a logout up, nor wait for the apps before a restart. They also follow neither the theme nor the language of Bach's programs.

## Decision

1. **`bach-logout` is a program and a crate of its own.** It uses only what `docs/interfaces.md` lists, so another menu can take its place. `Super`+`Escape` starts it unless `wm.kdl` says otherwise.
2. **Five buttons stand over the blurred screen:** lock, log out, sleep, restart, shut down. K, L, U, R and S pick them, and so do the arrows with Enter, and the mouse. Escape or a click beside them closes the menu. The other monitors stay as they are.
3. **Log out, restart and shut down ask the apps first.** The menu goes away, so that the question of an app can be seen. When something is still open after 1.5 seconds, a card at the bottom names it and has a button that brings it up. Once the last window is gone, it goes on by itself. It waits without an end, because the card says that it waits.
4. **"Anyway" is never chosen by itself.** Neither is it by a mouse that rests where a card appears.
5. **Restart and shut down warn first when another account is logged in,** by what `loginctl` lists.
6. **`logind` does the rest.** Sleep, restart and shut down go through `systemctl`, lock through `bachctl lock`.
7. **`bach-control` gets `logout show N`,** which brings an open window up. Its numbers come with the answers to the other `logout` requests.
8. **The code that takes a picture of a monitor moves from `bach-screenshot` to `bach-window`,** which therefore needs `png` and `tiny-skia`. Both programs use it.

## Considered

- **Shipping wlogout with settings of ours.** It would add GTK and a second look, and could not name the app that is still open.
- **Drawing the menu in the compositor.** A fault in it could then end the session.
- **Hibernate.** Many computers are not set up for it, and a button that fails helps nobody.

## Consequences

- When the monitor cannot be captured within 0.7 seconds, the menu stands on a plain ground.
- Without `loginctl`, or when it needs more than two seconds, nobody is warned of another account. `systemctl` decides by itself whether it lets the person restart.
- Apps that closed before the person chose to stay remain closed.
- Tests: the panel, the blur and the lists alone; the whole menu against Bach's real server, with keys and the mouse; one logout with it in the VM test. Sleep, restart and shut down are tested up to the command that is run.

## In plain words

Press Super and Escape. The screen blurs and five large buttons appear. If you log out and an editor still has unsaved work, the menu steps aside, the editor asks its question, and a small card says who is being waited for. When everything is closed, you are logged out. Nothing is thrown away unless you choose "log out anyway".
