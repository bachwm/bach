# 0102: A screen that keeps failing is put aside, and Bach says so

Status: Accepted

## Context

ADR 0013 rule 2 promises quarantine from M4: a screen that has used up its quick retries is reported by `bachctl` and the black box with the reason, keeps its slow retry, and is planned as if it were off. Quarantine ends when the screen lights, and with every event that restarts the retry counts or changes what the screen should do.

What exists already: the model backs off a failing screen (ADR 0008 rule 7: 100 ms doubling for four quick retries, then once per rescan interval), a broken link (ADR 0037) and a stall (ADR 0101) each keep their own count, and the plan already puts a screen that is waiting out its backoff behind every ready one when they compete for a free CRTC. A CRTC a screen still holds stays its own until it is switched off: a stalled screen holds its CRTC until the switch-off succeeds, and a screen whose link is being set up again holds its lit CRTC. That is needed for a safe recovery, and this ADR does not change it. Nobody is told when a screen reaches the slow pace.

ADR 0013 also says "every step-down has failed too". A failure never steps a screen down: only a refusal does (ADR 0054), and a failure is retried at the same mode. So a failing screen has no step-downs to use up; a screen the display refuses at every mode is already reported as dark with the refusal as its reason.

## Decision

1. **Put aside means the quick retries are used up.** An output is put aside while it is wanted, the session is not away, it is not showing (lit with a good link), and the largest of its failure count, link failure count and stall count is above the quick retries (four). The model answers this (`Model::quarantined`); it changes no timing and no plan, as ADR 0013 says.
2. **It ends by itself.** Lighting the screen ends it, because a lit screen with a good link is showing. A confirmed reset (start, VT switch, wake-up) clears all three counts; this ADR adds the link failure count to what a reset clears, which ADR 0013 already asked for. A replug or a new EDID gives a new output with fresh counts.
3. **Bach says so.** `bachctl status` shows such a monitor as "dark; degraded: put aside after N failed tries, tried again every few seconds", with the last reason: the last failed or refused command, a failed switch-off, "a frame did not complete within a second" after a stall, or "its link stays broken" when nothing else was recorded. A screen that is lit is reported with its current failure count, never with old stalls that only slow its next retry. The black box gets a `quarantine` record when a screen is put aside, with its connector, the count and the last reason, and another when it is no longer put aside.
4. **Not yet.** `bachctl output retry` needs `bachctl` to send a request, which its connect-and-read protocol (ADR 0047) cannot; it is M4's next step. The settings file is read only at start until live reload comes (M3 step 6), so a change of its output blocks cannot end a quarantine until then.

## Consequences

- `bach_model::Output::tries()` gives the count that decides; the status shows it as the failed tries.
- A reset also clears the link failure count, checked the moment the reset ends, before any scan; the planted bugs "a reset keeps the count of a broken link" and "a screen is put aside while it still has a quick retry" guard this rule and the threshold.
- Simulation tests cover the quarantine starting only after the fourth quick retry, ending when the slow retry lights the screen, ending at a VT switch, a replug starting outside it, and stalls leading to it. A driver test covers the status and the two black box records.
- VKMS never fails a commit on its own, so the VM test does not show a quarantine.

## In plain words

Say one of your monitors keeps failing to turn on. Bach tries again quickly four times, then once every few seconds, forever, so a monitor that had a passing hiccup comes back by itself. That part was already there.

What is new: once Bach is down to the slow tries, it says so. `bachctl status` shows that monitor as "put aside", with how often it failed and the last error, and the black box notes when it was put aside and when it came back. It comes back the moment it lights, or when you switch VT, wake the machine or replug it.
