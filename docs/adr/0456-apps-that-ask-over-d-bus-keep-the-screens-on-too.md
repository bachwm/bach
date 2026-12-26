# 0456: Apps that ask over D-Bus keep the screens on too

Status: Accepted; adds to 0170, 0191 and 0393

## Context

An app that shows a film asks Bach through Wayland to keep the screens on, and that holds off the lock by time as well (ADR 0170, 0393). For ADR 0454 this was tried with a real Chrome, and there was a hole. Chrome asks through Wayland only while one of its own windows has the keyboard. When a video begins at another moment, such as the next one of a list, the session locks in the middle of it.

There is a second way to ask. Programs of one session send each other messages over D-Bus, and `org.freedesktop.ScreenSaver` is an old, common name there with two calls: `Inhibit` asks to keep the screens on, and `UnInhibit` takes that back. Chrome uses it beside Wayland, but only when some program has taken that name. In Bach nobody had.

Apps from Flatpak ask in a third way, through the portal, which does for them what the sandbox does not let them do. In Bach its GTK part takes such asks (ADR 0265). It always answers yes. Then it passes the ask on to `org.freedesktop.ScreenSaver`, if there is one. Without one nothing happens, and the app believes that it was heard.

Firefox tries these ways one after the other and stops at the first yes: that name, then the portal, and Wayland last. So where the portal ran, a video in Firefox never held anything on in Bach.

A video in a browser keeps the session from locking, without any setting.

## Decision

1. **With `--tty` Bach answers to `org.freedesktop.ScreenSaver` on the session bus,** with `Inhibit` and `UnInhibit`, at the two paths that programs use: `/org/freedesktop/ScreenSaver` and `/ScreenSaver`. That serves the apps that ask there and those that ask through the portal, so `bach-portals.conf` stays as it is.
2. **An app with windows holds the screens on only while one of them is in sight,** as through Wayland. Bach knows the app by the process that asks, so of two copies of one player only the windows of the one that asks count. Another program can pass the ask on, as the portal does, and it can have windows of its own, such as the one for choosing a file. So when none of the windows of the process that asks has the name that the ask gives, but another one has it, Bach goes by that one. D-Bus does not say which window an ask is for, so any window of the app will do.
3. **An app without a window holds them on as long as a screen is lit.** That is new, since through Wayland only a window can ask. A music player that hides in the bar has nothing that could be in sight.
4. **An ask ends when the app takes it back or leaves the bus,** so an app that crashes holds nothing on.
5. **All else is as through Wayland.** `bachctl status` names the app, and with it the program that passed the ask on: ``lock: held off by `org.example.Call` (program `xdg-desktop-portal-gtk`, process 812), which asks to keep the screens on``. The log and the black box say when the lock was due (ADR 0454). `held-off-by nothing` lets these apps hold no lock off either (ADR 0455). While another console is shown, or the screens are dark, no ask counts.
6. **Not Bach itself listens on the bus, but a small process of its own,** `bach-core --listener`, which Bach's starter starts and ends with Bach. Every program of the person can send messages to that name, each up to 128 MiB large, and the library for D-Bus takes one into memory whole before anybody can refuse it. A fault there would end Bach, and with it the session. Here it ends one process, which may use at most 64 MiB. Bach then forgets what it was told and starts it again, first at once and then after a rest that grows to 8 seconds.
   - **It tells Bach over a line of its own who asks and who stops,** in messages of at most 1 KiB with one fixed form, and Bach tells it nothing. Bach reads at most 32 of them at a time. One that has not that form ends the process.
   - One app can ask at most 64 times at once, and all together 512 times. Bach keeps to the second number itself too.
   - **Each start of the process numbers the asks from another place.** An app that takes back an ask from before a restart then does not end the one it made since.
7. **When Bach does not hear the apps, `bachctl status` says so and why,** also when Bach itself does nothing by time, since tools such as `swayidle` go by what Bach hears. `bachctl doctor` warns.
   - **Another program can have the name already,** for example `hypridle`. Then that program hears the apps, and Bach waits until it goes: ``screens: apps that ask over D-Bus to keep the screens on are heard by `hypridle` (process 4711) and not by Bach``. A program that asks the bus to take the name from Bach gets it. Bach's part here can be replaced like its other tools.
   - Without a session bus Bach tries again, first after a second and then more and more seldom, at least once a minute.

## What was left out

- **The other calls of that name.** `SimulateUserActivity` would let a program pretend that a person is there, and `Lock` is logind's in Bach (ADR 0395). They get an error.
- **Telling apps that the session is locked,** with `GetActive` and `ActiveChanged`. Password stores lock themselves when they hear that. It is worth having, but Bach would have to talk to the process that listens. Today `GetActive` gets an error too.
- **Other names for the same thing,** such as `org.freedesktop.PowerManagement`, and logind's list of programs that keep the computer awake. No app that was tried needed them.
- **A thread of Bach's own** in place of a process, as Bach has one for logind. There only root's service answers on the system bus. Here it is every program of the person, and a release build of Bach ends when any of its threads fails.

## Consequences

- A program without a window can now hold the lock off. It is named in the status, and `held-off-by nothing` stops all of them.
- Whoever takes over the process that listens can hold the lock off, which every program of the person may do anyway. It can open nothing.
- Asks through a program that stands between, such as the one that Flatpak puts between an app and the bus, and asks of X11 apps come from another process than the app's window. They count for an app without a window, unless the name they give is that of a window. So they hold the screens on rather too long than too short.
- Two Bachs of one person share the session bus. The second one waits for the name, and its status says that the first one's process has it.
- The nested window offers nothing of this, as with Wayland (ADR 0170).
- It was tried with Bach's real server and this process, on a bus of their own: Chrome 159 with a video that begins while another window has the keyboard, Firefox 162 with a video, and an app outside a sandbox that asks xdg-desktop-portal 1.18.4 with its GTK part 1.15.1. All three hold the screens on and let go again. An app from Flatpak was not tried.
- An app that asks the portal and is gone in the same moment leaves its ask behind, because the portal then forgets to take it back. Bach cannot see that. The status names the portal, and the ask ends with it.
- The starter keeps one more process, `bach-core --listener`. The VM test looks after every Bach that neither it nor the starter is left.

## In plain words

Some programs ask to keep the screen on in an older way that Bach did not understand. Chrome does so for a video that starts while you work in another window, and programs from Flatpak always do. Bach now hears these too, so your session does not lock in the middle of such a video. `bachctl status` names every program that asks.
