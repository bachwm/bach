# 0007: The TTY hello world draws on the CPU

Status: Accepted, partly superseded by 0009 (the buffers CPU drawing writes into), by 0018 (finding the screens, and what happens on resume) by 0046 (the longest time limit), by 0371 (no time limit unless one is asked for) and by 0380 (the quit keys while the session is locked)

## Context

M0's third step puts the hello world straight onto real screens from a text console (TTY3), with no other compositor underneath, while another session keeps running on another VT. Smithay's GPU drawing on real screens needs two `unsafe` calls (`EGLDisplay::new`, `GlesRenderer::new`), and ADR 0005 forbids `unsafe` without its own decision. Smithay's `DrmCompositor` also needs its Wayland server feature, which nothing else uses yet.

## Decision

- `bach-core --tty` takes the seat through libseat (logind where systemd runs), opens the primary GPU, finds every connected screen, gives each a CRTC of its own (a maximum matching, so one screen never takes the only CRTC another could use) and its preferred mode, and shows the frame counter on all of them. Plain `bach-core` still opens the nested window.
- Drawing is done on the CPU by Smithay's pixman renderer into linear GBM buffers, swapped by `GbmBufferedSurface` and paced by the screens' vblank events. A screen whose buffers are not linear and writable by the CPU is skipped with a message rather than left dark. No `unsafe`. GPU drawing on real screens waits for its own ADR about `unsafe`.
- Because the program owns the keyboard while its VT is active, it handles the escape keys itself: Ctrl+Alt+F1 to F12 switch VT, and Ctrl+Alt+Backspace quits. Modifiers are tracked per keyboard, so several keyboards and unplugging one cannot confuse them. It also quits by itself after 60 seconds unless `--for SECONDS` (1 to 3600) says otherwise. SIGINT and SIGTERM still stop it cleanly.
- When logind pauses the session (a VT switch), the program stops drawing and releases the display and the keyboards; on resume it takes them back with every connector switched off first, since the other compositor may have routed screens to different CRTCs, starts drawing again from the next timer tick. Each screen remembers whether a frame completion is still owed, separately from whether it is stalled. On resume, after switching every connector off (which makes the kernel finish any flip still pending), Bach reads all queued completions from the DRM device right away and settles the owed frames with them; a frame whose completion is still not there is released, since its screen is off. If those completions cannot be read, a screen that is owed one stays stalled. Only then does drawing start again, so an old completion can never be taken for a new frame. Kernel timestamps are not used to tell completions apart, because after a mode set they can predate the commit; on the CI machine that froze the first frame. The escape keys follow the seat, not the display: they keep working even if taking the display back fails. The screens blank for a moment on the way back; that is the price of a known starting state.
- Display errors are counted and printed, at most 20 of them, and never stop the program. A screen whose frame is not shown within a second while the display is ours is reported as stalled and left alone until the next VT switch resets it. The screens are found once at startup: hotplug belongs to the output model (ADRs 0002 and 0003) in M1 and M2.
- Smithay features added: `backend_drm`, `backend_gbm`, `backend_libinput`, `backend_session_libseat`, `backend_udev`, `renderer_pixman`. `bach-core` drops its unused dependency on `bach-model` until it has something to use; the allow list keeps it.
- The drawing code is shared by both modes (`backend::paint`); the escape keys, the CRTC assignment and the argument parsing are pure functions with unit tests.

## Consequences

- Building needs `libudev`, `libseat`, `libinput`, `libgbm`, `libpixman` and `libdrm` development files. On Arch they come with Hyprland's own dependencies.
- CI can build and unit-test this mode but cannot run it. Running it is a manual check from a TTY until the VM layer exists.
- CPU drawing is plenty for a counter and gives Bach a GPU-free path, but it will not carry real desktops on large screens.

## In plain words

Bach can now take over the real screens from a text console and show the counter on every monitor, without Hyprland. It draws with the processor instead of the graphics card for now, which keeps the code free of unsafe parts. Ctrl+Alt+F2 takes you back to Hyprland, Ctrl+Alt+Backspace quits, and it quits by itself after a minute.
