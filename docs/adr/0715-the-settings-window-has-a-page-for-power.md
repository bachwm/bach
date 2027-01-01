# 0715: The settings window has a page for power

Status: Accepted, partly superseded by 0716 (rule 2: two more settings), by 0720 (what the page shows for a button without a setting) and by 0721 (rule 2: one more setting). Supersedes in part 0481 (rule 4) and 0612 (rule 6): the size of the wide window.

## Context

When a computer sleeps, warns about its battery or darkens its screens, and what its lid and its power button do, stands in two files: `power.kdl` and `config.kdl`. To change it a person has to know both, and that `bach-power` must run at all. Nothing but `bachctl doctor` says what cannot work here (ADR 0714).

The window has two pages (ADR 0683), named side by side in its header, beside the list of profiles. A third name does not fit there in every language.

## Decision

1. **The pages stand in a list at the side of the window:** Displays, Colours, Power. The wide window is 216 units wider for it, 1316 by 792; what was there keeps its size. The narrow one stays 620 by 1026 and has the names at its top, as before.
2. **The page "Power" shows ten settings that exist already,** and a click changes one of them:
   - of `power.kdl`: sleep on battery and on the charger, the two warnings, sleep when the battery is nearly empty;
   - of `config.kdl`: `screens-off-after-minutes`, `power-button`, `lid-closed-on-battery` and `lid-closed-on-charger`;
   - and `manage`, as the switch of rule 5.

   On a computer with a battery, a setting that has one value for battery and one for the charger stands as one row with two columns, and the column that counts now is marked. All others stand below as cells. Without a battery there are only cells.
3. **The files are the truth.** The page shows what they say, and for a setting that is not there, what Bach does by itself. A click changes one value and nothing else in the file, as on the page "Colours": comments stay, a setting that is missing is added at the end, a missing file is made, and a file with a mistake is not touched. The code for it is now shared: `bach-config` finds the value in the text, `bach-file` reads, checks and saves. `bach-theme` uses the same.
4. **What works here comes from `bach-power works`,** which the window asks when it opens and every 5 seconds while the page is open, never waiting for the answer. The command has three more lines for it:

   | Line | Answers |
   |---|---|
   | `charger` | `yes` or `no`: which of the two columns counts now |
   | `watts` | what the computer takes from its battery now, or `none` |
   | `runs` | `yes` when a `bach-power` of this person runs |

   - What the computer does not have, a battery or a lid, is not on the page.
   - What cannot work is grey and says why: the computer cannot sleep, the system forbids it, or it wants a password. A lid can still be told to stay awake there.
   - A lid or a button that is set, and that the system still decides about, says so.
   - The last line of the page then names `bachctl doctor`, which knows what to do.
5. **One switch says whether Bach manages power.** It is on when `manage` is not `no` and `bach-power` runs. Off writes `manage no`. Nobody can press it before the first check has said whether one runs. On writes `manage yes`, starts `bach-power` if none runs, and, whether it runs or not, adds `autostart "bach-power"` to the person's `wm.kdl` if nothing there starts it.
6. **The window never makes a `wm.kdl`.** A new one would take the place of the one in `/etc/xdg/bach`, and with it the bar and everything else of `bach-desktop`. When there is none of the person's own, and the one for everybody does not start `bach-power`, the window says that it runs only until the next logout.

## Consequences

- `bach-settings` depends on `bach-config` and `bach-file`, and may start `bach-power`. It still uses nothing that another program could not use.
- The page works also when Bach does not answer.
- A value that is not in the list, written by hand, is shown and stays until another one is chosen.
- For the lid and the button, "The system decides" is shown while there is no setting. The way back to it is to take the line out of the file.
- A changed file keeps who may read it.
- **Left out,** because each is rare and would need much code:
  - Mistakes in `wm.kdl` that only `bach-wm` itself notices, such as a key that does not exist, do not keep the window from adding its line. The line counts once the mistake is gone.
  - When a settings file is taken away, the programs that run go on with what it said, as before. The page shows what counts after their next start.
  - Every `autostart` line with `bach-power` in one of its words counts as a line that starts it, also `bach-power check`.
- `runs` looks for a process called `bach-power` without arguments. One that was started under another name is not seen.
- On a screen narrower than 1316 units the window is drawn a little smaller than before.
- The painter works out every place for the whole picture and only then moves it onto the part that it draws anew. Before, the rounding differed between the two, and the edge of a letter could be a quarter of a dot off.
- **Tests.** Every setting and every value on the page is one that the files take, and what is shown without a setting is what the templates say. The page fits in three languages on both boards, for a laptop, a desktop computer and one that cannot sleep. The whole program, against Bach's Wayland server, changes one value in each of the two files.
- Not tried on a real laptop yet.

## In plain words

The settings window has a third page: Power. There you say after how many minutes the computer goes to sleep, on battery and on the charger, when you want to be warned about the battery, when the screens go dark, and what the lid and the power button do. A click counts at once and is saved in your settings files, where the rest stays as you wrote it.

On a laptop the page also says how full the battery is and how many watts the computer uses. What cannot work on your computer is grey and says why.

One switch turns all of the power saving off, for when you use another program for it.
