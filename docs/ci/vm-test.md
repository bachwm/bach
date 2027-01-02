# The VM test

`cargo xtask vm-test` runs `bach --tty` on imaginary VKMS screens inside a virtme-ng VM with a pinned kernel (ADR 0010). Its parts run in eleven VMs that start side by side, `--plugging`, `--settings`, `--commanded`, `--sleep`, `--announced`, `--managed`, `--restarts`, `--locked`, `--unused` (ADR 0393), `--login` (ADR 0598) and `--cards` (ADR 0753), and no more than five VMs run at once among the runs that share a cache folder (`BACH_VM_CACHE`). While a bug is planted, the eleven run one after another until one fails (ADR 0182, 0201, 0204), the one that the bug's entry names as `first` before the others (ADR 0383).

It needs `qemu-system-x86`, `virtme-ng`, `seatd`, `udev`, `dbus-daemon` and the kernel build tools (`flex bison bc libelf-dev libssl-dev`), and `/dev/kvm` to be fast. Inside the VM Bach also draws with Mesa's software renderer, whose packages stand in [`BUILDING.md`](../../BUILDING.md). The first run builds the kernel.

What every run obeys:

- Each Bach gets up to 30 seconds to open its Wayland socket before the test's own limits count, because the first one in a new VM reads the graphics driver from a cold disk.
- The test says so when that took 8 seconds or longer, and a Bach that fails has its problem printed right under what it said.
- A part that fails while no bug is planted ends its output with the last 40 lines of the kernel's log and of the black box.
- After every Bach of the VM test nothing of it may be left: no lit screen, nobody holding the card, no Wayland socket, none of its parts still running, and the console in text mode (ADR 0060). The console is not read after the two sleeps, where the VM runs from memory, and a Bach that the test crashes on purpose may leave a screen lit.

Below stands what each part tries. The lines under a run follow one another.

## Plugging, consoles, and the card going away: `--plugging`

- The first run switches the imaginary card off and on again (ADR 0041), with a Wayland test app connected that must be answered after every step (ADR 0042).
  - The app first opens a window, which must be answered with the room of a lit screen, 1024 by 768, and `bachctl status` must then say that a lit screen draws it (ADR 0128, 0131, 0132), and `bachctl screenshot` must write a 1024 by 768 PNG for each lit screen (ADR 0240).
  - That screen must have the app draw at least 20 times in a second (ADR 0299).
  - The app must be told one output for each lit screen (ADR 0134).
  - A client that connects to the `bachctl` socket and asks for the status only 0.3 seconds later must be answered too (ADR 0105).
  - An app that sends nonsense must be let go, and Bach must say why with the program's name and record it without (ADR 0266).
  - `bachctl output retry` must be told that no monitor is put aside (ADR 0106).
  - `bachctl screens off` must make every screen dark and the status say so, and the app must then be asked to draw only about 10 times in a second (ADR 0299).
  - A screen is then unplugged and the session goes to another VT and back, which must light nothing.
  - `bachctl screens on` must light what is still plugged in (ADR 0110).
  - The example program `examples/bach-monitors.py` then flips a screen and keeps that, and flips it back, and must do the same while the session is locked, and be told of the lock and of a screen unplugged before and during it (ADR 0403).
  - The lock program then locks the session: `bachctl screenshot` must be refused (ADR 0240).
  - A recorder that got pictures of a screen before must get only black ones and be told when that screen is unplugged (ADR 0351), one that got pictures of a window must get black and the window again after the unlock (ADR 0352).
  - Every lit screen must draw only its lock surface while a screen is unplugged, another is plugged in and the first are put back.
  - No screen may draw a frame that is not locked, and the session must stay locked when the lock program is killed, with every screen drawing a new frame with only the padlock and its lines in it (ADR 0382, 0386), and a second lock program must take over.
  - Ctrl+Alt+Backspace on a keyboard that the test makes must then reach that lock program and not end Bach (ADR 0380), before it unlocks (ADR 0174).
  - During that run the test counts the blobs the card holds: whenever the same screens are lit as at an earlier step, there must be no more than there were (ADR 0104).
  - The run ends with the card going away and coming back while `seatd` is stopped for three seconds: Bach must say that its main loop stood still while asking the seat, and that it turns again (ADR 0109).
- Before that run, Bach is started once where no seat answers and must end with a failure and say why.
  - After it, Bach is started with no card and no screen, then gets a card, then a screen. `bachctl logout` ends it, and Bach's last line must say so (ADR 0670).

## The settings Bach keeps and the places it gives: `--settings`

- Three runs each give Bach a settings file: one that Bach must keep a copy of, one with a mistake that must bring that copy back and make Bach behave by it, and one that asks for a grace period of 9 seconds, longer than the built-in 6 (ADR 0044, 0072).
- The run with that third file pulls the screen's plug three times, for a moment, for 7 seconds and for longer than the grace period, and checks the places Bach gave (ADR 0029).
  - Meanwhile the test holds the lock on the kept copy, so Bach must report the copy as not written and still stop cleanly.
- That third run ends by plugging in a second screen, which Bach's last line must name to the right of the first (ADR 0051), and waits until Bach has written the pair into its memory.
- A short run after it starts with both screens and checks that the copy is then written, and that the two screens sit where they sat (ADR 0052).

## Changes asked with `bachctl`, and our windows for them: `--commanded`

- `bachctl output 1 mode 800x600` must give the screen that mode and `bachctl status` must show it on trial.
  - `bachctl config show` must show it on trial, and so must the JSON of `bachctl state` (ADR 0401).
  - A `bachctl watch` must have told the state before the change, the trial and its end, and nothing as the seconds passed (ADR 0402).
  - Bach must put it back after 15 seconds and say so, keep it when it is asked again and kept, which `bachctl config show` must then show, refuse a mode the screen lacks, and record the commands without a name (ADR 0144, 0148).
  - A window of the test app must be told 800 by 600 during the trial and 1024 by 768 after it (ADR 0131).
- `bachctl doctor` must find that Bach and take it for the installed one (ADR 0420).
- Bach is then started again: the screen must come back in the kept mode with no trial, and in its own mode in safe mode (ADR 0145).
- One more Bach runs `bach-settings` on a screen at a scale of 1.25: worked with the test's keyboard alone it must put a change on trial, put it back before its time is over, try it again and keep it, save a profile under a typed name and delete it (ADR 0484), and end when its window is closed (ADR 0482).
- One more, at the same scale, runs `bach-screenshot`: with M it must save a picture of the whole screen in its own dots, and one started after it must end at Escape and save nothing (ADR 0630). With a made-up tablet plugged in, `bach-tablet` must choose the monitor at M and keep it at Enter (ADR 0732). `bach-logout` then ends this Bach: L is pressed, and Bach must say that a logout ended it (ADR 0671).

## What the settings file sets up, and a sleep that nobody announces: `--sleep`

- The first run has a settings file that names the first screen `big`, scales it to 1.5 through that name, and turns the second to the right and flips it.
  - Bach's last line must give both their sizes on the desktop and the flip, Bach must say what the scaled monitor is called, by both its names, and the black box must tell each place's scale, turn and flip and no name (ADR 0080, 0146, 0147).
- The next run has a settings file in which the second screen mirrors the first and is turned to the right.
  - Bach starts with the second screen alone, which must be an ordinary screen, then the first is plugged in, and Bach's last line must name the first alone on the desktop and the second as its mirror, with both states said in order and recorded without a name (ADR 0084).
  - The test app then opens a window, which `bachctl status` must say both screens draw (ADR 0133), and the app must be told only the copied screen's output (ADR 0134).
- The next run has three screens and a settings file that switches the first off, asks 800 by 600 of the second and a size it lacks of the third, and gives the last two their positions.
  - The first must stay dark, Bach's last line must name the third at the corner in its own best mode and the second beside it at 800 by 600, and Bach must say, and record without a name, which monitor is switched off and which gets another mode than was wanted (ADR 0087).
- In another run a stand-in logind announces a sleep that never comes and then the wake-up.
  - Bach must switch its screen off and light it again, and the card must then hold no more blobs than before (ADR 0104).
  - With a window of the test app open, a lock program asks for the lock while the screen is off for the sleep, which must be confirmed before the wake-up, and the screen must draw only the lock from its first frame after it, and the window again after the unlock (ADR 0174).
- The next run starts with two screens and saves the settings file anew while Bach runs, first so that the first screen is switched off and the second turned, then with a mistake.
  - Only the second screen may be lit after the first save, the kept copy must hold that file, the broken save must change nothing, and Bach must say and record both (ADR 0088).
  - Between the two a save asks another mode of the lit screen, which must get it in place, without being lit anew and without one more blob left with the card (ADR 0140).
  - After that `bachctl config reload`, with the file unchanged, must make Bach say that it read the file again.
- Another run has two profiles: Bach starts with the first screen alone and its profile, then a dock brings two more, one after the other.
  - With half of the dock no profile may be in use, with all of it the first screen must go dark and the others get the mode and the spots of the dock's profile, and once the dock is gone the first profile must be back, all told by `bachctl config show` and recorded without names (`guest/profiles.rs`, ADR 0560).
  - `bachctl profile` must then save that, switch to none, put that back, keep it, switch back and delete the saved one (ADR 0561).
- In another run Bach is started with `--draw gpu` and two screens: it must say that it draws with the GPU, light both without drawing either with the CPU, `bachctl status` must say how it draws, and `bachctl screenshot` must write a 1024 by 768 PNG for each of the two (ADR 0240).
  - A recorder must get a screen into its memory and into a picture of the graphics card (ADR 0351), and one of a window must get that (ADR 0352).
  - Bach must say that apps can hand over pictures of the graphics card, and an app whose picture lies in the memory of the imaginary card must be told that Bach can use it and be drawn on a lit screen (ADR 0245).
  - The picture of the test bar, which never changes and stands on one of the two screens, must not be copied again while it is shown (ADR 0300).
  - The settings file is then saved so that the first screen is off, so that the second gets another mode, and so that it gets its own back, and the card must hold no more blobs at the end than after the first save (ADR 0111).
- The last run puts the VM to sleep for 5 seconds and wakes it (ADR 0021).
  - A Bach that is then started with a note of its login from before that sleep must be locked from its first frame on, and end and say why when its settings are broken and no copy is kept (ADR 0606).

## The console beneath Bach, and a sleep that logind announces: `--announced`

- Bach lights two screens and sleeps with a notice from a stand-in logind in `xtask/src/logind.rs` (ADR 0022).
  - One screen is unplugged after Bach lets the sleep go ahead, which must light nothing, and only the other may be lit after the wake-up (ADR 0100).
  - Both Bachs have a `lock` block, and a lock program must hold the lock after the wake-up (ADR 0394).
  - Before that sleep a Bach runs on a text console that shows and keeps what is typed and turns Ctrl keys into signals, with `WAYLAND_DEBUG=1`: the test locks it, gives that console its keys back with Alt+SysRq+R, presses Ctrl+C, Ctrl+Z, Ctrl+\ and Ctrl+Break and sends INT and QUIT, and the same lock program must hold the lock, the right password open the session, and the console, Bach's output and the black box hold no password, and a second Bach, which TSTP, TTIN and TTOU can stop, must go on when it gets them at the lock and leave no memory file when it then crashes (ADR 0457).

## Window managers: `--managed`

- The first Bach starts with two windows of the test app, and the settings file is then saved with a `window-manager` line naming the test window manager: it must be in control within 12 seconds, ask each app for a size of half the screen, say it was told both windows and the screen, have been started with the variables of a Wayland session (ADR 0243), the X11 address (ADR 0256) and the control socket (ADR 0401).
  - The black box must record its life without its program (ADR 0201).
  - It is then killed and must be started again, restarted with `bachctl wm restart`, then taken by hand with `bachctl wm take`, whose program is killed so that the configured one must come back and `bachctl` must end with the code of a kill, each new one must be told both windows and the screen.
  - One that breaks a rule in its first round must have nothing of that round applied, be let go and started again until Bach gives up after five, while both apps stay answered and keep their sizes (ADR 0202).
- Another Bach, with a stand-in for `xwayland-satellite` in its `PATH`, must start it when something connects to the X11 socket, hand it that socket, refuse who waits when it is killed, start it again for the next one and leave nothing of it behind (ADR 0256).
- A third Bach runs the test window manager with a round open nearly all the time: a second screen comes, goes and comes back within the grace period, which the window manager must be told as held and lit again, then goes for good, which it must be told as held and then removed (ADR 0206).
  - An app then closes and the window manager is frozen.
  - It must never be told anything during an open round, must keep control through the first two, and must be replaced after it freezes while the other app stays answered (ADR 0203).
- A fourth Bach starts `bach-wm` by itself, once the settings file is saved without a line that names a window manager (ADR 0555), over two app windows, which it must tile side by side, 496 by 744 and 495 by 744, and keep at those sizes after it is killed and after `bachctl wm restart` (ADR 0239), although another file took the place of `bach-wm` in between (ADR 0551).
  - The windows must become 24 shorter while the test bar is there, also after `bach-wm` is killed, and as high as before once it goes (ADR 0254).
  - With the session locked Ctrl+Alt+Shift+R must reach the lock program and start no other `bach-wm` (ADR 0380).
  - A volume key whose line says `while-locked=yes` must run its command at the lock and on dark, locked screens without the lock program hearing it (ADR 0510).
  - An app that is frozen must be gone within 10 seconds after `bach-wm msg kill` (ADR 0541).
  - Once both apps are gone a screen with a still window must be drawn at most twice in 2 seconds, once for an app that asks when it was seen, three times in a row, and again when the test bar appears, and `wayland-delay` must be told that its picture for each of five keys reached the screen (ADR 0410).
  - While a small square then moves in a window for two seconds, at least 20 frames must be drawn and on average no more than a quarter of the screen in each (ADR 0411).
- A fifth Bach has three screens and a settings file that names the third the main screen and then the second: a window must open on the third, be told the size of the second once the third is pulled out, and its old one when that is back (ADR 0610), and the size of the first once `bachctl` named that one the main screen and the third is pulled out again (ADR 0611).
- The last Bach, started with `--draw gpu`, runs `bach-wm` with a `wm.kdl` that asks for round corners, a border that fades, a shadow and a blur, over a see-through window on a two-coloured wallpaper, and `bachctl screenshot` must show an empty black screen while a stand-in that never takes control starts, Bach's own numbers once no window manager is configured, and an empty screen again once `bach-wm` is in control, before the wallpaper (ADR 0350), then each of them at its place, none of them once the window is fullscreen, and all again after it (ADR 0298).
  - `bach-wm` is then killed in the middle of a workspace switch that takes 2 seconds, and the window must stand at its place within 0.8 seconds, while the next `bach-wm` is held back (ADR 0334).
  - The overview must then show the field of the search and the window small, on a card with round corners, with the number of its workspace beside it and the label of its app on it (ADR 0442), and under it the card for a new workspace (ADR 0444).

## Restarts of the window manager: `--restarts`

- The test window manager is restarted with `bachctl wm restart` while two app windows are open, 1,000 times when `BACH_VM_THOUSAND_RESTARTS` is set, as CI sets it on `main`, and 100 times otherwise: each new one must take control and say what it was told, both apps must be answered every hundred restarts, and at the end Bach and its starter must hold as many handles and threads as before, have grown by at most 1,024 kB, run only the window manager in control and the program that listens on D-Bus (ADR 0456), and leave no process unreaped (ADR 0204).

## The lock program that Bach starts and keeps: `--locked`

- For the first Bach a settings file names the test lock program in a `lock` block: `bachctl lock` must say that the session is locked and every lit screen draw only the lock, also after a change of its mode, the left button of a mouse that the test makes must reach the lock program as the right one while the file says `left-handed yes` and as the left one again after it (ADR 0530). A pen that the test makes must reach the lock program as a mouse, its tap as the left button and its lower button as the right one (ADR 0730), and the first button of a tablet that the test makes as the key that the file gives it (ADR 0733).
  - A lock program that Bach did not start must be refused, also after the block was taken out of the file, Ctrl+Alt+Shift+Return must start the lock program anew without a key for it, one that is killed must be started again, at once and then after a pause, until no restart is left, the padlock must then stand there with the lines that say what to do (ADR 0386) and `bachctl lock take` must bring the program back, whose yes alone opens the session, but not while another console is shown.
  - Once it is open, five keys are pressed in a window of `wayland-delay`, which must be told that its picture for each of them reached the screen (ADR 0413).
  - The lock key must then lock it too, and a lock program that listens must hear neither that key nor the emergency key (ADR 0384).
- Another Bach, whose lock program does not exist, must stay locked and say so (ADR 0383).
  - Its block says `console-keys no`, so the keys for the next console must lead there while the session is open and nowhere while it is locked, also at a lock program that is there and hears them, and also when the file has lost that line meanwhile, and lead there again at the lock after that (ADR 0458).
  - There Bach's starter is killed, `bachctl lock take` must say that Bach cannot start programs, and `bachctl lock take PROGRAM` must bring in a lock program that holds the lock, a second one that takes the lock from the first although that was stopped, and, after the second is killed, a third that opens the session (ADR 0385).
- The next Bach runs with the real `bach-guard`, without `bach-lock` beside it, with PAM and the service file of `share/`, and a lock program that speaks `guarded 1`: a wrong password, a guard that is killed, a lock program that unlocks by itself and one that stands still must leave the session locked, with the count of wrong passwords kept, and the right password typed on the keyboard must open it (ADR 0391).
  - A lock and the right password must also work while the emergency key, pressed 72 times, has opened the 48 terminals that Bach allows (ADR 0460).
  - That program must also be asked to prepare at Bach's start and after each opening, and `bachctl status` must show its trouble, and why another one that speaks `guarded 2` would fail (ADR 0392), and that no password can be checked while PAM's service file is gone (ADR 0451).
  - `bachctl lock check` must say so at once without a change of the settings, say it no more once the file is back, and say that it cannot tell while the session is locked (ADR 0452), and name the test's keyboard as one that every program may read (ADR 0453).
- After it comes one more Bach, with the same guard, a `lock` block that names no program and so means `bach-lock`, and two keyboard layouts that Alt+Shift changes (ADR 0397, 0398, 0450): `bachctl status` must say that its wallpaper is missing, other files then take the places of `bach-lock` and `bach-guard`, which must change nothing, no more than their removal later.
  - The lock key must lock, and the session must stay locked and every lit screen show only the lock while two screens are pulled out and put back, the first time while a wrong password is being checked, which the test's PAM file holds up until then, while Enter is held in the empty field, which must start nothing and not make the program grow, and after the program is killed.
  - The right password must open it, also once the wallpaper is there and the screens have come to rest, and when Ctrl lit the dark screens and was let go once they showed the lock, and when six keyboards with odd names, plugged in while the session is locked, each type letters of it.
  - Neither the black box nor what was printed may hold a password, and the black box neither the program's name nor the wallpaper's path.
- The next Bach there has a lock program that is missing, for which Bach's own lock must come at once, come again at `bachctl lock take` after the settings were saved with other minutes, and open with the password.
  - The next is one that checks the password itself with `fallback yes`, which is killed twice: Bach's own lock must follow it, and the next lock must start that program again.
- The next one has no `lock` line: another lock program may lock it first, then the lock key must bring Bach's own lock and the password open it (ADR 0461).
  - Nothing may lock with `lock none` or while the password of the account is switched off, and `bachctl status` must say why.
- The last two there each lack one file beside them, first `bach-guard` and then `bach-lock`, and may restart nothing: each must stay locked, say why that one could not start, also after the settings were saved during the lock, and name `bachctl lock take PROGRAM`, which must bring in a lock program, under which the status still says why, say all that again once that one is killed, and bring in a second one that opens the session (ADR 0450).

## A session that locks by itself: `--unused`

- With `after-minutes 1`, `bachctl screens off` must lock the session, the key that lights the screens must not reach the lock program and the next one must.
  - `bachctl screens off` must lock nothing once the file says `lock none`.
  - An app that asks to keep the screens on must hold the lock off for a minute without use, while `bachctl status` names it with its process and the keyboard that was used last, the log must say so with its name and the black box without it, and once the app is gone the status must say that the lock was due and who held it off, until the next lock (ADR 0454).
  - An app without a window that asks over D-Bus must be named too, again after the program that listens was killed and asked anew, and no more once it is gone, and so must another program that takes the place of Bach there, also while Bach does nothing by time (ADR 0456).
  - With `held-off-by nothing` the lock must come although an app asks to keep the screens on, and the status say that no app can hold it off (ADR 0455).
  - The picture of the screen must be half as bright 33 seconds after the last use as right after it, because the lock is less than half a minute away then (ADR 0718).
  - A session behind another console must be locked a minute after its last use and draw no open frame when the console comes back (ADR 0393). An app that asked to hear when nobody uses the machine must hear so there, and hear that it is in use again when the console comes back.
- Before that, `bachctl lock check` must end with success for a `plain` lock program there (ADR 0452).
  - A stand-in logind announces two sleeps, one with the session open and one while a lock program has the lock, which must be gone after it: Bach must have locked and switched its screens off when it lets go of logind's lock, and a new lock program must hold the lock after the wake-up (ADR 0394).
  - It must be told of each lock and opening and asked to lock another login, which `bachctl status` must name, its `Lock` must lock and its `Unlock` open nothing (ADR 0395).
- A lid switch is then plugged in beside a monitor, and Bach must hold logind's `handle-lid-switch` lock, also while the screens are off, light them when the lid opens, give the lock back only some seconds after the monitor is pulled out, and take it again for the next one (ADR 0500).
  - With the three settings for the lid saved as `sleep` Bach must hold that lock for the settings and let go of the one for the monitor, and ask logind for a sleep once that monitor is pulled out for good under the closed lid, not beside the monitor and not in the moment after it is pulled out (ADR 0713). The test waits until half a minute has passed since the last wake-up first, because Bach asks for no such sleep before.
  - With `power-button sleep` it must also hold `handle-power-key`, and ask for a sleep when the power button of the test's keyboard is pressed.
  - Then the lid is opened and closed beside the monitor, and Bach must ask for a sleep once more (ADR 0721). That takes up to half a minute, the least time between two such sleeps.

## The login with the real greetd: `--login`

- A password is first tried with `bach-guard --try`, which must take the right one, refuse a wrong one and an account that has ended (ADR 0600).
- Then the real greetd, with PAM and the service file of `share/`, runs `bach-login-start` with the real guard and login programs on two screens, with accounts made for the test and with `WAYLAND_DEBUG=1`, which none of Bach's own programs there may have, while the console beneath must be quiet and Bach's memory closed (ADR 0457).
  - Before it types a name or a password into a new login screen the test waits until the guard and the login program have done nearly nothing for half a second.
  - A password typed as the name and a wrong password must be refused, the first only after a password was asked for, and be written nowhere, a login given up with Esc or by a crash must not count as a wrong password (ADR 0593).
  - The login must listen on no socket, take the screen that its settings file names as the main one (ADR 0613), say which greetd runs it (ADR 0599).
  - A second graphics card with a monitor comes while the login screen stands there. It must show the login screen too, and be dark once the right password has started the session.
  - The right password must start the session, also after the login program and the guard were killed while the password was asked for, a locked `bach --tty` that is killed must leave the login screen, which must have got the wallpaper that this session left for it (ADR 0607) and its scale and main screen (ADR 0608), and none of its own programs.
  - One that is killed three times and the emergency key must bring the text login, which must let the person in, one that stands still because `seatd` is stopped must end by itself after half a minute and the next one let the person in.
  - The second login program, named in `login.kdl`, must be refused with a wrong password, give a second question of PAM up, answer it at the next try and let the person in (ADR 0604).
  - Nothing may be left once greetd is told to end (ADR 0598).
- That part then goes on from memory, like `--sleep`, and puts the VM to sleep with six logins under way, the drawn one and five text logins under a greetd of their own, each held at another moment, from a password that was typed and not sent to a profile that runs: none may begin a session after the wake-up, each must ask for the name again and then let its person in, and the password that the drawn login sends only after the wake-up must count for nothing (`xtask/src/guest/login/asleep.rs`, ADR 0605).

## The programs of the test

The VM test uses small programs of `xtask` as the apps, the lock, the bar and so on. Each can also be started by hand; `cargo xtask` names their options.

| Command | What it is |
|---|---|
| `wayland-probe` | an app that must stay connected and be answered through every change (ADR 0042) |
| `wayland-lock` | a lock program that takes the lock by itself (ADR 0174) |
| `guarded-lock`, `guarded-login` | a lock and a login made from the contracts alone, which cannot open anything themselves (ADR 0391, 0604). `guarded-lock --trouble TEXT` reports a trouble before it says that it is ready, `--speaks CONTRACT` names another contract |
| `wayland-wm` | a window manager that can also hold its rounds or break a rule (ADR 0201) |
| `wayland-bar` | a bar at the top of the screen (ADR 0254) |
| `wayland-capture` | a recorder of a screen or a window (ADR 0351) |
| `wayland-scene` | a wallpaper and a window in which every effect of `bach-wm` can be found (ADR 0298) |
| `wayland-mover` | a window that stands still or moves, and says how evenly it was asked to draw (ADR 0410) |
| `wayland-delay` | a window that says how long an answer to a key took to reach the screen, in any compositor (ADR 0413) |

## Monitors on two graphics cards: `--cards`

- The VM has two imaginary cards with one screen each. Bach runs five times (ADR 0753).
- In the first two runs it draws with the GPU, and then with the CPU while the monitor of the other card is turned and scaled. Both screens must be lit, and what the kernel sends to them must differ, because each shows the number of its place.
  - After each of these steps both must show their screen again: the monitor of the showing card is unplugged and plugged in, the console is switched away and back, the showing card goes and comes back, and the drawing card goes and comes back. In the last case the other card must draw from then on.
  - While the monitor is unplugged, Bach must have closed that card.
  - The console is left with Ctrl+Alt and an F key. The screen of the showing card must then be black.
  - `bachctl screenshot` must write a picture of each screen, and none at the lock. No program that Bach started may hold one of the cards.
- At the lock, sixty pictures in a row that the kernel sends to each screen are read. One screen must stay black, and the other may show one picture besides black, that of the pointer. Before the lock the numbers on the screens change all the time, so a picture of the open session would be seen.
  - This is asked at once when the lock program is told that the session is locked, and again after the monitor of the showing card was plugged in, the screens were switched off and on, the console was left and came back, and each card went and came back.
  - Then the lock program is killed, and another one must be able to take the lock over and open it.
- In the next two runs the second monitor mirrors the first, with `drawing-card` once naming the second card and once a card that is not there. Both screens must draw the window of a client. The test's window manager keeps the numbers away, so that only what the mouse touches is drawn and carried. Both screens must then get the very same picture, also after the mouse moved in small steps and after the screens were switched off and on.
- The last run is in safe mode, in which only one card may light its screen.

## The programs of the test

The VM test uses small programs of `xtask` as the apps, the lock, the bar and so on. Each can also be started by hand; `cargo xtask` names their options.

| Command | What it is |
|---|---|
| `wayland-probe` | an app that must stay connected and be answered through every change (ADR 0042) |
| `wayland-lock` | a lock program that takes the lock by itself (ADR 0174) |
| `guarded-lock`, `guarded-login` | a lock and a login made from the contracts alone, which cannot open anything themselves (ADR 0391, 0604). `guarded-lock --trouble TEXT` reports a trouble before it says that it is ready, `--speaks CONTRACT` names another contract |
| `wayland-wm` | a window manager that can also hold its rounds or break a rule (ADR 0201) |
| `wayland-bar` | a bar at the top of the screen (ADR 0254) |
| `wayland-capture` | a recorder of a screen or a window (ADR 0351) |
| `wayland-scene` | a wallpaper and a window in which every effect of `bach-wm` can be found (ADR 0298) |
| `wayland-mover` | a window that stands still or moves, and says how evenly it was asked to draw (ADR 0410) |
| `wayland-delay` | a window that says how long an answer to a key took to reach the screen, in any compositor (ADR 0413) |

## Monitors on two graphics cards: `--cards`

- The VM has two imaginary cards with one screen each. Bach runs twice, once drawing with the GPU and once with the CPU (ADR 0753).
- Both screens must be lit, and what the kernel sends to them must differ, because each shows the number of its place.
- After each of these steps both must show their screen again: the monitor of the showing card is unplugged and plugged in, the console is switched away and back, the showing card goes and comes back, and the drawing card goes and comes back. In the last case the other card must draw from then on.
- While the monitor is unplugged, Bach must have closed that card.
- The console is left with Ctrl+Alt and an F key. The screen of the showing card must then be black.
- At a lock the status must say that both screens show only the lock, also when the monitor of the showing card was plugged in during the lock. What the kernel sends to the screen of the showing card must then be the black picture of the lock program and nothing else. The status is asked again after the lock program was killed.
