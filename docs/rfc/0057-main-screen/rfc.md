# RFC 0057: A main screen

## Status

Accepted, with both recommendations at the end. All of it is built: the line in the settings file and what Bach and `bach-wm` do with it (ADR 0610), naming it with `bachctl` and over the socket (ADR 0611), the line in the settings window (ADR 0612), and the line in the login's settings file (ADR 0613).

The case that started it: a monitor was unplugged, its workspaces went to a screen where nobody wanted them, and the display settings had no way to say which screen should get them.

Each step of the plan gets its own ADR (0610 to 0619 are set aside). It builds on ADR 0246 to 0248 (homes and ties of workspaces), ADR 0206 (screens that are held), ADR 0143 to 0145 (changes on trial and kept), ADR 0560 and 0561 (screen profiles), ADR 0480 to 0484 (the settings window) and [RFC 0056](../0056-interfaces-for-other-programs/rfc.md) (every tool can be replaced).

## Summary

1. **One of the screens on the desktop is the main one, always.** The person can name it. Otherwise it is the one that has been on the desktop longest, which is the one `bach-wm` falls back to today.
2. **It is where things go that have no better place:** the workspaces of a monitor that left, and the focus and the pointer at a login.
3. **Everything that knows its place keeps it.** Homes, ties and moves by hand win over the main screen. New windows and launchers still open on the screen the person is on.
4. **Bach decides which screen is the main one and tells the window manager.** The window manager decides what to do with it.
5. **It is named like every other screen setting:** in `config.kdl`, with `bachctl`, in the settings window, over the socket, and in a screen profile.

## Problem statement

The following example describes the behaviour before ADR 0610.

When a monitor goes for good, `bach-wm` gives all its workspaces to "the first lit screen that is left" (ADR 0246 rule 2). In the code that is the lit screen with the lowest number in `bach-wm` (`first_lit` and `hand_over` in `crates/bach-wm-model/src/lib.rs`). Numbers are given in the order in which screens appear. So it is the screen that has been there longest since it was last plugged in.

For the person that order means nothing. An example with a laptop, a big Dell and a small Dell on a dock:

- The laptop started without the dock, so its panel is the oldest screen.
- The person pulls the cable of the small Dell. Its workspaces go to the laptop's panel, though the big Dell is right in front of them.
- Had the big Dell been there before the panel, they would have gone to it.

Neither earlier workaround met both needs:

- **Moving each workspace by hand** (Mod+Ctrl and a direction) gives it a new home. It then stays there when its monitor returns (ADR 0246 rule 5).
- **A tie in `wm.kdl`** (ADR 0247) says where a workspace lives while its monitor is there, and nothing about where it goes when that monitor is away.

The same accident of order decides where the first workspace and the focus are after a login, and where the pointer starts (ADR 0160 rule 4).

## Goals

- G1. A person can say once which screen takes the workspaces of a monitor that left.
- G2. For someone who never names a main screen, workspaces go where they go today. The two rare differences stand under "Without a name".
- G3. Once the session has begun, naming another main screen moves nothing.
- G4. Another window manager, settings window or script can do all that ours do with it.
- G5. A main screen that is unplugged, dark or not known never leaves a workspace without a screen.

## Non-goals

- **Where new windows, launchers and notifications open.** They open on the screen in focus (ADR 0254, 0263). That stays, and so does what the direction keys do.
- **The arrangement of the screens.** The main screen need not stand at 0,0, and naming one moves no screen.
- **Bars.** A bar names its screens in its own settings. No Wayland protocol that bars commonly know tells of a main screen. A script can read it from the socket.
- **X11 apps.** X11 has a "primary output", and `xwayland-satellite` sets it to the screen of the X11 window in focus. That helps games open where the person is, so it stays.
- **Tying workspaces to "whichever screen is the main one".** Such a tie would move workspaces each time the main screen changes, against G3.

## Existing implementations and prior art

- **KDE** had one primary screen, and since Plasma 5.27 an order of all screens, set by a checkbox for two screens and a sorted list for more ([Marco Martin: Multi screen](https://planet.kde.org/marco-martin-2022-12-16-multi-screen)). KWin tells its desktop with a protocol of KDE's own, [`kde_output_order_v1`](https://wayland.app/protocols/kde-output-order-v1). The order answers what comes next when the first one is away. This RFC takes that over, without a list to sort.
- **Wayland itself** has no notion of a main monitor. [An issue from others](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/issues/102) asks for one in `xdg-output`.
- **sway** lets each workspace name several outputs, of which the first one that is there is used ([sway(5)](https://man.archlinux.org/man/sway.5.en)). That answers the question for each workspace and has to be written for each. One answer for all is what was missing here.

## Proposed design

### Which screen is the main one

Bach goes through these from the top and takes the first monitor that has a lit screen on the desktop:

| | Named by |
|---|---|
| 1 | a change on trial |
| 2 | a change kept while the profile in use was in use |
| 3 | the profile in use, in the order of its line |
| 4 | a change kept without a profile, the last one first |
| 5 | the settings file, in the order of its line |
| 6 | nobody: the screen that has been on the desktop longest |

This is the order that every setting of a screen has (ADR 0560 rule 7). The difference is what happens when a monitor is not there: another setting then has no effect, and the main screen goes on to the next line. A saved profile is whole (ADR 0561 rule 3), so under one only lines 1, 3 and 6 count.

From that follow the cases:

- **The main screen is unplugged.** The next in the table is the main one, at once. When the monitor returns, it is the main one again.
- **A cable wobbles.** A held screen (ADR 0206) shows nothing, so another one stands in for these seconds. Nobody sees anything of that, because a change of the main screen moves nothing.
- **The lid is closed, the monitor copies another one or is switched off.** The same, as long as it has no lit screen on the desktop because of that. Only the screen counts, never the setting. A panel under a closed lid that stays lit because it is alone (`lid-closed-panel lit-when-alone`, ADR 0500), a monitor that stays on although the settings switch off every one, and a copy whose original is switched off (both ADR 0087) are screens on the desktop, so each can be the main one.
- **All screens are dark because nobody used the computer.** The desktop stands as it was, and so does the main screen.
- **No screen is there.** There is no main screen until one is lit.

**Without a name** (line 6) the age of a screen counts as `bach-wm` counts it today. It begins when the screen gets its spot on the desktop. A short loss of the cable, during which the screen is held, does not end it. It ends when the screen leaves the desktop: unplugged for good, dark under a closed lid, switched off, or turned into a copy. An example: a laptop has the panel and then gets the monitors B and C. The person closes the lid and opens it again. The panel now counts as the newest, so when C is unplugged, its workspaces go to B, as they do today. The place number would not do, because the panel keeps the lowest one through all of this. Screens that come at the same moment count in the order of their places.

What counts is what the window manager was told. A lid that is closed and opened again while one round is open, or between two rounds, leaves nothing to tell (ADR 0192 rule 3), so `bach-wm` keeps the screen and its age, and so does Bach. For that Bach compares the screens it tells in one manage round with those of the round before. A screen that was not told yet is newer than all that were. Without a window manager every change on the desktop counts.

Two cases changed even for users who never choose a main screen. Both involve a screen that returned or was held during a disconnection.

- Previously, restarting `bach-wm` discarded the connection order and skipped held screens. Bach now keeps the order across restarts.
- The pointer and safe mode used to pick the lit screen with the lowest place. They now follow the same choice as the workspaces.

**There is no "none".** Something has to take the workspaces, so Bach always names one, and a program can rely on it.

### What the main screen does

1. **Workspaces of a monitor that left go to the main screen,** with everything else ADR 0246 rule 2 says: the workspace the person was in stays in view and keeps the focus, the others wait hidden, and all go home when their monitor returns.
2. **A login begins on it.** `bach-wm` gives the main screen its workspace first, and it has the focus. Which one that is follows the rules of today: the lowest number tied to that monitor, else the lowest one remembered for it (ADR 0248), else the lowest free one. So workspace 1 is there at the very first login, when nothing is tied or remembered. After that `bach-wm` remembers for each number where it was, also for empty ones, and naming another main screen does not bring 1 along (G3). Whoever wants that ties it or moves it once by hand.
3. **The pointer starts in the middle of it,** and goes there when its own screen went and no window has the keyboard (ADR 0160 rule 4 takes the first lit screen there).
4. **Without a window manager** (safe mode) a window opens on it when no other window is there, and a panel that names no screen when neither the keyboard nor the pointer gives one. Both take the first lit screen today.

**When the beginning is over.** The focus and the pointer, and at a first login without ties workspace 1, have to end up on the same screen, also when the monitors of a dock light one after another. So there is one moment that decides:

- **With a window manager,** it is the start of the first manage round of this run of Bach. Bach works out the main screen, tells it in that round and puts the pointer in its middle. It does so also when somebody moved the mouse before, since there was nothing to work with yet. It leaves the pointer alone while something has a hold on it, by the list of ADR 0370 rule 3. If that window manager goes before it finished the round, the round of the next one is the first. That holds as long as Bach expects one (ADR 0350 rule 2), so also through the pauses between its restarts.
- **Without one,** in safe mode and at the login screen, it is the first key, click or movement of the mouse. Until then the pointer goes along when another screen becomes the main one. Bach is in this case too once it has given up on a window manager.

Whichever comes first ends the beginning for this run of Bach, for good. An example: `bach-wm` fails five times in its first round, Bach gives up, and the person works on the small Dell in safe mode. When `bachctl wm restart` then brings `bach-wm` back, the pointer stays on the small Dell. `bach-wm` finds no note and gives the focus to the main screen, as it takes the first lit one today.

A main screen that is lit only after that moment takes nothing away from the screen where the person has begun, except a workspace that is tied to it or remembered for it. That one goes home as it does today, with the focus when the person is in it (ADR 0246 rule 3).

One rare case is left as it is today. When every number is tied to other lit monitors, the main screen has no workspace to show, so the focus goes to a screen that has one (ADR 0247 rule 5). The pointer still starts on the main screen.

What wins over it, for a workspace, from the strongest: a move by hand, a tie whose monitor is there, a home whose monitor is there. Only then comes the main screen.

**After that moment a change of the main screen moves nothing.** It is asked at the moment something needs a place. So a workspace that already went to the laptop stays on the laptop when the person then makes the Dell the main screen, until its own monitor returns or it is moved by hand.

### In the settings file

```kdl
name "big" "DEL-U2720Q-7XYZ" "GSM-LG-ULTRAGEAR-1234"

main-screen "big"
```

- `main-screen` stands at most once at the top level and takes 1 to 8 names, each once: a monitor's own name or a given one (ADR 0147). The first one that is there counts: `main-screen "big" "small"`.
- When a given name stands for several monitors that are there, the one with the lowest place counts, as with `mirror` (ADR 0147 rule 4).
- A name that no monitor has is no mistake, because the monitor may only be away.
- A `profile` block takes the line too, in the same form. Each name has to be a monitor of that profile. It is no mistake when the profile switches such a monitor off or makes it copy another one. It can still be the only one that is lit (ADR 0087 rules 4 and 5), and a saved profile has to be readable as text for the file (ADR 0561 rule 1). As long as it has no screen on the desktop the next in the table counts, and `bachctl config show` says so.

### With `bachctl` and over the socket

- `bachctl output big main yes` names it. `bachctl status` and its map say which screen is the main one, and `bachctl config show` where that comes from.
- In `bach-control 1` a change has the line `monitor 5 main yes`. Nothing but `yes` is taken: to have another main screen, name that one.
- **What is refused by hand.** Which screen is the main one is decided by the screens on the desktop. A request is judged by whether it could have an effect now: with the whole change applied, a monitor that is switched off, copies another one or is the panel under a closed lid is refused with `setting` and the reason, unless it has a screen on the desktop all the same. Screens that are dark because nobody uses the computer have their spots, so they are accepted. The file takes any name, since it is written for other days too.
- **One change names one main screen.** A second `main yes` line in it, for whichever monitor, is refused with the number of its line, as a setting given twice is (ADR 0403 rule 5).
- **A later choice that joins the trial takes the place of the earlier one.** At most one choice is on trial, and the state shows only that. Keep keeps that one and the earlier one leaves no trace. Going back, or the end of the time, brings back the main screen and the list of kept choices from before the trial. When the monitor on trial is unplugged, its choice is put back (ADR 0143 rule 6).
- The state gets `"main":{"id":5,"chosen":true}`, or `null` when no screen is there. `id` is the main screen now. `chosen` says that naming it again would change nothing. It is `false` when nobody named it, or when it only stands in for one that was named before it. Each named monitor has `{"setting":"main","value":"yes","from":"file"}` among its settings. Both are additions, so the version stays 1. A program that does not know the setting `main` shows it as it stands or does not offer to keep the trial, as `docs/interfaces.md` already asks.
- **It is a trial of 15 seconds like every change by hand** and is kept with `keep`. Nothing can go dark here, so the time would not be needed for safety. But a change can hold several settings, a trial can be joined, and Keep writes into the profile in use. A setting that skipped all this would need rules of its own in Bach, in `bachctl` and in every settings window.
- **What was kept is a list, the last choice first.** Say the Dell was chosen at home and the LG at work. Each is the main screen where it is, and where both are there, the one chosen last is. The file wins as it does for every setting (ADR 0145): when it has a `main-screen` line, the kept choices end at its next save or at the next start.
- **A new saved profile** (ADR 0561) writes down a main screen only when somebody named one: all monitors of the profile that stand in lines 1 to 5, in that order, also one that is dark at that moment under a closed lid. So the same screen stands in before and after the saving. When nobody named one, the profile has no such line, and line 6 goes on deciding under it. Otherwise saving would turn an accident of order into a choice that nobody made.
- **Keep changes the main screen of a saved profile only when the trial named one.** That one then goes to the front of the line, and the others stay behind it. Every other change leaves that line as it is. An example: the profile "Desk" names the laptop's panel. The lid is closed, so the Dell stands in. The person changes the Dell's scale and keeps it. "Desk" still names the panel, and when the lid opens, the panel is the main screen again. A profile without such a line gets none that way.
- The file of kept changes gets a new heading once it holds such a choice. The older formats are still read.

`zwlr_output_manager_v1` knows no main screen, so tools such as `wdisplays` neither show nor change it.

### In the settings window

The controls of the selected monitor get a line "Main screen" with a button "Make main". For the monitor that is the main one, it depends on `chosen`. When it was chosen, the line says "This one" and there is no button. When it stands in or nobody chose, the line says "This one for now" and the button is there. So the person can make the choice stick before another monitor would get its turn. The picture marks that monitor with the word "Main" in its corner. Monitors without a screen on the desktop do not have the line. The question reads "Use Dell U2720Q as the main screen?", with Keep and Go back as ever. A single monitor needs none of this, so the line appears from two monitors on. The texts exist in English, Russian and Hebrew (ADR 0571).

Pictures of it come before it is built.

### What the window manager is told

`bach-wm-v1` gets one event, `main_output(output)`, on `bach_wm_v1`, with no output when none is lit. It comes at the start of a manage round: in the first one, and whenever the main screen changed, in the same round that tells the screens that caused it. A new screen is told first, then `main_output`, then `manage_start`, so the event never names a screen that the window manager has not heard of. A change during a round is told in the next one, as every other is (ADR 0192). So when a monitor goes, the window manager knows where its workspaces belong before it has to answer.

It is told and not enforced, like the free area (ADR 0254 rule 3). Another window manager can ignore it. One event on the global names one screen; an event on each output could name two or none.

**It needs a new version of the protocol,** because a program that gets an event it cannot read loses its connection. The interfaces are at version 2 now, so the event is marked `since="3"`, and Bach sends it only to a window manager that asked for version 3, as it does with `label_room` for version 2 (ADR 0442). An older window manager on a new Bach is never sent it and does what it does today.

`bach-wm` takes the main screen wherever it takes the first lit one now. On an older Bach, which offers only version 2, it is told none and goes on taking the first lit one.

### At the lock and the login screen

Neither program changes. Both draw their field on the screen with the pointer. The lock appears where the person last was, which is better than any fixed screen. At the login the pointer starts in the middle of the main screen, so the field is there by itself. It follows a main screen that lights later until the first key, click or movement, and stays where it is from then on, so it never moves away from somebody who types.

The login has a settings file of its own, `/etc/bach/login.kdl` (ADR 0595). It takes `main-screen` too, as part of what it says about the monitors, because the line refers to their names. That is a step of its own, after the thread that builds the login is done with that code.

## State ownership

| State | Owner | Who may change it |
|---|---|---|
| The name in the file | `config.kdl` | The person |
| Choices on trial and kept | `bach-core`, with the other changes by hand | `bachctl`, programs on the socket |
| The main screen in a saved profile | `bach-core`, with that profile | The same |
| Which screen is the main one now | `bach-model`, worked out from the lit places and the names | Nobody directly |
| Where each workspace is and lives | The window manager | The person, through it |

The rule is pure code in `bach-model`, next to the one that picks the monitor a mirror copies. Nothing keeps the answer longer than until the next change of the screens or the settings, so it cannot grow stale. For line 6 the model also keeps the order in which the screens came onto the desktop, at most one entry for each open place.

## Limits

- 8 names in the line, at the top level and in a profile.
- The kept choices count toward the 64 monitors for which Bach keeps changes (ADR 0143). A further one is refused with `full`.
- The event goes out at most once in a manage round.

## Failure scenarios and recovery

| What happens | What Bach does |
|---|---|
| The named monitor is never plugged in | The next in the table is the main one. `bachctl config show` says that the name is not here |
| It goes, comes back within the grace period | Its workspaces stay on it (ADR 0246 rule 6). Another screen stands in as the main one meanwhile |
| The main screen on trial is switched off by a change that joins the trial | The next in the table is the main one. Keep keeps both, and the choice counts again once that monitor is on |
| Two monitors go at once, the main one among them | One round tells both and the new main screen. All their workspaces go there |
| The main screen is held while another monitor goes for good | The workspaces go to the screen that stands in, and stay there until they go home |
| Two monitors that Bach cannot tell apart | In the file both have the name, and the lower place counts. By hand it is refused with `ambiguous`, as every change is |
| The window manager crashes | The next one is told the main screen in its first round. Where each workspace is comes from the note (ADR 0238) |
| The file has a mistake in the line | The whole file is not used and the last good settings hold (ADR 0044) |
| An older Bach reads the kept changes | It says that the file is of another format and starts without them, as with profiles |

## Security considerations

- A program that can name the main screen can already switch screens off. Nothing new is open to it, and sandboxed apps do not reach the socket by default.
- The setting works while the session is locked, as the others do. It shows no window and moves none.
- The black box says `place 2 is the main screen` and never a name (ADR 0058).

## Affected invariants

- ADR 0246 rule 2: "the first lit screen that is left" becomes "the main screen". The same holds for a workspace that is made while the screen with the focus is held (rule 6). Rules 1, 3 to 5 and 7 to 9 stand.
- ADR 0160 rule 4 and ADR 0250 rule 2: "the first lit screen" becomes "the main screen".
- New: while any screen of the desktop is lit, exactly one of the lit ones is the main one.

## Alternatives considered

- **Do nothing and use ties.** A tie says where a workspace lives, not where it goes meanwhile.
- **A list of monitors for each workspace,** as in sway. More can be said with it, and it has to be written for every workspace, in a file, by everybody. It can still be added to `workspaces` in `wm.kdl` later and would then win over the main screen.
- **A setting in `wm.kdl`.** The pointer, safe mode and the login need the main screen when no `bach-wm` runs. The settings window may not rely on `wm.kdl`, which another window manager does not have (RFC 0056).
- **`main yes` in the `output` block.** Two blocks could say it, and nothing in the file would show which one counts. One line with an order can.
- **Remembering a choice for each set of monitors,** as with the layout (ADR 0050). A new set would begin with no choice, though the person's favourite monitor is there. Whoever wants different ones for different sets has profiles.
- **The largest screen, or the laptop's panel, when nobody named one.** Either guess is wrong for many, and it would change what happens today without anyone asking for it.
- **Moving the waiting workspaces when the main screen changes.** It would help in the one moment in which somebody makes the choice because of them. Every other change, by a cable or a lid, would move windows too.

## Test definitions

- T1. The table: each line wins over those below it, a monitor that is not lit is passed over, and exactly one lit screen is the main one after every step of the model's random test.
- T2. With no name given, the main screen is the one `bach-wm` takes today, through any order of plugging, short losses, a mode change, and a lid that is closed and opened: panel A, then B and C, lid closed and opened, C unplugged, and its workspaces are on B. The same with a saved profile in use and C switched off instead. When the lid is closed and opened while a round is held open, the panel keeps its age. A test with both sides joined compares the two, as long as `bach-wm` is not restarted. After a restart the main screen is the same as before it.
- T3. Three monitors; one that is not the main one goes: its workspaces are on the main one. It returns: they are home.
- T4. The main one goes: its workspaces are on the next. It returns: they are home, and it is the main one again.
- T5. After the beginning, changing the main screen moves no workspace, window, focus or pointer. The random test of `bach-wm-model` changes it at any time and checks that.
- T6. Homes, ties and moves by hand win. A workspace tied to a lit monitor never goes to the main one.
- T7. A login with ties or remembered homes: the focus and the pointer are on the main screen, which shows its own workspace. A first login where only 2 is tied to the main screen: it shows 2, and the other one 1. A first login where all 256 numbers are tied to the other screen: the focus is there and the pointer on the main one. A first login with two screens, without ties: workspace 1, the focus and the pointer are on the main one, although the other has the lower place. The same when the panel is lit first and the main one after it, before the first round, also when the mouse was moved in between. When the main one is lit after that round, all three stay on the panel. A window manager that dies in its first round does not end the beginning, so the next one brings the pointer along. After Bach gave up on it and somebody used the mouse in safe mode, a restart leaves the pointer where it is. At the login screen the pointer follows until the first key.
- T8. On the wire: the event comes in the first round, in the round that tells a removed screen, after a new screen that it names and before `manage_start`, and with no output when none is lit. A window manager of version 2 on the new Bach is never sent it and stays connected. The new `bach-wm` on a Bach that offers version 2 works as today.
- T9. The file: the line, its names, a given name for two monitors, a name that is no monitor of the profile. A profile whose main monitor is switched off is read. The template of `config.kdl` has the line (ADR 0580).
- T10. Trial, keep, going back, a restart, a save of the file, saving and switching a profile. Two choices in one change, refused with the line; two that join one trial, kept and put back, with the state after each step. A profile saved with a panel that is lit against its own `screen off` is shown as text, read again, and gives the same screens and the same main one. With the lid closed, a kept scale leaves the profile's main screen alone. A profile saved when nobody named a main screen has none in its text. One saved with the lid closed, while the settings name the panel and then the Dell, has both, and the Dell stands in before and after it, although an LG is older. The eligible cases: `lit-when-alone`, a copy whose original is off, the last monitor that stays on. The example in `docs/interfaces.md` is read by its test.
- T11. The settings window against Bach's real server, with the keyboard alone, from right to left as well, with a main screen that was chosen, one that stands in and one that nobody chose.
- T12. In the VM test: a screen is pulled while the settings name another one the main screen, and the window of its workspace is told the size of the main one. A planted bug, in which `bach-core` never tells the main screen, must be caught there.

## Acceptance criteria

- On the laptop with its dock: with the big Dell as the main screen, pulling the small Dell's cable puts its workspaces on the big Dell, and putting the cable back sends them home.
- Without the setting, workspaces go where they went before this RFC, also after the lid was closed and opened.
- `examples/bach-monitors.py`, or a copy of it, can name the main screen with nothing but what `docs/interfaces.md` says.

## Implementation plan

1. **ADR 0610: the setting and what it does.** The line in `config.kdl` and in `profile` blocks, the rule in `bach-model`, the pointer and safe mode, the event, `bach-wm`, `bachctl status`. This step alone solves the problem for whoever writes it into the file. It may be two pull requests, Bach first.
2. **ADR 0611: naming it by hand.** `bachctl output NAME main yes`, the socket and `docs/interfaces.md`, kept choices, saved profiles.
3. **ADR 0612: the settings window,** after pictures.
4. **ADR 0613: the login's settings file,** agreed with the thread that builds the login.

## Open questions

1. **Should "Make main" ask "Keep these settings?" like every other change?** Recommended: yes, for the reasons above. The other way is that it counts at once.
2. **Should a workspace that is moved by hand while its monitor is away go home when that monitor returns?** Today it stays where it was put, for good. Someone who moves a workspace only because its monitor was unplugged may mean "for now". Recommended: leave it. With a main screen there is less reason to move one, and "what I moved stays" is easy to remember.
