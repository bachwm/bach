# Packaging

`cargo xtask source FOLDER` makes the archive that every recipe builds from: the last commit, the changed `xwayland-satellite`, and the licence texts of all that is built in (ADR 0552).

- `install.sh`: the list of what is installed and where (ADR 0701). The recipe for Arch uses it, and a person on a distribution without a package runs it: [`docs/install.md`](../docs/install.md).
- `licences`: the texts for libraries that bring none, one file for each, named after the library.
- `arch/vm`: tries the installed package in a virtual computer with a real Arch.
- `arch`: the recipe for Arch Linux. It makes three packages: `bach`, `bach-login`, the drawn login screen (ADR 0557), and `bach-desktop`, the settings of a whole desktop (ADR 0559). `bach.files`, `bach-login.files` and `bach-desktop.files` name what each must hold, `bach` beside the icons and templates.
- `arch/bach-shot.sh`: builds the package of the screenshot tool `bach-shot` by the recipe in [its own repository](https://github.com/bachwm/bach-shot), from the tag that `arch/bach-shot.version` names. `bach-desktop` needs it, and it is tried, signed and given out with the others (ADR 0742). `install.sh` takes the same version.

To sign a version and give it out, follow [`docs/release.md`](../docs/release.md) (ADR 0582, 0586). What changed for people stands in [`CHANGELOG.md`](../CHANGELOG.md).

## Arch Linux

To build and check the packages in an empty Arch, on any computer with docker or podman:

```bash
packaging/arch/try.sh ~/bach-packages
```

It takes about 10 minutes and leaves `bach-VERSION-1-x86_64.pkg.tar.zst`, `bach-login-VERSION-1-x86_64.pkg.tar.zst`, `bach-desktop-VERSION-1-any.pkg.tar.zst` and the package of `bach-shot` in that folder.

To try them in a virtual computer, on a computer that also has QEMU:

```bash
packaging/arch/vm/try.py ~/bach-packages
```

It sets Bach's login up, drawn and as text, and logs in at each, on a computer with no login screen and on ones with GDM and SDDM (ADR 0557). It starts Bach without any settings and opens a terminal there (ADR 0555). There it also waits for the lock after 5 minutes, locks with the key, and opens with the password, also after PAM blocked the account for wrong ones; without a password, with an account from elsewhere and with a broken PAM file it wants no lock and the reason (ADR 0461). Then it logs in, updates and removes packages while Bach runs, and wants each change that would take something from the session refused, and the old programs back when they are killed (ADR 0553). Then it chooses "Bach" at GDM and at SDDM. At last it uses each part of `bach-desktop`, updates it while it runs, and wants the settings of a person and of an administrator left alone (ADR 0559). It also goes back one version, with a line in both settings files that the older one does not know (ADR 0582). The disk is made anew when a package is another one, and pictures of the screen are left in `~/bach-packages/vm`.

To see the workspaces in the bar, in Arch's own Waybar:

```bash
packaging/arch/widget/try.sh ~/bach-packages
```

It takes a minute, tries each setting of `widget.jsonc` and values that make no sense (ADR 0554), and leaves the pictures in `~/bach-packages/widget`.

To update the packages that this computer has to the last commit, with `rustup` installed:

```bash
git pull && packaging/arch/update.sh
```

It builds them, and `bach-shot` when `bach-desktop` needs a newer one, asks for your password and installs them. Their build number is the date and the time, so they count as newer than the ones before and older than the next version. The new Bach counts from your next login. From the second run on, `~/.cache/bach-packages/previous` holds the packages of the run before. To go back, give one `sudo pacman -U` the files there whose packages `pacman -Q | grep ^bach` names, and leave the others out.

To build it on Arch itself for the first time, with `rustup` installed, because Arch's own `rust` keeps the licence texts of its library elsewhere:

```bash
cargo xtask source ~/bach-packages
cp packaging/arch/{PKGBUILD,bach.install,bach-login.install} ~/bach-packages
cd ~/bach-packages
makepkg --syncdeps
```

`sudo pacman -U bach-VERSION-1-x86_64.pkg.tar.zst` installs it, and `sudo pacman -R bach` removes it. Neither changes how the computer starts or who logs you in; "Bach" appears in the list of sessions of the login screen that you have.

While Bach runs, `pacman` refuses to remove it, and refuses an update that takes away a library that the running session still needs. It changes nothing then and says to log out first. Every other update goes through.

`bach-login` is installed the same way, `bach-desktop` together with both and with `bach-shot`, which `packaging/arch/bach-shot.sh ~/bach-packages` builds when it is run in the checkout of Bach. `bach-login` turns nothing on; `sudo bachctl login setup gui` does. While Bach's login is in use, `pacman` refuses to remove `bach`.
