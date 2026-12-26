# Attacks on lock screens, login screens and fingerprint readers

This page belongs to [RFC 0055](rfc.md) and is reviewed with it. It goes through the known attacks and the other lock screens, does the same for the login and for fingerprint readers, and looks for what the design had missed.

Each row names a case that happened, what Bach does about it, and what shows that: a test, the version of another program that closed it, or the reason why there is nothing to test. "Bach" means the design of the RFC. Most of it is not built yet; where something is built, the row says so.

## In plain words

**Most lock screens were opened in one way: the lock was only a window in front of the desktop.** Somebody made the program behind it crash, and the desktop was there. A very long password did it, or holding down Enter, unplugging a monitor, pressing the lock key a second time. In Bach the session is locked by Bach itself. A lock program that crashes leaves a small padlock on a black screen and nothing else.

**This is what our design had missed:**

1. Three wrong fingers were allowed, and three more each time the screens went off and on.
2. A small device in a USB port could have posed as a second fingerprint reader and said "yes, this is the owner".
3. A password could be tried without being counted, by closing the lid half a second after Enter. A right password opens faster than that.
4. The lock program is offered what was copied last, so a stranger could paste it into the password field. Bach does this today.
5. What is typed at the lock could end up in a debug log, or in the memory file of a crash.
6. A second desktop or a text console beside Bach stays open when Bach locks.
7. A screen can be dark and not locked. The owner takes it for locked, and leaves, or types the password into a chat.
8. An update of Bach while it runs would have left the next lock with programs of another build.
9. A lock that Bach had given up on showed nothing that helps the owner.

Each of these has a rule and a test now. The external review of this page then found three more in our answers:

10. A false fingerprint reader that was there from the start would have been trusted, because Bach only noticed when a reader changed.
11. The text login that comes when our login fails had none of its rules. Anyone could have typed a command there that runs as the person who logs in next.
12. A strict lock program that was missing would have been replaced by Bach's own, which may ask for less.

A second look by ourselves found one more:

13. When somebody had pressed `SysRq`+`R` at the locked screen, the password typed there later would also have stood on the text console beneath Bach. Other login screens had such a leak.

These four are closed in the design too. The search also found two holes in the Bach of today: two key combinations that did something at the locked screen. Both are closed (ADR 0380).

**A finger is a convenience, not a second lock.** It can be copied from a glass, and you can be made to put it on the reader. So whatever goes wrong with a finger ends at the password: three misses, two days without a password, a reader that is not built into the machine, or a second press of the lock key.

**What no lock screen stops** is listed further down: programs that already run as you, and someone who opens the machine or starts another system on it.

## How to read the tables

- **Held:** the design had this before the search.
- **New:** added because of it.
- **Limit:** not stopped, and why.
- **Built:** on `main` today, with a test there.
- **Theirs:** closed by an update of another program, from the version named on. A package of Bach's has to ask for at least that version.
- **Absent:** Bach has nothing of the kind, so there is nothing to test. Whoever adds it later has to come back to this row.

The cases come from public reports, and each was read for this page. "Own reading" means that we read the source of the program. The numbers with an L are the tests of the RFC.

## Lock screens

### The lock went away

In all of these the desktop was drawn the whole time, and a window covered it. While Bach is locked it draws no app and sends no app a key, with or without a lock program (ADR 0173, built).

| Case | What happened | Bach |
|---|---|---|
| Android 5, [CVE-2015-3860](https://www.incibe.es/en/incibe-cert/early-warning/vulnerabilities/cve-2015-3860) | A password of thousands of letters, [made by copying and pasting](https://www.bitdefender.com/en-gb/blog/hotforsecurity/how-to-bypass-the-android-lock-screen-with-a-very-long-password), crashed the lock | **Held:** a crash opens nothing (L.03). **Built:** a password has at most 511 bytes, a longer one is refused and never cut, and nothing can be pasted (L.36, L.52) |
| Ubuntu's Unity, [2014](https://bugs.launchpad.net/ubuntu/+source/unity/+bug/1308572) | Holding Enter crashed the desktop shell, which came back open. The fix was a mark on the disk that says "locked" | **Held:** the lock is not in the program that draws. When Bach itself crashes, the session is gone and the login comes (L.21). **Built:** Enter in an empty field does nothing, however often or long (L.36) |
| GNOME, [CVE-2010-0732](https://access.redhat.com/security/cve/CVE-2010-0732) | Pressing Enter many times ended the lock | As above |
| GNOME, [CVE-2014-7300](https://bugzilla.redhat.com/show_bug.cgi?id=1147917) | Holding Print Screen filled the memory until the system killed the shell, and the lock with it | **Held:** every key goes to the lock and to nothing else, except keys for volume, brightness and media that the settings allow there, and of the programs these start at most 16 run at once (ADR 0510). Bach had one key like this, see below (L.05) |
| Cinnamon, [2021](https://www.openwall.com/lists/oss-security/2021/01/15/1) | A letter on the on-screen keyboard crashed the lock | **Absent:** an on-screen keyboard at the lock. **New:** one that comes later has to pass L.47 |
| hyprlock, [issue 437](https://github.com/hyprwm/hyprlock/issues/437) | The lock key pressed again while locked crashed it, and the session was open | **Held:** a second lock program is refused, and what it draws is never shown (L.09) |
| swaylock, [CVE-2022-26530](https://nvd.nist.gov/vuln/detail/CVE-2022-26530) | A crash gave access | **Held** (L.03) |
| xscreensaver, [CVE-2015-8025](https://bugzilla.redhat.com/show_bug.cgi?id=1274452); MATE, [CVE-2018-20681](https://access.redhat.com/security/cve/CVE-2018-20681) | Unplugging a monitor and plugging it in again ended the lock or showed the desktop | **Built:** the VM test plugs monitors while locked and looks at every frame (ADR 0174) |
| KDE, [CVE-2016-2312](https://app.opencve.io/cve/CVE-2016-2312) | Switching all screens off and on again opened the session | **Built,** in the same test |

### Something was seen or reached beside the lock

| Case | What happened | Bach |
|---|---|---|
| GNOME, [CVE-2023-43090](https://gitlab.gnome.org/GNOME/gnome-shell/-/issues/6990) | The screenshot tool worked at the lock, and a key in it showed the open windows | **Built:** no screenshot while locked, and a recording gets only black (ADR 0240, 0351) |
| GNOME, [CVE-2019-3820](https://access.redhat.com/security/cve/cve-2019-3820) | Some shortcuts of the desktop worked at the lock | **Built:** no key binding works while Bach is locked, except one that runs a command, has a key for volume, brightness or media, and says that it works there (ADR 0510). Of its own keys only those that change the console do (ADR 0380, L.05). The RFC adds one that starts a new lock program (L.06) and the lock key, which leaves only the password (L.54) |
| Ubuntu's Unity, [2014](https://bugs.launchpad.net/bugs/1313885) | A right click on the panel, which was drawn over the lock, brought the shortcuts back, and with them a box that ran commands | **Built:** nothing but the lock's own surface is drawn or can be clicked |
| GNOME Shell of CentOS, [CVE-2021-20315](https://bugzilla.redhat.com/show_bug.cgi?id=2006285) | The list of windows stayed on the locked screen. Anyone could close windows and start apps | **Built,** as above |
| KDE, [bug 376526](https://bugs.kde.org/show_bug.cgi?id=376526) | What was copied last could be pasted into the password field, which can show its text. Whoever had copied the password itself was open to anyone | **Built:** at the lock nobody with the keyboard has a clipboard, whichever lock program runs (ADR 0457, L.52) |
| Wayfire, [issue 2961](https://github.com/WayfireWM/wayfire/issues/2961) | The desktop showed through a lock surface that was half see-through | **Built:** black lies under the lock, also under see-through, small and late surfaces, and under one that asks for a blur of what lies behind it (L.48) |
| GNOME, [issue 3294](https://gitlab.gnome.org/GNOME/gnome-shell/-/issues/3294) | The desktop was visible for about a second after waking up | **Held:** Bach locks before the sleep goes on (L.07). The one case left is written in the RFC under Before a sleep (L.25) |
| [The lock protocol itself](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/merge_requests/186); labwc 0.9.3 (own reading) | A compositor could say "locked" while the desktop was still on the screen. The protocol was made stricter. labwc still says it at once and hides the windows up to a tenth of a second later | **Held:** "asked" and "shown" are two things, and Bach says "locked" only when each screen has shown it (L.01) |

### Input went past the lock

| Case | What happened | Bach |
|---|---|---|
| Weston, [change 738](https://gitlab.freedesktop.org/wayland/weston/-/merge_requests/738) | The first input after the lock was asked for reached the app, because hiding waited for the next picture | **Held:** no app hears anything from the request on (L.01) |
| xtrlock, [CVE-2016-10894](https://ubuntu.com/security/CVE-2016-10894) | It blocked keyboard and mouse but not a touch screen, so a second finger reached the apps | **Built:** Bach reads no touch screen today, and each of the 13 kinds of input that it does read is tried against the lock. A test fails as soon as Bach takes a kind that is not among them, so a pen, an on-screen keyboard, an input method and remote control cannot be forgotten (L.47) |
| Our own finding | While the finger matches, the rest of a password is still being typed, and lands in the window that comes back | **Held:** a finger counts only while the field is empty and no newer key is on its way, and no key goes over to an app (L.16) |

### The owner could not get in

This is no break-in, but people answer it by switching the lock off.

| Case | What happened | Bach |
|---|---|---|
| Hyprland, [issue 8847](https://github.com/hyprwm/Hyprland/issues/8847) | The lock program died after a sleep. The only way back was another console | **Held:** Bach starts it again (L.03). **Built:** when no start is left, the screen itself says what to do (L.40) |
| niri, [issue 2986](https://github.com/niri-wm/niri/issues/2986) | The lock program was restarted while it locked. The screen stayed blank for good, as the protocol wants it | As above |
| Fedora, [bug 2375328](https://bugzilla.redhat.com/show_bug.cgi?id=2375328) | An updated library broke KDE's lock program | **Built:** when somebody else's lock program fails a second time, Bach's own takes over, where that makes nothing weaker (L.40) |
| Arch, [task 22623](https://bugs.archlinux.org/task/22623) | The C library was updated while xscreensaver was running. The PAM modules no longer fitted the running program, and it refused its owner | **Held:** each password is checked by a new process. **Built:** Bach starts its own programs from the files it opened when it started, so an update cannot mix two builds (L.53) |
| KDE, [bug 495451](https://bugs.kde.org/show_bug.cgi?id=495451) | The PAM file named modules that an update had removed. After a sleep the screen was empty, without a word | **Held:** `bachctl lock check` says so while the session is open, and the lock says "This computer cannot check passwords" (L.13, L.49) |
| KDE, [bug 521900](https://bugs.kde.org/show_bug.cgi?id=521900) | Every wake-up counted as a wrong password. After three of them the account was closed for 10 minutes | **Built:** only a password that was typed starts a check, and the key that lights the screens is not typed into the field (L.36). At the login, a password question that was given up is no wrong password for `pam_faillock` either (L.19) |
| KDE, [bug 509079](https://bugs.kde.org/show_bug.cgi?id=509079) | Ending the lock program ended the whole session | **Built:** the session stays, locked (ADR 0173) |

### Something other than the password said yes

| Case | What happened | Bach |
|---|---|---|
| Android, [CVE-2022-20465](https://www.securityweek.com/google-pays-70k-android-lock-screen-bypass) | Unlocking a SIM card closed the wrong screen: the lock behind it. The fix was to name the screen that is to be closed | **Held:** each yes names the lock and the sleep it belongs to, and counts for nothing else (L.24). **Built:** one that arrives when the lock was just given up opens nothing (L.41) |
| macOS, [CVE-2017-13872](https://objective-see.org/blog/blog_0x24.html) | "The check was done" was read as "the password is right". The user `root` got in with any password at the second try | **Held:** only the exact word for yes counts, from a checker that then ended with code 0. Everything else is a no (L.11) |
| Windows, [CVE-2019-9510](https://kb.cert.org/vuls/id/576688/) | A locked remote session came back open after the network was cut for a moment | **Held:** being locked is a state of Bach, not of a connection or a program (L.03, L.15) |
| swaylock 1.8.6 (own reading) | It opens when any program of the person sends it a signal | **Held** for a lock with the guard: nothing but the guard's yes opens it (L.04) |
| logind's `Unlock` | `loginctl unlock-session` is how a broken lock of GNOME or KDE is opened | **Held:** ignored and noted (L.08). The way back is `bachctl lock take`, which stays locked |

### Something was plugged in

| Case | What happened | Bach |
|---|---|---|
| Ubuntu 10.10, [shown in 2011](https://lwn.net/Articles/427135) | A USB stick in a locked machine: the file manager opened its files to make small previews, and a crafted file ended the lock | **Limit:** Bach opens nothing that is plugged in, but another program of the person may. Bach tells logind that the session is locked, so that such a program can wait |
| Bluetooth, [CVE-2023-45866](https://ubuntu.com/security/CVE-2023-45866) | A stranger near the machine could connect as a keyboard and type | **Limit:** while Bach is locked such a keyboard types only into the lock. After the opening it types like any other. The cure is the update of BlueZ |
| libinput, [CVE-2022-1215](https://www.openwall.com/lists/oss-security/2022/04/20/2) | A device whose name held special signs could run code in the compositor | **Theirs:** libinput 1.20.1, 1.19.4 or 1.18.2. Whatever reads a device while Bach is locked can be attacked by one, so the VM test also plugs in six keyboards with odd names while Bach is locked, and types the password on them (L.46) |
| libinput, [CVE-2026-35093](https://www.openwall.com/lists/oss-security/2026/04/02/1) | A plug-in of libinput could leave its cage and run code in the compositor | **Absent:** Bach asks for no plug-ins. Fedora 43 and 44 build libinput so that they load all the same; there it is a **limit** and needs the update |
| Hyprland, [CVE-2026-129782](https://security-tracker.debian.org/tracker/CVE-2026-129782) | A program that posed as a mouse crashed the compositor | **Absent:** Bach offers programs no way to pose as a mouse. A test lists all that Bach offers and fails when something new comes, until somebody has looked whether it is such a way. When there is one, L.47 is for it |
| [GNOME with USBGuard](https://ryuzakikk.github.io/gnome/internship-update-2), [ChromeOS](https://9to5google.com/2019/01/02/chrome-os-usbguard-security/) | Both can refuse new USB devices while the screen is locked | **Limit:** a good idea for later. It must let the keyboard of a dock through, or the owner cannot type |

## What we found in Bach itself

We went through the code that runs while Bach is locked, as it is on `main`.

| Found | State |
|---|---|
| `Ctrl+Alt+Backspace` ended Bach while it was locked. When Bach had been started from a text console, that console was open then | **Built:** closed by ADR 0380 (L.05) |
| `Ctrl+Alt+Shift+R` started the window manager anew while Bach was locked, as often as anyone liked, until the memory was full | **Built:** closed by ADR 0380 (L.05) |
| The lock program was offered both clipboards, because it has the keyboard (ADR 0171) | **Built:** it is offered neither and can set neither (ADR 0457, L.52) |
| With `WAYLAND_DEBUG=1` in its environment, Bach wrote every key into its log, also those for the lock | **Built:** `bach --tty` and `bach --login` do not listen to it (ADR 0457, L.42) |
| Keys pass through Bach's memory, so a crash can leave them in a memory file | **Built:** none is written while Bach is locked (ADR 0457, L.42). **Limit:** what Bach got at the lock can still be in its memory after the opening, and so in the file of a later crash |
| The signals `INT`, `QUIT` and `TSTP` ended or stopped Bach. On a system that allows it, `SysRq`+`R` and then Ctrl+C, Ctrl+Break, Ctrl+\ or Ctrl+Z sent them to a Bach that was started from a shell | **Built:** no key on the console beneath Bach sends a signal any more, and Bach ignores these three while locked (ADR 0457, L.43). `bachctl lock check` names the danger (L.49) |
| A second desktop of the same person, on another console, stays open | **Built:** Bach asks logind to lock it too (L.44). **Limit:** logind only passes that on. A desktop that does not listen stays open, and `bachctl status` names it |
| A text console where the person is logged in stays open. So does one that lets somebody in without a password, by an automatic login there or by systemd's `debug-shell`, which is a root shell on console 9 | **Limit,** unless `console-keys no` is set (**built,** ADR 0458, L.57). The consoles stay reachable, as the way to rescue a session whose lock does not work (question 3 of the RFC). `bachctl status` names consoles that are logged in, and `bachctl lock check` those that ask for no password (L.49) |
| `bachctl` is answered while Bach is locked | Stays. Only a program of the person reaches it, or someone who logged in as them |

Closed already, in the code on `main`: only the lock's surface is drawn, on black. A second lock program is refused at once. With the lock every drag, menu, held button, key binding, swipe and token to bring up a window is let go. No app can hold the pointer or keep the screens on. A screen counts as locked only when it has shown a frame that was drawn for this lock.

## Where a password can end up

| Where | Bach |
|---|---|
| A debug log, as above | **Built** (L.42) |
| The text console beneath the login or the desktop. The password stood there in plain text with Ubuntu's GDM in [2018](https://bugs.launchpad.net/bugs/1767918) and [later](https://bugs.launchpad.net/bugs/2066363), and was reported for KDE's new login in [2026](https://bugs.kde.org/show_bug.cgi?id=514391). None of the reports settles the cause | **Built:** logind and seatd tell the kernel to give that console no keys, and `SysRq`+`R` undoes it (own reading). So Bach also keeps the console from showing or keeping what is typed (ADR 0457, L.43). **Limit:** when a Bach that was started from a shell crashes, that shell gets what was still waiting there. It is open then anyway |
| The console of a text login, when somebody types faster than `login` can ask, reported for [Ubuntu 16.04](https://bugs.launchpad.net/ubuntu/+source/shadow/+bug/1698604) | **New:** our text login lets the console show nothing by itself (L.56). **Limit** on the consoles from 2 on |
| The memory file of a crash | **Held** for the programs that handle the password: no memory file, and no other program of the person can look into them. **Built** for Bach while it is locked. A core limit of 0 would not be enough: the kernel still hands the memory to a crash service, which then has to be polite. For a process that is marked as not dumpable it does neither (own reading, `fs/coredump.c`; ADR 0457, L.42) |
| Swap and hibernation | **Held:** the buffers with the password are never swapped out (L.22). **Limit:** keys on their way through the kernel, libinput, Bach and the Wayland library cannot be wiped, and hibernation writes everything to the disk |
| Any program of the person, when they are in the group `input` | **Limit:** such a program reads every key, also at the lock. `bachctl lock check` warns (L.49) |
| The name field at the login, when somebody types the password there | **New:** what is in it is written nowhere until a login with it worked (L.51) |
| The number of dots | **Limit:** whoever looks over a shoulder learns the length |
| An argument, a file, the environment | **Held:** never (L.22) |

## Guessing

What PAM does by itself is less than it seems:

- `pam_faillock` closes an account for 10 minutes after three wrong passwords, where a distribution uses it. Not all do.
- It keeps its count in a file that only a program with root's rights can make. A lock runs without them. When the file is not there, nothing is counted and nobody is told (own reading). That is so after an automatic login, for example.
- A stranger can use it to keep the owner out: three wrong passwords, every 10 minutes. This is the system's rule, and an administrator can change it.
- **The text consoles take the same password,** and there PAM alone slows guessing. This is a limit as long as they can be reached from a locked session. `bachctl lock check` says when nothing slows them there (L.49), and `console-keys no` closes them while the session is locked (ADR 0458, L.57).

So the guard counts by itself, and Bach keeps the number:

| Wrong in a row | Wait before the next try |
|---|---|
| 1 to 4 | 2 seconds |
| 5 to 19 | 30 seconds |
| 20 and more | 5 minutes |

That is about 300 tries on the first day and 288 on each day after it. The waits go on during a sleep. A restart of the lock program, a crash of the guard, a sleep or a closed lid makes none of them shorter, and **each check counts that was started**, whatever ended it (**new**, L.33). The lock shows how many wrong tries there were, so the owner sees that someone was there. A wait does not hold back the finger, which has three tries of its own.

## Fingerprint readers

| Case | What happened | Bach |
|---|---|---|
| Microsoft Surface, [2023](https://blackwinghq.com/blog/posts/a-touch-of-pwn-part-i/); Windows Hello, [CVE-2021-34466](https://www.cyberark.com/resources/threat-research-blog/bypassing-windows-hello-without-masks-or-plastic-surgery) | A USB device took the place of the fingerprint reader and said "this is the owner". For faces, a false USB camera did the same | **New,** and the gravest gap we found. On Linux `pam_fprintd` uses the reader that has the most stored fingers, and `fprintd` files fingers by the kind of reader, not by where it is attached (own reading, 1.94.3). Some readers compare by themselves, so a false one of the same kind only has to say yes. So a finger counts only from a reader that is wired to the inside of the machine, by the word of the firmware. Neither being there from the start nor a right password makes another one trusted. And Bach has to be sure which device the reader is: the only one in the machine that is on the list of readers of `libfprint`, and taken just while our check runs (L.35) |
| BrutePrint, [2023](https://ar5iv.labs.arxiv.org/html/2305.10791) | On phones, a try that ended with an error was not counted. Whoever caused the error could try without end | **New:** a check counts as a miss from its start. An error, a reader that vanishes and a guard that dies change nothing about it. It is taken back only when the guard ended it and nobody touched the reader from start to end (L.32) |
| Our own first design | The three tries came back when the screens went off and on | **New:** only a right password brings them back (L.32) |
| `sudo`, [CVE-2024-37408](https://www.openwall.com/lists/oss-security/2024/06/14/3) | A program ran `sudo` out of sight, and the touch meant for something else gave it root's rights | **New:** the lock shows the finger sign only while its own check has the reader, which no second program can have at the same time (L.35). `bachctl lock check` warns when `sudo` takes a finger (L.49) |
| Dell with Windows, [2023](https://blackwinghq.com/blog/posts/a-touch-of-pwn-part-i/) | Somebody started Linux on the machine and put a finger of their own into the reader, under the owner's number | **Limit:** the reader keeps the fingers, not the encrypted disk. A firmware password that forbids other start disks helps |
| fprintd before 1.90.4, [2016](https://bugs.launchpad.net/ubuntu/+source/fprintd/+bug/1532264) | Anyone at an open session could add a finger without the password | **Theirs:** fprintd 1.90.4 |
| KDE, [bug 462041](https://bugs.kde.org/show_bug.cgi?id=462041) | After a sleep the reader stayed busy, and for a minute even the password did nothing | **Held:** password and finger have checkers of their own, neither waits for the other, and a sleep ends both (L.24, L.28) |
| KDE, [bug 506567](https://bugs.kde.org/show_bug.cgi?id=506567) | The question for the finger ran out and never came back | **New:** it comes back at the next key or movement of the mouse (L.32) |
| Framework, [a laptop](https://community.frame.work/t/normal-for-fingerprint-sensor-to-be-hot-after-locked-for-a-while/60081) | A reader that is always on gets hot | **New:** the reader rests when nobody is there (L.32) |
| Copied fingers, [Cisco Talos 2020](https://www.kaspersky.com/blog/sas2020-fingerprint-cloning/34929/) | Fingers made of glue opened most of the phones tried, 8 to 9 times out of 10 | **Limit:** who has to fear this sets `fingerprint no` |
| A forced finger | Someone is made to touch the reader, or sleeps | **New:** the lock key once locks, and twice leaves only the password. `bachctl lock no-finger` does it in one step (L.34, L.54). **Limit:** Bach cannot keep a finger from a `plain` program, and says so |
| GNOME 51, [2026](https://bugzilla.redhat.com/show_bug.cgi?id=2549082) | It took the finger off the first login, because a finger cannot open the store of saved passwords | **Held:** ours works only at the lock (question 2 of the RFC, L.18) |

**What phones ask for.** Apple wants the password [after a restart, after 48 hours without it, and after five misses](https://support.apple.com/guide/security/sec9479035f1/web). Android wants it after [24 to 72 hours, depending on how good the reader is](https://source.android.com/security/biometric/measure). Linux cannot say how good a reader is. So we take the careful end of both: 48 hours and three misses (**new**, L.32, L.34).

## Login screens

| Case | What happened | Bach |
|---|---|---|
| SDDM, [CVE-2018-14345](https://bugzilla.redhat.com/show_bug.cgi?id=1603420) | With a setting to go back into a session that is open, no password was asked | **Held:** every login starts a new session, and none leads into an open one (L.18) |
| GDM on Ubuntu, [CVE-2020-16125](https://blog.github.com/security/vulnerability-research/how-to-get-root-on-ubuntu-20-04-by-pretending-nobodys-home/) | The service that knows the users was made to hang. The login took the machine for a new one and offered to make an administrator | **Absent:** a first set-up. **New:** an error is shown as an error, never as "there are no users" (L.50) |
| GDM, [CVE-2019-3825](https://bugzilla.redhat.com/show_bug.cgi?id=1672825) and [CVE-2017-12164](https://bugzilla.gnome.org/show_bug.cgi?id=783779) | The automatic login opened a session that was locked | **Absent:** an automatic login. `bachctl login setup` replaces greetd's settings, so one that was there ends (ADR 0601) |
| LightDM, [CVE-2017-8900](https://ubuntu.com/security/CVE-2017-8900) | The guest was not locked in as promised | **Absent:** no guests |
| Helpers of [LightDM's KDE greeter](https://security.opensuse.org/2025/11/13/lightdm-kde-greeter-auth-helper.html), [cosmic-greeter](https://www.openwall.com/lists/oss-security/2026/04/16/3) and [Plasma Login Manager](https://security.opensuse.org/2026/04/27/plasma-login-manager.html), 2025 and 2026 | A part with root's rights read or wrote in folders that somebody else controls, and followed the links they had put there | **Held:** nothing of ours runs with root's rights. The picture for the login is left there by the person's own Bach, and read with care (L.20) |
| pam-u2f, [CVE-2025-23013](https://security.opensuse.org/2025/01/14/pam-u2f-ignore-returns.html) | A PAM module that could not check said "leave me out", and what was left said yes | **Built:** in our service files only "success" is good; every other answer of a module is a no, also "leave me out" (L.13) |
| COSMIC on Fedora 45, [bug 2531653](https://bugzilla.redhat.com/show_bug.cgi?id=2531653) | The login and a text console fought for the screen, and the desktop did not come | **Held:** the text login comes from the same script, after ours has ended. `bachctl login setup` turns off the login that was there (ADR 0601) |
| LightDM of Debian and Ubuntu, [2026](https://www.openwall.com/lists/oss-security/2026/11/16/10) | A program of someone who was logged in got into the login screen through a setting of its toolkit that loads code. From there it became root, through a folder that belongs to the login's user | **Held:** our login has no toolkit that loads code (question 5 of the RFC), no other program can connect to it (L.17), and nothing of ours runs with root's rights |
| `tuigreet` 0.10.2 and `agreety` 0.10.3, text logins for greetd (own reading) | Anyone at the keyboard can type a command before the login. It stays after a failed try, `tuigreet` can even keep it on the disk, and it runs as the person who logs in next | **New:** nothing that is typed at our logins is ever run. The drawn one starts only sessions that the system lists. The text login behind it is our own for this reason, and offers the person's own shell besides. Both ask after the right password, and take only what is on their list (L.56, L.58) |
| `agreety`, and the system's `login` on a text console (own reading) | What was typed for the password without Enter stays in the console's memory over a sleep. Whoever comes next presses Enter. `login` at least ends after a minute awake | **New:** our text login throws it away (L.56). **Limit** on the consoles from 2 on, which are not ours |
| greetd | We found no reported hole. It is small, but it is the one part that runs as root | Its updates matter. L.18 and L.19 run against the real one |

**A false login.** On a machine with several people, one of them can leave a program on a console that looks like the login. This is a **limit** of every login on Linux.

## What no lock stops

- **A program that runs as the person.** It can read their files, change their settings and end the lock program. See Security considerations in the RFC.
- **A picture that looks like the lock.** Such a program, or a web page that fills the screen, can ask for the password. One habit helps: press Bach's lock key before you type, `Ctrl+Alt+Shift+L` unless you chose another. No app and no window manager can keep that key from Bach, so a false lock is covered by the real one (L.54). At the real one it only means that your finger waits for your password. A key that you bound in `wm.kdl` does not promise this, because there the window manager has to answer. systemd has such a key as well since version 257, `Ctrl+Alt+Shift+Esc`, for programs that listen to it. Bach's own works without systemd too.
- **Someone who opens the machine:** through a Thunderbolt port, by cooling the memory, at the wires of the fingerprint reader, or at the disk.
- **Another start disk, and the file of a hibernation.** Disk encryption and a firmware password are for that.
- **The power button and the `SysRq` keys for a restart.** The session is lost, not open.
- **An app that holds the screens on,** such as a film. It holds off the lock by time as well, and over D-Bus it needs no window for that (ADR 0456). It cannot hold off the lock key or the sleep. `bachctl status` names it, and says when the lock was due and did not come (ADR 0454). With `held-off-by nothing` in the `lock` block it cannot hold off the lock by time either (ADR 0455).
- **A monitor that is switched off at its own button.** Bach is not told why it went dark, so nothing locks.
- **A closed lid at a dock.** The machine does not sleep then, so nothing locks. Who wants it to sets `HandleLidSwitchDocked=lock` for logind, which then sends the `Lock` that Bach obeys.
- **A keyboard that waits.** A device that looks like a USB stick can type once the session is open.

## The rules that came out of this

| Rule | Where in the RFC | Tests |
|---|---|---|
| Each started check counts; waits of 2, 30 and 300 seconds; Bach keeps the number | The guard | L.33 |
| Three misses end the finger until a right password; a check is a miss from its start and taken back only when nobody touched the reader | Fingerprint | L.32 |
| No finger after 48 hours without a password, after `no-finger`, or after a second press of the lock key | Fingerprint | L.34, L.54 |
| One reader, known for certain and wired to the inside of the machine; the sign only while we have it | Fingerprint | L.35 |
| An empty field, a held key and a key that lights the screens start nothing; too long is refused as a whole | `bach-lock`, and `contracts.md` for others | L.36 |
| The lock starts in the first keyboard layout, shows it, and gives the old one back | Bach's part for the lock | L.37 |
| No clipboard while locked | Bach's part for the lock | L.52 |
| Black under every lock surface | Bach's part for the lock | L.48 |
| Dark means locked | Bach's part for the lock | L.45 |
| No key in a log, no memory file | The password | L.42 |
| The console beneath Bach shows and keeps no key, and `INT`, `QUIT` and `TSTP` do nothing while locked | Bach's part for the lock | L.43 |
| The person's other desktops are asked to lock, and named when they do not | Bach's part for the lock | L.44 |
| The lock key is Bach's own | Bach's part for the lock | L.54 |
| The console keys can be switched off while locked | Bach's part for the lock | L.57 |
| Bach's own programs come from the build that runs | Bach's part for the lock | L.53 |
| When no start is left: nothing opens any more, and the screen says what to do | Lifecycle | L.40, L.41 |
| In a PAM file only "success" is good | The checker | L.13 |
| Every new kind of input, and every new way to show a picture, brings its test | Test definitions | L.47, L.48 |
| `bachctl lock check` names each danger of the machine it runs on | Public interfaces | L.49 |
| At the login an error is an error, and the name field is written nowhere | The guard at the login | L.50, L.51 |
| A session that was let in before a sleep does not begin after it | The guard at the login | L.18, L.56 |
| Whoever wrote the lock or login program, it cannot open anything, and the rules above hold | Somebody else's program | L.38, L.39, L.58 |
| Only Bach's own lock stands in for another, only where that makes nothing weaker, and for a `plain` one without the finger | Somebody else's program | L.39, L.40, L.55 |
| The text login keeps the rules of the login, and nobody leaves a command behind | The way back to a text login | L.56 |

## Keeping this page

- A new case gets a row in the pull request that answers it, with its test.
- Before each release somebody goes through the new reports about lock screens, login screens, greetd, `fprintd`, libinput and the PAM modules we use, and adds what is missing.
- A limit stays in the list until it is none any more.
