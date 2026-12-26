# 0101: A screen whose frame never completes is switched off and set up again

Status: Accepted; a monitor switching to its mode is given 5 seconds (ADR 0114), and for a frame that waits for an app's picture of the graphics card the time starts when its drawing is done (ADR 0245)

## Context

Bach shows each frame with a page flip and waits for the kernel's completion before it draws the next one. Since M1, a completion that has not come after one second counts as a stall (`flip::Pacer`): Bach writes a remark and then waits for that screen forever. The roadmap's T4.05 asks for more: a stalled screen is noticed and repaired.

What the kernel does around a flip that never completes (DRM atomic helpers, checked in the kernel's `drm_atomic_helper.c` and `drm_vblank.c`):

- A new commit on that CRTC with the non-blocking flag is refused at once with `EBUSY` while the previous commit is not done.
- A blocking commit on it waits for the previous one; the atomic helpers give each such wait 10 seconds. Smithay's switch-off (`clear`) is such a commit, so it freezes Bach's loop while it waits.
- After each such wait's 10 seconds the helpers log a timeout and go on, so the CRTC normally takes commits again. One commit can wait more than once for the same stuck frame: for the CRTC and again for the plane that holds the picture, each with its own 10 seconds, so about 20 seconds in all. Some waits inside a driver have no time limit, so a driver that is truly hung can hold the commit longer.
- Switching a CRTC off sends every event still queued for it (`drm_crtc_vblank_off`), so the completion Bach is owed normally arrives right after the switch-off.

ADR 0039 already keeps a CRTC that owes a completion from an earlier screen unused until that completion arrives. ADR 0037 relights a screen in place when its link breaks; that does not help here, because setting the same mode again in place goes through the same stuck CRTC.

## Decision

1. **A stall is an event of the output model.** When a screen's frame has not completed after one second, Bach tells the model `Stalled { crtc }`. The model marks the lit screen on that CRTC as held but unknown, which is how it already treats a command that never answered (ADR 0008): the screen is switched off, then lit again like a new screen, on whichever CRTC the plan gives it. A stall while the session is paused or asleep, for a CRTC no lit screen holds, or for a screen with a command in flight, changes nothing; Bach then waits one more second for that frame and tells the model again if it still has not come. Once the model has taken a stall, Bach draws nothing more on that screen, even if the late completion arrives during the wait: it only takes the completion, so that the CRTC owes nothing.
2. **Stalls back off.** Each output counts its stalls. A stall within one rescan interval (5 s) of the screen being lit counts on top of the last one; a later stall starts the count at one. A link set up again in place (ADR 0037) is not a new lighting and does not restart that interval. The wait from the stall to the switch-off, every retry after a failed one or one that never answered, and the retry after a scan finds a link still broken once it was set up again, grows with the largest of the output's counts (failures, link failures, stalls) as ADR 0008 rule 7's waits do: 100 ms, 200 ms, 400 ms, 800 ms, then once per rescan interval. A stall never brings forward a retry that was already due later. Once a screen has stayed lit for one rescan interval, its old stalls no longer slow a later failure, stall or lighting. So a screen that stalls right after every lighting is set up again less and less often, and never more than once per rescan interval for long. A confirmed reset (start, VT switch, wake-up) clears the count.
3. **The switch-off may wait, normally for at most the kernel's 10 seconds per wait, about 20 seconds in all.** Bach switches a stalled screen off with the same blocking commit as any switch-off (ADR 0018). If the old frame is still stuck, the kernel holds that commit until the frame is done or its 10-second limit passes, once for the CRTC and once more for its plane, and Bach's loop waits with it: all screens, input and Wayland clients pause for that time, once per stall, and the backoff of rule 2 keeps it rare. A driver hung so badly that one of its own waits never ends (they have no limit) can hold Bach longer; that is a kernel call that does not come back, which the watchdog step handles. The pictures would freeze during a GPU hang anyway. Keeping the loop free of that wait (a helper thread that switches the screen off, as an earlier version of this PR did) was dropped: the loop would still have to send nothing to that card meanwhile, since some drivers lock every screen for a mode set, and the review found that version opened more failure paths (VT switches, card changes, kernel objects left behind) than it closed. ADR 0013's watchdog, a later M4 step, is the place to revisit a kernel call that does not come back.
4. **The owed completion is still owed.** Switching the screen off does not pay for its frame (ADR 0039). The CRTC stays blocked until the completion arrives, which the switch-off normally causes; meanwhile the screen may light on another CRTC.

## Consequences

- `bach_model::Event` gets `Stalled { crtc }` and `Output` gets `stalls` and `lit_at`. The random tests can now send stalls (`Step::FrameStall`), and the rig checks that a stalled screen's next command waits at least the first backoff.
- `bach-core --tty` reports a stall to the driver as well as remarking on it. Once the model has taken the stall, Bach draws nothing more on that screen.
- A GPU that hangs can pause Bach, normally for up to about 20 seconds (10 per kernel wait) once per stall, longer if the driver itself never returns (the watchdog step).
- Before calling a frame stalled, Bach reads any completions already queued, so a completion that arrived but was not read yet never switches a healthy screen off. When those completions cannot all be read, Bach does not call the stall yet and waits another second.
- A CRTC that never completes keeps failing at the slow pace. ADR 0013's quarantine (M4's next step) is what makes that visible and keeps it from forcing a step-down on the other screens.
- VKMS cannot lose a completion, so the VM test cannot show a stall. The model is tested in the simulation, the driver against its recorder, and the kernel question is tested only on real hardware that stalls.

## In plain words

Bach shows each picture and waits for the screen to say "shown" before it draws the next. Sometimes a screen never says it, for example when the graphics driver hiccups. Until now Bach just noticed and waited forever, and that screen stayed frozen.

Now, after a second of silence, Bach switches that screen off and sets it up again, like a screen that was just plugged in. If the screen keeps freezing, Bach tries less and less often, at most once every few seconds, so it never spends its time on one broken screen. While the graphics card is really stuck, switching the frozen screen off can make Bach wait up to about twenty seconds, keyboard and apps included; normally the kernel never lets it wait longer, and the slowing-down above keeps it rare.
