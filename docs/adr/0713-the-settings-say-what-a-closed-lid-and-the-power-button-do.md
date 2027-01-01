# 0713: The settings say what a closed lid and the power button do

Status: Accepted, partly superseded by 0720 (rule 2 for the button: without a setting the menu opens) and 0721 (rules 1, 2 and 5: a third setting says what the lid does beside another monitor). Supersedes in part 0500.

## Context

What a closed lid and the power button do was up to logind, the system service for logins and sleep. Its settings lie in `/etc`, need an administrator and count for the whole computer. By themselves they shut the computer down at a short press, without asking the apps, and do the same for a closed lid on battery and on the charger.

ADR 0500 already takes the lid from logind, but only while another monitor is plugged in. logind lets a program of the session in front hold the locks `handle-lid-switch` and `handle-power-key`. As long as it does, logind leaves them alone, and the program has to act itself.

## Decision

1. **Three settings in `config.kdl`:**
   - `lid-closed-on-battery sleep|stay-awake` and `lid-closed-on-charger sleep|stay-awake`;
   - `power-button ask|sleep|screens-off|shut-down|nothing`.

   They are in this file because Bach itself reads the lid and the keys, whichever window manager runs. The login screen has none of them.
2. **Without a setting nothing changes.** logind does what its own settings say, and rules 7 and 8 of ADR 0500 stay as they are. When one of the two lines for the lid is there, Bach takes the lid, and the line that is missing counts as `sleep`.
3. **Bach holds logind's lock all the time while a setting is there,** in the mode `block`: `handle-lid-switch` on a machine with a lid switch, also without a monitor and whatever `HandleLidSwitchDocked` says, and `handle-power-key` with every value of `power-button`, also `nothing`. The two have a connection each, so that a refusal of one leaves the other alone. The threads are called `bach-handles`, in place of `bach-lid`.
4. **Bach and logind do not both act on one press.** Until logind has given its lock for the button, and after it refused, the button is logind's alone and the key passes on as without the setting. logind also ignores such a lock while another console is in front, and Bach hears no key then. For the lid the two do no harm to each other: when logind did not give that lock, Bach still asks for the sleep that its settings name.
5. **A closed lid sleeps when no other monitor is there.** A monitor that was pulled out counts as there for the grace period. Bach asks logind, as the logout menu and the login do. Whether the charger is in is asked of logind too (`OnExternalPower`), right before the sleep and only when the two settings differ. When the lid opens, a monitor comes or the settings change before the sleep is asked for, it is called off.
6. **It is asked again every 30 seconds while the lid stays closed,** and not in the first 30 seconds after Bach's start, a wake-up or the way back from another console. That one rule covers the charger that is pulled out under a closed lid, a program that blocked the sleep for a while, and a laptop that wakes up in a bag. logind waits as long for a dock after a wake-up. After the lid closed, and after the kernel said that something about the monitors changed, Bach waits 5 seconds. Someone may just have plugged in a monitor, and Bach has found it by then.
7. **The power button** is the key `KEY_POWER` of any keyboard. It acts when it is pressed, not when it is let go.
   - While the screens are dark, a press only lights them. In the first 3 seconds after Bach's start, a wake-up or the way back from another console it does nothing, since that press may be the one that woke the computer.
   - `ask` opens `bach-logout`, which Bach's starter finds in the `PATH`. While the session is locked, `ask` means `sleep`, because no window can be seen then.
   - `screens-off` does what `bachctl screens off` does, `shut-down` what logind does by itself: at once, without asking the apps.
   - With `nothing`, and without the setting, the key goes on to the window manager, where it is called `XF86PowerOff`. With every other value no app hears it.
8. **When logind does not do it, or does not give a lock,** Bach says why once, until it works or the reason is another one. The black box gets only that it did not happen, because logind's answer can hold the name of a program.

## Consequences

- Nobody needs to be an administrator to set the lid and the button, and each person of a computer has their own answer. A laptop can play music with its lid closed on the charger and still sleep on battery.
- A program that blocks a sleep, such as an update of the system, holds off the sleep of a closed lid until it is done. logind, asked by its own switch, would go over it (`LidSwitchIgnoreInhibited`).
- There is no value for the lid that only makes the screen dark or only locks. A closed lid does both already (ADR 0500), and `stay-awake` adds nothing to it.
- A long press is a press like any other for Bach. logind's setting for it (`HandlePowerKeyLongPress`, by itself `ignore`) does not count while Bach holds the lock. After some seconds the hardware cuts the power, as ever.
- The package `bach-desktop` cannot bring these settings, because Bach reads `config.kdl` only from the person's own folder. Someone who never set the button keeps the press that shuts down.
- Another menu can take the button: `power-button nothing` and a line for `XF86PowerOff` in `wm.kdl`.
- Safe mode reads no settings, and Bach in a window hears no lid and no such key, so both leave everything to logind.
- **Tests.** What a press does at which moment: `backend/button.rs`. When a closed lid asks for a sleep, and both locks at a stand-in logind on a real bus: `backend/lid.rs`. The question for the charger: `backend/power.rs`. The menu, and a menu that cannot open: `wayland/lives.rs`. The settings: `bach-config`. The VM test (`--unused`) plugs in a lid and a power button: Bach must take both locks, ask for a sleep when the last monitor is gone from beside the closed lid, and ask for one at a press. Two planted bugs watch over that.
- Tried on one laptop. Closing the lid puts it to sleep. Its firmware reports the power button only when it is held for about a second: the kernel's own counter for the button stays as it is after a shorter press, so neither logind nor Bach can hear one. The template and the page "Power" say so.

## In plain words

You can now say what happens when you close your laptop: sleep or stay awake, and a different answer for battery and charger. With another monitor plugged in, the laptop still never falls asleep because of the lid.

You can also say what the power button does. It can open the menu to lock, log out, sleep, restart or shut down, put the computer to sleep, make the screens dark, shut down, or do nothing. When the screens are dark, the first press only lights them, so nobody shuts the computer down by waking it.

If you set nothing, everything stays as it was: Linux decides, and on most computers a short press shuts down at once.
