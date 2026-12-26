# 0559: The desktop is a package of settings

Status: Accepted. Builds the first part of step 8 of RFC 0054. Adds to 0552 and 0556.

## Context

`bach` alone gives windows, workspaces and keys. A bar, a launcher, notifications and a wallpaper are other people's programs, and each needs settings that fit together. RFC 0054 settled that a package `bach-desktop` brings these settings and depends on the programs, and which programs these are. The look of the desktop was settled with pictures.

What was left open is how the parts are started, which program asks for an administrator's password, and what the package needs besides the programs that one sees.

## Decision

**Everything starts from one file, `/etc/xdg/bach/wm.kdl`.** It is the default for everybody without a `wm.kdl` of their own (ADR 0556). Each program is started with the path of its settings in `/usr/share/bach/desktop`, so nobody's own settings of Waybar, mako or fuzzel are read, and none are touched. kitty is the exception: our file ends by including the person's own, from the folder in which kitty itself would look, because people carry their terminal's settings from one computer to the next.

**Only `wm.kdl` is a file for administrators.** `pacman` keeps their changes to it and puts a new one beside it. The files in `/usr/share` come anew with each update. `wm.kdl` and the bar's file say at their top how to have one's own.

**`mate-polkit` asks for the administrator's password.** Apps such as a disk tool ask polkit, and polkit needs a program in the session that shows the question. Four are in Arch:

| Program | For | Against |
|---|---|---|
| `mate-polkit` | Maintained, small, uses GTK 3, which Waybar brings already | Brings `accountsservice` |
| `polkit-gnome` | The smallest | Its authors gave it up years ago |
| `lxqt-policykit` | Maintained | Brings Qt and parts of LXQt |
| `hyprpolkitagent` | Looks modern | Brings Qt and nine libraries of Hyprland |

**Apps have sound.** Browsers and most apps speak to PulseAudio. On an Arch that never had a desktop nothing answers them, and they would be silent. So the package needs `pipewire-pulse`. Whoever has PulseAudio is asked by `pacman` whether PipeWire may take its place. We do not support both: the bar and the volume keys speak to PipeWire, and with PulseAudio they would change a volume that nobody hears.

**Apps are dark too, as the desktop is.** Without a word from us the window that asks for the password was white in a dark desktop. The package says for the desktop named `Bach` alone that apps should be dark, in a file that GLib reads as the default of its settings, and brings `adw-gtk-theme` for GTK 3. Whoever has chosen a look keeps it, and in GNOME on the same computer nothing changes.

**The font of the look comes along.** Manrope is not in Arch. The package puts our copy into `/usr/share/fonts/bach` with its licence.

**The list of keys is a small script with fuzzel.** It shows itself at the first login of each person and notes that in their state folder, `bach-desktop/keys-shown`. `Super+F1` brings it back. A test compares it with the keys that the file binds.

**`bachctl doctor` warns** when `bach-desktop` is installed and the person's own `wm.kdl` starts no bar, and shows the line to add. It takes a bar for there when a known bar runs, or when one is named in any command that `wm.kdl` starts, also in a shell command.

**The trial in the virtual computer has two more cases.** `desktop` logs in without settings and uses each part: the list of keys, the launcher, a terminal, the question for a password, an X11 app, the volume, a notification, and the bar when the plug-in is gone. Then it does the same with a `wm.kdl` of the person's own. `update` puts the next version in while the desktop runs.

## Consequences

- Whoever wants another bar, launcher or notification program writes a `wm.kdl` of their own, and then our files do not count at all. There is no half-way.
- The network shows in the bar but cannot be changed from there. Which program does that depends on what the installer of the computer chose, so the package leaves it to the person.
- `bach-desktop` does not bring Bach's own login screen yet. The package `bach-login` is step 7, which waits for `bachctl login`, and `bach-desktop` will then need it. Until that, a person chooses "Bach" in the login they have, or types `bach --tty` at a console.
- The lock by time is the third part of step 5 and does not come with this package.

## In plain words

If you install `bach-desktop` and choose "Bach" at the login, you get a whole desktop: a bar, a launcher on `Super+d`, notifications, a wallpaper, sound, and a window that asks for the administrator's password. You write no file.

If you have settings of your own, they stay as they are and ours do not count. Then you see no bar of ours, and `bachctl doctor` tells you the line that would bring it.
