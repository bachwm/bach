# 0500: A closed lid makes the laptop's panel dark, and beside a monitor the lid is Bach's

Status: Accepted, partly superseded by 0713 (rules 7 to 9: with a setting for the closed lid Bach holds the lock also without a monitor and asks for the sleep itself, and the thread has another name)

## Context

ADR 0011 (open question 3) says that a closed lid turns the laptop's own panel off, also when it is the only screen, with a setting that keeps it lit then. Nothing in Bach read the lid switch. On a dock the panel stayed lit under the closed lid, and windows and the pointer could end up there.

There is a second problem at a dock. logind, the system service that puts a laptop to sleep when its lid closes, leaves the lid alone only while it takes the machine for docked. A monitor that Bach has switched off does not count for that. So a docked laptop with a closed lid could fall asleep a minute after its session was locked (ADR 0393).

## Decision

1. **The lid is an input of its own.** Bach reads the lid switch through libinput, with the keyboards and mice, so only while it has the seat. libinput tells a closed lid right after it names the switch. A lid switch that comes and says nothing counts as open. That also sets the lid right after another console was shown, when all devices come anew. libinput calls the lid open when the laptop's own keyboard is used under a lid that is said to be closed, for switches that hang.
2. **A closed lid makes the laptop's own panel dark at once.** The panel is what hangs on a connector of the kind eDP, LVDS or DSI. It is handled like a monitor that the settings switch off (ADR 0087): it keeps its place, has no spot on the desktop and shows no picture. Its windows go where windows of a screen that went away go, and the memory of layouts has an entry for the desk without the panel. There is no grace period, since nobody closes a lid by accident for a moment. Opening the lid lights the panel where it was.
3. **`lid-closed-panel off|lit-when-alone`** in `config.kdl` says what happens when the panel is the only screen. `off`, the default, makes it dark then too. `lit-when-alone` keeps it lit until another monitor is there that can show a picture. A monitor that was pulled out counts as there for the grace period. Safe mode behaves like `lit-when-alone`, since it must never take away the last screen.
4. **A panel under a closed lid does not count as a screen that stays.** When the settings switch off every other monitor, one of those comes on, as when the panel is not there at all.
5. **Dark means locked, here too.** When the closed lid leaves no monitor that can show a picture, Bach locks, by rule 5 of ADR 0393: only with a `lock` block, and not with `after-minutes 0`. At a dock with a lit monitor a closed lid locks nothing, as `attacks.md` of RFC 0055 says.
6. **Opening the lid is a use of the machine.** It lights screens that went off by themselves or on request, as a key does. Closing it is none.
7. **While another monitor is there, Bach keeps logind from the lid.** As long as a monitor beside the panel is plugged in or held, on a machine with a lid switch, Bach holds logind's lock `handle-lid-switch` in the mode `block`. logind then does nothing about the lid while Bach's session is the active one. When the monitor is gone for good Bach lets the lock go; logind looks at the lid again and puts the laptop to sleep if its settings say so. A short loss of the dock therefore does not end in a sleep. A person who asks for a sleep in any other way gets it.
8. **Someone's own choice for the dock stays theirs.** Bach first asks logind for its setting `HandleLidSwitchDocked`. Only when that is `ignore`, which it is unless someone changed it, does Bach take the lock. Otherwise it leaves the lid to logind and says so.
9. **A thread of its own talks to logind,** `bach-lid`, with two connections, as ADR 0019 has it for sleep. It starts when it is first needed, so never on a desktop computer. When logind does not answer, Bach says so once and asks again after a pause that grows.
10. **It can be seen.** `bachctl status` has a line `lid: closed; place 1 stays dark until it is opened`, or `lid: closed; it keeps no screen dark`. The state of `bach-control` has the standing `lid closed` for the panel. The black box has the lid's changes under `lid`. Asking for `screen on` for a panel under a closed lid is refused with the reason.

## Consequences

- A docked laptop with a closed lid stays awake when its screens go off, also behind the lock. That is what the last section of ADR 0393 left open.
- An undocked laptop goes to sleep by logind, as before. Bach makes the panel dark and locks a moment earlier.
- Between pulling the last monitor out and the sleep lie the seconds of the grace period.
- A laptop whose lid switch is broken and says "closed" shows nothing on its panel until its keyboard is used. `lid-closed-panel lit-when-alone` or safe mode helps then.
- When the lid switch itself disappears from a running system, Bach keeps the last thing it heard until the devices come anew.
- **Tests.** The panel, the setting, the grace period, a monitor the settings switch off, the refusal and what is told: `adapter/driver.rs`. The lock at logind, given back, left to logind, asked for again after logind restarts: `backend/lid.rs`, with a stand-in on a real bus. The setting: `bach-config`. The VM test (`--unused`) plugs a lid switch in beside a monitor: Bach must take the lock from a stand-in logind, keep it while the screens are off, light them when the lid opens, keep the lock for the first seconds after the monitor is pulled out, give it back then and take it again for the next monitor. The VM's imaginary screens are no laptop panels, so a panel that goes dark is tested only in the driver. Two planted bugs watch over the VM test.
- Not tried on a real laptop yet.

## In plain words

Close the lid of your laptop at your desk, and its own screen now goes dark. Your windows move to the monitors that are left, and the mouse can no longer get lost on a screen nobody sees. Open the lid, and the screen is back where it was.

With no monitor plugged in, closing the lid makes everything dark, locks the session, and Linux puts the laptop to sleep as before. If you want the laptop's screen to stay lit when it is the only one, write `lid-closed-panel lit-when-alone` in the settings.

At the desk there was one more trap: with the lid closed, Linux could put the laptop to sleep as soon as the monitors went off for a while. Bach now asks Linux to leave the lid alone while a monitor is plugged in. If you pull the plug and leave the lid closed, the laptop goes to sleep some seconds later.
