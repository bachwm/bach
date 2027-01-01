# Interfaces for other programs

This page lists every way a program can talk to Bach, and what each one will promise. Whoever writes a replacement for one of Bach's tools builds on what is written here, and only on that.

**Bach is in public alpha, and every promise on this page begins with the beta** (ADR 0709). Until then anything here can change with a release, the settings files too. The [changelog](../CHANGELOG.md) says what changed and what to edit.

**The rule:** a tool of Bach's gets nothing from Bach that a replacement cannot get. `bach-wm`, the lock screen, the login screen and the settings window use only what this page lists. When one of them needs more, the interface is written down here first (ADR 0400, [RFC 0056](rfc/0056-interfaces-for-other-programs/rfc.md)).

`bachctl` is part of Bach. It ships with it and may use requests of its own.

This page is under the MIT licence ([LICENSE-MIT](../LICENSE-MIT)), so you can copy from it into a program under any licence. Bach's programs are under the GPL (ADR 0540).

## What the promises mean from the beta on

| Promise | Meaning |
|---|---|
| **stable** | Things are only added. What would break a program gets a new version |
| **changing** | Described, but it works only with the Bach it was built with |
| **private** | No promise. It can change with every build |

From the beta on, Bach will speak an old version of a stable interface for at least six months after the first release with a new one. During the public alpha an old version can stop working with any build.

## All interfaces

| Interface | Used for | Promise |
|---|---|---|
| Common Wayland protocols, listed below | Windows, bars, launchers, wallpapers, lock screens, idle tools, capture, screen tools | stable, as each protocol defines it |
| `bach-wm-v1` | Window managers | changing |
| Settings file `config.kdl` | People, and programs that write it | stable: from the beta on, Bach reads every version of the file it has shipped since then. It refuses a name it does not know |
| Environment variables, listed below | Finding the session | stable; `BACH_SOCKET` with `bach-control` |
| `Inhibit` and `UnInhibit` of `org.freedesktop.ScreenSaver` on the session bus. See [Keeping the screens on](#keeping-the-screens-on) | Apps that ask over D-Bus to keep the screens on | stable |
| `--version`, as the only argument of each of Bach's programs. See [Versions](#versions) | Scripts, bug reports, packages | stable: the first line |
| `bach-control` on Bach's socket, and what `bachctl state` and `bachctl watch` print | Settings windows, status displays, scripts | stable |
| The lock screen's contract `plain` | Any lock program that Bach starts and starts again. See [Lock screens](#lock-screens) | stable |
| The contract `guarded 1` | Lock programs that leave the password to Bach's guard | changing. [RFC 0055](rfc/0055-lock-screen-and-login-manager/contracts.md) describes it and says what is missing |
| The contract `login 1` | Login programs that leave the password to Bach's guard | changing. [RFC 0055](rfc/0055-lock-screen-and-login-manager/contracts.md) describes it and says what is missing |
| `bachctl`: what else it prints and the requests of its own | People | private |
| `/usr/share/bach/waybar/widget.jsonc`, the module `cffi/bach-workspaces` that it describes, and the settings named in it (ADR 0554) | People, in Waybar's own settings | stable |
| `bachctl login setup gui\|tui`, run with `sudo` (ADR 0601) | People who want our login, also out of a build. It asks for a password and a yes at a terminal | the words of the command are stable, what it prints is private |
| `bachctl may-go`, which reads the files that an update takes away and fails when a running session still needs one (ADR 0553) or Bach's login is the login of the computer (ADR 0557) | Bach's packages | private |
| `bachctl logout` and `bachctl logout --anyway` (ADR 0670). See [Logging out](#logging-out) | Menus, keys and scripts | the words of the command and its success or failure are stable, what it prints is private |
| `bachctl crab` and the game `bach-crab` it starts | People. It never talks to Bach | private |
| `bach-wm msg`, `wm.kdl` and the other files and sockets of `bach-wm` | `bach-wm` alone. No other window manager has to offer them | set by `bach-wm`, not by Bach |
| `bach/wm.kdl` in the folders of `XDG_CONFIG_DIRS`, usually `/etc/xdg`: the default settings for everybody without a `wm.kdl` of their own (ADR 0556) | Packages and administrators; `bach-wm` reads it, and `bach-settings` looks in it for `bach-power` (ADR 0715) | set by `bach-wm`, not by Bach |
| The files in `/usr/share/bach/desktop`, the settings of `bach-desktop` for other people's programs (ADR 0559) | `bach-desktop`, and people who start the same bar from a `wm.kdl` of their own | `bar.jsonc` and `bar.css` keep their names; what they say can change |
| `$XDG_RUNTIME_DIR/bach-theme`, where `bach-theme` puts `bar.css`, `mako.conf`, `fuzzel.ini` and `kitty.conf` in the colours of the theme (ADR 0648). Each but the last begins by naming the file of the same name in `/usr/share/bach/desktop` | `bach-desktop`, and people who want the colours in settings of their own | changing |
| `$XDG_RUNTIME_DIR/bach-theme/colours.json`: the colours of the theme (ADR 0741). See [The colours of the theme](#the-colours-of-the-theme) | Any program that wants to look like the rest of the desktop | changing |
| `NAME-dark.jpg` and `NAME-light.jpg` in `~/.config/bach/themes`, else in `/usr/share/bach/desktop/wallpapers`: the wallpaper that `bach-theme wallpaper` shows with swaybg for the theme `NAME`. Without one it is `/usr/share/bach/desktop/wallpaper.jpg` (ADR 0682) | `bach-desktop`, and people who make a theme | changing |
| `lock.kdl` | `bach-lock` alone. No other lock program has to read it | set by `bach-lock`, not by Bach |
| `power.kdl` | `bach-power` alone, which puts an unused computer to sleep, warns about the battery (ADR 0501), sets the power profile (ADR 0716), dims the screen on battery (ADR 0717) and limits the charge of the battery (ADR 0719). It uses `ext_idle_notifier_v1` and nothing else of Bach's | set by `bach-power`, not by Bach |
| `bach-power works`: what of sleep, battery, power profiles, brightness, charging limit, lid and power button works on this computer, a name and its answer in each line (ADR 0714 to 0717, 0719) | `bachctl doctor` and `bach-settings` | changing |
| How Bach starts `xwayland-satellite` | Bach's own build of it, or the installed one | private |
| Bach's black box, kept changes and remembered layouts in `$XDG_STATE_HOME/bach` | Bach | private |

## Wayland protocols

Bach tells an app these globals. A test compares the table with what Bach really tells.

| Interface | Version | When | Sandboxed apps | What it is for |
|---|---|---|---|---|
| `wl_compositor` | 5 | always | yes | Surfaces |
| `wl_subcompositor` | 1 | always | yes | Surfaces inside surfaces |
| `wl_shm` | 2 | always | yes | Pictures in ordinary memory |
| `zwp_linux_dmabuf_v1` | 5 | graphics card | yes | Pictures drawn by the graphics card |
| `wp_linux_drm_syncobj_manager_v1` | 1 | graphics card | yes | When such a picture is finished and when Bach has read it; only where the driver can tell (ADR 0708) |
| `wl_seat` | 10 | always | yes | Keyboard and pointer |
| `wl_output` | 4 | screen on the desktop | yes | One for each lit screen that is part of the desktop |
| `zxdg_output_manager_v1` | 3 | always | yes | Where a screen stands and what it is called |
| `xdg_wm_base` | 7 | always | yes | Windows and menus |
| `zxdg_decoration_manager_v1` | 2 | always | yes | Tells apps to draw no title bar |
| `org_kde_kwin_server_decoration_manager` | 1 | always | yes | The same, for GTK |
| `xdg_activation_v1` | 1 | always | yes | Asking for a window to be brought up |
| `wp_viewporter` | 1 | always | yes | How big a picture is shown |
| `wp_fractional_scale_manager_v1` | 1 | always | yes | The exact scale of a screen |
| `wp_cursor_shape_manager_v1` | 2 | always | yes | Pointer shapes by name |
| `zwp_relative_pointer_manager_v1` | 1 | always | yes | Each movement of the mouse, for games |
| `zwp_pointer_constraints_v1` | 1 | always | yes | Holding the pointer still or inside an area |
| `zwp_pointer_gestures_v1` | 3 | always | yes | Pinches, resting fingers and swipes on a touchpad; a swipe that the window manager bound goes only to it |
| `zwp_tablet_manager_v2` | 1 | always | yes | Pens on a drawing tablet: pressure, tilt, the eraser and the buttons on the pen; the tablet's own buttons are not told, they press the keys that a person gives them (ADR 0733) |
| `wl_data_device_manager` | 3 | always | yes | Clipboard, and dragging things between apps |
| `zwp_primary_selection_device_manager_v1` | 1 | always | yes | Paste with the middle button |
| `ext_background_effect_manager_v1` | 1 | always | yes | A blur behind part of a window |
| `zwp_idle_inhibit_manager_v1` | 1 | real screens | yes | Keeping the screens on while a video runs |
| `wp_presentation` | 2 | real screens | yes | Hearing when a picture reached the screen |
| `zwlr_layer_shell_v1` | 5 | always | no | Bars, launchers, notifications, wallpapers |
| `ext_workspace_manager_v1` | 1 | always | no | Workspaces, for bars |
| `wp_security_context_manager_v1` | 1 | always | no | Marking apps as sandboxed, for Flatpak |
| `ext_data_control_manager_v1` | 1 | always | no | Reading and setting the clipboard without the keyboard, for helpers such as `wl-paste` |
| `zwlr_data_control_manager_v1` | 2 | always | no | The same, older |
| `ext_session_lock_manager_v1` | 1 | real screens | no | Lock screens |
| `ext_idle_notifier_v1` | 2 | real screens | no | Hearing that nobody uses the computer |
| `zwlr_output_manager_v1` | 4 | real screens | no | Reading and changing the monitors |
| `ext_output_image_capture_source_manager_v1` | 1 | real screens | no | Naming the screen to capture |
| `ext_foreign_toplevel_list_v1` | 1 | real screens | no | A list of the windows that may be captured |
| `ext_foreign_toplevel_image_capture_source_manager_v1` | 1 | real screens | no | Naming the window to capture |
| `ext_image_copy_capture_manager_v1` | 1 | real screens | no | Capturing a screen or a window |
| `bach_wm_v1` | 5 | window manager | no | Window managers |

**When** says when a global is there:

- **always:** also while Bach runs in a window of another session;
- **screen on the desktop:** one global for each lit screen that is part of the desktop, and only with `bach --tty`. A monitor that mirrors another has none: it shows the other one's (ADR 0134). When Bach runs in a window there is none either;
- **real screens:** only with `bach --tty`;
- **graphics card:** while the graphics card draws every lit screen, and only with `bach --tty`;
- **window manager:** only on the connection Bach made for its window manager.

**Sandboxed apps** are those that come through a sandbox such as Flatpak (ADR 0172). What **When** says holds for them too, and on top of that they do not see the globals with "no". A program of yours that comes through no sandbox sees every global whose **When** is met; Bach asks for no further permission. There is one exception: a lock program on the connection that Bach hands it, at its start or through `bachctl lock take`, sees neither `ext_data_control_manager_v1` nor `zwlr_data_control_manager_v1` (ADR 0376).

**Before the login,** `bach --login` offers the globals to the login program alone. That program is told what a sandboxed app is told, and `ext_session_lock_manager_v1`. The conditions are the same there: `wl_output` for each lit screen, `zwp_linux_dmabuf_v1` while the graphics card draws them all, and what is there on real screens (ADR 0596).

**Times:** keys, clicks and movements of the pointer carry the time at which the kernel heard them, in milliseconds by the clock `CLOCK_MONOTONIC`. `wp_presentation` uses the same clock, so a program can work out how long its answer took to reach the screen (ADR 0413).

**Where Bach departs from a protocol:** xdg-shell cuts the part that `set_window_geometry` names to the surface once, when it is applied. Bach does that anew at each commit until a picture has held the whole part, and leaves it alone from then on. While none of the part lies on the picture, the window is the whole picture (ADR 0337). So an app may name its new part one commit before it brings the bigger picture (ADR 0336).

## Window managers

The protocol and all its rules are in [`bach-wm-v1.xml`](../crates/bach-core/protocol/bach-wm-v1.xml). Its code can be generated from that file alone, in any language that has a Wayland scanner.

It is **changing**: requests are still added without a new version, so use the file of the same build as your Bach. Since version 2, an event that is added gets a `since` in the file, and Bach sends it only to a window manager that binds the global with at least that version. So bind the version your program was written for, and never a higher one. An example is `main_output`, since version 3: it names the main screen, where the workspaces of a monitor that left belong and where a login begins. `config.kdl` names it with `main-screen`, and which one it is now is worked out by Bach (ADR 0610). A request that is added with a `since`, such as `set_light` since version 5, may only be sent to a Bach that offers that version.

- **Started by Bach:** name the program in `config.kdl`, as in `window-manager "my-wm"`. Without the line it is `bach-wm`, and `window-manager none` means that Bach starts none (ADR 0555). The program is named with its folder or to be found in `PATH`. For `bach-wm` without a folder Bach takes the file beside `bach` as it was when Bach started, when there is one (ADR 0551). Bach starts it and hands it a connection in `WAYLAND_SOCKET`. It has 10 seconds to take control. When it crashes, exits, breaks a rule of the protocol or takes no control in time, Bach starts it again, first at once and then after a growing pause. The fifth such failure in a row gives up; a run of 60 seconds or more starts the count again. One that sends `stop` and then ends is **not** started again, because it asked to stop. To be started anew on purpose, use `bachctl wm restart` (ADR 0198, 0199).
- **Started by hand:** `bachctl wm take my-wm` runs it in your terminal in place of the running one (ADR 0205).

At a login `bach-wm` does more than place windows. For now another window manager has to do this itself; it is planned to move out of `bach-wm`:

- It tells systemd and D-Bus about the session and stops the portals of the session before. When systemd's environment names the `WAYLAND_DISPLAY` of another session that is still there, it leaves all that alone until that one has ended, because the apps of the other session would open in Bach otherwise. It does not look for X11 sessions (ADR 0264, 0275).
- It keeps `graphical-session.target` active until Bach ends, for the services that belong to a session (ADR 0265). When it is started again while Bach runs and finds that systemd does not know of the session, it does both anew (ADR 0268).
- It runs the `autostart` programs (ADR 0275).

## Lock screens

Any lock program that speaks `ext-session-lock-v1` works, such as `swaylock` or `hyprlock`. The session stays locked when it crashes. Who starts it depends on `config.kdl`:

**Without a `lock` line** Bach locks by itself as if `lock { }` stood there, but only when it knows that the person's password can open its lock: the account is one of this computer and has a password, and nothing is missing (ADR 0461). Otherwise it locks nothing by itself, and `bachctl status` says why. Any lock program may also lock the open session, started for example by a key binding or an idle tool; the one that comes first has the lock. Bach does not start such a program again. After a crash another lock program takes over (ADR 0173), and `bachctl lock take` gives the lock to Bach's own lock screen, also when the other one hangs (ADR 0450).

**With `lock none`** Bach locks nothing by itself, and any lock program may lock, as above.

**With a `lock` block** Bach starts it, and starts it again when it fails (ADR 0383). `lock { }` is Bach's own lock screen (ADR 0450). Another one is named together with its contract:

```kdl
lock {
  program "hyprlock"
  contract "plain"
  fallback yes
  key "Ctrl+Alt+Shift+l"
  restarts 5
  after-minutes 5
  held-off-by any-app
  console-keys yes
  show-on-login no
}
```

- `program` is the program with its arguments, looked up in `PATH`, without a shell. `contract "plain"` means that it checks the password itself. `contract "guarded 1"` is for a program made for Bach, which only draws and passes on what was typed; [its contract](rfc/0055-lock-screen-and-login-manager/contracts.md) is a page of its own, and the points below about `WAYLAND_SOCKET` and `unlock_and_destroy` do not hold for it. `restarts` is how often it may be started again until the session opens, 0 to 100, and 5 when left out.
- **Bach's own lock screen** is the file `bach-lock` beside `bach`. It speaks `guarded 1` (ADR 0397). Bach opens it when it starts and never looks for it in `PATH`, so an update counts from the next login on (ADR 0450). Its wallpaper stands in `~/.config/bach/lock.kdl`: the line `version 1`, and below it `background "~/pictures/lake.jpg"`, with a path from the root or from the home folder. When that picture cannot be used, `bachctl status` says why, and the background is a plain one.
- **Bach's own lock screen stands in** for a program that speaks `guarded 1`: from its second failure on, for the last restart that is left, and at once when the program is not there or speaks another contract. It stays until the session opens. For a `plain` program it does so only with `fallback yes`. Bach cannot know what such a program asks for, and its own lock asks only for the password (ADR 0450).
- **The login screen can show the lock's picture** with `show-on-login yes` (ADR 0607). It is off when left out, because others can then see that picture and read what the monitors are called. The three colours of the theme the login has also without the line (ADR 0684). Bach keeps a small copy of it, 256 by 160 dots and three colours of the theme (the [exact form](rfc/0055-lock-screen-and-login-manager/contracts.md), ADR 0645), in `/var/lib/bach-looks` under the person's user number; `sudo bachctl login setup gui` makes that folder. The picture comes from Bach's own lock screen or from a program that speaks `guarded 1`. Beside it Bach leaves, as text, where the monitors stand, with their scale, turn and flip and the main screen (ADR 0608). The login uses that when `/etc/bach/login.kdl` says nothing about monitors. With `plain` the line needs `fallback yes`. Without the line Bach removes the picture and the monitors when it starts or reads its settings, and leaves the colours alone, with every dot black. `bachctl status` says so when the login screen lacks one of the two, and why.
- **The keyboard starts in the first layout** of the settings, whichever lock program shows the lock. The person changes it as always, and the opening brings back the layout from before the lock (ADR 0398).
- **The lock key** `Ctrl+Alt+Shift+l` locks, or the one that `key` names, written as in `wm.kdl` but without `Mod`. No app, window manager or lock program hears it. It works in every layout of the settings. When the named key cannot be used on the keyboard, or has the place of another of Bach's keys there, the usual one locks, and `bachctl status` says why (ADR 0384).
- **Keys for volume, brightness and media** can run a command at the lock. The window manager asks for that with `work_while_locked` on a key binding of `bach-wm-v1`, and `bach-wm` does when the key's line in `wm.kdl` says `while-locked=yes`. A lock program does not hear such a key. Every other key binding rests while the session is locked (ADR 0510).
- **Bach locks by itself** after `after-minutes` without use, 0 to 1440, 5 when left out and 0 for never. [An app that keeps the screens on](#keeping-the-screens-on) holds that off too. `bachctl status` names each app that does so now, and says when the lock was last due and which app held it off (ADR 0454). With `held-off-by nothing` no app can: the lock comes that long after the last use by a person, whatever runs, and an app only keeps the screens on until then. `any-app` is what holds without the line (ADR 0455). It also locks before the screens go off, by time or by `bachctl screens off`, unless `after-minutes` is 0. While it is locked the screens go off after a minute. The key that lights them again reaches nobody, except a key for volume, brightness or media that works while locked: it runs its command (ADR 0393, 0510).
- **logind's words** (ADR 0395): `loginctl lock-session` locks as `bachctl lock` does, and `loginctl unlock-session` opens nothing. logind's `LockedHint` for Bach's login says whether the session is locked. When Bach locks in front of the person, it asks logind to lock their other logins at this machine, and `bachctl status` names each one that does not say that it is locked.
- **`bachctl lock` locks.** It ends with success once every lit screen shows the lock, and with an error when that took longer than 5 seconds; the session is locked then too. Key bindings and idle tools run this. Before a sleep nobody needs to, because Bach locks by itself (ADR 0394). When Bach does not lock by itself, `bachctl lock` fails and says why.
- **At the lock there is no clipboard.** The lock program is offered nothing that was copied, and what it copies is not taken. After the opening the app that copied last has the clipboard again. Helpers that use it without the keyboard, such as a password store that takes a password out of it, go on meanwhile (ADR 0457).
- **Nobody else gets the lock** when there is a `lock` block, or once Bach has locked. A lock program that Bach did not start is told `finished` at once, and nothing is locked by it. So a key binding that starts `swaylock` itself has to run `bachctl lock` instead, and so has an idle tool. `bachctl doctor` finds a line of `wm.kdl` that starts `hyprlock`, `swaylock` or `gtklock` itself. It does not read the settings of an idle tool, so look there yourself (ADR 0659).
- **The program** finds its connection to Bach in `WAYLAND_SOCKET`, as every Wayland client library expects. It has 10 seconds to ask for the lock. When the password is right it sends `unlock_and_destroy`, and Bach opens the session. It does not while another console is shown: then the session stays locked, and Bach starts the program anew. When its connection closes before a yes, Bach starts it again, once the process it had started has ended, or after 3 seconds.
- **Bach asks a program that speaks `guarded 1` beforehand whether it would work** (ADR 0392): when Bach starts, when the `lock` block changed, when `theme.kdl` or `lock.kdl` was saved (ADR 0684) and after each opening. `bachctl status` says `degraded` and why when it would not, and shows what the program complains about. Its own lock screen is asked the same wherever it may stand in. A `plain` program is not asked. Wherever Bach's own part has to check the password, Bach also looks whether this computer can do that, for example whether the file is there that tells PAM how, and `bachctl status` says why not. It asks nobody for a password for that (ADR 0451).
- **`bachctl lock check` says whether the next lock would work now** (ADR 0452). Bach asks everybody anew, and `bachctl` looks at the settings and files around the lock. It ends with success when nothing speaks against the next lock. It ends with an error when something does, and also when it cannot tell: the session is locked, Bach does not lock by itself or does not answer. It also fails when something on this computer lets a person past the lock right now, such as a text console that asks for no password, and warns of what does so after a restart or reads the keys (ADR 0453). It also warns when nothing counts wrong passwords at the text consoles, and when keys of the kernel go around `console-keys no` (ADR 0458). It can take up to 50 seconds when a program of the lock does not answer. A tool of the system that hangs, such as `busctl`, adds at most 6 seconds. Run it after a change; `bachctl doctor` asks the same way. For a `plain` program it can only say whether the program and what it needs is there, and whether Bach's own lock may take its place.
- **`bachctl status` shows the `lock` line that Bach goes by**, in the line `settings for the lock:`, or `no line`. `bachctl lock check` and `bachctl doctor` judge the lock by that line, and say when the settings file has another one (ADR 0452). That line is for people, like the rest of the status.
- **A lock program can be tried without locking the session:** `cargo xtask lock-stage PROGRAM` opens Bach in a window, locked by it, with the password `bach`. Put `--plain` before a program that checks the password itself (ADR 0399). For a login program there is `cargo xtask login-stage PROGRAM` (ADR 0603).
- **It must have no grace time.** With `hyprlock --grace 5` any key opens the session in the first 5 seconds of each start.
- `Ctrl+Alt+Shift+Return` starts it anew when it hangs. The program does not hear that key.
- **The console keys** `Ctrl+Alt+F1` to `F12` lead to another console also while the session is locked, as the way to rescue a session whose lock does not work. With `console-keys no` they do nothing until it is open again, and a lock program hears them like every other key. Then only a login over the network can rescue it, so set one up first (ADR 0458).
- When no restart is left, a padlock stays on the screens, with the command under it that brings a lock program back (ADR 0386). `bachctl lock take`, run on another console, starts the program again, or Bach's own lock screen when the settings name none. It answers at once; `bachctl status` says whether the program has the lock.
- **`bachctl lock take [--contract plain] PROGRAM ARGS...`** runs another program in that terminal and gives it the lock (ADR 0385). It works in every locked state, also with `lock none` and when Bach can start nothing any more. The program finds its connection in `WAYLAND_SOCKET` and has the same 10 seconds and the same rules. `bachctl` becomes that program, so its process is the one that Bach ends when the program hangs: after TERM and a second it is killed. Do not go into the background, or Bach cannot do that. When it goes without opening the session, Bach starts the one of the settings, or its own. This is also the way to try a lock program of your own; you see in the terminal what it writes.

## Keeping the screens on

With `bach --tty` an app can ask Bach not to switch the screens off. That holds off the lock by time as well, unless the `lock` block says `held-off-by nothing` (ADR 0455). `bachctl status` names every app that does so.

- **Through Wayland,** with `zwp_idle_inhibit_manager_v1`: it counts while the window it is for is in sight (ADR 0170).
- **Over D-Bus,** with `Inhibit(name, reason)`, which gives a number, and `UnInhibit(number)` of `org.freedesktop.ScreenSaver` on the session bus, at `/org/freedesktop/ScreenSaver` or `/ScreenSaver` (ADR 0456). When the app has windows, it counts while one of them is in sight, otherwise as long as a screen is lit. The windows of the process that asks are meant; a program that asks for another app gives that app's ID as the name. It ends when the app takes it back or leaves the bus. The other calls of that name, such as `Lock` and `GetActive`, get an error.
- **From Flatpak,** through the portal. Its GTK part passes the ask on to that name.

Another program can answer to `org.freedesktop.ScreenSaver` in Bach's place, as `hypridle` does. The bus gives it the name when it was there before Bach or asks to replace who has it. Bach then hears none of these apps, and `bachctl status` says who does.

## The colours of the theme

A program that wants to look like the rest of the desktop reads `$XDG_RUNTIME_DIR/bach-theme/colours.json`:

```jsonc
{
  "version": 1,
  "shade": "dark",
  "background": "#0b0f16",
  "card": "#10151f",
  "chosen": "#191f2e",
  "text": "#ffffff",
  "soft_text": "#dde2ee",
  "quiet_text": "#d5daea",
  "accent": "#2ff0a8",
  "accent_end": "#9a86ff",
  "accent_text": "#a8f0d2",
  "on_accent": "#05130f",
  "focus": "#4fe8b4",
  "ring": "#6fd0d8",
  "glow": "#58d8c0",
  "error": "#ffa08f",
  "warning": "#ffb02e"
}
```

- **The names** are those of a theme's file, with `_` in place of `-`. `/usr/share/bach/themes/aurora.kdl` says what each is for. `shade` is `dark` or `light`.
- **They are the colours that `bach-theme` showed last.** The person's own accent is in them, and the shade is that of the part `apps` in `theme.kdl`.
- **After a change the file is replaced by a new one** of the same name, never written in place. To follow the theme, read it again about once a second, or watch its folder and not the file.
- **`bach-theme` writes it,** which `wm.kdl` starts with `autostart "bach-theme"`. While it runs, it looks at the theme once a second, so the file follows a change after a moment. When it ends, the file stays as it was until the person logs out. Where it never ran there is no file, and a program uses colours of its own. It does the same when `version` is not 1 or the file cannot be read. A name that it does not know it passes over, as later versions of Bach can add some.

## Settings windows and screen tools

`zwlr_output_manager_v1` lists the monitors and changes mode, scale, turn and position. Bach takes a change as a trial of 15 seconds, which `bachctl keep` keeps (ADR 0176). That protocol cannot say that a monitor mirrors another, that a change is on trial or where a setting comes from. `bach-control` tells all three and changes them.

A laptop's own screen is dark while its lid is closed, and nothing but the lid or the setting `lid-closed-panel` lights it then (ADR 0500). While another monitor is plugged in, Bach holds logind's lock `handle-lid-switch`, unless logind's setting `HandleLidSwitchDocked` is something other than `ignore`; a program that puts the machine to sleep when the lid closes has to look at the lid itself. With one of the settings `lid-closed-on-battery`, `lid-closed-on-charger` and `lid-closed-with-monitors` in `config.kdl` Bach holds that lock all the time and asks logind for the sleep itself. It holds `handle-power-key` with `power-button`, and without it when logind's setting `HandlePowerKey` is `poweroff`, which Bach asks for when it starts and when logind starts anew (ADR 0713, 0720, 0721). Another menu than ours gets the button with `power-button nothing` and a line for the key `XF86PowerOff` in `wm.kdl`.

Bach's own settings window is `bach-settings` (ADR 0482). For the monitors it uses `bach-control 1` alone. A theme or a mode picked there is written into `theme.kdl` (ADR 0683), and a choice for power into `power.kdl` or `config.kdl`; what works on the computer it asks `bach-power works` (ADR 0715). It turns a [drawing tablet](#drawing-tablets) over `bach-control` as well, and a button there starts `bach-tablet` (ADR 0734, 0735). So another window can do all that it does.

## The control socket: `bach-control`

With this interface a program asks Bach about the monitors and the session, hears about changes, and changes the monitors, the area on which a drawing tablet draws and the way the tablet lies. It is **stable** [from the beta on](#what-the-promises-mean-from-the-beta-on). [`examples/bach-monitors.py`](../examples/bach-monitors.py) is a small settings program that uses nothing but what stands here.

**Where.** `BACH_SOCKET` holds the path of a Unix stream socket. It is there only with `bach --tty`. When it is unset or empty, there is no such socket. Only programs of the same user are answered.

**The first line** a program sends is `bach-control 1`. Every line ends with a line feed. Bach answers with one line of JSON:

```json
{"bach-control":1,"speaks":[1],"run":"9f2c61d07be4a853"}
```

`run` is a random name of this run of Bach. The numbers of monitors and trials mean something only within one run. A program that opens another connection and wants to use such numbers sends `bach-control 1 9f2c61d07be4a853`. A Bach that was started anew since then refuses it with the code `run`.

When Bach does not speak the version, it says which ones it speaks and closes the connection:

```json
{"refused":{"code":"version","text":"this Bach speaks bach-control 1"},"speaks":[1]}
```

A Bach from before this interface answers with text that is not JSON.

**Requests** are lines of at most 512 bytes. Each has one answer, which is one line of JSON of at most 1 MiB. Bach reads the next request once the last answer is written.

| Request | Answer |
|---|---|
| `state` | The state, as below. Bach makes a new one no sooner than 50 milliseconds after the last, at its next look at the connections, so an answer can take a little longer than that. Do not take a short wait for a failure |
| `watch` | The same. After that the connection takes only `next` |
| `next` | The state, as soon as it differs from the last one sent on this connection. That may be at once |
| `windows` | The windows that may be captured, as [below](#the-windows). An older Bach refuses it with `unknown` |
| `change TRIAL`, lines, `apply` | See [Changing monitors](#changing-monitors) |
| `keep TRIAL`, `revert TRIAL` | The same |
| `profile` and more words | See [Screen profiles](#screen-profiles). An older Bach refuses it with `unknown` |
| `tablet` and more words | See [Drawing tablets](#drawing-tablets). An older Bach refuses it with `unknown` |
| `logout ask`, `logout open`, `logout end` | See [Logging out](#logging-out). An older Bach refuses it with `unknown` |

**To hear about changes,** open a connection for that alone, send `watch`, and send `next` each time you are done with a line:

- You always get the latest state. What changed and changed back before you asked is not told.
- Time passing during a trial is no change: count down from `left_ms` by yourself. When Bach stops that clock, lets it go on or starts it again, `clock` changes and you are told.
- A connection that watches may stay silent and leave its answer unread as long as it likes.
- Close it when you no longer need it. Bach sees that at once and gives the place to another.

**A refusal** has a `code` for programs and a `text` for people, which can change.

After these Bach closes the connection and carries out nothing that was sent after it. A program may then see an error instead of the end when it reads on:

| Code | Why |
|---|---|
| `version` | Bach does not speak this version |
| `run` | Bach was started anew since the program heard that `run` |
| `unknown` | Bach does not know this request, or does not take it on this connection: anything but `next` after `watch`, and `next` without it |
| `limit` | A line was too long, or a line or a change was not whole within a second of its beginning, or a change had more than 256 lines |
| `busy` | 8 programs are asking already or, for `watch`, 16 are watching. These have places of their own |

After these nothing was changed and the connection goes on. When one line of a change is to blame, `line` says which; the first line after `change` is 1:

| Code | Why |
|---|---|
| `trial` | What is on trial now is not what the program named. Read the state again and show it |
| `monitor` | No monitor that is plugged in now has that number, be it the one to change or the one to copy. The state can still list it as `unplugged` for a few seconds |
| `ambiguous` | Two monitors have the same name, so Bach cannot tell them apart |
| `setting` | Bach does not know this setting or value, the monitor does not have this mode, one change gives a monitor the same setting twice, or a drawing area is not on its monitor |
| `full` | Bach keeps changes of at most 64 monitors, those that are away included, and saves at most 32 profiles of at most 8 monitors |
| `name` | This cannot be the name of a profile |
| `taken` | There is a profile of that name |
| `profile` | There is no profile of that name |
| `fits` | The profile is for other monitors than those that are here |
| `file` | The profile stands in the settings file, so only the file can rename or delete it |
| `locked` | The session is locked, and this waits until it is open |

A program that does not watch and says nothing for 10 seconds, or does not read its answer for that long, is let go without a word. Connect again when you need to ask again.

### The state

```json
{"state":{
  "bach":{"version":"0.1.0","commit":"1882da3ad6399315181b9e09d4f8d8dbd565b809"},
  "monitors":[{
    "id":3,"place":1,"name":"DEL-U2720Q-7XYZ","given":"big","port":"DP-1",
    "plugged":true,"standing":"lit","why":null,
    "shows":{"mode":{"width":3840,"height":2160,"mhz":59997},"scale_percent":150,
             "turned":"upright","flipped":false,"x":0,"y":0,"mirrors":null},
    "modes":[{"width":3840,"height":2160,"mhz":59997}],"more_modes":0,
    "settings":[{"setting":"scale","value":"1.5","from":"trial"}]}],
  "more_monitors":0,
  "main":{"id":3,"chosen":true},
  "trial":{"number":7,"left_ms":12400,"clock":2,"stands":false,"switches":{"from":"On the go"}},
  "profiles":{"in_use":"Desk","automatic":false,
              "all":[{"name":"Desk","from":"saved","fits":true,"monitors":["DEL-U2720Q-7XYZ"]}]},
  "screens":"on",
  "settings":{"source":"file","safe_mode":false,"trouble":null,"mistakes":0},
  "session":{"locked":false},
  "keyboard":{"layouts":[{"layout":"us","variant":null,"name":"English (US)"},
                         {"layout":"ru","variant":"phonetic","name":"Russian (phonetic)"}],
              "active":0},
  "tablets":{"all":[{"name":"Wacom Intuos S Pen","width_um":152000,"height_um":95000}],
             "turned":"upright",
             "area":{"monitor":3,"name":"DEL-U2720Q-7XYZ",
                     "part":{"x":320,"y":180,"width":640,"height":400}},
             "kept":true},
  "captured":[],
  "captured_windows":0,
  "window_manager":"in control"}}
```

Every number is whole. What Bach cannot say is `null`. Pass over names and values that you do not know: a later Bach may add some. There is one exception. A setting with `"from":"trial"` that you do not know, show as it stands, by its `setting` and `value`, or do not offer to keep the trial. Otherwise a person keeps a change that they were never shown.

**Each monitor:**

| Name | Meaning |
|---|---|
| `id` | Its number for this interface. No other monitor gets it while Bach runs. A monitor that was unplugged and comes back gets a new one unless its serial number shows that it is the same, and so does one whose name Bach learns late. `null` for a monitor that is away and has no place |
| `place` | Its place, as `bachctl` and the numbers on the screens show it |
| `name` | What Bach calls it by its hardware. This is text from a device: do not trust it |
| `given` | The name the settings give it |
| `port` | Its socket on the computer, as in `wl_output`. `null` when it is not plugged in |
| `plugged` | Whether it is plugged in. One that is not is told while Bach holds its place or a kept change for it |
| `standing` | How it stands, see below |
| `why` | For people: what went wrong last |
| `shows` | What it shows now, and `null` when that is nothing. `mhz` is the refresh rate in thousandths of a hertz. `x` and `y` are its corner on the desktop. `mirrors` is the `id` of the monitor whose picture it shows |
| `modes` | At most 64 modes it has, the monitor's own best one first, the one it shows always among them. `more_modes` says how many were left out |
| `settings` | What is asked of it, in the words of `config.kdl`. `from` is `guess`, `file`, `kept` (with `bachctl keep`), `profile` (the screen profile in use) or `trial` |

| `standing` | Meaning |
|---|---|
| `lit` | It shows a picture |
| `setting up` | Bach is lighting it |
| `unsure` | Bach is finding out whether it is lit |
| `away` | The session is on another console or the computer goes to sleep |
| `screens off` | All screens are switched off for now; the session is locked first, unless `after-minutes` is 0 or Bach does not lock by itself |
| `switched off` | The settings switch it off |
| `lid closed` | It is the laptop's own screen, and the lid is closed |
| `unplugged` | It is not there |
| `dark` | It could not be lit; Bach tries again |
| `put aside` | It failed often; Bach tries again every few seconds |
| `no modes` | It offers no mode |
| `no pipe` | The graphics card has nothing left to drive it |
| `no room` | The graphics card cannot drive it beside the others |

At least 32 monitors with a place are told, those with a setting on trial before the others, and at most 64 without. `more_monitors` says how many were left out.

**Everything else:**

| Name | Meaning |
|---|---|
| `bach` | The Bach that runs. `version` is its version, and `commit` the commit it was built from, or `null` when the build was not told. An older Bach does not tell it |
| `main` | The [main screen](#changing-monitors), or `null` when no screen is there. `id` is the monitor that is it now. `chosen` says that naming it again would change nothing. It is `false` when nobody named one, or when this one only stands in for one that was named before it. An older Bach does not tell it |
| `trial` | The change that is put back unless someone keeps it, or `null`. `number` changes whenever what is on trial changes. `left_ms` is the time left when the line was made. `stands` says that the clock is stopped because nobody can see the screens. `clock` changes whenever the clock stops, goes on or starts again. `switches` is `null` unless the trial switches the screen profile; `from` in it is the profile before, or `null` when none was in use. **Read it before you ask "Keep these settings?"**, because no setting has `"from":"trial"` for the switch itself. An older Bach does not tell it |
| `profiles` | The [screen profiles](#screen-profiles). An older Bach does not tell it. `in_use` is the name of the one in use, also while it is on trial, and `null` when none is. `automatic` is true when none is in use because a person chose that for these monitors. `all` are those of the settings file and then the saved ones, the oldest first. `from` is `file` or `saved`. `fits` says that it is for exactly the monitors that are here. `monitors` are the names it uses for them |
| `screens` | `on`, `going off` or `off` (`bachctl screens off`, or nobody used the computer) |
| `settings` | `source` is where the settings come from: `file`, `copy` (the last ones that worked) or `built in`. `trouble` says what is wrong with the file: `unreadable`, `mistakes`, `not read`, `gone` or `null`. `mistakes` is how many it has |
| `session` | `locked` is true from the moment a lock is asked for, and stays true when the lock program goes away. It does not say that every screen shows the lock already |
| `keyboard` | The keyboard layouts, and `null` when apps get no keyboard. An older Bach does not tell it. `layouts` are those of the settings in their order, at most 4, or the usual one. `layout` and `variant` are the words of the settings, such as `us`, and `null` where the settings name none or could not be used. `name` is for people. `active` says which one is on, counted from 0, so it is `layouts[active]`. While the session is locked it is the one the password is typed in |
| `tablets` | The [drawing tablets](#drawing-tablets). An older Bach does not tell it. `all` are those that are plugged in, each with its name, which is text from a device, and the size of the part that feels the pen, in thousandths of a millimetre, or `null` for both sides when the tablet does not say it. The size is that of the tablet lying `upright`. `turned` is the way in which the tablets lie: `upright`, `right`, `upside-down` or `left`. `area` is the drawing area: `null` is the active monitor. Otherwise `name` is what Bach calls the monitor by its hardware, `monitor` is its `id`, or `null` while it has none, and `part` is the part of it, or `null` for the whole monitor. `kept` says that Bach remembers this area and this way |
| `captured` | The `id`s of the monitors that an app captures now or captured within the last second. A single picture taken by a screenshot tool counts too |
| `captured_windows` | How many single windows an app captures now or captured within the last second |
| `window_manager` | `in control`, `starting`, `waiting` (for its next start), `stopped`, `gave up`, `not configured`, `taken by hand`, `dropped` (one taken by hand went away) or `failed by hand` |

### The windows

```json
{"windows":[
  {"identifier":"9f3c61d20b7a485e0000000000000002","title":"Notes","app":"org.notes",
   "seen":{"x":0,"y":24,"width":960,"height":1056},"active":true},
  {"identifier":"9f3c61d20b7a485e0000000000000001","title":"Mail","app":"mail","seen":null,
   "active":false}],
 "more_windows":0}
```

This is for programs that let a person pick a window, such as the chooser of a screen-sharing portal, or Bach's own screenshot tool `bach-screenshot` (ADR 0630). The topmost window comes first. Windows hidden from capture are left out.

| Name | Meaning |
|---|---|
| `identifier` | The same one as in `ext_foreign_toplevel_list_v1`. No other window gets it |
| `title`, `app` | As in that list: cut at 1,024 bytes, without control characters |
| `seen` | The part of the window that is on its screen, in the desktop's units, as `x` and `y` of a monitor are. `null` when it cannot be seen: it is on a workspace out of sight or minimized, other windows cover all of it, its screen is dark or the session is locked |
| `active` | Whether it is the window that the person works in. At most one window is; none is while the session is locked |

At most 200 windows are told. `more_windows` says how many were left out.

### Changing monitors

A change is several lines, sent together:

```
change none
monitor 3 scale 1.5
monitor 5 position x=2560 y=0
apply
```

```json
{"done":{"trial":7}}
```

- **`change`** names the trial that the program saw in the state by its `number`, or `none`. When another one runs, the change is refused with `trial`. So nobody joins a trial they have not seen.
- **Between `change` and `apply`** there are at most 256 lines, each `monitor ID SETTING`. `ID` is the monitor's `id`, and the monitor must be plugged in. All must arrive within one second.
- **All lines are checked before one is carried out.** One refused line refuses the whole change.
- **`done`** says that Bach took the change, not that the monitor shows it yet. Read that in the state.
- **`trial`** in the answer is the number to keep or revert. It is `null` when nothing is on trial afterwards, because everything is back at what it was before.

| Setting | Values |
|---|---|
| `mode` | `2560x1440`, or with a refresh rate `2560x1440@59.951`. Take one that the monitor has |
| `scale` | `1`, `1.25`, `1.5`, `1.75`, `2`, `2.25`, `2.5`, `2.75` or `3` |
| `turned` | `upright`, `right`, `left` or `upside-down` |
| `flipped` | `yes` or `no` |
| `position` | `x=2560 y=0`, the top left corner on the desktop |
| `screen` | `on` or `off` |
| `mirror` | The `id` of the monitor to copy, or `none` |
| `main` | `yes`: this monitor is the main screen. Only one line of a change may say so |

**Where monitors may stand.** A monitor's size on the desktop is its mode's size divided by its scale, each side rounded to the nearest whole number, half up. For one that is `turned` to the `right` or the `left` the two sides change places. The positions that the settings give are obeyed when no two of these monitors overlap and each touches another along a side, directly or through others; a corner is not enough. Otherwise Bach obeys none of them and arranges the monitors itself. So when some have a position, a change of one monitor's mode, scale or turn should bring new positions for the others along. Only the distances between positions count: Bach puts the top left corner of the whole desktop at 0,0.

In the state, the settings use the same words, except that a mirror's `value` is the name of the copied monitor; its `id` is in `shows.mirrors` while the monitor copies it.

**The main screen** is where things go that have no better place: the workspaces of a monitor that left, and the mouse and the focus after a login. Naming one moves nothing that is there (ADR 0611). There is no `no`: to have another one, name that monitor. A monitor that has no screen of its own then, because it is switched off, shows the picture of another one or is dark under the closed lid, is refused with `setting`. What is kept is a list with the last choice first, so each of several monitors can be the main screen where it is plugged in. `main` stands among the `settings` of every monitor that somebody named, and which one of them it is now stands in `main` of the state.

**A change is on trial for 15 seconds.** After that Bach puts it back, also when the program that made it is gone.

- `keep 7` keeps what is on trial and `revert 7` puts it back at once. Both answer `{"done":{}}`, and are refused with `trial` when 7 is not what is on trial now.
- A change made during a trial joins it, and the trial gets its full time again. It gets a new number when that changes what is on trial. Asking again for what is on trial already leaves the number as it is; only `clock` changes then. The same trial can also be changed by `bachctl` and by screen tools. So watch the state while you ask "Keep these settings?", and show again what has changed.
- All this works while the session is locked too.

### Screen profiles

A profile holds the settings of a set of monitors. Bach uses it when exactly these monitors are here (ADR 0560). Some stand in `config.kdl`; others are saved with these requests, and Bach keeps them itself (ADR 0561). When several fit, Bach takes the one last picked for these monitors, else the first in `all` that fits.

| Request | What it does |
|---|---|
| `profile use TRIAL "NAME"` | Uses this profile, on trial for 15 seconds. `TRIAL` is as in `change`: the `number` of the trial the program saw, or `none`. That trial is put back first |
| `profile automatic TRIAL` | The same, but uses no profile: Bach arranges the monitors as without one |
| `profile save "NAME"` | Saves the screens as they are now as a new profile and uses it |
| `profile rename "NAME" "NEW NAME"` | Gives a saved profile another name |
| `profile delete "NAME"` | Deletes a saved profile. When it is in use, Bach takes another one that fits, or none |
| `profile show "NAME"` | Tells the profile as text for `config.kdl` |

Names stand in quotes. A name has 1 to 32 letters or digits of any script, spaces, `.`, `_`, `+` and `-`, with no space at either end and no `-` at the beginning. Leave that check to Bach and show what it refuses.

`use` and `automatic` answer like a change, with the number of the trial. It is `null` when nothing is on trial afterwards, because that profile was in use already. `save`, `rename` and `delete` answer `{"done":{}}`; they are refused with `trial` while anything is on trial. `show` answers:

```json
{"done":{"profile":"profile \"Desk\" {\n    output \"DEL-U2720Q-7XYZ\" {\n        scale 1.5\n    }\n}\n"}}
```

- **`keep` and `revert`** work as for every trial. A change made during a switch joins it. `keep` then keeps both, and `revert` brings back the profile from before.
- **What is kept while a profile is in use changes that profile.** A saved one is saved anew. For one of the file, the change holds on top of it until the file is saved or Bach starts again.
- **The trial ends by itself when the monitors change** and Bach picks anew.

### Drawing tablets

A pen on a drawing tablet draws on one part of the screens, the drawing area. By itself this is the active monitor, the one on which a launcher opens (ADR 0730). These requests choose another one (ADR 0731), and say which way the tablet lies (ADR 0735):

| Request | What it does |
|---|---|
| `tablet area 3` | The tablet draws on the whole monitor with this `id`, whichever one is active |
| `tablet area 3 x=320 y=180 width=640 height=400` | The tablet draws on this part of the monitor, in the desktop's units, counted from the monitor's top left corner |
| `tablet area active` | The tablet draws on the active monitor again |
| `tablet turned right` | The tablet lies on its side: its own upper edge points to the right. The other words are `left`, `upside-down`, and `upright` for a tablet that is not turned |
| `tablet keep` | Bach remembers the drawing area and the way the tablet lies as they are now, also after a restart |
| `tablet revert` | Goes back to what Bach remembers |

All answer `{"done":{}}`. A part is refused with `setting` unless it lies wholly on its monitor and the monitor is on the desktop.

- **Both count at once,** so a person can try them before they are kept. Only a stroke that has begun goes on as it began. What nobody keeps or reverts stays until Bach ends.
- **What a person draws keeps its proportions.** To use the whole tablet, give the area the proportions of `width_um` and `height_um`, and of `height_um` and `width_um` while the tablet lies to the `right` or to the `left`. With any other shape, a strip along two edges of the tablet does nothing.
- **When the monitor is not there,** or another one has the same hardware name, the tablet draws on the active monitor until that is over. When the monitor's size on the desktop changes, the area keeps its share of it, and the state tells the new numbers.
- **A part turns with the tablet.** When the tablet goes onto one of its sides, or back, the part turns around its middle. It gets smaller where the monitor has no room for it. The state tells the new numbers.
- There is one drawing area for all tablets, and all of them lie the same way.

`bach-tablet`, the frame over the screens with which a person chooses the area and turns the tablet, needs no other requests than these, the state and [the windows](#the-windows) (ADR 0732).

### Logging out

With these a menu logs a person out and lets every app save first (ADR 0670), as Bach's own menu `bach-logout` does (ADR 0671). The program does the waiting: when it goes away, nothing more happens and the session stays.

| Request | What it does |
|---|---|
| `logout ask` | Asks every window to close, as the key for closing does, and answers with the windows that are open now. An app may ask its person about unsaved work. Send it once |
| `logout open` | Answers with the windows that are still open. For a menu that shows them |
| `logout show 4` | Brings the open window with that number up and gives it the keyboard, or asks the window manager to, and answers with the windows that are still open. A number that is not open does nothing |
| `logout end` | Ends Bach when no window is open, and answers `{"done":{}}` before that. Otherwise it answers with the windows that are open, such as a question about unsaved work, and nothing ends |
| `logout end anyway` | Ends Bach at once, whatever is open, and answers the same. What is not saved is lost |

All of them are refused with `locked` while the session is locked.

```json
{"open":[{"window":4,"title":"notes.md","app":"edit"}],"more_open":0}
```

Windows out of sight count too, and those hidden from capture. `window` is a number that no other window of this run gets. `title` and `app` are as in [the windows](#the-windows). At most 200 are told; `more_open` says how many were left out.

`bachctl logout` uses these. It waits for a minute; when an app is still open then, it names it, ends with a failure, and the person stays logged in. With `--anyway` it waits 10 seconds and then ends Bach. From a terminal it goes on in the background, because the terminal is asked to close too.

### In a script

`bachctl state` prints the state as one line and deals with the first line itself:

```sh
bachctl state | jq -r '.state.monitors[] | select(.standing == "lit") | .port'
```

`bachctl watch` prints such a line at once and another after each change. It ends when nobody reads its output any more, and with a failure when Bach goes away:

```sh
bachctl watch | jq --unbuffered -r '.state.session.locked'
```

A bar that shows the keyboard layout, here as a module of waybar:

```jsonc
"custom/layout": {
  "exec": "bachctl watch | jq --unbuffered -c '.state.keyboard | if . then .layouts[.active] | {text: (.layout // .name // \"\"), tooltip: (.name // \"\")} else {text: \"\"} end'",
  "return-type": "json",
  "escape": true,
  "restart-interval": 2
}
```

With `--version N` both ask for another version. Without it the version is always 1, also when Bach speaks newer ones. When Bach does not speak the version, `bachctl` prints nothing, says why on standard error and ends with a failure.

## Versions

`bach`, `bachctl`, `bach-wm`, `bach-wm-autoname`, `bach-guard`, `bach-lock`, `bach-login`, `bach-logout`, `bach-power`, `bach-screenshot`, `bach-settings`, `bach-tablet`, `bach-theme` and `bach-crab` answer `--version` when that is their only argument, and end with success. The answer needs no running Bach:

```
bach 0.1.0
built from commit 1882da3ad6399315181b9e09d4f8d8dbd565b809
```

The first line is the program's name, one space and the version, and stays so. The other line is for people. All of Bach's programs have one version, and only those of one build belong together. After an update the programs that run are the old ones until the next login; `bachctl` and `bach-wm msg` say so when one of those refuses something (ADR 0551). `bachctl state --version N` is something else: there `N` is the version of `bach-control`.

## Environment variables

The window manager and the emergency terminal, and so every program they start, are told:

| Variable | Value | Meaning |
|---|---|---|
| `WAYLAND_DISPLAY` | such as `wayland-1` | Bach's Wayland socket in `$XDG_RUNTIME_DIR` |
| `DISPLAY` | such as `:1` | Bach's address for X11 apps. Not there when X11 apps cannot run |
| `BACH_SOCKET` | such as `/run/user/1000/bach-wayland-1.sock` | The control socket. Not there when Bach has none |
| `XDG_SESSION_TYPE` | `wayland` | The kind of session |
| `XDG_CURRENT_DESKTOP` | `Bach` | The desktop, by which portals choose their settings |
| `ELECTRON_OZONE_PLATFORM_HINT` | `auto` | Has older Electron apps use Wayland |
| `QT_QPA_PLATFORMTHEME` | `gtk3` | Has Qt 6 apps take dark or light, icons and font from GTK's settings. When it is set before Bach starts, that value stays (ADR 0647) |

Bach's own login tells the session it starts `BACH_LOGIN_SLEPT`, how long the machine had slept in all when the login asked for the name, in milliseconds. Bach reads it at its start and tells it to no program (ADR 0606). That is **private**.

A window manager is also told `WAYLAND_SOCKET`, its own connection. A program run with `bachctl wm take` is told the same. `bach-wm` tells D-Bus and systemd too, so the programs they start know these variables except `ELECTRON_OZONE_PLATFORM_HINT` and `QT_QPA_PLATFORMTHEME`; there `BACH_SOCKET` can be empty.

Neither `bach --tty` nor `bach --login` listens to `WAYLAND_DEBUG`, which would write each key into the log, nor passes it on to anybody (ADR 0457). To watch what one app says, set it for that app: `WAYLAND_DEBUG=1 kitty`.

The helper for X11 apps, `xwayland-satellite`, is started in another way: with a Wayland socket of its own, no `DISPLAY` and no `BACH_SOCKET`. That holds for Bach's own build and for the installed one; the variable `XWLS_ONE_SIZE` does something only in Bach's own (ADR 0256, 0260, 0277). On that socket, and nowhere else, Bach offers the global `bach_x11_v1`, with which it asks the helper to end a single X11 app (ADR 0541). That is **private**.
