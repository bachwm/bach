# Icons for the bar

The workspaces in the bar (`"shows": "workspaces"`, ADR 0436) show these icons. To add your own, put a file into `~/.config/bach/icons`, not here:

- `lazygit.svg` is the icon of the program, the app or the site called lazygit. A `.png` works too.
- The picture has to be a shape on a clear background. The bar gives it its colour.
- A file with the name of one of these takes its place. So does one named after a drawn icon, such as `terminal.svg`, `browser.svg` or `files.svg`.
- When a name does not fit, say in `~/.config/bach/icons/names.json` what the icon stands for:

```json
{
  "mytool": {"programs": ["mt", "mytool-tui"], "apps": ["org.example.mytool"], "sites": ["my tool"]}
}
```

`programs` run in a terminal, `apps` are app ids or a word of one (`bach-wm msg windows` shows them), `sites` are how the titles of a site's pages end, and `starts` how they begin. The bar shows a new file or name after two seconds.

The files come from Simple Icons (https://simpleicons.org), unchanged, from its release 16.41.0. For another icon in this folder, add its entry to `names.json` with its name there as `from`, and run `scripts/icons.py`.

## Licences

Simple Icons gives its collection away under CC0 1.0, but that does not cover every icon in it. The logos belong to their owners, many are trademarks, and Bach uses them only to name the program, app or site. Bach's own licence does not cover them.

For 41 of the 365 files Simple Icons names a licence of the logo itself. This is what release 16.41.0 says, not checked with the owners. The link is where Simple Icons took the logo from and redrew it as a shape in one colour. For the other 324 it names none.

These stay out: a logo whose licence forbids commercial use (`vue`), one with terms of its own (`fedora`, `webpack`), and those that Simple Icons gave up, such as `slack` and `openai`. Their apps get a drawn icon.

| File | Logo | Licence | From |
|---|---|---|---|
| `android` | Android | CC-BY-3.0 | <https://partnermarketinghub.withgoogle.com/brands/android/visual-identity/visual-identity/logo-lock-ups> |
| `angular` | Angular | CC-BY-4.0 | <https://angular.dev/press-kit> |
| `apache` | Apache | Apache-2.0 | <https://www.apache.org/foundation/press/kit> |
| `codeberg` | Codeberg | CC0-1.0 | <https://codeberg.org/Codeberg/Design/src/commit/ac514aa9aaa2457d4af3c3e13df3ab136d22a49a/logo/special/codeberg-logo_special_fake-transaprency.svg> |
| `copilot` | GitHub Copilot | MIT | <https://primer.style/foundations/icons/copilot-24> |
| `debian` | Debian | CC-BY-SA-3.0 | <https://www.debian.org/logos> |
| `deluge` | Deluge | GPL-3.0-only | <https://github.com/deluge-torrent/deluge/blob/0b5f45b486e8e974ba8a0b1d6e8edcd124fca62a/deluge/ui/data/pixmaps/deluge.svg> |
| `deno` | Deno | MIT | <https://github.com/denoland/docs/blob/5dee713844c7447f80acd4093caa9d350d80bf36/static/img/logo.svg> |
| `dotnet` | .NET | CC0-1.0 | <https://github.com/dotnet/brand/blob/c7d0f51b8ec59531332d05fb27a5b758a7a3d689/logo/dotnet-logo.svg> |
| `emacs` | GNU Emacs | GPL-2.0-or-later | <https://git.savannah.gnu.org/cgit/emacs.git/tree/etc/images/icons/hicolor/scalable/apps/emacs.svg> |
| `flatpak` | Flatpak | CC-BY-3.0 | <https://flatpak.org/press> |
| `forgejo` | Forgejo | CC-BY-SA-4.0 | <https://codeberg.org/forgejo/meta/raw/branch/readme/branding/logo/forgejo-monochrome.svg> |
| `freecodecamp` | freeCodeCamp | CC-BY-SA-4.0 | <https://design-style-guide.freecodecamp.org> |
| `gentoo` | Gentoo | CC-BY-SA-2.5 | <https://wiki.gentoo.org/wiki/Project:Artwork/Artwork#Variations_of_the_.22g.22_logo> |
| `gimp` | GIMP | CC-BY-SA-4.0 | <https://gitlab.gnome.org/GNOME/gimp-data/-/blob/e62f1905dcef7ec831ea6c052bb035eb37eaa69e/images/logo/gimp-logo-unicolor.svg> |
| `git` | Git | CC-BY-3.0 | <https://git-scm.com/community/logos> |
| `godot` | Godot Engine | CC-BY-4.0 | <https://godotengine.org/press> |
| `inkscape` | Inkscape | CC-BY-SA-3.0 | <https://inkscape.org/gallery/=inkscape-branding/inkscape-brand-assets/> |
| `java` | OpenJDK | BSD-3-Clause | <https://hg.openjdk.java.net/duke/duke/file/ca00f100dafc/vector/Agent.svg> |
| `javascript` | JavaScript | MIT | <https://github.com/voodootikigod/logo.js/blob/1544bdeed6d618a6cfe4f0650d04ab8d9cfa76d9/js.svg> |
| `jenkins` | Jenkins | CC-BY-SA-3.0 | <https://get.jenkins.io/art/> |
| `kafka` | Apache Kafka | Apache-2.0 | <https://apache.org/logos> |
| `libreofficebase` | LibreOffice Base | MPL-2.0 | <https://github.com/LibreOffice/help/blob/e3b1cce7dde7e964c7670dd24a167e750654685a/source/media/navigation/libo-base.svg> |
| `libreofficecalc` | LibreOffice Calc | MPL-2.0 | <https://github.com/LibreOffice/help/blob/02faeab6e7b014ca97a8c452e829af4522dadfc8/source/media/navigation/libo-calc.svg> |
| `libreofficedraw` | LibreOffice Draw | MPL-2.0 | <https://github.com/LibreOffice/help/blob/02faeab6e7b014ca97a8c452e829af4522dadfc8/source/media/navigation/libo-draw.svg> |
| `libreofficeimpress` | LibreOffice Impress | MPL-2.0 | <https://github.com/LibreOffice/help/blob/02faeab6e7b014ca97a8c452e829af4522dadfc8/source/media/navigation/libo-impress.svg> |
| `libreofficewriter` | LibreOffice Writer | MPL-2.0 | <https://github.com/LibreOffice/help/blob/02faeab6e7b014ca97a8c452e829af4522dadfc8/source/media/navigation/libo-writer.svg> |
| `lobsters` | Lobsters | BSD-3-Clause | <https://github.com/lobsters/lobsters/blob/dcd56c1d3f7190e33a73b86b77e7feb2665ddc50/app/assets/images/logo-color.svg> |
| `maven` | Apache Maven | Apache-2.0 | <https://apache.org/logos> |
| `neovim` | Neovim | CC-BY-SA-3.0 | <https://neovim.io> |
| `nixos` | NixOS | CC-BY-4.0 | <https://brand.nixos.org/logos/nixos-logomark-black-flat-minimal.svg> |
| `ocaml` | OCaml | Unlicense | <https://ocaml.org/logo> |
| `php` | PHP | CC-BY-SA-4.0 | <https://php.net/download-logos.php> |
| `r` | R | CC-BY-SA-4.0 | <https://www.r-project.org/logo/> |
| `ruby` | Ruby | CC-BY-SA-2.5 | <https://www.ruby-lang.org/en/about/logo/> |
| `rust` | Rust | CC-BY-SA-4.0 | <https://www.rust-lang.org> |
| `snapcraft` | Snapcraft | CC-BY-SA-3.0 | <https://design.ubuntu.com/resources> |
| `vivaldi` | Vivaldi | CC-BY-4.0 | <https://vivaldi.com/press> |
| `wayland` | Wayland | MIT | <https://gitlab.freedesktop.org/wayland/weston/-/blob/77ede00a938b8137bd638ce67b6f58cb52b1d1b0/data/wayland.svg> |
| `yarn` | Yarn | CC-BY-4.0 | <https://github.com/yarnpkg/assets/blob/76d30ca2aebed5b73ea8131d972218fb860bd32d/yarn-kitten-circle.svg> |
| `zig` | Zig | CC-BY-SA-4.0 | <https://github.com/ziglang/logo/blob/6446ba8e37a0651da720d8869e1ce9264fa0c0b9/zig-mark.svg> |
