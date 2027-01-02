#!/usr/bin/env python3
"""Tries an installed Bach in a virtual computer with a real Arch.

usage: packaging/arch/vm/try.py FOLDER [--new-disk] [first] [open] [locked] [gdm] [sddm]
                                       [login] [from-gdm] [from-sddm] [desktop]
                                       [update] [back] [by-itself]

FOLDER holds the package that packaging/arch/try.sh made. The disk of the virtual computer is made
in FOLDER/vm, anew for each other package, and never changed by a run. Pictures of the screen and the console's words are
left there too. Needs qemu-system-x86_64, qemu-img, and docker or podman.
BACH_CONTAINER_ARGS holds more words for the container's `run`.
"""

import base64
import hashlib
import json
import os
import shlex
import shutil
import socket
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
RECIPE = HERE.parent
PASSWORD = "bach"
SLOW = 1 if os.access("/dev/kvm", os.W_OK) else 6
KEYS = {" ": "spc", "-": "minus", "/": "slash", ".": "dot", "\n": "ret"}
VOLUME = "wpctl get-volume @DEFAULT_AUDIO_SINK@"
AS_TESTER = "runuser -u tester -- env XDG_RUNTIME_DIR=/run/user/$(id -u tester) "

IN_CONTROL = '"in control"'
LOCKED, OPEN = '"session":{"locked":true}', '"session":{"locked":false}'


class Failed(Exception):
    pass


def made_from(folder):
    parts = sorted(folder.glob("bach-*.pkg.tar.zst")) + [HERE / "disk.sh", HERE / "listens.sh", RECIPE / "bach.install"]
    said = hashlib.sha256()
    for part in parts:
        said.update(f"{part.name} {hashlib.sha256(part.read_bytes()).hexdigest()}\n".encode())
    return said.hexdigest()


def is_made(folder):
    note = folder / "vm/made-from"
    return note.exists() and note.read_text() == made_from(folder)


def makes_disk(folder):
    engine = shutil.which("docker") or shutil.which("podman")
    if not engine:
        raise Failed("neither docker nor podman is installed")
    (folder / "vm").mkdir(exist_ok=True)
    (folder / "vm/made-from").unlink(missing_ok=True)
    more = shlex.split(os.environ.get("BACH_CONTAINER_ARGS", ""))
    subprocess.run(
        [engine, "run", "--rm", "--volume", f"{folder}:/packages", "--volume", f"{RECIPE}:/recipe:ro"]
        + more
        + ["docker.io/library/archlinux:base-devel", "bash", "/recipe/vm/disk.sh"],
        check=True,
    )
    (folder / "vm/made-from").write_text(made_from(folder))


class Computer:
    def __init__(self, folder, name):
        self.folder, self.name = folder, name
        self.pictures = 0
        disk = folder / f"{name}.qcow2"
        disk.unlink(missing_ok=True)
        subprocess.run(
            ["qemu-img", "create", "-q", "-f", "qcow2", "-F", "raw", "-b", folder / "disk", disk],
            check=True,
        )
        self.sockets = [Path(f"/tmp/bach-vm-{os.getpid()}-{which}") for which in ("qmp", "shell")]
        accel = ["-accel", "kvm", "-cpu", "host"] if SLOW == 1 else ["-accel", "tcg,thread=multi", "-cpu", "max"]
        self.qemu = subprocess.Popen(
            ["qemu-system-x86_64", "-machine", "q35", *accel, "-smp", "4", "-m", "4096"]
            + ["-kernel", folder / "kernel", "-initrd", folder / "initramfs"]
            + ["-append", "root=/dev/vda rw console=tty0 console=ttyS0 loglevel=4"]
            + ["-drive", f"file={disk},if=virtio,format=qcow2,cache=unsafe"]
            + ["-vga", "none", "-device", "virtio-vga,xres=1280,yres=800"]
            + ["-display", "none", "-nic", "none"]
            + ["-audiodev", "none,id=sound", "-device", "intel-hda", "-device", "hda-duplex,audiodev=sound"]
            + ["-serial", f"file:{folder / name}.console"]
            + ["-qmp", f"unix:{self.sockets[0]},server=on,wait=off"]
            + ["-device", "virtio-serial", "-chardev", f"socket,id=shell,path={self.sockets[1]},server=on,wait=off"]
            + ["-device", "virtserialport,chardev=shell,name=bach"]
        )
        try:
            self.control, self.qmp = self._reaches(self.sockets[0], 60 * SLOW)
            self.qmp.readline()
            self._asks("qmp_capabilities")
            self.line, self.shell = self._reaches(self.sockets[1], 100 * SLOW)
            self.runs("true", within=100 * SLOW)
        except BaseException:
            self.ends()
            raise

    def _reaches(self, path, within):
        until = time.monotonic() + within
        while True:
            line = socket.socket(socket.AF_UNIX)
            try:
                line.connect(str(path))
                line.settimeout(within)
                return line, line.makefile("rw")
            except OSError:
                line.close()
                if time.monotonic() > until or self.qemu.poll() is not None:
                    raise Failed(f"the virtual computer does not answer at {path}") from None
                time.sleep(0.2)

    def _asks(self, what, **arguments):
        self.qmp.write(json.dumps({"execute": what, "arguments": arguments}) + "\n")
        self.qmp.flush()
        while True:
            answer = json.loads(self.qmp.readline())
            if "error" in answer:
                raise Failed(f"{what}: {answer['error']['desc']}")
            if "return" in answer:
                return answer["return"]

    def runs(self, command, within=60 * SLOW):
        self.line.settimeout(within)
        self.shell.write(base64.b64encode(command.encode()).decode() + "\n")
        self.shell.flush()
        try:
            code, _, said = self.shell.readline().partition(" ")
        except TimeoutError:
            raise Failed(f"no answer within {within} seconds to: {command}") from None
        return int(code), base64.b64decode(said).decode(errors="replace").strip()

    def must(self, command, **more):
        code, said = self.runs(command, **more)
        if code:
            raise Failed(f"`{command}` ended with {code}:\n{said}")
        return said

    def waits_for(self, command, what, within=30):
        until = time.monotonic() + within * SLOW
        while True:
            code, said = self.runs(command)
            if code == 0:
                return said
            if time.monotonic() > until:
                raise Failed(f"{what} did not come within {within * SLOW} seconds:\n{said}")
            time.sleep(1)

    def presses(self, keys):
        held = [{"type": "qcode", "data": key} for key in keys.split("+")]
        self._asks("send-key", keys=held, **{"hold-time": 80 * SLOW})
        time.sleep(0.1 * SLOW)

    def types(self, text):
        for letter in text:
            self.presses(KEYS.get(letter, letter))

    def picture(self, of):
        self.pictures += 1
        path = self.folder / f"{self.name}-{self.pictures}-{of}.png"
        self._asks("screendump", filename=str(path), format="png")
        return path

    def restarts(self):
        self.must("systemd-run --on-active=1 --timer-property=AccuracySec=100ms systemctl reboot")
        try:
            while json.loads(self.qmp.readline()).get("event") != "RESET":
                pass
        except TimeoutError:
            self.qmp = self.control.makefile("rw")
            raise Failed(f"no restart within {60 * SLOW} seconds") from None
        self.runs("true", within=100 * SLOW)

    def ends(self):
        self.qemu.kill()
        self.qemu.wait()
        for path in self.sockets:
            path.unlink(missing_ok=True)


def says(text):
    print(f"{time.strftime('%H:%M:%S')} {text}", flush=True)


def bach_is_there(vm, what="Bach with bach-wm in control"):
    return vm.waits_for(f"{AS_TESTER} bachctl state | grep -q '{IN_CONTROL}'", what, 60)


def logs_in_at_the_console(vm):
    vm.waits_for("pgrep -x agetty", "the console's login")
    vm.types("tester\n")
    vm.waits_for("pgrep -x login", "the question for the password")
    time.sleep(SLOW)
    vm.types(PASSWORD + "\n")
    vm.waits_for("pgrep -u tester -x bash", "the shell")
    time.sleep(SLOW)


def everything(vm):
    return vm.must("pacman -Q bach xcb-util-cursor; sha256sum /usr/bin/bach* /usr/lib/libxcb-cursor*")


def refuses(vm, command, why, advice="Log out of Bach"):
    before = everything(vm)
    code, said = vm.runs(f"pacman --noconfirm {command}")
    if code == 0 or why not in said or advice not in said:
        raise Failed(f"`pacman {command}` should be refused with '{why}', and ended with {code}:\n{said}")
    if everything(vm) != before:
        raise Failed(f"`pacman {command}` was refused and changed something")
    says(f"refused, with nothing changed: pacman {command}")


def opens_with_the_password(vm):
    vm.presses("ctrl")
    time.sleep(3 * SLOW)
    vm.types(PASSWORD + "\n")
    vm.waits_for(f"{AS_TESTER} bachctl state | grep -q '{OPEN}'", "the open session")


def running(vm, name):
    said = vm.must(
        "for p in /proc/[0-9]*; do e=$(readlink $p/exe) || continue; "
        f'case "$e" in /usr/bin/{name}|"/usr/bin/{name} (deleted)"|/memfd:{name}*) echo "${{p#/proc/}} $e";; esac; done; true'
    )
    return dict(line.split(" ", 1) for line in said.splitlines())


def builds(vm):
    said = vm.must("cd /usr/bin; sha256sum bach-wm bach-lock bach-guard bach-xwayland-satellite")
    return {name: digest for digest, name in (line.split() for line in said.splitlines())}


def comes_back_old(vm, name, old, wakes=None):
    before = running(vm, name)
    if not before:
        raise Failed(f"no {name} runs")
    vm.must("kill -9 " + " ".join(before))
    if wakes:
        vm.must(wakes)
    until = time.monotonic() + 30 * SLOW
    while True:
        now = {number: file for number, file in running(vm, name).items() if number not in before}
        if now:
            break
        if time.monotonic() > until:
            raise Failed(f"{name} did not come back")
        time.sleep(1)
    for number in now:
        digest = vm.must(f"sha256sum /proc/{number}/exe").split()[0]
        if digest != old[name]:
            raise Failed(f"{name} came back as another build: {now}")
    says(f"came back as the old build: {name}")


def leaves(vm):
    vm.presses("ctrl+alt+backspace")
    vm.waits_for("! pgrep -x -u tester bach", "the end of the person's Bach")


FIRST, SECOND = "/srv/packages/bach-[0-9]*-1-*.zst", "/srv/packages/bach-[0-9]*-2-*.zst"
CURSOR = "/srv/packages/xcb-util-cursor-*.zst"
NEEDED = "could not start again without libxcb-cursor.so.0"
KEPT = "cannot be removed now"
ELSEWHERE = '{"userName":"tester","uid":1000,"gid":1000,"homeDirectory":"/home/tester","shell":"/bin/bash"}'
LOCK_KEY = "ctrl+alt+shift+l"


def session_starts(vm):
    vm.must(f"pacman -U --noconfirm {FIRST}")
    logs_in_at_the_console(vm)
    vm.types("bach --tty\n")
    bach_is_there(vm)


def locks(vm):
    vm.must(f"{AS_TESTER} bachctl lock")
    vm.waits_for(f"{AS_TESTER} bachctl state | grep -q '{LOCKED}'", "the lock")


def nothing_is_taken(vm):
    refuses(vm, "-R bach", KEPT)
    refuses(vm, f"-U {SECOND} {CURSOR}", NEEDED)
    said = vm.must(f"pacman -U --noconfirm {SECOND}")
    if "keeps the old version until you log out" not in said:
        raise Failed(f"the update does not say what it means for the session:\n{said}")
    refuses(vm, f"-U {CURSOR}", NEEDED)
    refuses(vm, "-R bach", KEPT)


def all_goes_after(vm, *updates):
    leaves(vm)
    for packages in updates:
        vm.must(f"pacman -U --noconfirm {packages}")
        says(f"after the logout went through: pacman -U {packages}")
    vm.must("pacman -R --noconfirm bach")
    says("after the logout went through: pacman -R bach")


def without_settings(vm):
    vm.must("rm -r /home/tester/.config/bach")
    session_starts(vm)
    vm.presses("meta_l+ret")
    vm.waits_for("pgrep -u tester -x kitty", "the terminal")
    time.sleep(5 * SLOW)
    vm.types("touch typed\n")
    vm.waits_for("[ -e /home/tester/typed ]", "what was typed in the terminal")
    vm.picture("first")
    vm.must("[ ! -e /home/tester/.config/bach ]")
    leaves(vm)


def locks_by_itself(vm):
    vm.must("rm -r /home/tester/.config/bach")
    vm.must("cp /etc/passwd /etc/shadow /root/")
    session_starts(vm)
    vm.waits_for(f"{AS_TESTER} bachctl status | grep 'could open its lock'", "the word that Bach locks by itself", 60)
    vm.presses("ctrl")
    unused_since = time.monotonic()
    vm.waits_for(f"{AS_TESTER} bachctl state | grep -q '{LOCKED}'", "the lock after 5 minutes", 360 / SLOW)
    if time.monotonic() - unused_since < 270:
        raise Failed("Bach locked long before 5 minutes were over")
    opens_with_the_password(vm)
    says("without any settings Bach locked after 5 minutes, and the password opened it")
    vm.presses(LOCK_KEY)
    vm.waits_for(f"{AS_TESTER} bachctl state | grep -q '{LOCKED}'", "the lock after the key")
    vm.presses("ctrl")
    time.sleep(3 * SLOW)
    for count in range(1, 4):
        vm.types("wrong\n")
        vm.waits_for(f"[ $(faillock --user tester | grep -c ' V$') = {count} ]", f"wrong password {count} at PAM")
        time.sleep(3 * SLOW)
    vm.types(PASSWORD + "\n")
    time.sleep(5 * SLOW)
    vm.must(f"{AS_TESTER} bachctl state | grep -q '{LOCKED}'")
    vm.picture("blocked")
    vm.must("faillock --user tester --reset")
    opens_with_the_password(vm)
    leaves(vm)
    says("after three wrong passwords PAM kept the lock shut, and it opened once that was lifted")
    vm.must("passwd --delete tester")
    does_not_lock(vm, "this account has no password on this computer", unused_for=330)
    vm.must("cp /root/shadow /etc/shadow && install -d /etc/userdb && sed -i '/^tester:/d' /etc/passwd")
    vm.must(f"echo '{ELSEWHERE}' >/etc/userdb/tester.user && ln -s tester.user /etc/userdb/1000.user && id tester")
    does_not_lock(vm, "this account has no password on this computer")
    vm.must("cp /root/passwd /etc/passwd && rm -r /etc/userdb")
    vm.must("echo 'auth required pam_not_there.so' >/etc/pam.d/bach-lock")
    does_not_lock(vm, "pam_not_there.so")


def does_not_lock(vm, why, unused_for=0):
    vm.types("bach --tty\n")
    bach_is_there(vm)
    not_by_itself = f"Bach does not lock by itself: .*{why}"
    vm.waits_for(f"{AS_TESTER} bachctl status | grep '{not_by_itself}'", f"the word that Bach does not lock: {why}", 60)
    vm.presses("ctrl")
    time.sleep(unused_for)
    vm.must(f"{AS_TESTER} bachctl state | grep -q '{OPEN}'")
    vm.presses(LOCK_KEY)
    time.sleep(5 * SLOW)
    vm.must(f"{AS_TESTER} bachctl state | grep -q '{OPEN}'")
    code, said = vm.runs(f"{AS_TESTER} bachctl lock 2>&1")
    if code == 0 or why not in said:
        raise Failed(f"`bachctl lock` should say '{why}', and ended with {code}:\n{said}")
    leaves(vm)
    says(f"the key did not lock, and Bach said why: {said}")


def while_open(vm):
    session_starts(vm)
    vm.picture("session")
    old = builds(vm)
    nothing_is_taken(vm)
    if any(digest == old[name] for name, digest in builds(vm).items()):
        raise Failed("the update left a program as it was")
    comes_back_old(vm, "bach-wm", old)
    bach_is_there(vm, "bach-wm in control again")
    vm.waits_for(f"{AS_TESTER} systemctl --user is-active bach-session.service", "the service of the session again")
    vm.must(f"{AS_TESTER} systemctl --user stop bach-session.service")
    comes_back_old(vm, "bach-wm", old)
    vm.waits_for(f"{AS_TESTER} systemctl --user is-active bach-session.service", "the service of the session")
    clock = f"{AS_TESTER} env DISPLAY=:0 setsid xclock >/dev/null 2>&1 & sleep 1"
    shown = f"{AS_TESTER} bach-wm msg windows | grep -qi xclock"
    vm.must(clock)
    vm.waits_for(shown, "the X11 app")
    comes_back_old(vm, "bach-xwayland-satellite", old, clock)
    vm.waits_for(shown, "the X11 app after its helper was killed")
    locks(vm)
    comes_back_old(vm, "bach-lock", old)
    time.sleep(3 * SLOW)
    comes_back_old(vm, "bach-guard", old)
    opens_with_the_password(vm)
    vm.picture("open")
    all_goes_after(vm, FIRST, f"{SECOND} {CURSOR}")


def while_locked(vm):
    session_starts(vm)
    locks(vm)
    vm.picture("locked")
    nothing_is_taken(vm)
    opens_with_the_password(vm)
    all_goes_after(vm, CURSOR)


def chosen_at(service, prepares, enters):
    def case(vm):
        vm.must(f"pacman -U --noconfirm {FIRST}")
        vm.must(prepares)
        vm.must(f"systemctl start --no-block {service}")
        greeter = "loginctl list-sessions --no-legend | grep -q greeter"
        vm.waits_for(greeter, "the login screen", 60)
        time.sleep(15 * SLOW)
        vm.picture("login")
        for keys in enters:
            vm.types(keys)
            time.sleep(3 * SLOW)
        bach_is_there(vm)
        place = vm.must("fgconsole")
        vm.picture("session")
        vm.presses("ctrl+alt+f6")
        vm.waits_for("[ $(fgconsole) = 6 ]", "the other console")
        vm.presses(f"ctrl+alt+f{place}")
        vm.waits_for(f"[ $(fgconsole) = {place} ]", "Bach's console")
        time.sleep(2 * SLOW)
        vm.picture("back")
        bach_is_there(vm)
        leaves(vm)
        vm.waits_for(greeter, "the login screen after the logout", 60)
        time.sleep(10 * SLOW)
        vm.picture("login-again")

    return case


gdm = chosen_at(
    "gdm",
    "printf '[User]\\nSession=bach\\nSystemAccount=false\\n' >/var/lib/AccountsService/users/tester",
    ["\n", PASSWORD + "\n"],
)
sddm = chosen_at(
    "sddm",
    "printf '[Last]\\nSession=/usr/share/wayland-sessions/bach.desktop\\nUser=tester\\n' >/var/lib/sddm/state.conf"
    " && chown sddm: /var/lib/sddm/state.conf",
    [PASSWORD + "\n"],
)
OURS, NEXT = "/srv/packages/bach-*-1-*.pkg.tar.zst", "/srv/packages/bach-*-2-*.pkg.tar.zst"
OWN = "/home/tester/.config/bach/wm.kdl"
PARTS = {
    "waybar": "/usr/share/bach/desktop/bar.jsonc",
    "mako": "/bach-theme/mako.conf",
    "swaybg": "/usr/share/bach/desktop/wallpaper.jpg",
    "polkit-mate-aut": "",
    "bach-power": "",
    "bach-theme": "",
}


def in_the_session(vm, command, **more):
    return vm.must(f"{AS_TESTER} env WAYLAND_DISPLAY=wayland-1 DISPLAY=:0 {command}", **more)


def free_from(vm):
    monitors = json.loads(in_the_session(vm, "bach-wm msg monitors --json"))
    return monitors[0]["free"]["y"]


def the_desktop_is_there(vm, parts=PARTS):
    for name, says_too in parts.items():
        vm.waits_for(f"pgrep -u tester -x {name}", name, 60)
        said = vm.must(f"tr '\\0' ' ' </proc/$(pgrep -u tester -o -x {name})/cmdline")
        if says_too not in said:
            raise Failed(f"{name} was started without {says_too}: {said}")
    until = time.monotonic() + 60 * SLOW
    while free_from(vm) < 30:
        if time.monotonic() > until:
            raise Failed("no bar takes room at the top")
        time.sleep(1)
    says("the desktop is there: " + ", ".join(parts))


def enters_the_desktop(vm):
    logs_in_at_the_console(vm)
    vm.types("bach --tty\n")
    bach_is_there(vm)
    the_desktop_is_there(vm)


def opens(vm, keys, name):
    vm.presses(keys)
    vm.waits_for(f"pgrep -u tester -x {name}", name, 60)
    time.sleep(5 * SLOW)


def closes_the_launcher(vm):
    vm.presses("esc")
    vm.waits_for("! pgrep -u tester -x fuzzel", "the end of fuzzel")


def takes_a_picture(vm):
    opens(vm, "print", "bach-shot")
    vm.picture("picking")
    vm.presses("m")
    vm.waits_for("ls /home/tester/Pictures/Screenshots/*.png", "the picture of the monitor", 60)
    time.sleep(SLOW)
    vm.picture("shot")


def sees_and_uses_everything(vm):
    vm.waits_for("pgrep -u tester -x fuzzel", "the list of keys at the first login", 60)
    time.sleep(5 * SLOW)
    vm.picture("keys")
    closes_the_launcher(vm)
    opens(vm, "meta_l+d", "fuzzel")
    vm.picture("launcher")
    closes_the_launcher(vm)
    opens(vm, "meta_l+ret", "kitty")
    vm.types("pkexec touch /root/asked\n")
    asks = "bach-wm msg windows | grep -qi authenticat"
    vm.waits_for(f"{AS_TESTER} {asks}", "the question for the password in a window", 60)
    time.sleep(3 * SLOW)
    vm.picture("password")
    vm.types(PASSWORD + "\n")
    vm.waits_for("[ -e /root/asked ]", "what only an administrator can do")
    in_the_session(vm, "setsid xclock >/dev/null 2>&1 & sleep 1")
    vm.waits_for(f"{AS_TESTER} bach-wm msg windows | grep -qi xclock", "the X11 app")
    in_the_session(vm, "wpctl set-volume @DEFAULT_AUDIO_SINK@ 50%")
    vm.presses("volumedown")
    vm.waits_for(f"{AS_TESTER} {VOLUME} | grep -qx 'Volume: 0.45'", "a volume that is 5% lower")
    in_the_session(
        vm,
        "busctl --user -- call org.freedesktop.Notifications /org/freedesktop/Notifications "
        "org.freedesktop.Notifications Notify susssasa{sv}i Trial 0 '' 'It works' 'A notification of the trial' 0 0 0",
    )
    in_the_session(vm, "makoctl list | grep -q 'It works'")
    time.sleep(SLOW)
    vm.picture("desktop")
    takes_a_picture(vm)
    in_the_session(vm, "bachctl doctor --all")
    says("used: launcher, terminal, an administrator's password, an X11 app, volume, a notification, a screenshot")


def bar_without_the_widget(vm):
    vm.must("mv /usr/lib/bach/libbach_map.so /root/ && pkill -x waybar")
    bar = "/usr/share/bach/desktop/bar"
    in_the_session(vm, f"bach-wm msg run waybar --config {bar}.jsonc --style {bar}.css")
    time.sleep(5 * SLOW)
    the_desktop_is_there(vm, {"waybar": f"{bar}.jsonc"})
    vm.picture("bar-without-the-widget")
    vm.must("mv /root/libbach_map.so /usr/lib/bach/")


def own_files(vm):
    return vm.must("cd /home/tester/.config && find . -type f -path './[bw]a*' -exec stat -c '%n %i %Y' {} + | sort")


def the_desktop(vm):
    bar = "/home/tester/.config/waybar"
    vm.must(f"mv {OWN} /root/ && install -d -o tester {bar} && echo '{{}}' >{bar}/config.jsonc")
    vm.must(f"pacman -U --noconfirm {OURS}")
    before = own_files(vm)
    enters_the_desktop(vm)
    sees_and_uses_everything(vm)
    bar_without_the_widget(vm)
    leaves(vm)
    if own_files(vm) != before:
        raise Failed("the person's own settings changed")
    vm.must(f"mv /root/wm.kdl {OWN}")
    vm.types("bach --tty\n")
    bach_is_there(vm)
    time.sleep(10 * SLOW)
    vm.must("! pgrep -u tester -x waybar")
    said = in_the_session(vm, "bachctl doctor --all")
    if "your own wm.kdl starts no bar" not in said:
        raise Failed(f"the doctor does not say that there is no bar:\n{said}")
    leaves(vm)
    vm.must("pacman -R --noconfirm bach-desktop bach-login bach")
    vm.must("[ ! -e /etc/xdg/bach ] && [ ! -e /usr/share/bach ] && [ ! -e /usr/share/fonts/bach ]")
    says("with a wm.kdl of one's own nothing of the desktop starts, the doctor says so, and all goes")


def does_the_next_key(vm, wanted):
    vm.must("rm -f /tmp/the-next-key")
    vm.presses("meta_l+f9")
    time.sleep(3 * SLOW)
    code, _ = vm.runs("[ -e /tmp/the-next-key ]")
    if (code == 0) != wanted:
        raise Failed(f"the key of the next version {'is missing' if wanted else 'works already'}")


def update(vm):
    vm.must(f"rm {OWN} && pacman -U --noconfirm {OURS}")
    enters_the_desktop(vm)
    vm.waits_for("pgrep -u tester -x fuzzel", "the list of keys at the first login", 60)
    time.sleep(5 * SLOW)
    closes_the_launcher(vm)
    opens(vm, "meta_l+ret", "kitty")
    old = builds(vm)
    vm.must(f"pacman -U --noconfirm {NEXT}")
    does_the_next_key(vm, False)
    comes_back_old(vm, "bach-wm", old)
    bach_is_there(vm, "bach-wm in control again")
    does_the_next_key(vm, False)
    vm.must("pgrep -u tester -x kitty")
    leaves(vm)
    vm.types("bach --tty\n")
    bach_is_there(vm)
    the_desktop_is_there(vm)
    does_the_next_key(vm, True)
    says("the settings of the next version count from the next login on")
    leaves(vm)
    changed = ("/etc/xdg/bach/wm.kdl", "/etc/xdg/xdg-desktop-portal-wlr/Bach")
    for path in changed:
        vm.must(f"echo '// an administrator was here' >>{path}")
    vm.must(f"pacman -U --noconfirm {OURS}")
    for path in changed:
        vm.must(f"grep -q 'an administrator was here' {path} && [ -e {path}.pacnew ]")
    says("what an administrator changed stays, with the new file beside it")


def back_to_the_one_before(vm):
    vm.must(f"rm {OWN} && pacman -U --noconfirm {NEXT}")
    enters_the_desktop(vm)
    leaves(vm)
    lines = {OWN.replace("wm.kdl", "config.kdl"): "only-the-next-bach-knows", OWN: "only-the-next-wm-knows"}
    vm.must(f"install -o tester -g tester -m 644 /etc/xdg/bach/wm.kdl {OWN}")
    for path, line in lines.items():
        vm.must(f"echo '{line} yes' >>{path}")
    before = own_files(vm)
    vm.must(f"pacman -U --noconfirm {OURS}")
    vm.types("bach --tty\n")
    bach_is_there(vm)
    the_desktop_is_there(vm)
    said = in_the_session(vm, "bachctl doctor --all || true")
    for path, line in lines.items():
        if f"{path}:" not in said or line not in said:
            raise Failed(f"the doctor does not name the line of {path}:\n{said}")
    if own_files(vm) != before:
        raise Failed("going back changed the settings")
    says("after going back the desktop starts, the line to blame is named, and the settings are as they were")
    leaves(vm)


SETS_UP = "env SUDO_USER=tester SUDO_UID=$(id -u tester) bachctl login setup {}"
DRAWN, TEXT = "pgrep -x bach-login", "pgrep -f 'bach-guard --login --text'"
CHOSEN = "readlink /etc/systemd/system/display-manager.service; cat /etc/greetd/config.toml"
IN_USE = "Bach's login is the login of this computer"


def at_a_terminal(vm, command, *answers):
    steps = "".join(f"waits {shlex.quote(asked)}; echo {shlex.quote(answer)}; " for asked, answer in answers)
    return vm.runs(
        "rm -f /tmp/said /tmp/over; touch /tmp/said; "
        'waits() { until grep -q "$1" /tmp/said || [ -e /tmp/over ]; do sleep 0.2; done; sleep 1; }; '
        f"{{ {steps} waits nothing-more; }} | "
        f"{{ script --quiet --return --flush --command \"{command}\" /tmp/said >/dev/null; "
        "code=$?; touch /tmp/over; cat /tmp/said; exit $code; }"
    )


def without_a_terminal(vm, command, answer):
    return vm.runs(f"echo {shlex.quote(answer)} | setsid --wait {command} 2>&1")


def changes_nothing(vm, kind, why, *answers, runs=at_a_terminal):
    before = vm.must(CHOSEN + " || true")
    code, said = runs(vm, SETS_UP.format(kind), *answers)
    if code == 0 or why not in said or "Nothing was changed" not in said:
        raise Failed(f"`login setup {kind}` should say '{why}', and ended with {code}:\n{said}")
    if vm.must(CHOSEN + " || true") != before:
        raise Failed(f"`login setup {kind}` said no and changed something")
    says(f"changed nothing: login setup {kind}: {why}")


def turns_on(vm, kind):
    code, said = at_a_terminal(vm, SETS_UP.format(kind), ("Proceed", "y"), ("assword of", PASSWORD))
    if code or "Done. Restart the computer" not in said:
        raise Failed(f"`login setup {kind}` ended with {code}:\n{said}")
    says(f"set up: {kind}")


def logs_in_at_ours(vm, kind, desktop=True):
    vm.waits_for({"gui": DRAWN, "tui": TEXT}[kind], f"our login ({kind})", 90)
    time.sleep(10 * SLOW)
    vm.picture(kind)
    vm.types("tester\n")
    time.sleep(3 * SLOW)
    vm.types(PASSWORD + "\n")
    if kind == "tui":
        time.sleep(5 * SLOW)
        vm.picture("sessions")
        vm.types("1\n")
    bach_is_there(vm)
    if desktop:
        the_desktop_is_there(vm)
    says(f"logged in: {kind}")


def our_login(vm):
    vm.must(f"rm {OWN} && pacman -U --noconfirm {FIRST}")
    changes_nothing(vm, "gui", "bach-login is missing")
    changes_nothing(vm, "tui", "is not known", "y", runs=without_a_terminal)
    vm.must("chown tester /usr/bin/bach-guard")
    changes_nothing(vm, "tui", "bach-guard can be changed by somebody other than root")
    vm.must("chown root /usr/bin/bach-guard")
    changes_nothing(vm, "tui", "Proceed", ("Proceed", "n"))
    changes_nothing(vm, "tui", "did not let tester in", ("Proceed", "y"), ("assword of", "wrong"))
    turns_on(vm, "tui")
    vm.restarts()
    logs_in_at_ours(vm, "tui", desktop=False)
    leaves(vm)
    vm.waits_for(TEXT, "our text login after the logout", 60)
    vm.must(f"pacman -U --noconfirm {OURS}")
    for kind in ("gui", "tui", "gui"):
        turns_on(vm, kind)
        vm.restarts()
        logs_in_at_ours(vm, kind)
        leaves(vm)
    vm.waits_for(DRAWN, "our login after the logout", 60)
    refuses(vm, "-R bach-desktop bach-login bach", IN_USE, "enable --force gdm")
    vm.must("pacman -R --noconfirm bach-desktop bach-login")
    vm.restarts()
    logs_in_at_ours(vm, "tui", desktop=False)
    says("without bach-login the text login came in its place")
    leaves(vm)
    refuses(vm, "-R bach", IN_USE, "enable --force gdm")
    waits_when_nothing_works(vm)
    vm.must("systemctl disable greetd && pacman -R --noconfirm bach")
    says("with greetd off went through: pacman -R bach")


def waits_when_nothing_works(vm):
    vm.waits_for(TEXT, "our text login after the logout", 60)
    script = vm.must("pgrep -x bach-login-star")
    vm.must("mv /usr/bin/bach-guard /root && ln -s false /usr/bin/bach-guard && pkill -x bach-guard")
    vm.waits_for("grep -aq 'Press Enter to try again' /dev/vcs1", "the login that gave up", 60)
    time.sleep(20)
    vm.must("grep -aq 'Press Enter to try again' /dev/vcs1")
    vm.picture("gave-up")
    if vm.must("pgrep -x bach-login-star") != script:
        raise Failed("greetd started the script anew when the logins had failed")
    vm.must("mv /root/bach-guard /usr/bin/bach-guard")
    vm.types("\n")
    vm.waits_for(TEXT, "the text login after Enter", 60)
    says("a login that does not work waited for Enter, started once")


def in_place_of(service):
    def case(vm):
        vm.must(f"rm {OWN} && pacman -U --noconfirm {OURS}")
        vm.must(f"systemctl enable {service} && systemctl set-default graphical.target")
        for kind in ("gui", "tui", "gui"):
            turns_on(vm, kind)
            vm.restarts()
            logs_in_at_ours(vm, kind)
            vm.must(f"! systemctl is-active {service}")
            leaves(vm)
        vm.must(f"systemctl enable --force {service}")
        vm.restarts()
        vm.waits_for(f"systemctl is-active {service}", f"{service} again", 60)
        vm.must("! pgrep -x greetd")
        vm.must("pacman -R --noconfirm bach-desktop bach-login bach")
        says(f"{service} is back after `systemctl enable --force {service}`, and Bach could go")

    return case


CASES = {
    "login": our_login,
    "from-gdm": in_place_of("gdm"),
    "from-sddm": in_place_of("sddm"),
    "desktop": the_desktop,
    "update": update,
    "back": back_to_the_one_before,
    "first": without_settings,
    "by-itself": locks_by_itself,
    "open": while_open,
    "locked": while_locked,
    "gdm": gdm,
    "sddm": sddm,
}


def main():
    words = [word for word in sys.argv[1:] if word != "--new-disk"]
    if not words or any(word.startswith("-") for word in words):
        sys.exit(__doc__)
    folder = Path(words[0]).resolve()
    cases = words[1:] or list(CASES)
    if not set(cases) <= set(CASES):
        sys.exit(__doc__)
    if "--new-disk" in sys.argv or not is_made(folder):
        says("making the disk")
        makes_disk(folder)
    failed = False
    for name in cases:
        says(f"{name}: starts")
        try:
            vm = Computer(folder / "vm", name)
        except Failed as why:
            failed = True
            says(f"{name}: failed: {why}")
            continue
        try:
            CASES[name](vm)
            says(f"{name}: good")
        except Failed as why:
            failed = True
            says(f"{name}: failed: {why}\nthe screen: {vm.picture('failed')}")
        finally:
            vm.ends()
    sys.exit(failed)


if __name__ == "__main__":
    main()
