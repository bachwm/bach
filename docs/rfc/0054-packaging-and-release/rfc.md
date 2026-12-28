# RFC 0054: Packaging and release

## Status

Accepted, and being built step by step. Steps 1 to 3 and 5 to 7, the first part of step 8, and step 9 of the [plan](#implementation-plan) are built (ADR 0461, 0550 to 0559, 0582, 0586). See the [release guide](../../release.md) for publication steps. [`plain-words.md`](plain-words.md) is the short version and is reviewed with it. Each step of the plan brings its own ADR.

This much is decided:

- Arch Linux comes first. Bach has a signed package repository of its own, with GitHub's release pages as the place for its files, and the maintainer signs on their own computer.
- Bach has to work right after it is installed. Waybar is not ours to ship. The setup of whoever develops Bach must not become everybody's default.
- The program that shows as the window manager is called `bach`, not `bach-core`.
- `bach-desktop` brings the login screen along, switched off. A person turns it on with `sudo bachctl login setup gui` or `tui`, which first says exactly what it will do and asks. It is a simple setup: a short look at the computer, one statement of what will happen, and then it is done. It does not study a login that was there before, and there is no command that takes it back. It sets up our own login only. Another lock or login is a matter of guides and settings files.
- Settings that name no window manager mean `bach-wm`. Bach locks by itself after 5 minutes.
- The desktop brings Waybar, kitty, fuzzel, mako and swaybg. Pictures settled its look.
- Nobody's own Waybar settings are touched, and our widget for the workspaces can be made to fit the style of any bar.

Everything else here is a proposal.

It changes these earlier decisions, each to be replaced by the ADR of the step that builds it:

- **ADR 0198 and 0350.** Settings without a `window-manager` line mean that no window manager runs. They would mean `bach-wm`.
- **ADR 0198 and 0256, 0257.** Bach found `bach-wm` and its own `xwayland-satellite` through `PATH` at each start or at Bach's start. It opens them once, beside itself, as it does with `bach-lock` (ADR 0450, 0551).
- **ADR 0580** leaves open whether a first start copies a settings file. The answer is no.

## Summary

Bach becomes three packages. **`bach`** holds every program of ours except the drawn login screen, built together. **`bach-login`** holds that login screen. **`bach-desktop`** holds no program: it brings settings that make a complete desktop, and it depends on `bach`, `bach-login`, Waybar and the other programs such a desktop needs, which come from Arch itself.

Whoever installs `bach-desktop` logs in and has a bar, a launcher, a terminal, notifications and a wallpaper, without writing a file. Whoever installs only `bach` gets windows, workspaces and keys, and picks the rest. No package ever writes into a person's own folders, and none changes how the computer starts. A command does that, when a person asks for it.

An update never disturbs the session that runs. The new version counts from the next login.

## Problem statement

Today Bach runs from a source folder. `scripts/hands-on.sh --tty` builds it, links some files into the person's own folders and tells them to copy others by hand. Only its author can use it that way. In detail:

- **Files.** Ten programs, one plug-in and six kinds of data files have to land in the right places. Two of the programs, the guard and the lock, must lie beside the compositor (ADR 0389, 0450). Without the PAM file no lock opens.
- **First start.** Without a settings file Bach shows the number of each screen and starts nothing. A person who logs in for the first time sees a test picture and no way to do anything.
- **Updates.** Bach, `bach-wm`, `bachctl`, the guard and `xwayland-satellite` count on being the same build (ADR 0105, 0238, 0257, 0388). A package manager replaces the files while Bach runs. If `bach-wm` then crashes, Bach starts the new one, which may speak another form of `bach-wm-v1`. Bach gives up after five short runs, and a harmless update has cost the person their window manager.
- **No version.** Every crate is `0.0.0` and no program can say which one it is, so a bug report cannot either.
- **Untried combinations.** Bach was tried with the programs its author uses. Nobody has checked it with the versions that a fresh Arch installs.

## Goals

- Installing one package gives a working desktop at the next login, on a computer that has never seen Bach.
- One command updates it, and one removes it. A running session survives both.
- Bach is always tried with the versions of other programs that people really get, again and again and not once.
- Each program says its version.
- What we give away meets the licences of Bach and of everything built into it.

## Non-goals

- Packages for other distributions. Nothing here may make them harder; a section below looks ahead.
- Deciding when Bach becomes public, where bug reports go or who gets the public alpha.
- Shipping, copying or changing Waybar, or anyone else's program except `xwayland-satellite`, of which Bach already builds its own.
- Building the login screen and its commands, which RFC 0055 does. This RFC says which package holds what, and what a new user meets.
- Commands that set up locks, logins or bars of other people.
- An installer, a settings program for the whole desktop, or automatic updates.
- Crash reports, the user guide and the website, which are separate items of the public alpha. The package only has to leave room for them.

## Existing implementations and prior art

- **niri** on Arch is one package. Waybar, fuzzel, mako and the others are optional dependencies, which `pacman` lists and does not install. A person who misses that list starts with an empty screen and has to know which key opens what.
- **sway** reads `/etc/sway/config` when the person has no file. The advice is to copy it and change the copy. Its default file can name a bar and a terminal without writing into anyone's home folder.
- **GNOME and KDE** use packages or groups that pull in a whole desktop. The desktop is complete, and nobody has to assemble it.
- **Distributions that ship a ready Hyprland** usually copy a set of files into the home folder. Those copies then never hear of improvements, and updates have to guess what the person changed.

This RFC takes the separate package from the big desktops and the settings file outside the home folder from sway.

## Proposed architecture

### The packages

| Package | What it holds | What it needs |
|---|---|---|
| `bach` | All programs of ours, the plug-in for Waybar, our `xwayland-satellite`, icons, templates, the session entry, the PAM file, the portal files, licences | Only the libraries that these programs load, and PAM |
| `bach-login` | The program of the drawn login screen | `bach` of the same version, greetd |
| `bach-desktop` | The default settings, the bar's look, a wallpaper of our own | `bach` and `bach-login` of the same version, and the programs of the table below |
| `bach-debug` | What a crash report needs to name the lines of code. `makepkg` makes it | `bach` of the same version |

**Why our programs are not split up.** Most count on the same build. Someone who prefers another window manager, lock or settings window names it in the settings, and ours then lies unused on the disk. All of them together are 47 MB today. Splitting would save a part of that and would allow combinations that nobody has tried.

**Why the desktop is a package of its own.** Two kinds of people install Bach. One wants a desktop. The other has their own bar and launcher and would be annoyed by four programs they never asked for. Optional dependencies serve only the second kind.

**Why the login screen is a package of its own.** It does not belong to one person's session. It runs before anyone logs in, for every user of the computer, also for those who then start KDE or GNOME. Whoever installs only the compositor has not asked for that.

**The text login needs no package more.** It is the guard with a front of text (ADR 0590). The script that greetd starts (ADR 0593) and the PAM file of the login lie in `bach` too, because both logins need them. They do nothing until greetd is told to use them, so for `bach` greetd is an optional dependency.

### Where files go

| What | Where |
|---|---|
| `bach`, `bachctl`, `bach-wm`, `bach-wm-autoname`, `bach-guard`, `bach-lock`, `bach-power`, `bach-settings`, `bach-crab`, `bach-xwayland-satellite` | `/usr/bin` |
| The plug-in `libbach_map.so` | `/usr/lib/bach/` |
| `share/login/bach-login-start`, and from `bach-login` the program `bach-login` | `/usr/bin`, since the script runs what lies beside it |
| `share/bach/icons`, `share/bach/templates` | `/usr/share/bach/` |
| `widget.jsonc`, which describes our widget to Waybar and is new | `/usr/share/bach/waybar/` |
| `share/applications/bach-settings.desktop` | `/usr/share/applications/` |
| The session entry `bach.desktop`, which is new | `/usr/share/wayland-sessions/` |
| `share/pam.d/bach-lock` | `/usr/lib/pam.d/` |
| `share/pam.d/arch/bach-login` | `/etc/pam.d/` |
| `share/xdg-desktop-portal/bach-portals.conf` | `/usr/share/xdg-desktop-portal/` |
| `share/xdg-desktop-portal-wlr/Bach` | `/etc/xdg/xdg-desktop-portal-wlr/` |
| Licences | `/usr/share/licenses/bach/` |
| From `bach-desktop`: `wm.kdl` | `/etc/xdg/bach/` |
| From `bach-desktop`: the settings of the bar and the other programs, the wallpaper, the list of keys | `/usr/share/bach/desktop/` |
| From `bach-desktop`: the font Manrope | `/usr/share/fonts/bach/` |
| From `bach-desktop`: the word that apps are dark in Bach | `/usr/share/glib-2.0/schemas/` |

All programs lie in one folder because the guard and the lock have to lie beside the compositor. A hidden folder with links would serve as well, but greetd has to call the guard by name, and one folder is easier to understand.

The PAM file goes to `/usr/lib/pam.d`, not `/etc/pam.d`. The guard looks in both, `/etc/pam.d` first (ADR 0387). So an administrator's own file wins and no update touches it. It also means that `pacman` does not refuse the package on a computer where the file was once copied to `/etc/pam.d` by hand.

No package brings an `/etc/bach/login.kdl` (ADR 0595). The login works without one, and its template lies with the others.

Not packaged: `bach-wlcs`, `bach-test`, `xtask`, the hardware helper and `scripts/`.

### The program is called `bach`

The compositor's program becomes `bach`. The crate stays `bach-core`, because ADRs and the code speak of it everywhere and nobody outside sees it. The session entry runs `bach --tty` and names the desktop `Bach`, as Bach tells its programs already (ADR 0243). Tests, scripts, the script of the login and `bachctl doctor` follow. No second name is kept: nobody but its author has the old one.

### Versions

All crates share one version, `0.1.0` for the first package. Everything before the beta is the public alpha (ADR 0709). The middle number grows with each release that has something new, the last one with fixes only.

- Every program answers `--version`, as its only argument, with its name, the version and the commit it was built from. `bachctl state --version N` keeps its meaning: there it is the version of the state's form.
- `bachctl status` says the version of the Bach that runs. The black box records it at each start.
- `bachctl doctor` names both when the installed one is another. It notices that already, without a number.

A build from an archive has no git to ask. The recipe hands the commit over, and a build that is told none says so.

### An update never touches the session that runs

**Bach keeps the programs it depends on.** When it starts, its starter opens `bach-wm` and `bach-xwayland-satellite` beside it, as it opens `bach-lock` today, and starts these open files later. Replacing a file on the disk changes nothing for a file that is already open. So a `bach-wm` that crashes after the update comes back as the same build.

- This holds for `window-manager "bach-wm"`, written without a folder. A path with a folder in it is run as it stands, and so is any other window manager. `bachctl wm take` goes on running what it is given, so a developer can still try a new build in a running session.
- `bach-wm` starts itself once more, through systemd, to keep `graphical-session.target` active (ADR 0265). It asks the kernel for its own path, and that answer is wrong once the file was replaced. The ADR of this step has to give it a path that lasts.
- An open file, not a sealed copy, is enough here. The guard is sealed because its word opens the session (ADR 0389). `bach-wm` decides nothing of that kind.

- `bachctl doctor` advises `bachctl wm restart` today when only `bach-wm` was replaced. For an installed Bach the advice becomes to log in again, since a restart would bring the old one.

**A library that goes away stops the update, not the session.** An open program still asks for its libraries by name each time it is started. When an update takes away the form of a library that the old lock, guard, `bach-wm` or `xwayland-satellite` needs, that program cannot start any more, and a locked session could no longer be opened. So `bach` brings a hook for `pacman`. It runs before anything is changed, and only when such a library file would disappear or `bach` itself would be removed. While a session of the installed Bach runs, it refuses and says to log out and repeat the command from a console. What counts is what the programs of the running session need, not those on the disk: after a first update these can be other ones, and a second update could then take away what only the old session still uses. When the hook cannot find out, it refuses. All other updates go through.

**The default settings stay those of the login too.** At a login, which `bach-wm` tells from a restart already (ADR 0275), it puts a copy of the default `wm.kdl` into the runtime folder, under the name of this Bach's socket and in place of any older one. It does so also when the person has a file of their own, and it notes when there is no default at all. For the rest of the session the copy is the default, for a `bach-wm` that was started again as well. So a new package changes no key in the middle of the work, and the old program never gets a line it does not know.

**Commands from the new version meet the old Bach.** `bachctl` and `bach-wm msg` are started by hand or by a bar, so they are new at once. Where the running one does not understand them, they must say "Bach was updated, log in again", not show a broken answer. `bachctl lock` and the lock key must work in any case: the request `lock` never changes its form.

**The package itself stops, restarts and ends nothing.** After an update it prints one line, that the new version counts from the next login.

### The login

**Installing changes no login.** The session entry puts "Bach" into the list that GDM, SDDM and others show, and a person can stay with the login they have. Bach was started from greetd so far. GDM and SDDM are tried before the written steps name them (P.19).

**A package cannot ask.** Packages on Arch are expected to install without questions, since many are installed by scripts. So the packages print two lines at the first installation: that "Bach" can be chosen at the login screen, and that `sudo bachctl login setup gui` turns our own on. `bach` alone prints the same and says that `gui` needs the package `bach-login`.

**The command says what it will do, and asks.** RFC 0055 builds it and settles its words. On a computer with SDDM it could look like this:

```
$ sudo bachctl login setup gui

Password of anna, to try it with Bach's login:
It works.

This makes Bach's login screen the login of this computer. It will:
  1. write /etc/greetd/config.toml, and keep a copy of the old one beside it
  2. turn sddm.service off and greetd.service on

It counts from the next start of the computer.

Proceed? [Y/n]
```

- **It is a simple setup.** It looks whether what our login needs is there, and whether the files that greetd will start as root belong to root, so that nobody else can put a false login in their place. What was there before is not studied.
- **It tries the password first.** An account from a company's directory can work with GDM and not with ours, and then nobody could log in any more. When our login says no, nothing is changed.
- **`gui` and `tui` can be changed at any time.** `gui` is the drawn login, with the text login behind it when it cannot start. `tui` is the text login alone (ADR 0593).
- **There is no command that goes back.** The login from before stays installed, and `sudo systemctl enable --force sddm`, for example, chooses it again. The guide says so.
- **Two things end with the change:** sessions of X11 are not offered, because our login starts Wayland sessions only (ADR 0590), and an automatic login in greetd's old settings is gone.

**On a bare Arch,** with a console and nothing else, this is the whole way, once our repository is entered. Arch installs no `sudo` by itself; without it the same commands are run as root, who names the account to try.

```
sudo pacman -S bach-desktop
sudo bachctl login setup gui
reboot
```

**What is in use cannot be removed.** The hook of the section above also refuses to remove `bach` while greetd is the login of this computer and its settings name our script. It says how to choose another login first. `bach-login` can go at any time, since the text login then takes its place (ADR 0557).

### The first start

**Settings without a `window-manager` line mean `bach-wm`.** This also holds when there is no file at all. `window-manager none` says that no window manager is wanted. Otherwise a person who writes a `config.kdl` only to set a monitor's scale would lose their windows. Safe mode goes on starting none, and the tests that want none say so. The template changes with it.

**`bach-wm` reads `/etc/xdg/bach/wm.kdl` when the person has no `wm.kdl` of their own.** More exactly, it looks in the folders of `XDG_CONFIG_DIRS`, which is `/etc/xdg` when unset. The first file found counts, whole. Files are never mixed, so what a person reads is what they get. When neither is there, the built-in settings count, as today.

The person's own file wins from the moment it exists, and the default counts again when it is gone. `bach-wm` therefore looks for the person's file also while it goes by the default. As always, a saved file changes keys and looks at once, but starts and ends no program (ADR 0275): another bar comes with the next login.

To change the desktop, a person runs `bach-wm own-settings`. It copies the default file to the place where `bach-wm` looks for theirs, wherever `XDG_CONFIG_HOME` puts that, makes the folder, and says the path. When there is a file already, it changes nothing and says so.

**The price of whole files** is that a person who starts from an empty `wm.kdl` has no bar. `bachctl doctor` says so when `bach-desktop` is installed and the person's file starts no bar, and shows the one line to add. It never advises to copy over a file that is there. `bach-wm msg settings` and the doctor name the file that counts.

**`config.kdl` gets no such default.** What it holds depends on the computer, and Bach guesses well without it.

**Nothing is copied into the home folder unasked.** A copy would stop hearing of improvements, and a later update could not tell what the person changed.

### The default desktop

These are settings in the file of `bach-desktop`. They are not new built-in values of `bach-wm`. So a person with a `wm.kdl` of their own sees no change.

- One bar at the top of each monitor: the workspaces on the left, the title of the window in the middle, and tray, network, sound, battery, keyboard layout and clock on the right. No monitor is named anywhere.
- i3's keys with Super, which `bach-wm` has by itself, and `Super+d` for the launcher, which it does not. The keys for volume, brightness and media work, also on a locked screen.
- Clicking a window gives it the keyboard. The built-in way, where it follows the mouse, surprises people who do not know it.
- Small gaps, and Bach's own dark colours.
- The session locks after 5 minutes without use, for accounts whose password the lock can check (below). `bach-power` runs and warns about the battery.
- At the first login a short list of the most important keys, which `Super+F1` brings back.

The lock is the one item that belongs in `config.kdl`, which has no default file. So Bach has to know by itself that it should lock. A default `config.kdl` beside the default `wm.kdl` would not do: it would be lost with the first monitor setting a person writes. The lock gets its last review before this is switched on.

**Bach locks unasked only where it knows of nothing that would keep the password from opening it.** Our PAM file checks passwords of accounts of this computer. Someone who logs in through a company's directory, with `systemd-homed` or without any password would be locked out. The guard's look (ADR 0451) finds missing files, but it cannot tell that. So without a `lock` line Bach locks by itself only when it also knows that the account is one of this computer and has a password. When it does not know, it does not lock, and `bachctl status` and the doctor say why. It does not lock either when the guard's look finds trouble or cannot tell.

This is no promise that the next password is taken. After many wrong tries PAM blocks an account for a while, or until an administrator lifts that, and the lock then stays shut like every other login of that account. Whoever writes a `lock` block decides all this themselves. ADR 0461 says how Bach finds out, and `lock none` switches it off.

Pictures of all this were approved. The lock screen, which the third part of step 5 switches on, was shown and approved on its own before (ADR 0396).

**The names are settled, not the look.** So are the 5 minutes, `bach-wm` without a line and the programs. kitty is the terminal because it is in daily use in Bach; `terminal "wezterm"` changes it. mako shows notifications and no more, and who wants a list of past ones takes swaync.

**Waybar.** `bach-desktop` depends on Arch's own `waybar` and starts it with our settings file, `waybar -c … -s …`. The person's own Waybar settings are neither read nor touched. Our widget for the workspaces is the plug-in in `bach`, which that file names by its path. When Waybar cannot load the plug-in, the bar has to come up without it; the test below checks that.

**A person's own Waybar** stays as it is, also after `bach-desktop` is installed. Our bar is started and not theirs, because a bar made for another compositor often uses modules that work only there. Who wants their own writes `autostart "waybar"` in their `wm.kdl`. To have our widget in it, they add two things by hand:

```
"include": ["/usr/share/bach/waybar/widget.jsonc"],
"modules-left": ["cffi/bach-workspaces", "clock"]
```

The file names the plug-in and its settings, so its path stands in one place that we keep right. Both go into what is there: a file that has an `include` or a `modules-left` gets one more entry in it, not a second line of that name, which would push the clock and the rest out. The documentation shows it on a file with modules in it. The name in the list has to be written by the person, because Waybar never adds to a list from an included file. A value in their own file wins over ours.

**The widget fits the bar it is in.** Its colours, its font and the icon of each app can be chosen today (ADR 0436, 0438). Its shape cannot. So it gets settings for the radius of the corners, the spacing, the size of the icons, the height of the boxes and the thickness of the edges. Without them it looks as it does now. A value that makes no sense is left out with a line in Waybar's log, and never costs the bar. Whoever wants something quite different uses Waybar's own `ext/workspaces`, which CSS styles in full.

**Other bars** see Bach's workspaces and can change them when they speak `ext-workspace-v1` (ADR 0208, 0209), as Quickshell does from 0.3 on. That was not tried with Bach yet. Our widget is a plug-in for Waybar and works nowhere else.

### Dependencies

`bach` needs only what its programs cannot start without. The recipe's list is compared with what the built programs really load, so it cannot go stale. Today these are `libgbm`, `libseat`, `libudev`, `libinput`, `libpixman`, `libxkbcommon` and `libpam`. Mesa's EGL is opened only at run time, so it does not show up there and is written down by hand.

`bach-desktop` needs these. "Tried" says what this repository records, not that every version works.

| For | Program | State |
|---|---|---|
| Bar | `waybar` | Tried, also with the plug-in, at 0.13 |
| Terminal | `kitty` | Tried, in daily use |
| Launcher | `fuzzel` | Tried with Ubuntu 24.04's version (ADR 0252) |
| Notifications | `mako` | The same |
| Wallpaper | `swaybg` | The same |
| Login screen | `greetd`, through `bach-login` | In daily use, with another login |
| X11 apps | `xorg-xwayland` | Tried, with our own `xwayland-satellite` |
| Screen sharing | `xdg-desktop-portal`, `-wlr` from 0.8 on, `-gtk`, `slurp`, `pipewire`, `wireplumber` | Tried with OBS |
| Volume, brightness, media keys | `wireplumber`, `brightnessctl`, `playerctl` | The volume is tried |
| Sound of apps | `pipewire-pulse`, which takes the place of PulseAudio | Tried that it comes along |
| Clipboard in scripts | `wl-clipboard` | Tried (ADR 0376) |
| Asking for an administrator's password in a window | `mate-polkit` (ADR 0559) | Tried |

**How it is kept true.** Arch changes every day, so trying once is not enough. A test installs all packages on a fresh Arch each week and before each release, and looks at the desktop (P.06 below). When an update of Waybar breaks our bar, that test says so before a person does.

**When a library changes its form** and gets a new name, a program built against the old one no longer starts. The package names these libraries with their exact form, so `pacman` refuses such an update until there is a new Bach. A refused update is a nuisance; a session that does not start is a disaster. The weekly test tells us to build one.

### Building and giving out

- **The recipe** is a `PKGBUILD` in `packaging/arch/`. It builds everything from one source archive, in an empty Arch with only the declared tools, so a forgotten dependency fails there. It also builds the pinned and patched `xwayland-satellite`.
- **The maintainer builds and signs, on their own computer** (ADR 0582). A tag `v0.1.0` marks the commit. The key never goes to GitHub or to a CI machine. So nobody can change a package after it was signed, wherever it lies. What happens before is another matter: GitHub hands the source to the build and is trusted for that. Before anything is signed, a script compares the commit that the programs name with the tag in the maintainer's own copy of the source. That catches a mistake, not an attack.
- **The repository** is a set of files on a release page: the packages, their signatures, and the list that `pacman` reads, signed too. Packages go up before the list that names them. A person adds the key and an entry to `/etc/pacman.conf` once, and from then on `pacman -Syu` updates Bach with everything else.
- **The entry says `SigLevel = Required TrustedOnly`.** Arch's usual setting takes a list without a signature, so ours has to ask for it, for packages and for the list.
- **The name.** `pacman` takes a package from the first repository that has the name. Before the entry is published we check that no repository of Arch has a `bach`, and choose another package name if one does. The program keeps its name.
- **Until there is a public home** a tester gets the same packages and their signatures as files and installs them with `pacman -U`. By itself `pacman` takes a local file without a signature. So the written steps set `LocalFileSigLevel = Required` for that command through a settings file of its own, or have the tester check the signature with `pacman-key --verify` first, against a key they got another way. Nothing else in this RFC waits for that decision.
- **Going back** works with the packages before, which stay on the release page. All that are installed, `bach`, `bach-login`, `bach-desktop` and perhaps `bach-debug`, go back together in one `pacman -U`, since they ask for each other's exact version. The steps are those of a local file, with the signatures. If a library has a new form since then, `pacman` refuses the old packages, and the way out is a fixed new release. What comes back are the programs, not the settings. A newer Bach reads every old `config.kdl` (RFC 0056), but an older one refuses a file with a line it does not know. It then tries its copy of the last settings that worked, which the newer Bach may have written too. If that fails as well, Bach and `bach-wm` start with their built-in settings and say which line is to blame. The files stay as they are. The release notes name the lines that are new, so a person knows what to take out.

**What goes out with it.** Bach is GPL 3 or later, so whoever gets a package must also get its source. Each release has one archive with Bach, its vendored copies and the patched `xwayland-satellite`, which has the licence MPL 2, and a second one with all libraries from crates.io (ADR 0582). The package brings the licence texts of all libraries that are built in and of the fonts, collected by a tool that fails when one is missing. Logos whose terms are not settled stay out: those that ADR 0540 names, `vue`, `fedora`, `webpack` and the eleven that Simple Icons dropped.

### Bach installed and Bach from source, on one computer

Bach's author has both. The package lives in `/usr`, a build from source in its folder, and each finds its own `bach-wm`, lock and guard beside it. Two things need care, and the step that installs the package on the laptop does them:

- `hands-on.sh --tty` put links into the person's data folder. They go before the files in `/usr`, so they are taken away.
- Waybar settings that name the plug-in's old path need one change.

`bachctl doctor` tells an installed Bach from one in a source folder. For the first it says "install the package again", not "copy this file from `share/`".

## State ownership

| State | Owner |
|---|---|
| Files under `/usr` | The package. Nobody edits them |
| `/etc/xdg/bach/wm.kdl`, `/etc/xdg/xdg-desktop-portal-wlr/Bach`, `/etc/pam.d/bach-login` | The package, but an administrator's changes survive an update. For that each recipe names its file under `backup`; `pacman` then puts a new one beside it as `.pacnew` |
| `~/.config/bach`, `~/.config/waybar` | The person. No package writes there, and a program of ours only when the person tells it to, as with `bach-wm own-settings` |
| `$XDG_STATE_HOME/bach`, `$XDG_STATE_HOME/bach-wm`, caches | Bach. Removing the package leaves them, and the documentation names them |
| `/etc/greetd/config.toml` and which login service is on | The administrator. Our package never writes there; `bachctl login setup` does, when asked |
| `/etc/bach/login.kdl` | The administrator |
| `/var/lib/bach-login`, open to greetd's user alone | The login. `login setup` makes it, and removing the packages leaves it |
| The programs of the running session | The Bach that runs, as files it holds open |
| The default `wm.kdl` of the running session | `bach-wm`, as a copy in the runtime folder |
| The signing key | The maintainer alone |

## Lifecycle and state transitions

| Event | What happens |
|---|---|
| `bach-desktop` is installed | Files appear. Nothing starts and no login changes. "Bach" is offered at the login screen, and a line names the command for ours |
| `login setup gui` or `tui` | The next start shows our login on console 1. The session that runs goes on, and the other consoles stay as they are |
| `bach` is to be removed while greetd starts our login | Refused, with the advice to choose another login first |
| First login | No settings of the person: `bach-wm` with the default desktop |
| The person makes a `wm.kdl` of their own | It counts at once for keys and looks. Programs it starts come with the next login |
| The package is updated while Bach runs | The session goes on with the old programs. The new ones count from the next login |
| `bach-wm` or the lock crashes after that | The same old build is started again, with the settings of the login |
| `xwayland-satellite` crashes after that | The X11 apps are lost, as today. The same old build starts when the next X11 app does (ADR 0256) |
| An update would take away a library of the running session | `pacman` changes nothing and says to log out first |
| `bach-desktop` is removed, `bach` stays | The next login has windows and keys without a bar |
| `bach` is to be removed while it runs | The same: refused until logout, whether the session is locked or not. Otherwise the PAM file and the lock's files would be gone, and the next lock would have no way out |

## Public interfaces and protocols

New, and to be listed in [`docs/interfaces.md`](../../interfaces.md) with the step that builds them:

- `--version` of each program. Its first line is `NAME VERSION`, which is stable.
- The path `/usr/lib/bach/libbach_map.so`, which people write into their Waybar settings. Stable.
- The path `/usr/share/bach/waybar/widget.jsonc` and the names of the widget's settings, which people write into their Waybar settings as well. Stable.
- `bachctl login setup gui|tui` and `--yes`. Its words for people can change.
- `/etc/xdg/bach/wm.kdl` and `bach-wm own-settings` belong to `bach-wm` alone, as `wm.kdl` does.
- The version in the state of `bach-control 1`, as one more name.

`bach-wm-v1` stays marked as changing.

## Failure scenarios and recovery

| What fails | What happens |
|---|---|
| Waybar, or another program of the desktop, does not start | Windows and keys work, and `bachctl doctor` says what is missing. `Super+Return` opens a terminal when one is installed |
| Our login does not come up after `login setup` | The script goes from the drawn login to the text login (ADR 0593). If greetd itself does not start, a person logs in on another console and turns their old login on with `systemctl` |
| The splash of a computer with an encrypted disk stays in front of the login | The same way. Tried in P.22 before such computers are called supported |
| NVIDIA's own driver is not ready when the login starts | The script tries the drawn login three times, then comes the text login. Not promised before P.22 |
| `login setup` is cut off halfway | Running it again finishes the change |
| The default `wm.kdl` has a mistake | `bach-wm` starts with its built-in settings and says so. A test reads the file with the program's own code before it is packaged |
| `bach-wm` does not start at all | Safe mode, and the emergency key opens a terminal when one is installed (ADR 0198). Without one the person goes to a console |
| An update is cut off halfway | The running session is untouched. `pacman -S bach bach-desktop` puts it right, from a console if need be |
| A release is bad | The one before is installed again with `pacman -U` |
| A library gets a new form before we built for it | `pacman` refuses the update and names Bach as the reason |
| The signature does not fit | `pacman` installs nothing |
| The signing key is lost or stolen | A new key, announced where the releases are. People have to trust it by hand, so a paper copy and a revocation certificate exist from the first day |

## Affected invariants

- **A change of displays never costs the session.** Untouched. The same promise now holds for an update.
- **A locked session stays locked** (RFC 0055). Its programs are still opened at the start and never looked for in `PATH`.
- **`bach-core` starts programs only through its starter** (ADR 0191). Two more open files, no new way to start.
- **A tool of ours gets nothing that a replacement cannot get** (RFC 0056). Bach holds `bach-wm` open, which others do not get. It is no interface: another window manager is started from its path, and its own package decides how it lives through an update.

## Alternatives considered

- **One package with optional dependencies,** as niri has it. Less for us to keep up. Rejected, because the first login would be an empty screen, which is what Bach must not show.
- **`bach-login` left out of `bach-desktop`.** Then the line after the installation would name a command that does not work yet. It brings greetd along, which does nothing until it is switched on.
- **The package turns our login on by itself.** One step less on a bare Arch. Rejected: a package must not change how a computer starts.
- **A command that sets up another lock,** such as `bachctl lock use hyprlock`. It would have to write into a person's own settings file. Rejected: three lines in `config.kdl` do it.
- **A command that adds our widget to a person's Waybar settings.** The same reason, and their file can have any shape.
- **One package for each program.** Rejected above: the programs belong together.
- **A script or a page that tells people how to set up Waybar.** It has to be run or read, it writes into the home folder, and it is out of date with the next Waybar. The page still exists, for people with their own bar.
- **Bringing our own copy of Waybar.** We would have to follow its security fixes. Rejected.
- **Settings of the person laid over the default file,** line by line. Changing one key would then keep the bar. But nobody could read in one place what counts, and each list would need a way to take an entry away again.
- **Versioned folders,** `/usr/lib/bach/0.1.0/`, with the old one kept until the next login. It solves the update for every program at once, but `pacman` has no such notion and someone has to clean up.
- **`bach-wm` and Bach compare their versions when they meet.** They would notice the wrong pair, but the person would still be without a window manager. Holding the file open avoids the wrong pair.
- **The AUR.** It takes no new accounts since August 2026. A recipe there could follow later.
- **A Flatpak or an AppImage.** A compositor needs the graphics card, the seat and PAM of the system. Neither is made for that.
- **One archive for all distributions.** It cannot say what it needs, cannot be updated by the system, and the graphics driver has to come from the system anyway.

## Security considerations

- **Packages run as root while they are installed.** Ours have an install script that prints a few lines, and the hook, which only looks whether a session runs and refuses. They bring no service, no program with root's rights and no rule for `sudo`.
- **`bachctl login setup` runs as root,** and only then does any part of `bachctl`. It reads nothing from a person's folders, takes no path from the command line, writes only greetd's settings, never through a link, and starts the system's own tools by their full path. It refuses when a file that our login is made of does not belong to root. The password that it tries goes to one short-lived process that asks PAM (ADR 0600), and nowhere else.
- **The key stays with one person** and off all servers. The signature says that the maintainer gave the package out. It does not say that the package fits the source: whoever controls the computer that builds could slip something in before it is signed. A build that can be repeated bit by bit on another computer would show that; it is an aim for `1.0`.
- **The signature covers the list too, and is asked for,** so nobody can add a package of their own to it. Someone who controls the release page can still serve an old list with its old signature, and so hold an update back. `pacman` does not notice that.
- **Files that Bach holds open** are those in `/usr/bin`, which only root can write. A person's own build is no weaker than today.
- **`XDG_CONFIG_DIRS`** is set by the person's own login. It gives no power that their own `wm.kdl` does not have.
- **The default desktop locks,** and the package brings what the lock needs.
- **What we give out** contains no logs, no names of anybody's monitors and no paths of the machine that built it. Today's release build has 344 pieces of text with such paths in `bach-core` alone, so the recipe has to take them out, and a test looks for them in the finished package.

## Test definitions

P.01 to P.04 are run for `bach` alone first, and for all packages once the others exist.

| ID | Scenario | Expected result |
|---|---|---|
| P.01 | Build the recipe in an empty Arch with the declared tools only | The packages come out; `namcap` finds no error |
| P.02 | Compare the declared libraries with those the programs load | The same list |
| P.03 | Install on an Arch with nothing but the base | All files at their places, and the same login as before for the next start; every program answers `--version` with the version of the package; `bachctl doctor` finds no problem with `bach-desktop`, and with `bach` alone only that there is no terminal |
| P.04 | Remove everything again with no session running | No file of ours is left outside the home folders |
| P.05 | Start the installed Bach in the VM with no settings of the person, with `bach` and the terminal `foot`, which the test adds | `bach-wm` is in control, `Super+Return` opens a terminal |
| P.06 | The same with `bach-desktop` | A bar with our widget, a wallpaper; `Super+d` opens the launcher; a notification is shown; an X11 app opens; the picture is kept for a person to look at |
| P.07 | As P.06, with a plug-in that Waybar cannot load | The bar is there without it |
| P.08 | With two Wayland windows and one X11 app open and no `wm.kdl` of the person, update to a package with another version and another key in the default file, then kill `bach-wm`, the lock and `xwayland-satellite`, and start a new X11 app | The old key works before and after `bach-wm` came back, and also after a `wm.kdl` of the person was made and removed again; each program comes back as the old build, the last one with the new X11 app; both Wayland windows keep their places; the lock opens with the password; `bachctl` says to log in again where it has to |
| P.09 | Log in after that, with another login of the same person open on a console all the time | Everything is the new version, and the new key works |
| P.10 | A person's own `wm.kdl` is there, through install, login and update; in a second run only their own Waybar settings are | Their `wm.kdl` counts. In the second run the bar is ours, from our two files. In both, everything under the settings folder is as it was, also with `XDG_CONFIG_HOME` empty or pointing elsewhere |
| P.11 | Search the package for paths of the build machine, and for the licence of each built-in library | None, and all |
| P.12 | From the repository: a package with one byte changed; one with no signature, neither beside it nor in the list; a list with one byte changed; a list with no signature. With our steps for local files: the first two | Refused each time |
| P.13 | While Bach runs, once open before its first lock and once locked: remove all packages of Bach; update Bach together with a stand-in library whose old form goes away; update Bach first, and take the library away in a second step | The hook refuses the removal, the joint update and the second step, in its own words and with nothing changed. The lock opens with the password. After logout the same commands work |
| P.14 | Go back one version with `bach` and `bach-desktop` installed, after both settings files got a line that only the newer one knows | Bach and `bach-wm` start, say which line is to blame, and leave the files as they are |
| P.15 | An administrator changed both files under `/etc/xdg`, and the new package has others | Theirs stay, and ours lie beside them as `.pacnew` |
| P.16 | Log in with an account of this computer, with one that has no password and with one from another source | Only the first is locked by time; the status says why the others are not. With our PAM file changed to one the guard does not take, the first is not either. When PAM has blocked the first one for wrong tries, its lock stays shut until that is lifted, and then opens |
| P.17 | `bach-wm own-settings` with a default file that the test supplies through `XDG_CONFIG_DIRS`: with no folder, with a file already there, with `XDG_CONFIG_HOME` set, and with no default file | The file is made where `bach-wm` reads it; an existing one is never changed. With no default it says so and names the template |
| P.18 | On an Arch with one user, a console and nothing else: install `bach-desktop`, `login setup gui`, restart, log in, `login setup tui`, restart, log in, `gui` again. The same with SDDM, and with GDM | Our login each time and then the default desktop |
| P.19 | Choose "Bach" in GDM and in SDDM; change to another console and back; log out | The desktop starts, survives the change, and ends at the login |
| P.20 | Our widget through `widget.jsonc` in a Waybar file of the test's own that has modules and an `include` already, without settings, with each of them, and with values that make no sense | The other modules stay. Without settings the picture is the same as before; each setting shows; a senseless value is named in the log and the bar stands |
| P.21 | `login setup` where it must change nothing: a no at the question; a password that our PAM service does not take; no terminal; a program of our login that does not belong to root; `gui` without `bach-login` | Each time it says why, and the next start is the old one. `tui` without `bach-login` works |
| P.22 | A cold start with our login on a computer with an encrypted disk and a splash, and on one with NVIDIA's own driver, on real hardware | The drawn login, or the text login where one can see it. Until then the documentation does not call these supported |
| P.23 | After a switch: remove `bach` with all that needs it; then remove `bach-desktop` and `bach-login` alone; choose the old login again and remove `bach`; make the text login fail | The hook refuses to let `bach` go while our login is in use, in its own words, and nothing else. After that it lets it go. greetd starts our script once and not five times |
| P.24 | On a laptop in daily use: install, work for a day, update, go back one version | By hand |

P.01 to P.04 and P.11 need no screen and run in a container. P.05 to P.10, P.13 to P.21 and P.23 run in the VM that the VM test already uses, with an installed Arch as its disk. They run when `packaging/`, `share/` or the starter changes, weekly, and before each release. They are not part of the checks of every PR, which have to stay fast. T8.05 of the roadmap is P.03, P.05 and P.06 together.

## Acceptance criteria

- P.01 to P.21 and P.23 pass, P.24 went well, and what P.22 did not show is written down as not supported.
- A person who has never used Bach installs it from the written steps alone, on a computer that never had Bach, and logs in to a working desktop.
- The default desktop is approved from a picture.
- An ADR exists for each step.

## Implementation plan

Each step is one or more PRs and can be used on its own.

1. **Name and version.** The program is called `bach`; all crates get `0.1.0`; `--version`, `bachctl status` and the black box say it.
2. **Safe updates.** Bach holds `bach-wm` and its `xwayland-satellite` open. `bachctl` says when it meets another build. With VM tests that replace the files, as the test of `bach-lock` does already.
3. **The package `bach`.** The recipe, the session entry, licences, the doctor's words for an installed Bach, the hook, P.01 to P.04 for this package, P.11, P.13 and P.19.
4. **A laptop in daily use runs it.** Its Bach comes from the package. This is the first real trial, before there is anything for others.
5. **The first start.** `window-manager` by default, the default `wm.kdl` and its copy for the session, `bach-wm own-settings`, P.05, P.16 and P.17.
6. **The widget's settings.** Radius, spacing, icon size, height and edges, `widget.jsonc`, and P.20. It waits for none of the others.
7. **The login's package.** `bach-login` and the refusal in the hook, once RFC 0055 has built the commands, with P.21 and P.23, and P.18 as far as it goes without the desktop.
8. **The desktop.** First a picture, then the package `bach-desktop`, the programs of the table tried one by one, P.01 to P.04 again for all, P.06 to P.10, P.15 and P.18.
9. **Giving out.** The release build, the signing key and its steps on paper, the check of the name, the repository, P.12 and P.14.

Steps 1 to 4 need no decision about the public alpha. Step 9 needs a public home only for its last part.

### Other distributions

Fedora would be second and Ubuntu 26.04 third. This is a first look, not a survey.

| | Fedora | Ubuntu and Debian |
|---|---|---|
| Rust 1.97, which Bach needs | Fedora 44 has a newer one | 26.04 has 1.93, so the build brings its own; 26.10 has it |
| `xdg-desktop-portal-wlr` 0.8 | Yes | 26.04 yes. 24.04 has 0.7.1, with which nothing can be shared, so 24.04 is out |
| PAM | A file of its own on top of `system-auth`, with the account and session parts of Fedora | On top of `common-auth`; see RFC 0055 |
| Which login manager starts | The same link as on Arch. Fedora's presets can switch a new service on | Also `/etc/X11/default-display-manager` and debconf's answer. GDM's package sets the link by these again when it is updated, so `setup` has to change all three |
| Also | SELinux: the lock, and also the greeter, which starts our script, takes the seat and writes the last login. Fedora has rules for greetd, and ours are tried with them in force | A `.deb` repository has its own form of signing |

**`login setup` is offered on a distribution only once P.18, P.21 and P.23 passed there.** Also, installing must leave greetd switched off there. On Arch a new service stays off unless an administrator's preset says otherwise; so P.03 compares the link before and after the installation, and `bach-desktop`'s written steps name the presets.

What keeps the way open: no path is written into a program where the recipe could give it, PAM files belong to each package, and the tests P.03 to P.06 know nothing of `pacman` but the step that installs.

## Open questions

1. **Is the name `bach` still free** in the distributions? In Arch it is (ADR 0582). For the others it is checked when their turn comes.
2. **Which program asks for an administrator's password in a window?** `mate-polkit` (ADR 0559).
3. **How does the default desktop look?** As in the pictures that were approved.
