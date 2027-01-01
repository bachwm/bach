# 0720: The power button opens the menu by itself

Status: Accepted. Supersedes in part 0713 and 0715.

## Context

ADR 0713 gave the power button five answers in `config.kdl` and changed nothing without one. logind then shuts the computer down at the first short press. It asks no app, so unsaved work is lost, and a press by accident is enough. It does so behind the lock too, where anybody can press.

## Decision

1. **Without `power-button`, Bach does what `power-button ask` does.** It holds logind's lock `handle-power-key`. A short press opens the menu to lock, log out, sleep, restart or shut down, and behind the lock it means sleep (rule 7 of ADR 0713).
2. **Someone's own choice in logind stays theirs.** Bach first asks logind for its setting `HandlePowerKey`. Only when that is `poweroff`, which it is unless someone changed it, does Bach take the lock. Otherwise it leaves the button to logind and says so, as rule 8 of ADR 0500 has it for the lid at a dock. Bach asks when it starts and when logind starts anew. logind does not announce that it only read its settings again. It goes by them at once, and Bach from the next login. So after such a change from `ignore` to `poweroff` a press shuts the computer down until then.
3. **The login screen and safe mode leave the button to logind,** as before. The menu belongs to a session, and safe mode brings nothing of its own.
4. **The page "Power" and `bachctl doctor` say who has the button.** Without a setting the page shows "Ask what to do", and "The system decides" only where logind kept the button.

## Consequences

- An update changes what a short press does on most computers. `power-button shut-down` gives the old answer.
- Holding the button for several seconds cuts the power as before. The hardware does that.
- logind's setting for a long press, `HandlePowerKeyLongPress`, does not count while Bach holds the lock. By itself it is `ignore`. Someone who changed only that one gets it back by changing `HandlePowerKey` too.
- On a computer that cannot sleep, a press behind the lock does nothing. Holding the button still switches it off.
- A key `XF86PowerOff` in `wm.kdl` works with `power-button nothing`, or where logind's own setting is `ignore`. Someone who keeps the button from logind with a program of their own, so that their key works, now writes `power-button nothing`.
- A press in the instant in which logind gives its lock can do nothing, or both what logind and what Bach does with it. ADR 0713 has that too, and it is now there in every session. It takes a press just as logind starts anew or the setting changes: at its own start Bach acts on no press for 3 seconds.
- The thread `bach-handles` now runs in every session on real screens, also on a computer without a lid.
- **Tests.** What a press does without a setting: `backend/button.rs`. Who gets the button when logind's setting is `poweroff` or another one: `backend/lid.rs`, at a stand-in logind on a real bus. What the page and the doctor say: their own tests. The VM test's stand-in for logind answers `ignore`, so the button stays logind's there until `power-button` is set, and no VM test opens the menu.

## In plain words

A short press of the power button used to shut the computer down at once, without asking your apps. Now it opens a menu: lock, log out, sleep, restart or shut down. While the screen is locked, a press only puts the computer to sleep.

If you told Linux itself what the button does, that stays. If you want the old way back, choose "Shut down" for the power button on the page "Power".
