# Releasing Bach

How a version of Bach becomes packages that somebody else can install, and what that person does. Only for Arch Linux so far (RFC 0054, ADR 0582). The public place is the release page of `bachwm/bach` on GitHub (ADR 0586).

## Once: the key

The key says that a package comes from you. It stays on your own computer.

```bash
gpg --quick-generate-key 'Bach packages' ed25519 sign 3y
gpg --armor --export-secret-keys 'Bach packages' > bach-key-secret.asc
```

Put the second file and the file that `gpg` names as the revocation certificate on something that lies in a drawer, and delete the copy here. Whoever has them can sign in your name. Without them, a broken disk means a new key, which every person who uses Bach has to add by hand.

Before the three years are over, `gpg --quick-set-expire FINGERPRINT 3y` gives the key more time. Give out `bach.asc` anew after that. The fingerprint stays the same. A new key has another one. This page, `docs/install.md` and the script `install` of the website name it.

## Which number comes next

All of Bach has one version. The middle number grows when something is new or a setting changed, the last one when there are only repairs. The public alpha ends with the beta, which also begins the promises of `docs/interfaces.md` (ADR 0709).

## For each version

The computer needs `podman` or `docker`, QEMU (`qemu-system-x86_64` and `qemu-img`), and the Rust that `rustup` installs. The Rust of a distribution lacks a file with licences that goes into the source, and `try.sh` then stops at its first step.

1. Set the version in `Cargo.toml` and in `packaging/arch/PKGBUILD`, let `cargo update --workspace` write it into `Cargo.lock`, and give the heading "Not released yet" in `CHANGELOG.md` the number, as in `## 0.2.0`. Merge all four. A test compares them.
2. Mark the commit and work from it:

   ```bash
   git tag v0.1.0
   git checkout v0.1.0
   ```

3. Build and check the packages, and try them in the virtual computer. `try.sh` also builds that of `bach-shot`, from the tag that `packaging/arch/bach-shot.version` names:

   ```bash
   packaging/arch/try.sh ~/bach-0.1.0
   packaging/arch/vm/try.py ~/bach-0.1.0
   ```

4. Get the sources of all libraries, and try the signing with a key that is made for the trial:

   ```bash
   cargo xtask source --libraries ~/bach-0.1.0
   packaging/arch/try-release.sh ~/bach-0.1.0
   ```

5. Sign:

   ```bash
   packaging/arch/release.sh ~/bach-0.1.0 'Bach packages'
   ```

   It refuses when a package or a source comes from another commit than the one your tag names, or the packages from more than one build. After it, `~/bach-0.1.0/repository` holds everything to give out: the packages, with that of `bach-shot`, their sources, the sources of the libraries, a signature for each, the list for `pacman` and the key `bach.asc`. `~/bach-0.1.0/notes.md` is what the changelog says of this version, with the fingerprint of the key.

6. Once `bachwm/bach` is public, put it all on GitHub as a draft, which nobody else sees:

   ```bash
   git push origin v0.1.0
   gh release create v0.1.0 --repo bachwm/bach --draft --verify-tag --title 'Bach 0.1.0' \
     --notes-file ~/bach-0.1.0/notes.md ~/bach-0.1.0/repository/*
   ```

7. Look at the draft on GitHub, leave "Set as a pre-release" off, and press "Publish release". From that moment `pacman` finds the new version.

## A new `bach-shot` without a new Bach

`bach-shot` has its own repository, version and tag. Its package lies beside Bach's, because `pacman` looks only into the newest release of Bach. So a new one goes into that release. Push its tag, and go into the folder from which you signed that release:

```bash
cd ~/bach-0.4.0
mv --no-target-directory repository repository-with-0.1.0
rm bach-shot-*
~/projects/bach/packaging/arch/bach-shot.sh . 0.2.0
~/projects/bach/packaging/arch/release.sh . 'Bach packages'
```

`repository-with-0.1.0` carries the version of `bach-shot` that goes, so each keeps a folder of its own. Install the new package on your own computer and try it. Then give it out, and take the old one away, so that nobody who downloads every file gets two:

```bash
gh release upload v0.4.0 --repo bachwm/bach --clobber repository/{bach-shot-*,bach.db*,bach.files*} &&
  for old in repository-with-0.1.0/bach-shot-*; do
    gh release delete-asset v0.4.0 "${old##*/}" --repo bachwm/bach --yes
  done
```

While the files go up, which takes some seconds, `pacman` may refuse the list. `packaging/arch/bach-shot.version` gets the new number with the next version of Bach.

## What a person does who gets the files

They need the whole folder `repository`, and from you, in another way, the fingerprint of the key. `gpg --fingerprint 'Bach packages'` shows it to you.

```bash
gpg --show-keys --fingerprint bach.asc
```

When that shows the fingerprint you told them:

```bash
sudo pacman-key --add bach.asc
sudo pacman-key --lsign-key AE73F53E6D1E06ADA449D123BE1980BFF48DED06
sed 's/^#* *LocalFileSigLevel.*/LocalFileSigLevel = Required/' /etc/pacman.conf > pacman-bach.conf
sudo pacman --config pacman-bach.conf -Syu
sudo pacman --config pacman-bach.conf -U bach-{,login-,shot-,desktop-}[0-9]*.pkg.tar.zst
```

The third line matters. By itself `pacman` takes a file without a signature. The fourth updates the whole computer. The fifth is for when that went through, since Bach's packages are built for an up-to-date Arch.

Then they log out, choose "Bach" at the login screen, and have the desktop. `sudo bachctl login setup gui` gives them Bach's own login screen.

## Going back one version

In the folder of the version before, the line with `sed` and the last line again, all packages of Bach together. Older versions have no package of `bach-shot`: leave `shot-,` out of the line for them. When Bach then says that a line of a settings file cannot be used, that line came with the newer version. Bach starts without it, and nothing in the file is changed.

## Updating Bach through pacman

A person adds this to `/etc/pacman.conf`, after the key, and `sudo pacman -Syu` updates Bach with everything else:

```
[bach]
SigLevel = Required TrustedOnly
Server = https://github.com/bachwm/bach/releases/latest/download
```

GitHub sends this address on to the newest release that is neither a draft nor a pre-release. `packaging/arch/try-release.sh` tries the first two lines with a folder on the disk.
