# 0013: Failure model

Status: Accepted, rule 3 partly superseded by 0108 (the outputs of a model found broken are forgotten, not kept as unknown)

## Context

The roadmap's promise is that a change in physical displays never, by itself, costs the graphical session or its applications, as an engineering objective for recoverable failures, not a guarantee against kernel faults, GPU hangs or compositor crashes (roadmap section 1). M0 test T0.04 asks that each major failure class have an owner and an expected behaviour. M4's error classification sketches recovery by scope, and the invariants INV-01 to INV-15 say what must hold.

Parts are already decided: events only mark state for a coalesced rescan (ADR 0003), release builds abort on panic (ADR 0005), the output model confirms what it publishes and retries within bounds (ADR 0008), display changes follow ADR 0011's rules, and a broken configuration never takes over (ADR 0012). This ADR ties them into one model.

Two limits shape it. A GPU reset can destroy GPU contexts that applications own, whatever the compositor does; the kernel leaves that recovery to userspace, and Vulkan applications see it as `VK_ERROR_DEVICE_LOST` ([kernel][drm-reset], [Vulkan][vk-lost]). And a Wayland client can exhaust a compositor's resources without breaking the protocol, so disconnecting clients for protocol errors is not enough.

## Decision

1. **Priorities.** When guarantees conflict, Bach gives way in this order, never the reverse:
   1. Security: a locked session is never exposed (INV-13).
   2. Session survival: applications and their connections stay alive.
   3. Availability: input and healthy screens keep working.
   4. Correctness: state stays consistent and valid.
   5. Performance: latency and dropped frames.
   6. Visual quality: animations, effects and seamless transitions.

   Bach degrades in function before it degrades in availability, and in availability before it compromises security. Dropping an animation to keep latency, or giving up a frame-perfect transition to stay responsive, is fine; weakening the lock to recover from a fault never is.

2. **Smallest scope first.** A failure is handled at the smallest scope that contains it: a frame, a buffer, one screen, one GPU, then the session. Retries are bounded and back off (INV-11), as ADR 0008 rule 7 already says for screens.
   - From M4, a screen is quarantined once ADR 0008 rule 7's quick retries are used up and every step-down of ADR 0011 rule 4 has failed too. Quarantine changes no retry timing: the screen keeps its slow retry, once per rescan interval, so a screen that failed during a passing driver hiccup lights again by itself. What quarantine adds is that `bachctl` and the black box report the screen and the reason, and the other screens are planned as if it were off, so a stuck screen never forces a step-down on working ones.
   - Quarantine ends when the screen lights, and with every event that restarts ADR 0008's retry counts or changes what the screen should do: a confirmed reset (startup, VT switch, wake), a hardware change on its connector (a replug or a new EDID), a change to its wanted configuration, or `bachctl output retry`.

3. **A broken invariant found at run time resets its owner.** Tests and debug builds stop on it. A release build records it and resets the smallest scope that owns the broken state, such as one GPU's output model, because keeping the session (priority 2) outranks a model whose picture is wrong (priority 4). A panic is a bug, and release builds still abort on it (ADR 0005).
   - The reset goes through ADR 0008's own path and never forgets what the hardware may still own. The owner's gate closes and what it had in flight is forgotten, so a late answer changes nothing (ADR 0008 rules 5 and 6). Every CRTC and buffer it holds stays held, as unknown. ADR 0008's reset command goes out, and nothing is lit, published or reused until that reset is confirmed and a fresh scan is in (INV-02, INV-04).
   - If the broken invariant is about ownership itself, such as a CRTC or buffer held twice, every resource of that GPU is treated as unknown and the whole GPU is reset. A resource that may still be in use is never reused to get a screen back: if the reset keeps failing, that GPU's screens stay dark (ADR 0008 rule 7) and Bach says so.

4. **Every failure class has an owner and an expected behaviour.**

   | Class | Example | Owner | Expected behaviour | From |
   |---|---|---|---|---|
   | Display change | Hotplug, dock, KVM, a blip | Output model (ADR 0008, 0011) | The session and apps are untouched; ADR 0011's rules | M1 |
   | Display command failure | A commit fails, a flip never completes, `link-status` turns `BAD` | Output model | Bounded retries and step-down from M2; quarantine from M4 (rule 2); `bachctl` says why | M2 |
   | Session pause | VT switch, sleep, logind pausing a device | ADR 0008's gates | No hardware access while paused; reset and fresh scan on return | M2 |
   | GPU reset or loss | A GPU hang, an external GPU unplugged | One lifecycle per GPU (ADR 0011 rule 7) | New buffers and a full redraw. Screens that depend on the lost GPU, to scan out or to be drawn (ADR 0011 rule 7 lets one GPU draw another's screen), recover or go dark each on its own; unrelated GPUs and screens are untouched. Client connections stay; contexts the apps own may be lost, and their recovery is up to the app and the driver | M4 |
   | GPU allocation failure | No memory for a buffer | Renderer | That screen degrades or stays dark; no crash | M4 |
   | Client protocol error | A malformed request | Wayland server | Only that client is disconnected (INV-10) | M5 |
   | Client resource abuse | Floods of requests, huge buffers, never reading its events | Wayland server | Per-client limits on queued events, memory and buffers, fair processing, and Bach never blocks on a client; a client that hits a limit is disconnected | M5 |
   | Frozen client | Stops answering or drawing | Wayland server, window management | Others are unaffected; every wait for a client has a deadline | M5 |
   | Window manager failure | Crash, hang, invalid requests | Window manager boundary (ADR 0014) | Apps and layout survive, safe mode takes over, bounded restarts | M7 |
   | Configuration error | A typo, a conflict | Configuration (ADR 0012) | The running configuration stays | M2 |
   | Lock screen failure | The locker crashes | Session lock | The screens stay locked and black, a trusted locker is restarted, the desktop is never shown | M6 |
   | Event loop stall | A kernel call that never returns | Watchdog thread | Detected and recorded; Bach cannot unblock the kernel | M4 |
   | Bach bug | A panic | None | Release builds abort (ADR 0005); the black box keeps the lead-up; apps lose their connections | M2 |
   | Kernel or driver failure | A kernel panic, a GPU hang that freezes the machine | Outside the promise | Bach records what it can | |
   | Out of memory | The heap is exhausted | Outside the promise | The process aborts | |

5. **A black box records the lead-up to every failure.** Bach keeps a bounded, continuously written recording of what it saw and decided: hardware events and the results of hardware operations, relevant Wayland protocol events, window manager transactions, timer expirations and event order, periodic checkpoints of the model's state, configuration versions, and every detection and recovery decision.
   - It is written off the event loop as Bach runs and never depends on cleanup code. While the writer keeps up, an abort loses only the entries still queued for it. When the writer falls behind, for example on a stalled disk, entries are dropped and counted, never queued without bound and never waited for, and the writer records the gap and its count when it catches up. An abort during a stall can lose the whole tail, and a machine crash can lose what the kernel had not yet written.
   - Its size is capped and its format is versioned. Every record can be checked on its own, so a torn last record is detected and skipped, and gaps and checkpoints are explicit.
   - Privacy is decided at the recording boundary by an allowlist: each kind of event records only fixed, sanitized fields, such as object numbers, sizes, times, enum values and error codes. Payloads are never recorded: no screen or buffer contents, no clipboard or selection data, no text-input strings, no window titles. Key events carry no key identity unless the user turns that on for a bug report, and even then never from the moment a lock is requested until the session is unlocked, whether or not the lock has been confirmed, failed or changed locker, and never for a key sent to a locker. The recording stays on the machine.
   - Replaying a recording through the pure model (ADR 0002) in the simulator should turn a production failure into a regression test. That is a goal, not a guarantee: replay starts at a checkpoint, covers only spans without a gap, and races, memory corruption and driver bugs may not replay.

6. **Every degraded state is visible.** `bachctl` shows quarantined screens, lost GPUs, safe mode, a configuration fallback and black box drops, each with the reason.

## Consequences

- M2 adds the first black box (hardware events, model decisions, timers, configuration versions), the run-time invariant check with reset of its owner, and `bachctl` status. M4 adds the watchdog, quarantine and GPU recovery, M5 per-client limits, M6 the lock, and M7 window manager transactions in the recording.
- Tests: an invariant broken on purpose in a release-mode test resets only its owner and keeps other screens running, including with a commit outstanding and its stale completion arriving after the reset, where nothing it held is reused before the confirmed reset; a screen that fails for a while lights again at its slow retry with no replug, and one that keeps failing stays quarantined until a replug, a VT switch or `bachctl output retry`; losing a GPU that draws another GPU's screen darkens or recovers only that screen; a client that never reads its socket is disconnected without stalling others; the black box survives a normal abort with only queued entries lost, and an abort during a stalled writer leaves a readable file whose missing tail is detected; it drops entries instead of blocking when its writer is stalled; text-input, clipboard and lock screen events leave none of their payload in the saved recording, even with key identity turned on, including keys typed into the locker while the locked frame is still unconfirmed; a recording replays to the same model decisions.
- RFC 0026 (error classification and recovery policy) and RFC 0028 (watchdogs, retries and stalled operations) in the roadmap start from this table.

## In plain words

When something breaks, the smallest possible thing breaks. A bad frame is dropped, a broken screen goes dark, a crashed graphics card recovers, and the session and apps carry on; only a bug in Bach itself, or a frozen kernel, costs you your apps. When two goals clash, security wins first, then keeping your apps alive, then keeping screens and input working, then correctness, speed and looks. Some apps may still need to recover their own graphics after a card crash, because that part belongs to them. A black box keeps a short recording of what happened before each failure, so we can replay it and fix it, and `bachctl` always tells you what is degraded and why.

[drm-reset]: https://docs.kernel.org/gpu/drm-uapi.html#device-reset
[vk-lost]: https://registry.khronos.org/vulkan/specs/latest/html/vkspec.html#devsandqueues-lost-device
