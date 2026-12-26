# 0037: A broken link is how Bach notices a quick replug

Status: Accepted

## Context

ADR 0008 left a hole, and ADR 0011 kept it open as its question 7: the unseen quick replug. Bach notices a monitor's absence only when a scan sees its connector empty. If a cable is pulled and pushed back between two scans, every scan still sees the same monitor in the same socket. Bach keeps the screen as it was and does nothing.

Usually nothing is the right response. The kernel never switches a CRTC off by itself when a cable is pulled. It keeps sending the same picture, and an HDMI or DVI monitor picks it up again when the cable is back. DisplayPort is different. The two ends agree on the link's speed and lanes, which is called link training, and a cable that was pulled breaks that agreement. The driver tries to train the link again by itself. i915 does, for example. When it cannot, it sets the connector's `link-status` property to `BAD` and sends a hotplug notice. From then on the screen stays black until a program sets the mode again with `link-status` set back to `GOOD` (ADR 0011, "What the kernel does"). ADR 0011 rule 4 already says that Bach relights a connector whose link is `BAD`. Nothing does that yet.

ADR 0011 named three ways to check a hotplug notice for a lit connector that looks unchanged: read `link-status`, try a test-only commit, or relight it. A test-only commit cannot tell anything more: the kernel accepts it whether the link works or not. Relighting on every notice costs a blink on every spurious notice, and docks and KVM switches send many.

## Decision

- **`link-status` is the only check.** A hotplug notice for a lit connector that looks unchanged leads to the scan it always led to, and nothing more. If the driver could not train the link again, the scan sees `link-status` `BAD` and Bach relights the screen. If the driver trained it again by itself, or the monitor is HDMI and simply picked the picture up again, nothing blinks. This settles ADR 0011's question 7.
- **Each look reads `link-status`.** It is read from the same connector properties as the EDID and the path (ADR 0029), and only for a connected connector. A connector without the property counts as `GOOD`. The snapshot gives the model the link of each connector (`Link::Good` or `Link::Bad`).
- **The model relights a lit screen whose link is `BAD` in place.** It sends `Enable` with the screen's own CRTC and mode. The screen keeps its output instance and its place, and no other screen is touched. If the monitor's preferred mode changed as well, the model lights the screen at the new mode in the same step. In `bach-core` that case does not reach the display: a monitor whose list of modes changed is a new monitor there (ADR 0018), so it is switched off and lit anew, and the new screen gets the commit below.
- **A relight is judged by the first scan sent after it was answered.** A scan sent before the relight could still see the old `BAD`. Its answer about the link is ignored. A scan sent after it that still sees `BAD` counts as a failed relight, and the next one waits with ADR 0008's backoff: 100 ms, doubling, then the rescan interval. A relight that the display answers "failed" adds to the same count, so a mix of refused relights and relights that did not help keeps the slow pace. Only a scan that sees `GOOD` clears the count. The driver sends a new hotplug notice when its training fails again, so a link that keeps failing is tried again at a falling rate, not in a loop.
- **`bach-core --tty` relights with one atomic commit.** It sets the connector's `link-status` to `GOOD` and allows a full mode set, so the kernel trains the link with the CRTC's current mode and picture. It keeps the screen's surface, buffers and frame counter. A blocking commit waits for a frame that is still on its way, so no frame completion is lost. A newly lit screen whose link is still `BAD` gets the same commit right after its first frame. Smithay's commits do not touch `link-status`, and a monitor plugged in after a link broke would stay black otherwise. A failure there is a remark only, and the next scan finds the link still `BAD`.
- **A card without atomic mode setting cannot relight in place.** The legacy way to set a mode, `SETCRTC`, sets `link-status` back to `GOOD` by itself, so a newly lit screen is fine there. An in-place relight on such a card is answered "failed". i915, amdgpu, nouveau and VKMS all have atomic mode setting.

## Consequences

- The relight commit is a blocking mode set on the main loop, like every `Enable` and `Disable` since ADR 0018, and like Smithay's own switch-off. The kernel makes it wait for a frame still on its way on that CRTC, which is one frame on healthy hardware. Moving mode sets off the main loop stays with the decision ADR 0018 left for GPU drawing, after M2.
- `ConnectorReport` has a new field, `link`. `Output` has `link`, `relit` and `link_failures`.
- The fake hardware can break a link of a lit connector (`break_link`) and keep it broken through relights (`keep_link_broken`, a broken screen like a refusing one). Lighting a connector heals its link. A link that stays broken sends a new hotplug notice after each relight, as a real driver does. The random test does both. The rig checks that a settled screen does not show a broken link.
- Six new planted bugs: a broken link is never relit, the link of a lit screen is never read again, a relight is never checked, a scan sent before the relight judges it, a healed link keeps its failures, a refused relight forgets the link's failures. Two existing ones moved to the new code: "no retune" and "modes are not refreshed".
- VKMS has the `link-status` property, but its link never breaks. So the VM test checks only that reading the property breaks nothing. The commit that relights runs for the first time on real hardware, and only when a link really breaks. The hardware tests can force one on the CI machine only if its driver offers a way, so a DisplayPort cable pulled for a moment on the laptop is the realistic check.
- A monitor that loses its picture without `link-status` turning `BAD` stays black until a VT switch or a replug that a scan sees. Nothing in the kernel tells Bach about it.

## In plain words

Say your DisplayPort cable gets bumped out and pushed back in, so quickly that Bach never sees the socket empty. Bach thinks nothing happened. With HDMI that is fine: the monitor picks the picture up again by itself. With DisplayPort the screen can stay black, because the two ends have to agree on a speed again.

When they can't agree, the kernel raises a flag on that socket that says "link broken". Bach now looks for that flag every time it looks at the sockets. When the flag is up, Bach sets that one screen up again in place. Its number and position stay the same, and the other screens don't blink. If the screen breaks again straight away, Bach tries again less and less often instead of hammering it.

Without the flag, Bach does nothing, so a harmless notice never makes a screen blink. None of this can be tried in the VM, because its imaginary screens never break a link. A real DisplayPort cable on the laptop is the first true test.
