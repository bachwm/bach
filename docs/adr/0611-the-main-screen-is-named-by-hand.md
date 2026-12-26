# 0611: The main screen is named by hand

Status: Accepted; the second step of [RFC 0057](../rfc/0057-main-screen/rfc.md)

## Context

ADR 0610 gave Bach a main screen that a line in `config.kdl` names. Everything else about a monitor can also be changed with `bachctl` and over Bach's socket, tried for 15 seconds, kept, and saved in a screen profile. The main screen should be part of the profile when it is changed. The settings window needs this step before it can have a button for it.

## Decision

1. **`bachctl output NAME main yes` names it,** and so does the line `monitor 5 main yes` of a change in `bach-control 1`. Nothing but `yes` is taken: to have another main screen, name that one. One change has at most one such line; a second is refused with its number.
2. **It is a change like every other:** on trial for 15 seconds, kept with `keep`, put back otherwise (ADR 0144). At most one choice is on trial. A later one that joins the trial takes its place, and the earlier one leaves no trace. When the chosen monitor is unplugged during the trial, the choice is put back.
3. **What is kept is a list, the last choice first.** Each choice is the main screen where its monitor is, and where several are, the one chosen last is.
4. **The order is** the choice on trial, those kept while the profile in use was in use, the line of that profile, those kept without a profile, the line of the file, and then the screen that has been there longest. Under a saved profile only the first, the third and the last count, because a saved profile is whole (ADR 0561 rule 3).
5. **A line in the file ends what was kept,** at the next save of the file or the next start, as for every setting (ADR 0145). A line in a `profile` block ends what was kept while that profile was in use.
6. **Keep writes the choice into a saved profile that is in use,** at the front of its line, at most 8 names. Every other change that is kept leaves the line as it is. A new saved profile gets all monitors that are here and were named, in their order, also one that is dark at that moment. When nobody named one, it gets no line.
7. **A monitor that could not be the main screen is refused,** judged with the whole change applied: one that is switched off, shows the picture of another one or is dark under the closed lid. One of these that has a screen on the desktop all the same is taken, for example the only monitor, which stays on although the settings switch it off (ADR 0087).
8. **The state says** `"main":{"id":5,"chosen":true}`, or `null` when no screen is there. `chosen` is true when the main screen is the one that the first name in the order of rule 4 stands for, so a program knows when naming it again would change nothing. A given name for several monitors counts as one name here. Every monitor that somebody named has `main` among its settings, with where that comes from. The version of `bach-control` stays 1, because names were only added.
9. **The file of kept changes** gets the heading `format 4` once it holds a chosen main screen. Formats 1 to 3 are still read.
10. **In `bach-model` it is a `Setting` like the others,** `Main`, but `Commanded` keeps these in a list of their own, since their order counts. The map of `bachctl status` says `main` in the box of that monitor.

## Consequences

- An older Bach that finds `format 4` says that the file is of another format and starts without kept changes and without saved profiles, as with `format 3` before.
- Until the settings window has its own words for it, it shows a choice on trial as `main yes`, as `docs/interfaces.md` asks of a program that does not know a setting.
- Screen tools such as `wdisplays` neither show nor change it, because their protocol has no word for it.
- Tests: the list, a trial, a joined choice and an unplugged monitor in `bach-model`, with two planted bugs; the order, both kinds of profiles, saving, refusals and a save of the file in `adapter/driver/tests/main_screen.rs`; the file in `kept`; the line of a change and the state in `control/speaking.rs`; the map in `bachctl`. The VM test names another main screen with `bachctl`, keeps it and unplugs a monitor, whose window has to go there.

## In plain words

`bachctl output big main yes` makes that monitor your main screen. Nothing moves. After 15 seconds it goes back unless you say `bachctl keep`.

You can choose the Dell at home and the LG at work, and Bach remembers both. If you saved a screen profile and it is in use, Keep changes the main screen in that profile, and only there. Changing something else in the profile, such as a scale, never changes its main screen.
