# RFC 0054 in plain words: packaging and release

## What this is about

Bach is available as packages for Arch Linux. The [installation guide](../../install.md) also covers building from source on other distributions. This RFC explains how packaging and updates work.

## The packages

**`bach`** has all our programs in it: the compositor, the window manager, the lock, the settings window and the rest. They are built together and belong together. You still choose another lock or window manager in the settings if you want one.

**`bach-desktop`** has no program in it. It has settings that make a complete desktop, and it tells Arch which other programs to install with it: Waybar, a terminal, a launcher, notifications, a wallpaper.

**`bach-login`** has our login screen. `bach-desktop` brings it along, but it stays switched off until you say so. It is apart because a login screen is for the whole computer, not only for Bach.

So we do not ship Waybar. Arch does, and keeps it up to date. We only bring a settings file for it, with our workspace widget in the bar. Bach starts Waybar with that file, and your own Waybar settings are never read or changed. If you want our widget in your own bar, you add two lines to it. Its colours, font and icons can be changed already; its corners, spacing and sizes will be too.

If you have your own bar and launcher, you install only `bach`.

## The login

Installing Bach changes nothing about how your computer starts. "Bach" stands in the list of the login you have.

To use our login screen you run `sudo bachctl login setup gui`, or `tui` for a plain text login. It tries your password with our login, so that nobody is locked out. Then it says what it will do: write greetd's settings, keep a copy of the old ones, turn the old login off and ours on. Then it asks, and only after your yes it acts. You can change between the two at any time. No command goes back; the guide says how to choose another login by hand. While our login is in use, `pacman` refuses to remove Bach.

On a computer with nothing but Arch, you install `bach-desktop`, run that one command, restart, and have a complete desktop.

The setup command configures Bach’s own login. Choose a replacement lock or login program in the settings files.

## The first login

You install `bach-desktop`, choose "Bach" at the login screen, and there is a desktop: one bar at the top, i3's keys, a launcher on `Super+d`, and a short list of the most important keys.

No file is written into your home folder. The default settings lie in `/etc/xdg/bach/wm.kdl`. When you want something else, you run `bach-wm own-settings`. It puts a copy into your own folder, and you change that. From then on only your file counts.

Whoever has such a file already sees no change.

If you leave out the window manager setting, Bach starts `bach-wm` (ADR 0555).

## Updates

An update can replace the window manager while the compositor is running. A restart must keep the two on compatible versions (ADR 0551).

So Bach keeps its own window manager open from the start, as it already does with the lock. What was running stays the old version until you log out. The next login has the new one. In the rare case that an update would take away something the running session needs, `pacman` changes nothing and asks you to log out first. The same goes for removing Bach while it runs.

## The name and the version

The program is called `bach`, so tools that show the window manager say "bach" and not "bach-core". Every program can say its version. The first is 0.1.0, and everything before the beta is the public alpha.

## Does it work with the programs of other people?

The release plan calls for testing a fresh Arch installation each week and before release. The checks cover the bar, launcher, notifications and an X11 app.

## How it gets to people

The maintainer signs packages locally and publishes them on [GitHub Releases](https://github.com/bachwm/bach/releases). After you configure the repository and trust the signing key, `pacman` checks package signatures and updates Bach with the rest of the system. The build still relies on GitHub for the source.

## The order of work

1. The name `bach` and the version.
2. Updates that do not disturb a running session.
3. The package `bach`.
4. A laptop in daily use runs the package.
5. A first start without any settings.
6. The settings for the look of the workspace widget.
7. The package of the login screen.
8. The desktop package.
9. The signed repository.

## What is decided and what is open

Decided are the packages and the login command, `bach-wm` as the window manager when the settings name none, locking after five minutes, the programs of the desktop and its look, and the way of updates and signing.

With no lock block, Bach enables automatic locking only for a local account with a password. Run `bachctl status` to check whether it is enabled. See the [configuration template](../../../share/bach/templates/config.kdl) for explicit settings.

Arch uses the package name `bach` (ADR 0582). Check availability separately when packaging for another distribution.
