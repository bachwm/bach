# 0501: `bach-power` puts an unused computer to sleep and watches the battery

Status: Accepted, partly superseded by 0714 (rule 9: `bachctl doctor` has a group for all that is about power; rule 3 has a sixth setting, `manage`) and by 0716, 0717 and 0719 (rule 3: two settings for the power profile, one for the brightness, one for the charge)

## Context

Bach switches the screens off after a while without use (ADR 0169), locks (ADR 0393) and knows what to do when a sleep comes (ADR 0019, 0020, 0394). But nothing starts that sleep, and nothing says that the battery runs low: a laptop left alone ran until it was empty, and everything open in it was lost. The roadmap said that this needs nothing from the core and can be a tool of its own.

It is set only in a file: no window for it, and no commands beside a check of that file.

## Decision

1. **A program of its own,** `bach-power`, in a crate of its own. It runs beside Bach and uses only what every program can use: the Wayland protocol `ext-idle-notify` tells it when nobody uses the computer, `/sys/class/power_supply` tells it about battery and charger, logind puts the computer to sleep, and the desktop's notification program shows its warnings. When it fails, Bach goes on.
2. **It runs only when the person wants it,** by the line `autostart "bach-power"` in `wm.kdl`. It ends with Bach. A Bach in a window does not tell when nobody uses the computer, so `bach-power` ends at once there and never puts the computer of the desktop around it to sleep.
3. **`~/.config/bach/power.kdl`** has five settings, each a whole number, with 0 for never:

   | Setting | Built in | Meaning |
   |---|---|---|
   | `sleep-on-battery-after-minutes` | 15 | Sleep after so many minutes without use, on battery |
   | `sleep-on-charger-after-minutes` | 0 | The same while the charger is plugged in |
   | `battery-low` | 15 | At this percentage, one notification that goes by itself |
   | `battery-very-low` | 5 | At this percentage, one that stays until it is closed |
   | `sleep-at-battery` | 3 | At this percentage, a last notification, and sleep one minute later |

   The file is read with the rules of Bach's other files, looked at every 2 seconds and counts as soon as it is saved. A broken file changes nothing. `bach-power check [FILE]` says what is wrong with it.
4. **Without use** means what it means for the screens: no key, no pointer, and no visible app that holds the screens on, such as a film. The time starts anew when another number of minutes begins to count, because the charger was plugged in or pulled or the file was saved, and after a wake-up, so a laptop that wakes up in a bag goes back to sleep.
5. **Nobody is overruled when a computer is only unused.** It stays awake while a program has asked logind to block sleep or idling (`block` or `block-weak`, for `sleep` or `idle`), and while another console is in front, where Bach hears no keys. `bach-power` asks again every minute and writes the reason to its output once.
6. **An empty battery goes before all that.** At `sleep-at-battery` the last warning comes, and a minute later `bach-power` asks logind for the sleep without looking at who blocks it. logind has the last word: when it refuses, the ask is repeated every minute. The minute is a whole one: it runs also when no program shows the warning, and a computer that counts as unused in the meantime does not sleep sooner. Plugging the charger in stops it and takes the warning back. After a wake-up without the charger there is a new warning and a new minute, and so there is after another `power.kdl` was saved. When the minute is called off in another way, the warning on the screen is replaced by the one that holds, or taken back.
7. **The battery** is what all batteries of the computer hold together. Batteries that measure in different units count with their percentages, one like the other. Batteries of mice and headsets do not count. The computer runs on battery when one of its batteries says that it is being emptied and no charger is there. Behind a charger that is too weak, the time without use is that of the charger, but the warnings and the sleep at the end come as without one. A computer with no battery counts as plugged in.
8. **Right before each sleep everything is looked at again.** The questions to logind can take seconds. Once they are answered, `bach-power` hears what Bach has told it meanwhile and reads the charger again, and only then sends the ask, on the connection that is already open. So a key pressed or a charger plugged in a moment before still counts.
9. **It is seen where one looks.** `bachctl doctor` checks `power.kdl`, warns when nothing starts `bach-power` though that file is there, and warns when `bach-power` is started but no program shows notifications.
10. **Questions over D-Bus wait at most 5 seconds,** each over a connection of its own that is closed after it. `bach-power` has one thread and waits for these answers; Bach never waits for `bach-power`.

## Consequences

- New crate `crates/bach-power`, with `bach-config`, `rustix`, `wayland-client`, `wayland-protocols` and `zbus`, all of them in Bach's tree already. A package has to install one more program.
- Another idle tool, notification program or power tool can take its place. A desktop that wants warnings needs a notification program, such as `mako`; Bach has none of its own.
- Whether the session is locked during the sleep is decided by Bach's `lock` block (ADR 0394), not here. While the session is locked, nobody sees the notifications.
- Music alone keeps the computer awake only when its player asks logind for that. Many do not.
- Hibernation, power profiles, brightness and a limit for charging are not part of it.
- A battery that lies about its charge, or falls from 4% to nothing, can still die. `sleep-at-battery` can be set higher.
- **Tests.** The rules, pure and with made-up times: `rules.rs`. Batteries and chargers from folders like the kernel's: `supplies.rs`. The settings: `bach-config`. The whole program against Bach's real Wayland server, with a stand-in for logind and for the notification program on a real bus: `crates/bach-power/tests/bach.rs`. The doctor: `bachctl`. That a real sleep works is tested for Bach in the VM; `bach-power` itself was not run on a real laptop yet.

## In plain words

Leave your laptop alone on battery for a quarter of an hour, and it goes to sleep. On the charger it stays awake, unless you set a time for that too. A film that plays or a program that is updating the system keeps it awake.

When the battery runs down you get a note at 15%, and one that stays on the screen at 5%. At 3% you have one more minute to plug in the charger. Then the laptop goes to sleep, so what you had open is still there after you found a socket.

You switch this on with one line in `wm.kdl`: `autostart "bach-power"`. Every number can be changed in `power.kdl`, and 0 switches that part off.
