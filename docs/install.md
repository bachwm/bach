# Installing Bach

Installing Bach does not change how your computer starts or who logs you in. "Bach" appears beside your other sessions at the login screen, and those stay.

| Distribution | How | Tried |
|---|---|---|
| Arch Linux | [packages](../README.md#arch-linux) | used every day |
| Ubuntu 26.04 and Fedora 45 | [from source](../README.md#build-and-install) | tested in a virtual machine |
| Debian 13 | [from source](../README.md#build-and-install) | tested in a virtual machine without screen sharing |
| Ubuntu 26.10 | from source, as for 26.04 | build verified only |
| Ubuntu 24.04 | not recommended | it builds, but parts of the desktop are too old there |
| NixOS and others | not yet | Bach builds with Nix, but needs a module for passwords and paths |

## The commands

They stand in the README, for [Arch Linux](../README.md#arch-linux), [Ubuntu 26.04](../README.md#ubuntu-2604), [Debian 13](../README.md#debian-13) and [Fedora 45](../README.md#fedora-45). Ubuntu 26.10 takes those of Ubuntu 26.04, and has the font with the icons of the bar as the package `fonts-nerd-symbols`.

`packaging/install.sh` builds for some minutes, asks for your password, and installs the compositor, the window manager, the lock and the whole desktop. Then log out, choose "Bach" at your login screen and log in. `bachctl doctor` says what is missing or wrong.

To update, run `git pull` and the script again in that folder. The new Bach counts from your next login. Do not change `/etc/xdg/bach/wm.kdl`, because an update brings it anew. `bachctl config init` gives you settings of your own.

To take Bach away, log out of it and run `packaging/install.sh --remove`. Your settings in `~/.config/bach` stay. On Arch, `sudo pacman -Rs bach-desktop` does the same.

## Arch Linux by hand

The command in the README does these steps for you. First the key that signs the packages:

```bash
curl -LO https://github.com/bachwm/bach/releases/latest/download/bach.asc
gpg --show-keys --fingerprint bach.asc
```

When that shows one key with the fingerprint `AE73 F53E 6D1E 06AD A449  D123 BE19 80BF F48D ED06`, let `pacman` trust it:

```bash
sudo pacman-key --add bach.asc
sudo pacman-key --lsign-key AE73F53E6D1E06ADA449D123BE1980BFF48DED06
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

With a bar and a launcher of your own, `bach` alone is enough. For Bach's login screen, install `bach-login` too, and for pictures of the screen with the Print key `bach-shot`.

## What is different from Arch

- **Debian 13 cannot share screens.** Bach needs version 0.8 of `xdg-desktop-portal-wlr`, and Debian 13 has 0.7.1.
- **Ubuntu and Debian start a bar and notifications of their own in every session.** The script turns these two off in Bach only, because Bach's desktop starts its own. If you write settings of your own, start them there with `autostart`.
- **Ubuntu 26.04 and Debian have no package of the theme `adw-gtk3`.** Older GTK apps keep their usual look there.

## Bach as the login screen

You do not need this. It replaces the login screen that you have, so try Bach first, and read what the command says before you agree.

```bash
sudo apt install greetd    # Ubuntu and Debian
sudo dnf install greetd    # Fedora
sudo bachctl login setup gui
```

On Arch, `bach-desktop` has brought `greetd` along, so only the last command is needed. If you used `greetd` before, its old settings stay in `/etc/greetd/config.toml.before-bach`.

Elsewhere, run the two commands right after each other: on Ubuntu and Debian, `greetd` turns itself on when it is installed. `tui` in place of `gui` gives a login as text. It was tried on Ubuntu 26.04 and Fedora 45.

Before you take Bach away, turn another login on, because the script refuses otherwise. With GDM that is `sudo dpkg-reconfigure gdm3` on Ubuntu and Debian, and `sudo systemctl enable --force gdm` on Fedora.
