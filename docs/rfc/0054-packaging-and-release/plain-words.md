# RFC 0054 in plain words: packaging and release

## What this is about

Today only its author can use Bach, from a folder with the source. This RFC says how it becomes something that other people install with one command, on Arch Linux first. Nothing of it is built yet.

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

The command sets up our own login only. Another lock or login is named in settings files, as the guides will say.

## The first login

You install `bach-desktop`, choose "Bach" at the login screen, and there is a desktop: one bar at the top, i3's keys, a launcher on `Super+d`, and a short list of the most important keys.

No file is written into your home folder. The default settings lie in `/etc/xdg/bach/wm.kdl`. When you want something else, you run `bach-wm own-settings`. It puts a copy into your own folder, and you change that. From then on only your file counts.

Whoever has such a file already sees no change.

One thing in Bach itself changes: without a line that names a window manager it starts ours. Today it shows a number on each screen and nothing else.

## Updates

An update replaces files while you work. Today that can go wrong: if the window manager crashes after it, the new one starts under the old Bach, and the two may not understand each other.

So Bach keeps its own window manager open from the start, as it already does with the lock. What was running stays the old version until you log out. The next login has the new one. In the rare case that an update would take away something the running session needs, `pacman` changes nothing and asks you to log out first. The same goes for removing Bach while it runs.

## The name and the version

The program is called `bach`, so tools that show the window manager say "bach" and not "bach-core". Every program can say its version. The first is 0.1.0, and everything before 1.0 is the beta.

## Does it work with the programs of other people?

Trying that once is not enough, because Arch changes every day. A test installs everything on a fresh Arch each week and before each release, starts the desktop and checks the bar, the launcher, a notification and an X11 app. When a new Waybar breaks our bar, we hear it from the test.

## How it gets to people

The maintainer builds the packages and signs them on their own computer, with a key that never leaves it. So nobody can change a package after that. GitHub, which hands out the source, has to be trusted for now. They lie on a GitHub release page, and people add that page to `pacman` once. After that Bach is updated with the rest of the system.

Where Bach becomes public is still open, and most of the work does not wait for it.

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

Locking by itself comes only once the lock has had its last review, and only for accounts of this computer that have a password. For others, such as company accounts, our lock might not be able to check it.

Still open is whether the package name `bach` is free.
