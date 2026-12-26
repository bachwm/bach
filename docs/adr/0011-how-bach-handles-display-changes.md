# 0011: How Bach handles display changes

Status: Accepted, partly superseded by 0071 (rule 3: a monitor behind a hub is held 6 seconds by default) and by 0072 (rule 3: every monitor is held 6 seconds by default)

## Context

The roadmap's M0 asked for a recorded baseline of how existing compositors, Hyprland first, behave on hotplug. That was dropped: Hyprland's behaviour is the problem Bach exists to fix, not a yardstick. Instead, M0 studies how other systems handle display changes, lists the edge cases a strategy has to survive, and decides Bach's rules up front.

Six systems were compared:

- **Windows 11** keeps a persistence database of display settings that the hot-plug manager applies ([CCD][ccd]). When a monitor goes, its windows can be minimized, and when it comes back Windows "puts everything back exactly where you had it before" ([support][win-multi]). By default, a GPU that cannot finish or preempt its work within 2 seconds is reset and the desktop comes back with a flicker; apps that handle "device removed" keep running. By default the sixth hang within a minute stops the system ([TDR][tdr]).
- **macOS** lets the user arrange or mirror displays ([Apple][mac-displays]). A vendor blog, not independently verified, reports that it places windows by basic rules after a reconnect rather than restoring them ([blog][mac-blog]); apps exist to fix that.
- **GNOME (Mutter)** stores one configuration per set of connected monitors in `monitors.xml`, and keeps the layouts of other sets intact ([Mutter][mutter]).
- **KDE (KWin)** matches a monitor to its saved settings by a short EDID identifier when that is unique among connected monitors, then by a hash of the whole EDID, then by MST path, and only then by connector name ([KWin source][kwin-src], [MR][kwin]). Qt 6.6 apps reconnect to a restarted compositor and restore their windows; their author says this works for the majority of apps, while OpenGL needs a workaround and other toolkits only have patches ([KDE][qt-handoff]).
- **sway** has no built-in layout memory; kanshi applies profiles matched by connector name, which the manual warns is unstable across reboots, or by make, model and serial ([kanshi][kanshi]). One report shows a hybrid-GPU laptop whose input froze after unplugging a screen wired to the second GPU ([sway #4571][sway-4571]).
- **niri** moves a lost monitor's workspaces to another monitor and moves them back when it returns. A regular workspace forgets its monitor once a new window is opened on it; a named one remembers until moved by hand ([niri][niri]).

Kernel facts come from `drivers/gpu/drm/drm_connector.c` at v7.3 and the DRM documentation ([source][drm-connector], [drm-kms][drm-kms]):

- `PATH` names how a DP MST sink is connected, as `mst:<parent>-<ports>`. The parent is a KMS object id, which the kernel says is not stable.
- `TILE` groups connectors that together form one screen.
- `link-status` may turn `BAD`, with a hotplug event, when something fails during or after a mode set. The screen then gets no pixels. Userspace is expected to pick a mode that still exists and set it again with `link-status` set back to `GOOD`. i915 first retrains the link by itself and hands recovery to userspace only when that fails ([i915][i915-link]).
- `non_desktop` says the output should not be used for a standard desktop or console, for example a VR headset.
- i915 disables a hotplug interrupt for a while when it fires too often (a hotplug storm) ([i915 hotplug][i915-hpd]).
- Asking for a connector's modes with an empty mode list makes the kernel probe the monitor, rereading its status, modes and EDID. The kernel's own documentation says this can be slow, may flicker and blocks the caller, and that userspace should do it only at startup, after a hotplug event or when the user asks ([uapi][drm-uapi]).

## Decision

`bach-core` follows seven rules. They extend ADR 0008's model. Rule 2 replaces its placeholder for what the model wants ("every connected monitor at its preferred mode, side by side"). Rule 1 answers its monitor identity question, rule 3 its question about apps seeing screens blink, and rule 7 the part of its stuck-reset question that crosses GPUs. Its unseen quick replug stays open (open question 7).

1. **A monitor is known by what it is.** Bach does its utmost to tell monitors apart before it falls back to where they are plugged in.
   - Its key is the EDID maker, product code, serial number, and week and year of manufacture. The serial is the text serial when the EDID has one, otherwise the numeric one; placeholders such as 0, 1, 01010101 or a string of zeros count as no serial. In a sample of 1,500 desktop monitor EDIDs from the public linuxhw database ([linuxhw][linuxhw]), about 7% had no usable serial; the manufacture date still separates units from different batches. Connector names and object ids are never part of the key.
   - Its port is where it is plugged in, as well as Bach can tell across reboots: the GPU's bus address, the type and number of the physical connector, and for DP MST the physical connector the hub hangs off (found by looking up `PATH`'s parent id in the current scan) followed by the chain of downstream port numbers. The number the kernel gives an MST connector itself is never used, because it is handed out in the order the hub's screens are discovered. Bus addresses and connector numbers are best effort, not promised by the kernel.
   - Connected monitors are matched against remembered ones, not only against each other. A key matches on its own, on any port, only when exactly one remembered monitor and exactly one connected monitor have it. Each remembered identity is given to at most one connected monitor.
   - A firmware update, a monitor's own menu setting or an EDID emulator can change other parts of the EDID. So when a connected monitor matches no remembered key, but its maker and its real text serial match exactly one remembered monitor and no other connected one, it is that monitor even though its product code or manufacture date changed. A numeric serial alone is not enough for this, because those are often shared.
   - When several remembered or connected monitors share a key (identical monitors without a serial, or with the same one), the port decides. Monitors on ports none of them used take the remaining ones in port order, most recently seen first, and any left over are new. Physically identical monitors therefore cannot be followed through a cable swap: their settings follow the port.
   - A monitor that never provides an EDID is known by its port alone (rule 3).
   - When Bach can tell two monitors apart only by their ports, its diagnostics (`bachctl`) say so, so a swapped arrangement after a cable swap has a visible cause.
   - Identity is separate from ADR 0008's output instances, which still change on every replug.
2. **Layouts are remembered per set of monitors, and settings per monitor.**
   - A set seen before gets its saved layout back exactly: which screens are on, their positions, and each one's settings.
   - Per monitor, Bach remembers its mode, scale, rotation, variable refresh (FreeSync, G-Sync, Adaptive-Sync), HDR and colour depth, but not its position.
   - A new set takes the layout of the largest set it contains that Bach remembers, the most recently used one when there is a tie. Every other monitor gets its own remembered settings, or its preferred mode if it was never seen, and is placed to the right of everything placed so far, top edges aligned, in port order. With nothing remembered, the laptop panel goes first. Positions never overlap, and Bach never mirrors unless asked.
   - Only intent is saved: a change the user made, in the config file or through a display tool speaking the standard output-management protocol (roadmap M5), or the layout Bach chose the first time it saw a set, once that set has stayed unchanged for the grace period, so a placeholder EDID that a dock or KVM shows for a moment never gets a layout of its own. A fallback from rule 4 is never saved, and Bach tries the intended layout again whenever the hardware changes.
   - Settings the user writes by hand always win over remembered ones and live in a separate file. Hand-written positions are placed first, may overlap if the user says so, and the rest are placed to their right.
3. **Blips are not changes.**
   - The hardware side follows ADR 0008 unchanged: when a scan sees a monitor gone, its output instance is retired at once, its CRTC is released only by a confirmed switch-off, and the model publishes only confirmed state (INV-08).
   - The session layer (roadmap section 3.1) keeps the output that apps see, and the windows on it, for a grace period of 3 seconds by default, which rides out cable wiggles and most dock resyncs. It is configurable. If a monitor with the same identity comes back within it, that output is attached to the new hardware instance. Any other monitor gets a new output. While held, the output shows nothing. A surface stops getting frame callbacks only when it is visible on no lit screen, so a window that also shows on a working screen keeps updating there; INV-09 forbids only sending frames to a screen that is gone.
   - The same hold covers a VT switch and system sleep. It lasts while ADR 0008's gate is closed and until the first fresh scan after it opens; only the monitors missing from that scan start their grace period.
   - The layout holds too. During the grace period the desktop keeps the layout of the set from before the disappearance, so the other screens keep their positions, and the window manager hears of a removal only when the grace period ends. Only then does rule 2 move to the layout of the new set.
   - While Bach itself has the screens blanked to save power, monitors that disconnect are held until the screens wake. Some DisplayPort monitors disconnect for as long as they sleep, so this keeps an idle desktop from rearranging itself. On wake a fresh scan decides; a monitor still missing then gets the normal grace period.
   - Watching for changes never stalls drawing. Probing a monitor blocks, so probes run off the main event loop and their results come back as events, as ADR 0003 and the rule against blocking waits require. The periodic rescan of ADR 0003 reads what the kernel already knows, which repairs a hotplug notice Bach missed. The kernel's own picture can be stale too, after a lost interrupt or during a hotplug storm, so the rescan also force-probes the connectors the kernel reports as disconnected: off the loop, one at a time, at a bounded rate, and also with zero outputs and no clients. A connector that shows nothing can be probed without touching a lit screen. A lit connector is force-probed only at startup, after a hotplug notice or when the user asks, as the kernel recommends. A game running on one screen keeps its frame rate while another screen is plugged in or flickers.
   - New monitors are collected before the desktop changes, because a dock turns its screens on one after another. Bach waits until no new monitor has appeared for 0.5 seconds, and never more than 2 seconds after the first, then lights them and switches to the new set's layout in one change. Plugging in a dock is then one change, like pulling it out.
   - A monitor whose output is being held and that comes back is reattached as soon as it is identified, without waiting for other arrivals, and its removal is cancelled. A new monitor that arrives while another is held waits for that hold to end, by return or by the end of its grace period. It waits only for the holds already running when it appeared, so the wait never exceeds the grace period. If no hold is running then, the arrivals and the removals become one change, to the layout of the set that is really connected. If a later hold is still running, the new monitor is lit without moving anything: every held output keeps its place until its own grace period ends, the new monitor goes to the right of everything, held places included, and the move to the remembered layout of the real set waits until no hold is running. Say monitor A is unplugged and a different monitor C goes into the same port at once: B stays where it is, C lights up when A's grace period ends, and the desktop changes once.
   - The kernel has already checked each EDID block's header and checksum and retried bad reads; an EDID whose identity fields do not look sane, such as a maker code that is not three letters, counts as unusable. A new monitor with no usable EDID yet gets a temporary identity that is never saved, and Bach reads the EDID again a bounded number of times over a few seconds. When the EDID arrives, the monitor is matched like any other and, if it is a known monitor, its saved settings are applied in one change while apps keep the same output. If the EDID belongs to a monitor whose output is being held, the held output wins: the temporary output is retired, its windows move to the held one, and apps see one change. A set of monitors that contains a temporary identity is never saved. A monitor that still has no EDID after the last read is known by its port (rule 1).
4. **A screen that can be lit is never left dark, unless the user wants it dark.**
   - The screens this rule lights are the ones the desired configuration enables. A monitor the user switched off, a laptop panel under a closed lid (open question 3) and a `non_desktop` output are not among them, so this rule never lights them. A screen switched off by the step-down below is a fallback: it is never saved as off (rule 2), and Bach tries to light it again whenever the hardware changes.
   - Every layout is tried with a test-only commit first. A passing test does not promise that the real commit succeeds, so a failed real commit is a failed command under ADR 0008: Bach rescans, plans again from what it sees, and keeps every screen that is still working.
   - Lighting a new screen leaves the screens already lit alone whenever the hardware allows: their modes and CRTCs stay as they are. When the new screen fits only if the others change too, which means a full mode set and a blink on that GPU, they blink once, in the same single change that lights the new screen, never several times.
   - When a layout does not fit, Bach steps down only on the GPU that refused it: lower colour depth (10 bits per colour to 8), then lower refresh rate, then lower resolution, and only then a screen switched off. A per-monitor setting, "keep refresh rate", swaps refresh rate and resolution for monitors where smooth motion matters more than sharpness, such as a gaming monitor. Bach prefers any layout that keeps every screen lit over one that lights fewer. Screens on other GPUs are never touched.
   - When `link-status` turns `BAD`, Bach reads the connector's modes again and relights it in one atomic commit that allows a full mode set, uses a mode that still exists and sets `link-status` back to `GOOD`. A link that keeps failing counts as a failed command under ADR 0008 rule 7's bounded retries, and then the step-down applies.
5. **No screens is a normal state.** With zero outputs the session keeps running, apps keep their windows, and drawing resumes when a screen returns (roadmap invariant INV-01).
6. **Kernel hints are followed.**
   - Outputs marked `non_desktop` are never part of the desktop, and Bach does not light them itself; lending them to an app, which is how VR runtimes drive headsets, is a later feature.
   - A `TILE` group is one monitor and one output. That output holds every connector and CRTC of the group, which extends ADR 0008 rule 3's one holder per resource to a group. All tiles are lit and switched off in one atomic commit, and the CRTCs are released only when every one is confirmed off.
   - An incomplete group, with a tile missing, too few free CRTCs or one tile's commit failing, is never published as the whole monitor. Bach switches the group off and lights the monitor through one connector, at a mode it offers that way, if it offers one; otherwise the monitor stays dark under rule 4's step-down.
7. **GPU trouble stays contained.**
   - Identity, layout memory and placement are decided once for the whole seat, above the GPUs, in the desired-configuration layer of roadmap section 3.1. It gives each remembered identity to at most one connected monitor, computes one desktop-wide layout, and hands each GPU its part. It never waits for a GPU.
   - Each GPU gets its own copy of ADR 0008's hardware lifecycle: its own picture of what it sees and what is confirmed, its own one change at a time, its own reset, retries and backoff. ADR 0008 rules 4 and 5, confirmed switch-offs and stale answers decided by identity, hold for each GPU.
   - Each copy lives for one lifetime of its device, from when Bach opens it until it is gone. Every lifetime has its own generation number, which every scan, command and answer carries, so an answer from a removed GPU is discarded even when the same device comes back at the same address.
   - The gate for VT switches and sleep stays shared. Each GPU also has a permission gate of its own, because logind pauses and resumes devices one at a time and reports a device gone on its own. A GPU acts only while both gates are open, and when its own gate reopens it does its own fresh scan and reset (ADR 0008 rule 6).
   - A GPU that is paused, stuck in a reset that never succeeds, or gone therefore never blocks another GPU's screens.
   - By default each screen is drawn by the GPU it is plugged into, so losing one GPU never blanks another GPU's screens. A setting can choose another GPU to draw on. When the whole picture a screen should show is one window's buffer, and the screen's GPU can show that buffer as it is, Bach puts the buffer on the screen directly instead of copying it (direct scanout), which is what games want. Whether it may is decided for every frame from the final picture: a lock screen (roadmap INV-13), a notification or overlay, a cursor the hardware cannot show on its own, or a rotation the hardware cannot apply means normal composition from that frame on. Buffers follow ADR 0008's lifetime rules either way.
   - The promise covers screens whose GPU can draw them. Screens drawn by one GPU and shown by another, as on hybrid laptops when the setting asks for it, depend on both; if the drawing GPU is lost, they stay dark until drawing moves to a GPU that is still there (M4).
   - A GPU reset means new buffers and a full redraw, in the spirit of Windows' TDR.

Where windows go when their screen leaves, and whether they come back, is policy and belongs to the future window manager. Windows 11 and niri show behaviour worth copying: windows or workspaces remember their home screen and return to it. The core provides the mechanism: stable monitor identities, outputs held through blips, surfaces that survive with no screen, and a signal when a known monitor returns.

## Edge cases

This is the test list for M1 to M4. Each case names the rule that covers it.

| Kind | Case | What goes wrong | Rule |
|---|---|---|---|
| Identity | Two identical monitors | About 7% have no usable serial, and a pair from one batch also shares its manufacture date | 1: serial, then manufacture date, then the port; a cable swap of true twins swaps their settings |
| Identity | A monitor whose EDID changes, or a KVM switch that rewrites it | If the maker, product or serial changes, it looks like another monitor | 1 covers changes elsewhere in the EDID; open question 6 |
| Identity | Dock screens behind one cable (DP MST) | Connectors are created at runtime with new ids, and `PATH` contains an unstable id | 1 |
| Identity | Tiled monitors | One screen arrives as two connectors; lighting one shows half a picture | 6 |
| Identity | A monitor with a late or missing EDID | The wrong layout is applied, or the right one is saved under a wrong identity | 3 |
| Layout | Two monitors remembered separately meet for the first time | Both remember the same position | 2 |
| Layout | A weak dock forces lower settings | The fallback replaces the layout the user wanted | 2, 4 |
| Timing | Quick replug, bad cable, dock power blip | Outputs vanish and return many times a second | 3 |
| Timing | A screen plugged in while a game runs | The game stutters while the new monitor is probed, or its screen blinks | 3, 4 |
| Timing | Unplug and replug between two scans | Nothing looks changed, but the screen may need a new mode set | Open question 7 |
| Timing | Dock unplugged or plugged in | Its screens go or come one after another, so windows move several times | ADR 0003; 3: one change after the grace period, or once arrivals are quiet |
| Link | DisplayPort link fails after a mode set | Black screen still reported connected (`link-status` `BAD`) | 4 |
| Link | Not enough bandwidth for the full layout | A naive compositor leaves a screen dark | 4 |
| Link | A test-only commit passes but the real commit fails | Something changed in between, and the screen's state is unknown | 4, ADR 0008 rule 4 |
| Link | VR headset | It looks like a monitor | 6 |
| Power | Monitor asleep or powered off | Some DisplayPort monitors disconnect for as long as they sleep, so blanking makes the layout jump | 3 |
| Power | All screens gone | Nothing to draw on; apps lose windows or the compositor crashes | 5 |
| Power | Lid closed or opened while docked | The panel often stays connected, so no connector change shows it | Open question 3 |
| Power | Unplug during sleep or during a VT switch | Bach wakes to different screens | ADR 0008 rule 6 |
| GPU | GPU hang and reset | Every buffer on the GPU may be lost | 7 |
| GPU | Screens wired to a second GPU, or an external GPU | Outputs live on a device that can sleep or vanish | 7 |
| GPU | Screens shown by one GPU and drawn by another | Losing the drawing GPU blanks the other GPU's screens | 7 |
| GPU | One GPU paused or removed while the session runs | logind pauses and resumes devices one at a time | 7 |
| GPU | An external GPU removed and plugged back | Late answers from its old life look current | 7 |
| Clients | A window lands on a screen with a different scale | Blurry or wrongly sized windows | Window manager, with the core telling apps their new scale first |
| Clients | Compositor crash | Every app dies unless it can reconnect | Outside the first promise (roadmap section 1); KDE shows reconnecting apps are possible |

## Open questions

Each has its answer, or the one assumed until a later ADR decides otherwise.

1. **Monitors that disconnect while blanked.** Decided: held until the screens wake (rule 3).
2. **Placing a new set.** Decided, as in rule 2: the largest remembered part keeps its layout, the rest go to the right in port order, and with nothing remembered the laptop panel is leftmost.
3. **Lid.** Decided: lid state is an input of its own, because the panel usually stays connected when the lid closes. A closed lid turns the panel off, also when no other screen is lit and the machine stays awake; Bach then runs with zero screens (rule 5), and opening the lid lights the panel again. A closed lid takes the panel out of what the desired configuration enables, so rule 4 does not light it. A config option keeps the panel lit when it is the only screen.
4. **Remembered state.** Hand-written settings in a config file; remembered layouts in `~/.local/state/bach`.
5. **Not enough bandwidth after every step down.** Decided: the screen on that GPU connected last goes dark first, so screens already in use keep working, and `bachctl` says why it is dark.
6. **An EDID rewritten by a KVM switch or firmware.** Decided: Bach identifies the monitor as well as it can and applies its saved settings; a KVM that passes the EDID through or replays a copy keeps the serial, so this usually just works. Otherwise the monitor counts as new, and the user can map it to an existing identity or alias. Aliases live in the config: a user-chosen name bound to one or more identities, usable in every config line, in `bachctl` and in window manager rules, so one alias can name two identities as one monitor. Bach may publish the alias as the screen's `wl_output` name, which the protocol leaves to the compositor ([wayland.xml][wl-output-name]). The protocol also requires that name to be unique among the outputs that exist and unchanged for as long as an output exists, so an alias never merges two monitors connected at the same time, and a published name never changes under a live output. What each screen is called when two monitors of one alias are connected together, or when an alias is edited while its screen is lit, is for the config ADR, with tests for both.
7. **The unseen quick replug** (ADR 0008). A grace period only starts when a scan sees a monitor gone, so a replug that falls between two scans shows nothing. M2 decides how a hotplug notice for a lit connector that looks unchanged is checked: `link-status`, a test-only commit, or relighting it, which costs a blink on spurious notices. M2 adds a regression test for it.

## Consequences

- The roadmap's M0 baseline item and test T0.03 now point here instead of to a recorded Hyprland baseline. Hyprland stays a source of failure reports, not a baseline.
- M1's model gains monitor identity, ports and the grace period, and the session layer gains held outputs. The VM test can already script plugs, unplugs, bursts and blips on VKMS, but not EDIDs, so identity is tested in the model first, including one monitor, then two identical ones, then one again, a reboot that renumbers every object id, two identical MST screens discovered in the opposite order, a second connector whose hub has the same port chain, and a monitor whose product code changes while its text serial stays.
- M2 settles open question 7 and tests late and missing EDIDs, a late EDID for a monitor whose output is held, a blip of one screen in a layout where the other screen would move, a window spanning two screens while one disconnects, a VT switch and a system sleep longer than the grace period with the same monitors, a monitor that sleeps longer than the grace period, a lid closed and opened with no connector change, a monitor replaced on the same connector while a flip is pending, a slow probe of a new monitor while another screen keeps its frame rate, a different monitor plugged into the port of one that is held, a held monitor returning just before its grace period ends while other arrivals are being collected, staggered removals where a second held monitor returns before its own deadline after a new one was lit, and ADR 0003's dropped-connect test with a fake whose kernel status stays stale until a forced probe.
- M3's transactional configuration implements layout memory, placement, intent versus fallback, the step-down ladder and tiled monitors, with tests for a test-only commit that passes before a real commit that fails, a tile that is found late, lost or whose commit fails, a bandwidth failure on one of two GPUs, a set reconnected with a monitor the user switched off, a "keep refresh rate" monitor stepping down, a new screen that fits without touching the lit ones and one that costs them exactly one blink, and two separately remembered monitors meeting for the first time.
- M4 implements one model per GPU under the seat-wide layout, per-device gates and generations, recovery from a GPU reset, drawing each screen on its own GPU with direct scanout for full-screen windows, and moving drawing off a lost GPU. Its tests: a session locked and unlocked while a full-screen window is shown by direct scanout, one GPU's reset never returns while another keeps showing frames, identical monitors on two GPUs and then one GPU lost, devices resuming in either order, a device removed while the session runs, and an old answer arriving after the same device came back.
- The window manager boundary (roadmap M5 to M7) must carry monitor identity and a "known monitor returned" signal.

## In plain words

Instead of measuring Hyprland, we looked at how Windows, macOS, GNOME, KDE, sway and niri deal with screens coming and going, and wrote down 26 tricky situations. Bach will recognise a monitor by what it is, not by which port it is on, and fall back to the port only when two monitors are truly identical. It remembers how you arranged each combination of monitors, and never lets a temporary downgrade overwrite what you chose. It ignores a screen that flickers off for a moment or goes to sleep, never leaves a screen black if it could show something, never makes a running game stutter because a screen was plugged in, keeps one graphics card's trouble away from another's screens, and keeps your session and apps running even with no screen at all. Where your windows go when a screen leaves is the window manager's call; the core gives it what it needs to send them back.

[ccd]: https://learn.microsoft.com/en-us/windows-hardware/drivers/display/connecting-and-configuring-displays
[win-multi]: https://support.microsoft.com/en-us/help/5005974
[tdr]: https://learn.microsoft.com/en-us/windows-hardware/drivers/display/timeout-detection-and-recovery
[mac-displays]: https://support.apple.com/guide/mac-help/mchlb5f905a1
[mac-blog]: https://dev.to/appish/mac-docking-station-windows-reset-how-to-keep-your-layout-when-connecting-44pd
[mutter]: https://www.github.com/GNOME/mutter/blob/main/doc/monitor-configuration.md
[kwin-src]: https://github.com/KDE/kwin/blob/v6.8.4/src/outputconfigurationstore.cpp
[kwin]: https://invent.kde.org/plasma/kwin/-/merge_requests/4431
[qt-handoff]: https://blog.davidedmundson.co.uk/blog/qt6_wayland_robustness/
[kanshi]: https://man.archlinux.org/man/kanshi.5
[sway-4571]: https://github.com/swaywm/sway/issues/4571
[niri]: https://github.com/niri-wm/niri/blob/main/docs/wiki/Workspaces.md
[drm-kms]: https://docs.kernel.org/gpu/drm-kms.html
[drm-connector]: https://github.com/torvalds/linux/blob/v7.3/drivers/gpu/drm/drm_connector.c
[i915-link]: https://www.kernel.org/doc/html/latest/gpu/intel-display/dp-link-training.html
[i915-hpd]: https://github.com/torvalds/linux/blob/v7.3/drivers/gpu/drm/i915/display/intel_hotplug.c
[drm-uapi]: https://github.com/torvalds/linux/blob/v7.3/include/uapi/drm/drm_mode.h
[linuxhw]: https://github.com/linuxhw/EDID
[wl-output-name]: https://gitlab.freedesktop.org/wayland/wayland/-/blob/main/protocol/wayland.xml
