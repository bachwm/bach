# 0541: A key ends an app that hangs

Status: Accepted

## Context

`close` (Mod+Shift+q) asks the app of a window to close it. An app that hangs does not hear the question, so its window stays, and the only way out was to find its process by hand in a terminal. This is gap 7 of the list of what Bach is missing.

Three things make it more than one signal:

- Ending a process can lose what was not saved.
- All X11 apps reach Bach through one program, `xwayland-satellite`. For Bach they are one app: ending "the app of this window" would end every one of them.
- Linux gives a process number away again when its process is gone. A number that was right when the app connected can later belong to somebody else.

## Options considered

- **`close` that ends the app when it does not answer.** One key less. But an app that asks "save your changes?" does not close either, and would be killed while the person reads the question. Rejected.
- **Bach asks each app now and then whether it still answers, and shows a question when one does not**, as GNOME and KDE do. It helps who does not know the key. It needs a dialog of Bach's own and a rule for when an app counts as hanging. It can come later and would use what is built here. Left out.
- **`bach-wm` ends the process.** Bach already tells it the process of each window (ADR 0314). But then the second step, some seconds later, is lost when `bach-wm` restarts in between, each window manager has to build it, and it cannot work for X11 apps. Rejected.
- **For X11 apps, Bach takes the process from what the helper says.** The number an X11 window gives is the app's own word. For a program shown over `ssh` it is a number of another computer. The helper is the one that knows the X11 connection and can check it. Rejected.
- **An action of its own, which Bach carries out, with the helper ending X11 apps.** Chosen.

## Decision

1. **`kill` is an action of `bach-wm`**, on **Mod+Shift+x** unless `wm.kdl` says otherwise, and `bach-wm msg kill`. It acts on the window with the keyboard. `close` stays as it is and never ends anything by force.
2. **The whole app goes, with all its windows.** A browser or a terminal that shows all its windows from one process loses all of them. Bach cannot end half a process.
3. **Bach does it**, asked with the request `kill` of `bach-wm-v1`, so that it goes on when the window manager goes away. It has two steps. First the process is told to end (`TERM`), and a program that still listens can save and clean up. When the window is still there 3 seconds later, or `kill` is asked again before that, the process is ended by force (`KILL`). An app whose window is gone in time, closed or only hidden, is left alone, since it may still be saving. What the app has sent by then is read first. Two asks that arrive together do both steps at once.
4. **When the window is still there 1 second after the force**, Bach cuts the app's connection, and the windows go with it. That happens when another process holds the connection too, or the kernel cannot end the process because it waits for a disk.
5. **Bach ends only the process that connected.** It notes the process and the time that process was born when the app connects. Before the first signal it takes a handle on the process and compares the time again. If the process is gone, belongs to somebody else by now or was never known, only the connection is cut. The same holds for process 1 and Bach's own.
6. **Of the X11 apps only the one with the window is ended, by the helper.** Bach never sends `xwayland-satellite` a signal for this. It asks it through a small protocol of its own, `bach_x11_v1`, which only the helper that Bach started is offered. When an app opens its first window, the helper takes a handle on the process that the X server says connected. That first look counts for as long as the X server names the same process for this connection, also when the app closes all its windows and opens another later. Both signals go through that handle, so they cannot reach a process that got the same number later. The helper sends them only when the window names the same process. For all others, such as a program shown over `ssh` or one whose first process is gone, it cuts that app's connection to the X server, which ends nearly every X11 program. With force it does both. An app that is gone already by then is no error: the helper goes on, and the other X11 apps with it.
7. **The helper needs Bach's patch for that** (`08-end-one-app.patch`). With an older or the installed helper, Bach asks the app to close its window, as `close` does, and says in its log why.
8. **No key does this in safe mode**, when no window manager runs, and none while the session is locked. In safe mode the emergency key opens a terminal, and `kill` works from there.
9. **The black box holds the number of the process**, not its name.

## Consequences

- `crates/bach-core/src/wayland/ending.rs` holds the two steps, `protocol/bach-x11-v1.xml` the protocol with the helper. A test compares it with the copy in the patch.
- The patch changes `Cargo.toml` and `wl_drm/src/` of `xwayland-satellite`, for the code made from the protocol and for signals. The rule that a patch stays inside the program's own folder now allows these two.
- Who has built the helper before must run `cargo xtask satellite` again to end single X11 apps.
- The VM test freezes an app and ends it with `bach-wm msg kill`.
- Logging out can later use the same two steps.

- One gap is left with X11 apps. The process that connected could end, and its number could go to another process, both before the app opens its first window. If the window then still names the old number, the wrong process is told to end. The X server does not tell when a client connected, so the helper cannot see this. Linux gives out numbers in turn, up to 4 million of them where systemd runs on a 64-bit machine, before it uses one again.

## In plain words

When a program hangs, press Super+Shift+X on its window. Bach first tells the program to end, which gives it the chance to save. If it is still there after 3 seconds, Bach ends it by force. If you do not want to wait, press the keys again.

All windows of that program go, and what it had not saved can be lost. Super+Shift+Q is still the friendly way: it only asks.

Older apps, which use X11, all talk to Bach through one helper program. Bach asks that helper to end just the one app, so the others stay open.
