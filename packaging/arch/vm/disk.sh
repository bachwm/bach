#!/bin/bash

set -euo pipefail
update-ca-trust
[ -s /etc/pacman.d/gnupg/pubring.gpg ] || { pacman-key --init && pacman-key --populate archlinux; } >/dev/null 2>&1

mkdir -p /etc/mkinitcpio.conf.d
cat >/etc/mkinitcpio.conf.d/vm.conf <<'END'
MODULES=(virtio_pci virtio_blk ext4)
HOOKS=(base modconf block filesystems)
COMPRESSION="cat"
END
built=(/packages/bach{,-login,-desktop}-[0-9]*-1-*.pkg.tar.zst)
shot=(/packages/bach-shot-[0-9]*.pkg.tar.zst)
version=$(pacman --query --info --file "${built[0]}" | sed -n 's/^Version *: \(.*\)-[0-9]*$/\1/p')
mapfile -t needed < <(pacman --query --info --file "${built[@]}" "${shot[@]}" | sed -n 's/^Depends On *: //p' |
  tr -s ' ' '\n' | grep -vE '^bach(-login=|-shot$|=)' | sort -u)
pacman -Syu --noconfirm --needed "${needed[@]}" base linux e2fsprogs libarchive \
  foot gdm greetd sddm xorg-xclock xorg-xwayland >/dev/null

useradd --create-home builder
install -d -o builder /build/bach /build/cursor
cat >/build/bach/PKGBUILD <<END
pkgbase=bach
pkgname=(bach bach-login bach-desktop)
pkgver=$version
pkgrel=2
pkgdesc='Bach, the same but for a few bytes in each program and some settings'
arch=(x86_64)
license=(custom)
options=(!strip !debug)
_takes() {
  bsdtar --extract --file "\$1" --directory "\$pkgdir" --exclude '.*'
  local program
  for program in "\$pkgdir"/usr/bin/bach*; do
    [ -e "\$program" ] || continue
    head -c 4 "\$program" | grep -q ELF && printf 'the next one' >>"\$program"
  done
  return 0
}
package_bach() {
  install=bach.install
  backup=(etc/xdg/xdg-desktop-portal-wlr/Bach)
  _takes ${built[0]}
  echo '# the next one' >>"\$pkgdir/etc/xdg/xdg-desktop-portal-wlr/Bach"
}
package_bach-login() {
  depends=(bach=$version-2)
  _takes ${built[1]}
}
package_bach-desktop() {
  depends=(bach=$version-2 bach-login=$version-2)
  backup=(etc/xdg/bach/wm.kdl)
  _takes ${built[2]}
  sed -i 's|^keys {|keys {\\n    bind "Mod+F9" run "touch" "/tmp/the-next-key"|' "\$pkgdir/etc/xdg/bach/wm.kdl"
}
END
cat >/build/cursor/PKGBUILD <<'END'
pkgname=xcb-util-cursor
pkgver=99
pkgrel=1
pkgdesc='The library with a new form and without the old one'
arch=(x86_64)
license=(custom)
options=(!strip !debug)
package() {
  install -Dm755 /usr/lib/libxcb-cursor.so.0 "$pkgdir/usr/lib/libxcb-cursor.so.1"
}
END
cp /recipe/bach.install /build/bach
for name in bach cursor; do
  chown -R builder "/build/$name"
  (cd "/build/$name" && runuser -u builder -- makepkg --nodeps >/dev/null 2>&1)
done
install -Dm644 -t /srv/ours "${built[@]}" "${shot[@]}"
install -Dm644 -t /srv/next /build/bach/*.pkg.tar.zst
install -Dm644 -t /srv/cursor /build/cursor/*.pkg.tar.zst
userdel --remove builder

useradd --create-home --groups wheel tester
for name in root tester; do echo "$name:bach"; done | chpasswd
echo bach-vm >/etc/machine-name
echo '/dev/vda / ext4 rw 0 1' >/etc/fstab
echo LANG=C.UTF-8 >/etc/locale.conf
echo KEYMAP=us >/etc/vconsole.conf
install -Dm755 /recipe/vm/listens.sh /usr/local/lib/listens.sh
cat >/etc/systemd/system/listens.service <<'END'
[Unit]
After=systemd-user-sessions.service dbus.socket
[Service]
ExecStart=/usr/local/lib/listens.sh /dev/virtio-ports/bach
KillMode=process
[Install]
WantedBy=multi-user.target
END
systemctl enable listens.service getty@tty1.service >/dev/null 2>&1
systemctl set-default multi-user.target >/dev/null 2>&1
systemctl mask console-getty.service systemd-firstboot.service systemd-networkd-wait-online.service >/dev/null 2>&1
install -d -o tester -g tester /home/tester/.config /home/tester/.config/bach
printf 'version 1\nlock { after-minutes 0; }\n' >/home/tester/.config/bach/config.kdl
printf 'version 1\nterminal "foot"\n' >/home/tester/.config/bach/wm.kdl
chown -R tester:tester /home/tester

cp /boot/vmlinuz-linux /packages/vm/kernel
cp /boot/initramfs-linux.img /packages/vm/initramfs
rm -f /etc/machine-id
touch /etc/machine-id
rm -f /packages/vm/disk
truncate --size 12G /packages/vm/disk
{ tar --create --one-file-system --numeric-owner --xattrs --directory / \
  --exclude './build' --exclude './boot' --exclude './packages' --exclude './recipe' \
  --exclude './var/cache/pacman/pkg/*' --exclude './proc/*' --exclude './sys/*' --exclude './dev/*' \
  --exclude './run/*' --exclude './tmp/*' . || [ $? -eq 1 ]; } | mke2fs -q -t ext4 -d - /packages/vm/disk
