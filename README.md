# Bach

A Wayland compositor and window manager for Linux, written in Rust on top of [Smithay](https://github.com/Smithay/smithay). Plugging in, pulling out or switching off a monitor never costs you the session or an app.

**Bach is a beta.** It is new, and few computers have run it so far. Keep your present desktop installed beside it.

![Three windows side by side under Bach's bar](docs/pictures/desktop.jpg)

## What it does

- **Monitors come and go.** Windows and apps stay. A monitor that returns gets its windows back, and profiles remember the arrangement for each desk.
- **Nothing takes the session along.** The window manager is a program of its own: when it crashes, your windows stay where they are and it starts again. When the graphics driver restarts, Bach draws on.
- **A lock that stays shut.** Bach keeps the screens locked also when the lock program crashes, and only a small program of its own that checks passwords can open it.
- **Windows arrange themselves,** in halves, beside one large window, or in a row that scrolls. The keys are those of i3.
- **An overview** of all workspaces, with live windows and a search.
- **The rest of a desktop:** a settings window for monitors and colours, screenshots with an editor, a logout menu, screen sharing, X11 apps, and nine colour themes, each light and dark and with its wallpaper. `bachctl doctor` says what is wrong with a setup.

![The overview: workspaces one below the other, with live windows](docs/pictures/overview.jpg)

## Install it

For now there are packages for Arch Linux only. First the key that signs them:

```bash
curl -LO https://github.com/bachwm/bach/releases/latest/download/bach.asc
gpg --show-keys --fingerprint bach.asc
```

Compare the fingerprint with the one on the [release page](https://github.com/bachwm/bach/releases). Then:

```bash
sudo pacman-key --add bach.asc
sudo pacman-key --lsign-key FINGERPRINT
```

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

With a bar and a launcher of your own, `bach` alone is enough. Log out and choose "Bach" at your login screen. `Super+F1` shows the most important keys. Later updates come with `sudo pacman -Syu`.

On another distribution, or to work on Bach, build it from source. [`CLAUDE.md`](CLAUDE.md) lists what that needs, under "Building", and `cargo run -p bach-core` then opens Bach as a window inside the desktop you have.

## Settings

Each settings file has a template in [`share/bach/templates`](share/bach/templates) with every setting in it, explained and switched off. Copy the one you want to `~/.config/bach` and read it from top to bottom; [`config.kdl`](share/bach/templates/config.kdl) and [`wm.kdl`](share/bach/templates/wm.kdl) are the two to start with.

## When something does not work

`bachctl doctor` looks at the whole setup first. For a fault, [open an issue](https://github.com/bachwm/bach/issues/new/choose). A way around the lock or between apps goes [another way](SECURITY.md).

## Read more

- [What is new](CHANGELOG.md)
- [What other programs can rely on](docs/interfaces.md): every tool of Bach can be replaced by one of yours
- [The plan](docs/bach-roadmap.md) and [why things are as they are](docs/adr)

## Licence

Copyright (c) 2026 Konstantin Rybakov. Bach is free software under the GNU General Public License, version 3 or any later version ([LICENSE](LICENSE)). It comes without any warranty. These parts have licences of their own (ADR 0540):

| Part | Licence |
|---|---|
| `crates/bach-core/protocol/bach-wm-v1.xml`, `docs/interfaces.md`, `docs/rfc/0055-lock-screen-and-login-manager/contracts.md`, `examples/` | MIT ([LICENSE-MIT](LICENSE-MIT)); the protocol file comes from River's and keeps its notice |
| `vendor/drm-ffi`, `vendor/libseat`, `vendor/wayland-backend` | MIT, see the `LICENSE` in each |
| `vendor/xwayland-satellite` | Mozilla Public License 2.0, as `xwayland-satellite` itself |
| `crates/bach-look/font` | SIL Open Font License 1.1, see `OFL.txt` there for Manrope and `OFL-Heebo.txt` for Heebo |
| `share/bach/icons`, the SVG files | Logos of their owners, see the `README.md` there |

Contributions from outside are not taken yet; `CONTRIBUTING.md` holds a draft of the rule for them.
