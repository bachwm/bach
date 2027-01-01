# Bach WM: Reliability-first Wayland compositor roadmap

**Project:** Bach WM  
**Component:** `bach-core`  
**Status:** Original engineering plan with milestone notes. See the [current roadmap](../README.md#roadmap) for release priorities.

**Foundation:** Rust, Smithay  
**Immediate scope:** M0–M4, with an early real-client survival test  
**Long-term scope:** M5–M8, providing infrastructure for an external window manager

## 1. Mission and scope

Build `bach-core`, a general-purpose Wayland compositor with exceptional reliability in handling physical displays, GPU resources and graphical sessions. The compositor must be independent of any particular window management paradigm. `bach-wm`, a future window manager with its own roadmap ([`docs/bach-wm-roadmap.md`](bach-wm-roadmap.md)), will be a separate executable and its first major consumer.

> A change in physical display topology must never, by itself, cause the loss of the graphical session or running applications.

This is an engineering objective for recoverable failures, not a guarantee against arbitrary kernel faults, GPU hangs or compositor process crashes.

### In scope

- GPU and display device management.
- Monitor hotplugging and multiple-monitor configurations.
- Rendering and frame scheduling.
- Display modes, refresh rates, scaling and transformations.
- Suspend, resume and hardware failure recovery.
- Wayland client, surface and buffer lifecycle.
- Input handling and session security mechanisms.
- External window management protocol.
- Automated testing, fault injection and diagnostics.

### Out of scope

- Tiling algorithms, workspaces and window management policy.
- Hyprland configuration and IPC compatibility.
- Desktop animations and decorative effects (the bach-wm roadmap schedules them, with the drawing in `bach-core` they need).
- Wallpaper manager, idle daemon and lock-screen application (RFC 0055 takes the lock and the login screen in).
- Desktop-specific customization.

The compositor must provide the mechanisms needed by these future components, including secure session locking, but not their application-level behavior.

### Project identity and ecosystem

**Bach** is the overall project brand. **Bach WM** is the name of the eventual complete desktop experience. The name reflects the architectural philosophy of independently functioning components working together within a rigorous structure, inspired by Bach's counterpoint.

**Tagline:** Desktop in harmony.

**Project description:** Bach is a reliability-first, modular Wayland compositor and window manager written in Rust. Designed for correctness, engineered to recover.

| Component | Name | Responsibility | Scope |
|---|---|---|---|
| Core compositor | `bach-core` | Display server, hardware lifecycle, rendering, input and session security | This roadmap, M0–M8 |
| Window manager | `bach-wm` | Desktop policy, layouts, workspaces and rules; looks and animations it asks Bach to draw | Own roadmap, `docs/bach-wm-roadmap.md` |
| Command-line interface | `bachctl` | Compositor diagnostics and control; future WM commands | Minimal diagnostics first; WM compatibility later |
| Wallpaper manager | `bachpaper` | Wallpaper rendering and configuration | Future desktop utility |
| Idle daemon | `bachidle` | Idle detection, locking orchestration and power policy | Future desktop utility; by RFC 0055 `bach-core` decides when to lock |
| Screen locker | `bachlock` | Secure authentication and lock-screen UI | Future desktop utility; security review required; built by RFC 0055 as `bach-lock`, with a login screen `bach-login` |
| Desktop portal | `xdg-desktop-portal-bach` | Desktop integration and screencasting | Evaluate reuse first; integration in M8 |
| Testing framework | `bach-test` | Simulation, fault injection, regression and hardware qualification | This roadmap, starting M0 |

Use a single Rust workspace for the initial project and independent executables for desktop components. Standard Wayland protocols are preferred so third-party utilities and window managers can be used without depending on the Bach ecosystem. The core must not depend on the presence of `bach-wm`, `bachpaper`, `bachidle` or `bachlock`. A future screen locker must not own the compositor's security state: the session remains locked if the locker crashes.

The component names are proposed public names. The original plan called for checking repository, package and executable names before publication. These naming decisions do not expand the immediate M0–M4 scope.

## 2. High-level architecture

```mermaid
flowchart TD
    Clients[Wayland applications] <--> Frontend
    WM[External window manager / future bach-wm] <--> Protocol
    subgraph Core[bach-core compositor process]
        Frontend[Wayland frontend]
        Protocol[WM protocol adapter]
        Scene[Scene manager]
        Input[Input router]
        Session[Session manager]
        subgraph Output[Output subsystem]
            Topology[Topology manager]
            Config[Display configuration]
            Resources[Resource lifecycle]
            Frames[Frame scheduler]
            Recovery[Recovery controller]
            Render[Rendering pipeline]
        end
        Frontend --> Scene
        Protocol --> Scene
        Input --> Scene
        Scene --> Render
        Session --> Resources
        Topology --> Config
        Config --> Resources
        Resources --> Frames
        Frames --> Render
        Recovery --> Resources
        Output --> Smithay[Smithay: DRM/KMS, GBM, EGL, libinput, session infrastructure]
        Frontend --> Smithay
        Input --> Smithay
        Session --> Smithay
    end
    Smithay <--> Kernel[Linux kernel and drivers]
    Kernel <--> Devices[GPUs, displays, input devices]
```

Smithay already provides substantial infrastructure for Wayland, DRM, device discovery, session management, GPU rendering and input handling. Its Anvil reference compositor demonstrates integration. Reuse these components rather than building another low-level hardware abstraction library.

The main contribution is correct orchestration, lifecycle management, recovery and testing.

## 3. Major architectural decisions

| ID | Decision | Reason |
|---|---|---|
| AD-01 | Rust and Smithay | Reuse established infrastructure and benefit from memory safety |
| AD-02 | External window manager | Isolate desktop policy from graphical infrastructure |
| AD-03 | Single authoritative state owner | Prevent contradictory state across subsystems |
| AD-04 | Single primary event loop | Minimize concurrency and synchronization complexity |
| AD-05 | Explicit resource ownership | Make GPU and display resource lifetimes predictable |
| AD-06 | Explicit lifecycle state machines | Prevent invalid operations during hardware transitions |
| AD-07 | Hardware state reconciliation | Handle duplicated, missing and unexpected hardware events |
| AD-08 | Transactional output configuration | Prevent inconsistent or partially published configurations |
| AD-09 | Independent session and display lifetimes | Keep applications alive without monitors |
| AD-10 | Simulated hardware backend | Enable repeatable hardware failure testing |
| AD-11 | Deterministic event replay | Reproduce bugs without the original hardware |
| AD-12 | Standard protocols first | Avoid unnecessary ecosystem dependencies |
| AD-13 | Graceful degradation | Prefer reduced functionality over session loss |
| AD-14 | Correctness before optimization | Avoid premature rendering and concurrency complexity |
| AD-15 | Versioned, pinned dependencies | Prevent uncontrolled upstream regressions |
| AD-16 | Independent Bach executables and standard protocols | Preserve process isolation and interoperability; avoid mandatory ecosystem coupling |

### 3.1 Independent state layers

| Layer | Responsibility |
|---|---|
| Session state | Applications, connections, surfaces and security. Exists regardless of hardware availability. |
| Desired output configuration | Preferred monitors, positions, resolutions, refresh rates and scaling. |
| Applied output topology | Currently enabled logical outputs and their actual geometry. |
| Physical resources | DRM devices, connectors, display controllers, framebuffers, GPU contexts and pending operations. |

The desired configuration survives hardware changes. Applied topology is reconciled against available hardware. Physical resources may be destroyed and recreated without destroying the session.

### 3.2 Event-driven reconciliation

```mermaid
flowchart TD
    Desired[Desired configuration] --> Reconcile[Reconciliation engine]
    Observed[Observed hardware state] --> Reconcile
    Reconcile --> Validate[Calculate and validate changes]
    Validate --> Apply[Apply changes]
    Apply --> Observe[Observe actual result]
    Observe -->|Commit, recover or retry| Observed
```

A hardware notification should primarily mean something may have changed and the relevant hardware state needs to be examined. Do not assume that every notification describes a complete, ordered or reliable history of the hardware. Serialize reconfiguration, coalesce redundant notifications and rescan when necessary.

### 3.3 Explicit output lifecycle

```mermaid
stateDiagram-v2
    [*] --> Discovered
    Discovered --> Initializing
    Discovered --> Retiring
    Initializing --> Active
    Initializing --> Recovering
    Initializing --> Retiring
    Active --> Suspended
    Active --> Recovering
    Active --> Retiring
    Suspended --> Initializing
    Suspended --> Retiring
    Recovering --> Initializing
    Recovering --> Retiring
    Retiring --> [*]
```

Illustrative lifecycle of one output instance. A disconnected output eventually finishes retiring; a newly connected output receives a new instance. Every state must define permitted operations, resource ownership, legal transitions, error handling and cleanup. GPU devices, session activation and frame submission have related but distinct lifecycles.

## 4. Development milestones

| Milestone | Objective | RFCs |
|---|---|---|
| M0 | Architecture and research | 0001–0006 |
| M1 | Minimal display engine | 0007–0011 |
| M2 | Hardware lifecycle and hotplugging | 0012–0016 |
| M3 | Multi-monitor topology | 0017–0023 |
| M4 | Hardware failure recovery | 0024–0029 |
| M5 | Wayland server and application lifecycle | 0030–0035 |
| M6 | Input and session security | 0036–0042 |
| M7 | External window management | 0043–0047 |
| M8 | Production qualification | 0048–0054 |

### M0: Architecture and research

**Goal:** Establish the architectural foundation and understand the infrastructure we are building upon.

#### Features and deliverables

- Analyze Smithay, Anvil, Niri, River and Aquamarine.
- Analyze historical Hyprland monitor-related crashes and root causes where documented.
- Establish subsystem boundaries and dependency rules.
- Define reliability guarantees, failure model and invariants (failure model: ADR 0013).
- Establish the Bach Rust workspace, component naming conventions and CI.
- Record the `bach-core` and future `bach-wm` ownership boundary (ADR 0014), and the components and their dependency boundaries (ADR 0015). Confirm public name availability before publishing packages.
- Establish hardware test harness requirements (ADR 0016; the harness went again with ADR 0651).
- Study how other systems (Windows, macOS, GNOME, KDE, sway, niri) handle display changes, and record Bach's strategy and its edge cases (ADR 0011).
- Decide the configuration format and how it is loaded, before the first setting lands (ADR 0012).

#### RFCs

| RFC | Subject |
|---|---|
| 0001 | Bach identity, project vision, scope and non-goals |
| 0002 | Bach component architecture, process isolation and dependency boundaries |
| 0003 | State ownership and event processing |
| 0004 | Reliability guarantees and failure model |
| 0005 | Testing strategy and CI |
| 0006 | Dependency and release management |

#### Tests and acceptance criteria

| ID | Scenario | Expected result |
|---|---|---|
| T0.01 | Build and test a clean checkout | Reproducible successful CI run |
| T0.02 | Introduce a forbidden dependency in a test fixture | Architecture check rejects it |
| T0.03 | Review the display-change strategy against its edge cases | Every edge case has a rule, an owner or an explicit open question (ADR 0011) |
| T0.04 | Review failure model | Each major failure class has an owner and expected behavior (ADR 0013) |
| T0.05 | Review component naming and dependency boundaries | `bach-core` and future ecosystem components have distinct responsibilities; core does not require future utilities (ADR 0015) |

**Exit criteria:** Every subsystem has an identified owner, dependencies and responsibilities. The failure model is documented. CI enforces architectural boundaries. No major feature implementation begins before foundational RFCs are accepted.

### M1: Minimal display engine

**Goal:** Display pixels on physical monitors without a window manager or desktop functionality. Initially display a colored background, output identifier and changing frame counter.

#### Features

- Session acquisition through libseat.
- DRM device discovery through udev.
- Connector and display mode enumeration.
- Display controller allocation.
- GBM/EGL initialization.
- Basic GLES rendering.
- Frame submission and page-flip completion.
- Clean resource shutdown.
- Minimal nested development backend.

#### RFCs

| RFC | Subject |
|---|---|
| 0007 | Hardware backend boundary |
| 0008 | GPU discovery and session acquisition |
| 0009 | Display initialization and resource ownership |
| 0010 | Rendering and frame scheduling |
| 0011 | Simulated hardware backend |

#### Tests

| ID | Scenario | Expected result | Where it is tested |
|---|---|---|---|
| T1.01 | Start with one monitor | Correct image displayed | Simulation: `a_monitor_present_at_startup_is_lit_at_its_preferred_mode`. VM: the second start, with one screen (ADR 0018). The picture itself (the place number and the frame counter) is looked at by a person on real screens |
| T1.02 | Start without monitors | Process remains healthy | Simulation: `starting_without_monitors_stays_healthy`. VM: a start with no card and no screen, then a card with no screen (ADR 0060) |
| T1.03 | Start with multiple monitors | All supported outputs render | Simulation: `monitors_are_published_side_by_side`, `more_monitors_than_crtcs_lights_as_many_as_possible`. VM: the first start, with two screens. Real screens: three on a laptop |
| T1.04 | GPU initialization fails | Controlled failure, diagnostic emitted | VM: where no seat answers, Bach says so and ends with a failure; without a graphics card it says that it waits, and takes the card when it comes (ADR 0041, ADR 0060) |
| T1.05 | Render continuously for 24 hours | No crash or unbounded resource growth | VM: `cargo xtask long-run`, a look every minute at memory, open files and threads (ADR 0046). Started by hand; a run of 24 hours passed on December 19, 2026 |
| T1.06 | Terminate compositor normally | Owned resources released | VM: after every Bach of the VM test, no screen is lit, nobody holds the card and the Wayland socket is gone; the console is in text mode after every Bach before the sleeps (ADR 0060) |

**Exit criteria:** Stable rendering on at least one physical GPU, working simulated backend and measurable resource ownership.

### M2: Hardware lifecycle and hotplugging

**Goal:** Make connecting and disconnecting monitors ordinary, safe operations. This is the most important milestone for the original problem.

#### Features

- Runtime connector discovery and removal.
- Hardware state reconciliation.
- Output instance and generation identifiers.
- Safe retirement of pending rendering resources.
- Duplicate event handling.
- Rapid reconnection handling.
- Independent GPU and connector lifetimes.
- Operation with zero connected displays.
- Deterministic recovery after failed initialization.

A connector that disappears and returns must not inherit stale events from its previous lifetime. A timeout alone must never be treated as proof that a GPU has finished using a buffer.

#### RFCs

| RFC | Subject |
|---|---|
| 0012 | GPU and output lifecycle state machines |
| 0013 | Hardware topology reconciliation |
| 0014 | Resource retirement and asynchronous completions |
| 0015 | Zero-output operation |
| 0016 | Hotplug event simulation and fault injection |

#### Tests

| ID | Scenario | Expected result | Where it is tested |
|---|---|---|---|
| T2.01 | Connect monitor at runtime | Output becomes active | Simulation: `a_monitor_plugged_in_while_bach_runs_is_lit`. VM: plug and unplug sequence (ADR 0018) |
| T2.02 | Disconnect while rendering | Safe retirement | Simulation: `a_monitor_unplugged_while_it_is_being_lit_is_switched_off_afterwards`, `a_monitor_unplugged_while_its_mode_changes_is_switched_off_afterwards`. Frames still on their way to the screen: `a_monitor_replaced_while_its_frame_is_on_the_way_does_not_hand_the_completion_on`, `a_crtc_whose_old_frame_is_not_done_is_blocked_and_the_others_are_not`, `a_reset_does_not_pay_for_a_frame_that_is_not_done` (ADR 0039) |
| T2.03 | Reconnect immediately | New valid output instance | Simulation: `reconnecting_gives_a_new_output_instance`. VM: quick replug (ADR 0029). A replug between two scans that breaks the link: `a_broken_link_is_relit_in_place_and_the_other_screen_is_left_alone`, `a_link_that_stays_broken_is_relit_less_and_less_often` (ADR 0037) |
| T2.04 | Receive duplicate hotplug event | No duplicate resources | Simulation: `a_burst_of_hotplugs_costs_one_scan`, `a_repeated_answer_changes_nothing` |
| T2.05 | Receive stale page-flip event | No corruption of current output | Simulation: `only_the_answer_to_the_command_in_flight_counts`, `an_answer_that_comes_after_its_timeout_changes_nothing`. Frame completions: `a_completion_counts_for_the_screen_that_showed_the_frame`, `a_pause_keeps_what_is_owed` (ADR 0039) |
| T2.06 | Disconnect every monitor | Session infrastructure survives | Simulation: `losing_every_monitor_keeps_the_model_running_and_they_come_back`, `starting_without_monitors_stays_healthy`. VM: every screen unplugged, with the test app `cargo xtask wayland-probe` connected and answered after every step of the first run (ADR 0042) |
| T2.07 | Reconnect after zero outputs | Rendering resumes | Simulation: `losing_every_monitor_keeps_the_model_running_and_they_come_back`. VM: a screen plugged back after all were unplugged |
| T2.08 | Simulated connector event lost | Reconciliation restores correct state | Simulation: `a_lost_connect_is_repaired_by_the_periodic_rescan` |
| T2.09 | Two monitors disappear simultaneously | Both retire safely | Simulation: `two_monitors_gone_at_once_are_switched_off_and_the_third_is_left_alone` |
| T2.10 | 100,000 randomized simulated operations | All invariants preserved | Simulation: `a_hundred_thousand_random_steps_in_one_run_keep_every_invariant` (one run), `random_hardware_sequences_keep_every_invariant` (1,000 short runs) |

The simulation tests are in `crates/bach-test/tests`.

**Exit criteria:** No compositor crashes during simulated hotplug stress tests, no leaked output instances, and repeated successful physical monitor reconnection.

Introduce a minimal real Wayland test client during M2 or earlier so that client connection survival is tested throughout M2–M4, rather than waiting for M5.

### M3: Multi-monitor topology

**Goal:** Support complex display configurations without inconsistent state.

#### Features

- Persistent monitor identification.
- Physical versus logical output coordinates.
- Independent monitor resolutions and refresh rates.
- Fractional and integer scaling.
- Rotation and reflection.
- Output enable and disable.
- Extended and mirrored output configurations.
- Configuration persistence and automatic restoration.
- Safe fallback when preferred modes are unavailable.
- Transactional configuration changes.

Monitor identification must account for missing or duplicate EDID information. Connector names alone are not reliable persistent identities.

#### Configuration transaction

1. Receive desired configuration.
2. Resolve hardware and resource constraints.
3. Calculate candidate topology.
4. Validate using DRM atomic test where supported.
5. Apply and track the hardware result.
6. Publish confirmed topology.

On failure, retain or restore a valid configuration where possible. Otherwise reconcile with actual hardware state. Successful atomic test-only validation does not guarantee a subsequent commit succeeds. Separate GPU devices cannot generally participate in a single globally atomic hardware transaction.

#### RFCs

| RFC | Subject |
|---|---|
| 0017 | Persistent monitor identity |
| 0018 | Logical coordinate system and topology |
| 0019 | Display mode selection |
| 0020 | Scaling, rotation and transformations |
| 0021 | Transactional output configuration |
| 0022 | Configuration persistence and restoration |
| 0023 | Multi-output frame scheduling and mirroring |

#### Tests

| ID | Scenario | Expected result |
|---|---|---|
| T3.01 | Two monitors with different refresh rates | Independent correct rendering |
| T3.02 | Mixed DPI displays | Correct logical geometry |
| T3.03 | Reconnect displays in a different order | Correct configuration restored |
| T3.04 | Invalid resolution requested | Valid configuration preserved |
| T3.05 | Atomic commit rejected | Consistent observed state |
| T3.06 | Monitor disappears during configuration | Transaction safely reconciled |
| T3.07 | Identical monitors connected | Distinct output identities |
| T3.08 | Rotate monitor during rendering | Correct geometry and presentation |
| T3.09 | Mirror monitors with different capabilities | Supported common configuration |
| T3.10 | Repeated configuration changes | No resource leaks |

**Exit criteria:** Reliable operation with complex multi-monitor setups, including mixed resolution, refresh rate and scaling.

### M4: Hardware failure recovery

**Goal:** Recover from hardware and session failures without terminating the compositor whenever the underlying system permits recovery.

#### Features

- Suspend and resume.
- Virtual terminal switching.
- Session pause and reactivation.
- Display power management.
- GPU device removal and reinitialization.
- Rendering context recovery where supported.
- Failed buffer allocation handling.
- Missing frame-completion detection.
- Bounded retries and backoff.
- Output quarantine after repeated failures.
- Health monitoring.
- Multi-GPU rendering and display ownership.

Use Smithay session activation and pause notifications as the foundation of session lifecycle management.

#### Error classification

| Failure scope | Recovery strategy |
|---|---|
| Individual frame | Drop or retry frame safely |
| Individual buffer | Reject or recreate affected buffer where possible |
| Individual output | Retire, disable or reinitialize output |
| GPU rendering context | Attempt context recovery |
| GPU device | Reinitialize device and reconcile dependent outputs |
| Session inactive | Pause hardware access |
| Permanent hardware failure | Preserve server and report unavailable hardware |
| Unrecoverable process or kernel failure | Diagnostic report and controlled restart if possible |

The default response to a recoverable error must not be a compositor restart. A process restart does not generally preserve existing Wayland client connections.

#### RFCs

| RFC | Subject |
|---|---|
| 0024 | Session activation and suspend lifecycle |
| 0025 | Display power management |
| 0026 | Error classification and recovery policy |
| 0027 | GPU context and device recovery |
| 0028 | Watchdogs, retries and stalled operations |
| [0059](rfc/0059-two-graphics-cards/rfc.md) | Screens on more than one graphics card (added January 1, 2027, in place of 0029, "Multi-GPU resource ownership") |

#### Tests

| ID | Scenario | Expected result | Where it is tested |
|---|---|---|---|
| T4.01 | Suspend and resume | Outputs restored | Simulation: `waking_up_without_a_sleep_notice_still_resets_and_scans_before_lighting`, `a_lost_scan_after_a_wake_up_is_sent_again_before_anything_is_lit`. VM: a real sleep nobody announces (ADR 0021) and one the stand-in logind announces (ADR 0022) |
| T4.02 | Disconnect dock during suspend | Correct topology after resume | Simulation: `waking_up_after_the_dock_was_unplugged_during_sleep`. VM: a screen unplugged after Bach lets the announced sleep go ahead (ADR 0100) |
| T4.03 | Switch virtual terminal repeatedly | No invalid hardware access | Simulation: `a_vt_switch_away_sends_nothing_and_the_way_back_resets_and_relights`, `a_second_switch_away_right_after_coming_back_keeps_the_gate_closed`, `an_answer_from_before_a_vt_switch_changes_nothing`; a VT switch every 1,000 steps of `a_hundred_thousand_random_steps_in_one_run_keep_every_invariant`. VM: VT switches in the first run, and the display taken back only when the kernel agrees (ADR 0026) |
| T4.04 | Rendering operation fails | Controlled recovery | A refused frame is retried after 1 s (`a_refused_frame_is_tried_again_only_after_the_deadline` in `crates/bach-core/src/flip.rs`); after three in a row the screen is switched off and set up again (ADR 0107): `the_third_refused_frame_in_a_row_says_that_the_screen_keeps_failing`, `a_frame_that_is_shown_starts_the_count_of_refused_frames_again` there, and the driver's `a_screen_whose_frames_keep_failing_is_switched_off_and_lit_again_and_says_why`. Not yet: recovery of GPU drawing, since Bach draws on the CPU |
| T4.05 | Frame completion missing | Stalled output detected and reconciled | A missing completion counts as a stall after 1 s (`a_missing_completion_counts_as_stalled_only_after_the_deadline` in `crates/bach-core/src/flip.rs`); the screen is switched off and lit again, less and less often (ADR 0101). Simulation: `a_stalled_screen_is_switched_off_and_lit_again_and_the_other_is_left_alone`, `a_screen_that_keeps_stalling_is_lit_again_less_and_less_often`, `a_stall_long_after_the_last_one_is_counted_afresh`; stalls among the random steps. Driver: `a_stalled_screen_is_switched_off_and_lit_again`, `a_stalled_screen_that_cannot_be_switched_off_yet_is_tried_again_later`. VKMS cannot stall, so no VM test |
| T4.06 | GPU allocation fails | No compositor crash | For the CPU-drawn buffers of today (ADR 0107): a buffer missing at a lighting fails the lighting, which is retried with backoff (`a_mode_set_that_keeps_failing_backs_off_and_recovers`); a buffer missing for a frame fails the frame, and three in a row set the screen up again, up to being put aside (`a_screen_whose_frames_keep_failing_after_every_new_start_is_put_aside`). Not in the VM: VKMS never refuses a buffer. Not yet: GPU buffers |
| T4.07 | Device disappears during rendering | Affected resources retired safely | Simulation: `a_replaced_card_is_reset_and_every_monitor_is_lit_again`, `an_answer_from_the_old_card_changes_nothing`. VM: the imaginary card switched off and on with the test app connected (ADR 0041, 0042) |
| T4.08 | Persistent output failure | Output quarantined | Put aside once the quick retries are used up, said by `bachctl status` and the black box (ADR 0102). Simulation: `a_screen_is_quarantined_only_once_its_quick_retries_are_used_up`, `a_quarantined_screen_lights_at_its_slow_retry_and_leaves_the_quarantine`, `a_vt_switch_ends_the_quarantine`, `a_replugged_monitor_starts_outside_the_quarantine`, `a_screen_that_keeps_stalling_is_quarantined_while_it_is_not_shown`; the bounded retries by `a_mode_set_that_keeps_failing_backs_off_and_recovers`, `a_link_that_stays_broken_is_relit_less_and_less_often`. Driver: `a_screen_that_keeps_failing_is_put_aside_said_so_and_taken_back_once_lit`. `bachctl output retry` tries every monitor that is put aside again at once (ADR 0106): `a_retry_asked_for_lights_a_screen_that_is_put_aside_at_once`, `a_retry_asked_for_gives_the_screen_its_quick_retries_again`, `a_retry_asked_for_does_nothing_for_a_screen_that_is_not_put_aside`, `a_retry_asked_for_while_the_session_is_away_does_nothing`, `a_retry_asked_for_forgets_the_stalls_of_a_screen_that_is_put_aside`; driver: `a_retry_asked_for_lights_a_screen_put_aside_without_a_wait_and_says_so`; VM: the command is answered |
| T4.09 | Recoverable GPU context loss | Rendering restored | See the GPU recovery notes below for context recreation and CPU fallback |
| T4.10 | KVM switching stress test | Session remains operational | Real screens: a laptop with a KVM switch, not run yet |

The simulation tests are in `crates/bach-test/tests`.

Beside the list: Bach checks its output model after every step and starts it over when it finds a fault of its own (ADR 0013 rule 3, ADR 0108). Model: the unit tests of `Model::broken` in `crates/bach-model/src/model.rs`, and the check run after every step of the scenarios and the random runs. Simulation: `a_model_told_it_is_broken_forgets_every_output_and_resets_the_display_before_it_lights_any`, `an_answer_to_a_change_from_before_the_model_broke_changes_nothing`, `a_model_that_breaks_again_right_after_it_started_over_waits_longer_each_time`, `a_model_that_keeps_breaking_is_started_over_once_in_a_rescan_interval_at_most`. Driver: `a_fault_found_in_the_model_starts_it_over_and_every_screen_is_lit_again`, `a_build_for_development_stops_on_a_fault_and_says_what_it_found`.

Also beside the list: a second thread watches whether Bach's main loop still turns (ADR 0013's event loop stall, ADR 0109). The rule: the tests of `watchdog::Watch` in `crates/bach-core/src/watchdog.rs`; the thread: `the_watching_thread_says_a_stall_writes_it_down_and_says_when_it_is_over` there. VM: the card comes back while `seatd` is stopped for three seconds, and Bach must say that its loop stood still while asking the seat.

Also beside the list: all screens can be asked off and on again (`bachctl screens off`, `bachctl screens on` or a key; ADR 0110), and stay off through whatever happens meanwhile. Model: the unit tests of the standing in `crates/bach-model/src/model.rs`. Simulation: `screens_asked_off_are_all_switched_off_and_nothing_is_lit_until_they_are_asked_on`, `a_monitor_plugged_in_while_the_screens_are_asked_off_is_seen_and_lit_only_when_they_are_asked_on`, `a_monitor_unplugged_while_the_screens_are_asked_off_is_forgotten_and_not_lit_later`, `screens_asked_off_stay_dark_through_a_vt_switch_a_sleep_and_a_new_card`, `screens_asked_on_before_the_switch_off_worked_are_lit_only_after_the_display_is_reset`; asking off and on among the random steps. Driver: `screens_asked_off_are_reset_dark_stay_dark_whatever_is_plugged_in_and_are_lit_when_asked_on`. VM: off, a screen unplugged and a VT switch while off, on again. The idle timer came with M6 (ADR 0169). Apps see the outputs go while the screens are off (ADR 0134).

The GPU rendering context of the table above: Bach draws with the GPU through a context that is told about a restart of the graphics driver, builds its drawing anew after one, and goes back to CPU drawing when that fails or happens twice within a minute (ADR 0111). The rules: the tests in `crates/bach-core/src/backend/gpu.rs`, which also paint the same picture with the GPU and the CPU on Mesa's software renderer. VM: a run told to draw with the GPU lights two screens. Not yet: a restart on a real card (needs real hardware), and drawing across two GPUs.

#### The lid, and the rest of power management

Looked at on December 23, 2026, by reading the code. The lid comes first and the rest after it.

- **The lid.** Built on December 24, 2026 (ADR 0500): a closed lid makes the laptop's panel dark, `lid-closed-panel lit-when-alone` keeps it lit when it is the only screen, and Bach keeps logind from the closed lid while another monitor is plugged in. What a closed lid does on battery and on the charger, and what the power button does, can be set since December 30, 2026 (ADR 0713). Not tried on a real laptop yet.
- **Locking before a sleep.** Built (ADR 0394). A closed lid also locks a laptop that stays awake with no other monitor (ADR 0500).
- **Sleeping after a long idle time, and warnings about a low battery.** Built as a program of its own, `bach-power` (ADR 0501): it puts a laptop on battery to sleep after 15 minutes without use, warns at 15% and 5% and lets it sleep at 3%, all of it set in `power.kdl`. It runs when `wm.kdl` starts it. Not tried on a real laptop yet.
- **Brightness and power profiles.** Bach has no part in them. A brightness key bound in `wm.kdl` runs its command, and also while the session is locked when its line says `while-locked=yes` (ADR 0510).
- **Trials.** A real sleep was tested only in the VM, and hibernation never.

**Exit criteria:** Hardware-related failures have documented, tested recovery behavior. No silent infinite retries or unbounded resource accumulation. The early Wayland client survives the supported hotplug and suspend scenarios.

### M5: Wayland server and application lifecycle

**Goal:** Run real graphical applications and demonstrate that they survive the hardware lifecycle scenarios developed in previous milestones.

#### Features

- Wayland server socket and client connection lifecycle.
- Core Wayland protocols.
- Shared-memory graphics buffers and DMA-BUF support.
- Surface creation, commit and destruction.
- `xdg-shell` application windows.
- Popups and subsurfaces.
- Output enter and leave events.
- Buffer synchronization and release.
- Presentation feedback.
- Minimal scene graph and test window placement.

At this stage, windows are placed by Bach's built-in safe mode (ADR 0014), which stays as the fallback whenever no window manager is in control. It is not a production window manager. Expand the early real-client test introduced during M1–M2 rather than starting all protocol work from scratch.

#### RFCs

| RFC | Subject |
|---|---|
| 0030 | Wayland frontend and client lifecycle |
| 0031 | Surface and buffer lifecycle |
| 0032 | Scene graph and rendering elements |
| 0033 | XDG shell and application windows |
| 0034 | Synchronization and presentation feedback |
| 0035 | Application survival during output changes |

#### Tests

| ID | Scenario | Expected result | Where it is tested |
|---|---|---|---|
| T5.01 | Start and close 1,000 clients | No resource leaks | `a_thousand_apps_come_and_go_and_nothing_is_left` in `crates/bach-core/src/wayland/lifecycle.rs` (ADR 0120) |
| T5.02 | Malformed client request | Only offending client disconnected | `a_broken_request_costs_only_the_app_that_sent_it`, `random_requests_never_bring_bach_down` and the tests of each limit, same file (ADR 0120); the bind with no name, the app that floods and the files nobody takes, same file (ADR 0121); the commits of subsurfaces that wait, and random trees of subsurfaces, `wayland/subsurfaces.rs` (ADR 0123) |
| T5.03 | Client exits during rendering | Safe surface retirement | `an_app_that_dies_while_drawing_leaves_nothing`, same file (ADR 0120) |
| T5.04 | Disconnect monitor with active clients | Clients remain connected | VM: the test app through every screen change of the first run (ADR 0042). Not yet with windows |
| T5.05 | Disconnect all monitors | Clients remain connected | VM: the same run (ADR 0042). Not yet with windows |
| T5.06 | Reconnect monitors | Existing surfaces render again | Not yet |
| T5.07 | Application submits buffer during hotplug | Correct synchronization | Not yet |
| T5.08 | Suspend with active applications | Applications survive resume | Not yet |
| T5.09 | Protocol conformance suite | All applicable required tests pass | Not yet |

Integrate the [Wayland Conformance Test Suite (WLCS)](https://github.com/canonical/wlcs) as applicable.

**Exit criteria:** Real applications survive monitor topology changes, including complete loss and subsequent restoration of all physical displays.

### M6: Input and session security

**Goal:** Turn the display engine into an interactive and secure Wayland compositor.

#### Features

- Keyboard and mouse handling.
- Touchpad and touch support.
- Input device hotplugging.
- Keyboard layouts through XKB.
- Pointer hit-testing and focus mechanisms.
- Cursor rendering.
- Clipboard and drag-and-drop.
- Idle notification and inhibition.
- Secure session locking and input routing isolation while locked.
- Output management protocol for external configuration tools.

#### RFCs

| RFC | Subject |
|---|---|
| 0036 | Input devices and seat lifecycle |
| 0037 | Input routing and focus mechanisms |
| 0038 | Pointer geometry across outputs |
| 0039 | Clipboard and drag-and-drop |
| 0040 | Idle management protocols |
| 0041 | Session locking and security invariants |
| 0042 | External output configuration protocol |
| [0055](rfc/0055-lock-screen-and-login-manager/rfc.md) | Lock screen and login manager (added December 23, 2026, on top of 0041) |

#### Tests

| ID | Scenario | Expected result | Where it is tested |
|---|---|---|---|
| T6.01 | Disconnect focused monitor | No stale input destination | The rules: `with_no_lit_screen_no_window_has_the_keyboard_until_one_lights`, `the_keyboard_stays_with_its_window_when_the_window_moves_to_another_screen`, `a_pressed_window_that_closes_or_loses_its_screen_lets_the_pointer_go` and the random test in `crates/bach-model/src/input/tests.rs` (ADR 0160). Through the seat: `with_no_lit_screen_keys_and_the_pointer_reach_no_app` and `a_window_that_goes_during_a_drag_leaves_no_button_down_and_the_one_below_hears_no_stray_release` in `crates/bach-core/src/wayland/hands.rs` (ADR 0162); on real screens not yet |
| T6.02 | Disconnect keyboard or mouse | Session remains healthy | The rules: `a_mouse_unplugged_with_a_button_down_lets_it_go`, same file (ADR 0160). Through the seat: `a_mouse_that_goes_away_lets_go_of_its_buttons_for_the_window_that_heard_them` in `crates/bach-core/src/wayland/hands.rs` (ADR 0162); with `--tty`, a keyboard that goes lets go only of its own keys: `two_keyboards_that_hold_one_key_let_it_go_only_when_both_have_and_one_that_goes_lets_go_of_its_own` (ADR 0163); not yet on real devices |
| T6.03 | Monitor scaling changes | Correct pointer coordinates | The rules: `the_pointer_keeps_its_share_of_a_screen_that_is_scaled_or_turned`, `a_window_under_a_scaled_screen_hears_the_pointer_in_its_own_units`, same file (ADR 0160). Not yet in `bach-core` |
| T6.04 | Lock screen and disconnect monitor | Session remains locked | VM test: the lock steps of the first run (`locked_through` in `xtask/src/guest.rs`, ADR 0174) |
| T6.05 | Connect monitor while locked | No desktop content exposed | VM test: same steps; no frame is drawn unlocked or with app pictures (ADR 0174) |
| T6.06 | Screen locker crashes | Session remains locked | VM test: the lock program is killed and the next one takes over (ADR 0173, 0174) |
| T6.07 | Unprivileged client attempts restricted operation | Access denied | `a_sandboxed_app_that_binds_a_hidden_global_is_let_go` in `crates/bach-core/src/wayland/sandboxes.rs` (ADR 0172) |
| T6.08 | Suspend and resume while locked | No security violation | VM test: a lock asked while the screens are off for an announced sleep is confirmed, and the screen lit after the wake-up draws only the lock from its first frame (`called_off` in `xtask/src/guest.rs`, ADR 0174) |

The `ext-session-lock-v1` protocol requires the compositor not to unlock merely because the locking client dies. This is a security invariant, not optional recovery behavior.

**Exit criteria:** Safe interactive sessions, correct input handling during hardware changes and verified lock-screen security.

### M7: External window management protocol

**Goal:** Make the compositor usable by independently developed window managers.

#### Features

- Window and output discovery.
- Surface positioning and sizing.
- Stacking, visibility and focus control.
- Input binding registration mechanisms.
- Atomic window management updates.
- State synchronization.
- Window manager disconnection and reconnection.
- Protocol version negotiation.
- Authorization of the controlling window manager.

The protocol is Bach's own, derived from River's `river-window-management-v1` and `river-xkb-bindings-v1` and improved where Bach's rules ask; compatibility with River is not a goal. It is offered only to the window manager Bach started or one handed out by `bachctl wm take`, and has parts of its own for what River lacks (ADR 0190). A malformed request or a round not finished within 1 second hands control to safe mode and restarts the configured window manager; one started by `bachctl wm take` is not restarted, and safe mode stays in control until a window manager is started by hand (ADR 0190 rule 6). M7 is the compositor side only: `bach-wm` itself has its own roadmap, [`docs/bach-wm-roadmap.md`](bach-wm-roadmap.md), which also holds the looks and animations protocols and the drawing they need.

#### Steps

1. Start programs safely: a starter process, launched before Bach opens anything, starts every program, so a program gets no handle except the intended ones; it checks that before every start (ADR 0191, which lifts ADR 0032's rule that `bach-core` starts no program).
2. The window manager's rounds in the pure model: rounds, deadlines, a round that lands whole, a window that goes during a round, a screen that leaves during one, safe mode taking over.
3. The protocol in `bach-core`: its files written from River's, windows, screens and seats, manage and render rounds, translated at the edge into Bach's state; code generated from the protocol files with `wayland-scanner`.
4. Keys and mouse: key and mouse bindings, drags, Bach's own keys before any binding (ADR 0014 rule 6), and M6's three safe-mode keys (ADR 0167) handed to the window manager while it is in control.
5. The window manager's life and death: a `window-manager` line in `config.kdl`, a private connection, restarts with backoff, the emergency terminal and restart keys, `bachctl wm` (who is in control, `take`), every round in the black box.
6. A test window manager, `cargo xtask wayland-wm`, that puts windows side by side, and the VM tests T7.01 to T7.08.
7. The protocol's parts for windows, screens and workspaces: urgency, activation, monitor identity and names, a known monitor's return, and workspaces served to bars through `ext-workspace-v1`. The area bars leave free comes with M8's layer shell (ADR 0206).
8. The protocol's parts for sharing and swipes: a window hidden from capture (in effect once capture exists, M8), the windows of a workspace, three-finger swipe progress.

#### RFCs

| RFC | Subject |
|---|---|
| 0043 | External window management protocol selection (decided as ADR 0190) |
| 0044 | Window and output state synchronization |
| 0045 | Window management transactions |
| 0046 | Window manager lifecycle and recovery |
| 0047 | Protocol authorization and compatibility |

#### Tests

| ID | Scenario | Expected result |
|---|---|---|
| T7.01 | Window manager connects | Receives complete current state |
| T7.02 | Window manager crashes | Applications survive |
| T7.03 | Window manager restarts | State resynchronized |
| T7.04 | Invalid positioning request | Request safely rejected: a malformed request disconnects the window manager, applies nothing of its round and hands control to safe mode; a request about a closed window changes nothing (ADR 0190) |
| T7.05 | Monitor disconnects during WM transaction | Consistent state published |
| T7.06 | Window destroyed during WM transaction | No stale object access |
| T7.07 | WM stops responding | Compositor remains responsive: a round not finished within 1 second hands control to safe mode, apps keep drawing and keys reach apps again (ADR 0190) |
| T7.08 | Restart WM 1,000 times | No application loss or resource leaks |

**Exit criteria:** A minimal external reference window manager can control `bach-core`. Its failure does not terminate applications or compromise session security. The reference WM is a protocol test fixture, not the production `bach-wm`.

### M8: Production qualification

**Goal:** Establish that the compositor is sufficiently reliable to become the foundation of a daily-use desktop.

#### Features

- XWayland integration.
- Layer-shell support, and the area its bars leave free told to the window manager (ADR 0206).
- Screen capture and screencasting protocols.
- Virtual screens: screens with no monitor behind them, for example to reach the session remotely while no monitor is plugged in. To be designed in a session of its own before any decision; what has been collected so far (lifetimes, permissions, capture protocols, what happens when physical monitors return) are open questions.
- Desktop portal integration, initially reusing compatible existing components where practical; evaluate whether `xdg-desktop-portal-bach` is required.
- Diagnostic bundles and crash reporting.
- Performance profiling.
- Packaging and stable dependency versions.
- Hardware compatibility documentation.
- Automated regression suites.

#### RFCs

| RFC | Subject |
|---|---|
| 0048 | XWayland integration |
| 0049 | Desktop integration protocols |
| 0050 | Screen capture and security |
| 0051 | Diagnostics and event replay |
| 0052 | Performance and resource budgets |
| 0053 | Hardware qualification matrix |
| [0054](rfc/0054-packaging-and-release/rfc.md) | Packaging and release qualification |
| [0056](rfc/0056-interfaces-for-other-programs/rfc.md) | Interfaces for other programs (added December 23, 2026) |
| [0057](rfc/0057-main-screen/rfc.md) | A main screen (added December 25, 2026) |

#### Tests and acceptance criteria

| ID | Scenario | Expected result |
|---|---|---|
| T8.01 | Common native and XWayland apps | Supported workflows function correctly |
| T8.02 | Output changes during screen capture | No crash, stale stream or unauthorized content |
| T8.03 | Extended hardware stress suite | All release gates pass |
| T8.04 | Replay a recorded simulated failure | Failure reproducible with recorded sequence |
| T8.05 | Install and launch release package | Documented installation works |
| T8.06 | Seven-day soak run | No crash or unbounded resource growth |

**Exit criteria:** The compositor passes the defined reliability gates, runs common desktop applications, supports the documented hardware matrix and exposes a stable window management integration boundary.

## 5. Testing architecture

| Layer | Purpose |
|---|---|
| Unit and property-based tests | State machines, invariants and configuration |
| Simulation and fault injection | Randomized hardware lifecycle scenarios |
| Wayland integration | Real clients, protocols and nested sessions |
| Kernel integration | VKMS and virtual machines |
| Physical hardware | Real GPUs, docks, monitors and KVMs |

### 5.1 Simulated hardware backend

The simulated backend must expose the same relevant operations as the production hardware adapter. It must exercise the production lifecycle management code, not a duplicate implementation.

Required fault injection:

- Connectors appearing and disappearing.
- Duplicate, missing and delayed hardware notifications.
- Reordered asynchronous events where the real API permits them.
- Failed display configuration and unsupported display modes.
- GPU initialization failures and removal.
- Failed buffer allocations.
- Delayed and missing page-flip completions.
- Session activation and deactivation.

### 5.2 Property-based testing

Use `proptest` to generate randomized operation sequences. Check all applicable invariants after each operation.

Example sequence:

```text
Connect GPU A
Connect monitor A
Connect monitor B
Submit frame to monitor A
Disconnect monitor A
Suspend session
Receive late frame completion
Reconnect monitor A
Disconnect monitor B
Resume session
Fail display configuration
Disconnect GPU A
```

When a test fails, store its random seed and minimized failing sequence as a regression case. Use an injectable clock where timing influences the model. Replay recorded outcomes of external operations rather than depending on real wall-clock timing.

Niri's development process is useful prior art for this approach, including large randomized layout test runs and explicit invariant checking.

### 5.3 Kernel integration

Use [VKMS](https://docs.kernel.org/gpu/vkms.html), the Linux Virtual Kernel Mode Setting driver, to exercise real DRM/KMS interfaces in virtual environments.

VKMS cannot reproduce every real GPU driver, USB-C dock, DisplayPort MST, power-management or hotplug failure. Its capabilities also depend on the tested kernel version. Physical testing remains mandatory.

### 5.4 Differential testing

Run comparable scenarios against existing compositors using pinned versions and identical hardware conditions.

| Reference implementation | Purpose |
|---|---|
| Anvil | Verify Smithay integration assumptions |
| Niri | Compare Rust compositor behavior |
| River | Compare external WM behavior |
| Hyprland | Compare against the original reliability problem |

Measure crashes, application connection survival, display recovery time, resource usage and rendering correctness. Record kernel, compositor, driver and firmware versions. Do not infer an architectural root cause merely from an observed crash.

## 6. Global system invariants

Document these in RFC 0004 and enforce them throughout the project. Every RFC must specify which invariants it affects.

| ID | Invariant |
|---|---|
| INV-01 | The graphical session does not depend on any physical monitor existing |
| INV-02 | Every hardware resource has exactly one authoritative lifecycle owner |
| INV-03 | Retired output instances cannot modify active output instances |
| INV-04 | GPU resources cannot be reused prematurely |
| INV-05 | Stale events cannot corrupt current state |
| INV-06 | Recoverable hardware errors cannot terminate the compositor |
| INV-07 | Invalid configurations cannot become authoritative |
| INV-08 | Published output topology reflects confirmed applied state |
| INV-09 | Disconnected outputs cannot receive new frame submissions |
| INV-10 | Invalid client behavior is isolated to that client |
| INV-11 | All queues, caches and retry mechanisms are bounded |
| INV-12 | Hardware cannot be accessed without required session permissions |
| INV-13 | Locked sessions never expose desktop contents |
| INV-14 | Window manager failure cannot destroy Wayland client connections |
| INV-15 | Repeated hardware events cannot create duplicate live resources |
| INV-16 | Which graphics card draws is asked for each screen, and nothing outside the drawing counts on one answer for all of them (ADR 0752) |

These invariants describe required behavior within the supported failure model. In particular, INV-10 cannot promise immunity to arbitrary resource exhaustion or implementation vulnerabilities, and INV-06 does not cover unrecoverable driver or kernel failures.

## 7. Repository structure

Start with a relatively small Bach Rust workspace. Split subsystems into crates only when doing so provides meaningful isolation. Use `bach-wm` and the desktop utility names for future executables, not empty placeholder crates.

```text
bach/
  Cargo.toml
  Cargo.lock

  crates/
    bach-core/
      src/
        server/
        session/
        output/
        render/
        surface/
        input/
        protocol/
    output-model/
    hardware-backend/
    smithay-backend/
    simulated-backend/
    bach-test/
    reference-wm/
    bachctl/

  tests/
    integration/
    conformance/
    regression/
    hardware/
    stress/

  docs/
    architecture/
    invariants/
    protocols/
    hardware/
    rfc/

  tools/
  .github/
    workflows/
```

### Dependency boundaries

```mermaid
flowchart TD
    Core[bach-core orchestration] --> Model[Pure output state and backend interface]
    Core --> Smithay[Smithay backend]
    Harness[bach-test harness] --> Core
    Harness --> Sim[Simulated backend]
    Smithay --> Model
    Sim --> Model
    Smithay --> Library[Smithay library]
```

The pure output model and backend interface do not depend on Smithay or hardware. The production adapter and simulated adapter implement the same relevant contract. Prefer a small testable seam over a generic graphics framework. Do not create a separate crate for every manager.

## 8. Reliability release gates

These are proposed initial qualification targets, not industry standards or evidence of already achieved reliability. Refine them after recording actual hardware baselines.

| Metric | Proposed target |
|---|---:|
| Simulated lifecycle events | At least 1,000,000, no invariant violations |
| Compositor crashes | Zero across the qualification suite |
| Continuous operation | Seven days of soak testing |
| Application connection survival | 100% across supported tested display changes |
| Physical hotplug cycles | 1,000 |
| Suspend and resume cycles | 100 |
| External WM restarts | 1,000, once M7 is implemented |
| Physical KVM switching cycles | 500 |

Measure recovery latency, memory growth, file descriptors, GPU allocations, outstanding frame operations and event-loop responsiveness. Define numerical budgets and measurement methods in RFC 0052. Automated physical cycling should use suitable equipment where available rather than relying on manual cable operations for every run.

### Hardware matrix

| Scenario | Qualification |
|---|---|
| AMD GPU | Required for broad release |
| Intel GPU | Required for broad release |
| NVIDIA GPU | Required before claiming NVIDIA support |
| Single monitor | Required |
| Multiple independent monitors | Required |
| Mixed DPI and refresh rates | Required |
| USB-C docking station | Required for declared dock support |
| Hardware KVM | Required for declared KVM support |
| Laptop with external displays | Required for declared laptop support |
| Multiple GPUs | Required for declared multi-GPU support |
| DisplayPort MST | Required for declared MST support |

Initially qualify the compositor on hardware actually available. Expand the support matrix incrementally and document unsupported configurations. The M4 prototype does not need to satisfy every broad-release hardware target.

## 9. RFC format

Every RFC should follow the same structure so agents cannot silently make architectural decisions during implementation.

```markdown
# RFC NNNN: Title

## Status

## Summary

## Problem statement

## Goals

## Non-goals

## Existing implementations and prior art

## Proposed architecture

## State ownership

## Lifecycle and state transitions

## Public interfaces and protocols

## Failure scenarios and recovery

## Affected invariants

## Alternatives considered

## Security considerations

## Test definitions

## Acceptance criteria

## Implementation plan

## Open questions
```

Require two documents per RFC:

```text
docs/rfc/0012-output-lifecycle/
  rfc.md
  plain-words.md
```

The technical RFC is the implementation contract for agents. The plain-words version explains the problem, proposed behavior, major decisions and acceptance criteria in concise human language for review and approval.

The RFC titles in this roadmap are a proposed index, not completed RFCs. Combine or split them if research establishes a simpler coherent boundary, recording the decision explicitly.

## 10. Agentic development rules

- No implementation without an accepted RFC or explicitly scoped maintenance task.
- No architectural decisions hidden inside implementation PRs.
- No global mutable state.
- No unreviewed `unsafe` code.
- No panic on external input or recoverable hardware errors.
- No blocking waits on the primary compositor event loop.
- No uncontrolled dependency additions.
- No unbounded queues, retries or caches.
- No duplicated production logic inside test backends.
- No weakening tests to make an implementation pass.
- Every reproducible bug requires a regression test where feasible.
- Every changed invariant requires explicit architectural review.

Agents may work in parallel on independent RFCs. Changes to shared state models, backend interfaces and resource ownership must be coordinated. Review the architecture and acceptance tests before implementation, and verify behavior independently rather than trusting agent-generated tests alone.

## 11. CI strategy

| Frequency | Tests |
|---|---|
| Every PR | Compilation, formatting, Clippy, unit tests, architecture checks |
| Every PR | Deterministic simulation and regression tests |
| Merge queue | Extended property-based and integration tests |
| Nightly, and by hand on a strong computer (ADR 0587) | Large randomized suites and fault injection |
| Weekly | Kernel integration, extended fuzzing and soak-test jobs |
| Release candidate | Full applicable physical hardware qualification |

Isolate hardware tests from the developer's active desktop session; a GPU or session failure must not take down the CI controller itself.

Suggested tools: Rust/Cargo, Smithay, Calloop, Proptest, cargo-fuzz, Insta, Tracing, GitHub Actions, VKMS, nested Wayland sessions and WLCS.

## 12. Estimated implementation effort

Rough sequential engineering effort with extensive AI assistance and active human architectural review. These are speculative planning estimates, not delivery commitments.

| Milestone | Effort | Cumulative effort |
|---|---:|---:|
| M0: Architecture and research | 1–2 weeks | 1–2 weeks |
| M1: Minimal display engine | 1–3 weeks | 2–5 weeks |
| M2: Hardware lifecycle | 2–4 weeks | 4–9 weeks |
| M3: Multi-monitor topology | 2–4 weeks | 6–13 weeks |
| M4: Hardware recovery | 3–6 weeks | 9–19 weeks |
| M5: Wayland server | 2–4 weeks | 11–23 weeks |
| M6: Input and security | 2–4 weeks | 13–27 weeks |
| M7: External WM protocol | 2–4 weeks | 15–31 weeks |
| M8: Production qualification | 4–8+ weeks | 19–39+ weeks |

Parallel work may reduce calendar time, but hardware debugging, security review and real-world validation are difficult to accelerate. Re-estimate after M1 and M2 using observed progress. Part-time work will extend calendar duration.

## 13. Release roadmap

### bach-core v0.1: Display engine (M0–M4)

A deliberately narrow hardware reliability proof of concept:

- Physical monitor rendering.
- Reliable hotplugging and zero-output operation.
- Multi-monitor configuration.
- Suspend and resume.
- Hardware error recovery.
- Simulated backend and automated stress testing.
- Resource and lifecycle diagnostics.
- Early real Wayland test client demonstrating session survival.

No production window manager, animations, workspaces or Hyprland compatibility. Qualify the hardware actually supported by this release.

| bach-core release | Scope |
|---|---|
| v0.1 | Display engine and hardware reliability proof of concept |
| v0.2 | Real Wayland applications (M5) |
| v0.3 | Interactive and secure sessions (M6) |
| v0.4 | External window management (M7) |
| v1.0 | Production qualification (M8) |

## 14. Definition of success

Open Firefox, several terminals and an editor. Connect three monitors with different resolutions and refresh rates. Repeatedly disconnect the docking station, switch a KVM, disconnect every monitor, suspend the computer and reconnect everything in a different order.

The applications remain running. Terminal sessions remain intact. The desktop reappears without restarting anything.

The product is a graphical session that survives a hostile hardware environment. Rust and Smithay are means to that end, not the end itself.

No userspace compositor can guarantee survival of every possible kernel failure, GPU driver hang or internal process crash. The objective is to eliminate avoidable failures, recover wherever technically possible and measure remaining failure modes explicitly.

Treat M0 through M4 as the immediate `bach-core` project scope. Keep M5 through M8 provisional. Validate the central architectural hypothesis before investing in full Hyprland compatibility through `bach-wm`. The core compositor release version does not imply that the complete Bach WM desktop is available.

## 15. Prior art and research starting points

These are project and specification references for the initial research phase. Pin exact revisions and verify relevant capabilities in the corresponding RFCs.

- [Smithay](https://github.com/Smithay/smithay) and [Anvil reference compositor](https://github.com/Smithay/smithay/tree/master/anvil).
- [Smallvil minimal compositor](https://github.com/Smithay/smithay/tree/master/smallvil).
- [Niri](https://github.com/niri-wm/niri): Rust compositor, layout testing and Smithay integration.
- [River](https://github.com/riverwm/river) and [River window management protocol](https://wayland.app/protocols/river-window-management-v1): compositor/WM separation.
- [Hyprland](https://github.com/hyprwm/Hyprland) and [Aquamarine](https://github.com/hyprwm/aquamarine): hardware failure research (not a behavioural baseline; see ADR 0011).
- [Linux DRM/KMS documentation](https://docs.kernel.org/gpu/drm-kms.html) and [VKMS](https://docs.kernel.org/gpu/vkms.html).
- [Wayland protocols](https://wayland.app/protocols/) and [session lock protocol](https://wayland.app/protocols/ext-session-lock-v1).
- [Wayland Conformance Test Suite](https://github.com/canonical/wlcs).

## 16. Immediate next actions

1. Create the Bach repository and record the project identity, naming conventions and mission in RFC 0001.
2. Pin a Smithay revision and study Anvil's actual backend integration before designing new abstractions.
3. Collect reproducible monitor hotplug failures on the current hardware, and agree the display-change strategy and its edge cases (ADR 0011).
4. Draft and review RFCs 0002–0005, including the external WM boundary and a concrete failure model.
5. Build the smallest physical rendering prototype and introduce a minimal real Wayland client before completing the hardware lifecycle milestone.
6. Implement simulation and regression tests alongside the production adapter, then proceed through M2–M4 using the exit criteria as gates.
