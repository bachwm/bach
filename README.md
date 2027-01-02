<div align="center">

<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/logo-dark.svg">
    <img src="docs/pictures/logo-light.svg" width="240" alt="Bach">
  </picture>
</h1>

**A tiling Wayland desktop built to keep your session alive**

[Website](https://bachwm.org) · [Installation](#installation) · [Documentation](#documentation) · [Report a bug](https://github.com/bachwm/bach/issues/new?template=bug.md)

</div>

Bach is a tiling Wayland compositor and window manager for Linux, written in Rust. It brings the whole desktop with it, from the bar to the lock screen, and is built so that one failing part does not take the others down.

Unplug your monitor. Restart the window manager. Move to another desk. Your applications stay open.

![A code editor, a file manager and Bach's settings window side by side, above the Aurora wallpaper](docs/pictures/desktop.jpg)

> **Bach is in public alpha.** It is under active development and has been tested on a limited range of hardware. Keep your existing desktop installed alongside it.

## Why Bach?

**Your session survives failures.** The window manager runs as a separate process. If it crashes, Bach restarts it and your windows stay open. Bach resumes rendering after a graphics driver reset, and the session stays locked even if the lock screen crashes.

**Plug and unplug freely.** When a monitor disappears, its workspaces move to one that is still there. When it comes back, they return to it. Profiles remember the arrangement for each desk.

**Ready out of the box.** The full desktop includes a bar, a launcher, notifications, a lock screen, a settings window, screenshots with an editor and screen sharing. Nine colour themes, each light and dark, change everything with one click. X11 applications run as well.

**Keyboard-driven by design.** Familiar i3-style shortcuts, three tiling layouts (dwindle, master and a scrolling row) and a live overview of all workspaces that you can search.

**Integrated, yet replaceable.** Bach's own window manager, lock screen and settings window use only [documented interfaces](docs/interfaces.md). You can replace any of them with a program of your own.

**Easy to diagnose.** `bachctl doctor` checks the whole setup, from the graphics card to screen sharing, and explains what is wrong.

![The dwindle, master and scrolling layouts, tiles resized with the mouse, the overview and a change of theme](docs/pictures/tour.webp)

## Installation

Bach adds a session to your login screen and leaves the others alone, so you can try it without giving up your current desktop. To go back, log out and choose the other session.

| Distribution | How | Tested |
|---|---|---|
| [Arch Linux](#arch-linux) | packages | used every day |
| [Ubuntu 26.04](#ubuntu-2604) | from source, with one script | in a virtual machine |
| [Debian 13](#debian-13) | from source, with one script | in a virtual machine, without screen sharing |
| [Fedora 45](#fedora-45) | from source, with one script | in a virtual machine |

On laptops with two graphics chips, the monitors of both light. One chip draws for all of them; the setting `drawing-card` chooses which. This is new and has been tried only in a virtual machine so far. NVIDIA's driver has been tried on one card so far, an RTX 3090.

### Arch Linux

First the key that signs the packages:

```bash
curl -LO https://github.com/bachwm/bach/releases/latest/download/bach.asc
sudo pacman-key --add bach.asc
sudo pacman-key --lsign-key AE73F53E6D1E06ADA449D123BE1980BFF48DED06
```

The last command names the key's fingerprint, so it fails if the download holds another key.

Add this at the end of `/etc/pacman.conf`:

```
[bach]
SigLevel = Required TrustedOnly
Server = https://github.com/bachwm/bach/releases/latest/download
```

And install the whole desktop, with a bar, a launcher, a terminal and notifications:

```bash
sudo pacman -Syu bach-desktop
```

This also updates the rest of your system, because Arch does not support installing new packages on an outdated one.

With a bar and a launcher of your own, `bach` alone is enough. Log out and choose "Bach" at your login screen. `Super+F1` shows the most important keys. Later updates come with `sudo pacman -Syu`.

You keep the login screen you have. If you would like Bach's own instead, run `sudo bachctl login setup gui`. It says what it will change and asks first. With `bach` alone, install `bach-login` first. [More about it](docs/install.md#bach-as-the-login-screen).

### Ubuntu 26.04

1. Install the packages Bach needs:

```bash
sudo apt install git rustup build-essential pkg-config clang libclang-dev \
  libxkbcommon-dev libudev-dev libseat-dev libinput-dev libpixman-1-dev \
  libdrm-dev libgbm-dev libxcb1-dev libxcb-cursor-dev
sudo apt install xwayland waybar fuzzel mako-notifier swaybg kitty mate-polkit \
  pipewire pipewire-pulse wireplumber wl-clipboard jq slurp playerctl brightnessctl \
  xdg-desktop-portal xdg-desktop-portal-gtk xdg-desktop-portal-wlr \
  fonts-dejavu adwaita-icon-theme gsettings-desktop-schemas libglib2.0-bin
```

2. [Build and install Bach](#build-and-install).

### Debian 13

1. Install the packages Bach needs:

```bash
sudo apt install git rustup build-essential pkg-config clang libclang-dev \
  libxkbcommon-dev libudev-dev libseat-dev libinput-dev libpixman-1-dev \
  libdrm-dev libgbm-dev libxcb1-dev libxcb-cursor-dev
sudo apt install xwayland waybar fuzzel mako-notifier swaybg kitty mate-polkit \
  pipewire pipewire-pulse wireplumber wl-clipboard jq slurp playerctl brightnessctl \
  xdg-desktop-portal xdg-desktop-portal-gtk \
  fonts-dejavu adwaita-icon-theme gsettings-desktop-schemas libglib2.0-bin
```

2. [Build and install Bach](#build-and-install).

Do not install `xdg-desktop-portal-wlr` on Debian 13. Its version is too old for Bach and keeps the bar from starting, so screens cannot be shared there.

### Fedora 45

1. Install the packages Bach needs:

```bash
sudo dnf install git rust cargo gcc pkgconf-pkg-config clang \
  libxkbcommon-devel systemd-devel libseat-devel libinput-devel pixman-devel \
  libdrm-devel mesa-libgbm-devel pam-devel libxcb-devel xcb-util-cursor-devel
sudo dnf install xorg-x11-server-Xwayland waybar fuzzel mako swaybg kitty mate-polkit \
  pipewire pipewire-pulseaudio wireplumber wl-clipboard jq slurp playerctl brightnessctl \
  xdg-desktop-portal xdg-desktop-portal-gtk xdg-desktop-portal-wlr \
  dejavu-sans-mono-fonts adwaita-icon-theme gsettings-desktop-schemas adw-gtk3-theme
```

2. [Build and install Bach](#build-and-install).

### Build and install

For Ubuntu, Debian and Fedora. First the font with the icons of the bar:

```bash
mkdir -p ~/.local/share/fonts
curl -L https://github.com/ryanoasis/nerd-fonts/releases/latest/download/NerdFontsSymbolsOnly.tar.xz |
  tar xJ -C ~/.local/share/fonts --wildcards '*.ttf'
fc-cache
```

Then Bach itself, as yourself and not as root:

```bash
git clone https://github.com/bachwm/bach.git
cd bach
packaging/install.sh
```

The build takes several minutes, and the script asks for your password to install the result. Log out and choose "Bach" at your login screen. To update, run `git pull` and the script again. To remove Bach, log out of it and run `packaging/install.sh --remove`.

[More about installing](docs/install.md): other versions, differences between distributions, and Bach as the login screen.

## Getting started

| Keys | Action |
|---|---|
| `Super+Return` | Open a terminal |
| `Super+D` | Open the launcher |
| `Super+Shift+Q` | Close the window |
| `Super+arrows` | Go to another window |
| `Super+Shift+arrows` | Move the window |
| `Super+1` to `Super+0` | Go to a workspace |
| `Super+Shift+1` to `Super+Shift+0` | Send the window to a workspace |
| `Super+E`, `Super+S`, `Super+W` | Dwindle, master or scrolling layout |
| `Super+O` | Overview of all workspaces |
| `Super+F1` | Show the most important keys |
| `Super+Escape` | Log out, sleep, restart or shut down |

If something looks wrong, run `bachctl doctor` first.

## Configuration

`bach-settings` arranges monitors, changes the theme, says when the computer sleeps and sets up a drawing tablet. Everything else is in text files in `~/.config/bach`:

- [`config.kdl`](share/bach/templates/config.kdl): monitors, keyboard, mouse, touchpad, drawing tablet, locking and the window manager to run.
- [`wm.kdl`](share/bach/templates/wm.kdl): keys, layouts, workspaces, window rules and appearance.

`bach-tablet` chooses where on your screens a drawing tablet draws, and turns the tablet. Give it a key in `wm.kdl`.

To begin, run

```bash
bachctl config init
```

It writes the settings files that you do not have yet, each with every setting and an explanation. A setting with `/-` in front is switched off: take the `/-` away to switch it on. Your `wm.kdl` begins as the desktop you see, with the bar, the wallpaper and all keys switched on. From then on updates no longer change those. The [templates](share/bach/templates) are here to read, too.

## Reliability

Bach's tests break things on purpose:

- **More than 6,000 automated tests** cover the compositor, the window manager and the lock screen.
- **[Virtual machine tests](docs/ci/vm-test.md)** run the real compositor in eleven VMs. They connect and disconnect monitors, remove the graphics card, suspend the machine, and crash the window manager and the lock screen.
- **Around 600 planted bugs** check the tests themselves: each one breaks Bach in a known way, and a test must notice.
- **Every fixed bug gets a regression test** where one is feasible.

[BUILDING.md](BUILDING.md) explains how to run them. The [failure model](docs/adr/0013-failure-model.md) describes what should survive which failure.

## Feedback and contributions

Bug reports, hardware testing and feedback are welcome. Run `bachctl doctor report`, review the file, then attach it to your [bug report](https://github.com/bachwm/bach/issues/new?template=bug.md). Please [report security vulnerabilities privately](SECURITY.md).

Code and documentation are welcome too. [CONTRIBUTING.md](CONTRIBUTING.md) shows how to start.

## Roadmap

Bach is in public alpha. This is what we work on, in this order. The order can change when your bug reports show something more urgent.

**Now: a clean base**

- **The screenshot tool in its own repository,** built on the library that Bach's other programs share.
- **Your theme's colours for more programs,** beyond the ones that Bach sets up for you.
- **A message on the screen** when one of your settings files has a mistake.
- **A history for the clipboard.**

**Next: better support for laptops**

- **Laptops with two graphics chips.** All monitors light; making the ones on the second chip as smooth as the others comes next.
- **Sound, Wi-Fi and Bluetooth** in one small panel, a program of its own that also runs beside other bars.
- **Night light.**

**Then: your desktop from another computer**

- **Virtual screens,** which need no monitor.
- **Remote sessions.** Leave your desktop running on one computer. On another, pick up where you left off.

**Then: a beta**

- **Settings that stay.** From the beta on, an update does not break your settings.
- **A step-by-step guide** through the installation and your first day with Bach.
- **A USB stick** to try Bach without installing it.

We always welcome reports from people who use AMD or NVIDIA graphics, other docks or other monitors.

**Later**

- **Bach's own bar.** Until then Bach sets up Waybar for you.
- **Packages for more distributions** than Arch.
- **Touchscreens.**
- **Typing Chinese and Japanese.**
- **Accessibility:** a magnifier, sticky keys and colour filters.
- **HDR and variable refresh rate.**

Do you want one of these sooner? Say so in the [discussions](https://github.com/bachwm/bach/discussions).

## Documentation

- [Installing, updating and removing Bach](docs/install.md)
- [Settings templates](share/bach/templates)
- [Interfaces for other programs](docs/interfaces.md)
- [Building and testing](BUILDING.md)
- [Changelog](CHANGELOG.md)
- [Development plan](docs/bach-roadmap.md) and [architecture decisions](docs/adr)

Bach is built on [Smithay](https://github.com/Smithay/smithay).

## Licence

Copyright (c) 2026 Konstantin Rybakov. Bach is free software under the GNU General Public License, version 3 or any later version ([LICENSE](LICENSE)). It comes without any warranty.

<details>
<summary>Parts with licences of their own</summary>

| Part | Licence |
|---|---|
| `crates/bach-core/protocol/bach-wm-v1.xml`, `docs/interfaces.md`, `docs/rfc/0055-lock-screen-and-login-manager/contracts.md`, `examples/` | MIT ([LICENSE-MIT](LICENSE-MIT)); the protocol file comes from River's and keeps its notice |
| `vendor/drm-ffi`, `vendor/libseat`, `vendor/wayland-backend` | MIT, see the `LICENSE` in each |
| `vendor/xwayland-satellite` | Mozilla Public License 2.0, as `xwayland-satellite` itself |
| `crates/bach-kit/font` | SIL Open Font License 1.1, see `OFL.txt` there for Manrope and `OFL-Heebo.txt` for Heebo |
| `share/bach/icons`, the SVG files | Logos of their owners, see the `README.md` there |

</details>
