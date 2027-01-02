# Building Bach

This page is for working on Bach. To use it as your desktop, follow [Installation](README.md#installation).

## What you need

[`rustup`](https://rustup.rs) installs the version of Rust that `rust-toolchain.toml` names.

Ubuntu and Debian:

```bash
sudo apt install build-essential pkg-config clang libclang-dev libxkbcommon-dev \
  libudev-dev libseat-dev libinput-dev libpixman-1-dev libdrm-dev libgbm-dev
```

Arch Linux:

```bash
sudo pacman -S --needed base-devel clang libxkbcommon systemd-libs seatd libinput \
  pixman libdrm mesa
```

Fedora:

```bash
sudo dnf install gcc pkgconf-pkg-config clang libxkbcommon-devel systemd-devel \
  libseat-devel libinput-devel pixman-devel libdrm-devel mesa-libgbm-devel pam-devel
```

## Run the compositor in a window

```bash
git clone https://github.com/bachwm/bach.git
cd bach
cargo run -p bach-core
```

This opens the compositor alone as a window inside your desktop, and names its Wayland socket, for example `wayland-1`. `WAYLAND_DISPLAY=wayland-1 kitty` then opens a terminal in it. The window manager, the bar and Bach's keys do not run there. To see the whole desktop, install it.

The lock screen and the login screen also open in a window, with the password `bach`:

```bash
cargo xtask lock-stage
cargo xtask login-stage
```

## Run it on real screens

`bach --tty` takes over the screens from a text console. `--for 60` ends it after 60 seconds, `--safe-mode` ignores your settings, and `--draw auto|cpu|gpu` chooses what draws. `Ctrl+Alt+Backspace` quits.

## Tests

| Command | What it does | What it also needs |
|---|---|---|
| `cargo test --workspace --locked` | All tests that need no virtual machine | `dbus libegl1 libegl-mesa0 libgles2 libgl1-mesa-dri` on Ubuntu and Debian, `dbus mesa` on Arch |
| `cargo xtask wlcs` | The Wayland conformance suite WLCS | `cmake libboost-dev libgtest-dev libgmock-dev libwayland-dev` on Ubuntu and Debian, `cmake boost gtest wayland` on Arch |
| `cargo xtask vm-test` | The real compositor on imaginary screens in eleven virtual machines | [its own page](docs/ci/vm-test.md) names it |
| `cargo xtask plant-bugs`, `cargo xtask plant-vm-bugs` | Break Bach on purpose and want a test to notice | the same as the tests they run |
| `scripts/full-checks.sh` | Everything above | a strong computer |

CI runs the first two, with the formatter and Clippy, on each pull request with code.
