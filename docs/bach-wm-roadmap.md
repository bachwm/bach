# bach-wm roadmap

`bach-wm` is Bach's window manager: the separate program that decides where windows go, which one has focus, the workspaces, the keys, the rules and how windows look and move. Bach (`bach-core`) keeps the apps, the screens, the input, the lock and the drawing, and does what `bach-wm` asks through Bach's window manager protocol, derived from River's (ADR 0014, ADR 0190). This roadmap holds `bach-wm`'s work and the parts of `bach-core` that only `bach-wm` needs, such as drawing its looks and animations. The compositor's own roadmap is `docs/bach-roadmap.md`; its M7 builds the protocol that W1 starts on.

This roadmap records the design decisions from December 17 to 20, 2026. The goal is a reliable desktop for daily use, with a Hyprland-style layout and i3 keyboard shortcuts.

## Ground rules

- **Not Hyprland-compatible.** No Hyprland config, `hyprctl` or Hyprland socket. The look and feel are Hyprland-like.
- **Standard protocols only for other tools.** Bars, launchers, notification daemons, lockers and screen tools speak the standard Wayland protocols; nothing depends on a `bach-wm` socket to work.
- **Bach draws, `bach-wm` asks.** Every effect and animation is a request; Bach draws it, drops it under load or for a fullscreen window, and jumps to the committed layout on any failure (ADR 0014 rule 8).
- **A `bach-wm` crash costs nothing.** Safe mode takes over, windows keep their places, and the restarted `bach-wm` gets the full picture (ADR 0014).
- **No plugins inside.** Extensions are separate programs on a versioned socket.
- **Settings in `~/.config/bach/wm.kdl`**, read with the same strict rules and the same reader as `config.kdl` (ADR 0012); a broken save keeps the old settings.
- The same development rules as Bach: small PRs, an ADR for each decision, pure parts tested without Wayland, no panic on outside input.

## Milestones

| Milestone | Objective | Needs |
|---|---|---|
| W1 | A tiling desktop to start from | M7 steps 1 to 6, and step 7's activation and urgency |
| W2 | Workspaces and monitors | W1, M7 step 7 |
| W3 | Rules, settings and commands | W1 |
| W4 | The daily extras | W2, W3, M7 step 8 (swipes) |
| W5 | Looks | W1 |
| W6 | Animations | W5 |
| W7 | Daily driver | W1 to W6, M8's layer shell |

W3 and W5 can run beside W2. The order of W5 and W6 is fixed because animations draw with what W5 builds.

### W1: A tiling desktop to start from

**Goal:** `bach-wm` starts under Bach and gives a usable tiling desktop on one or more monitors.

- The `bach-wm` crate and program, started by Bach from `config.kdl`'s `window-manager` line; a fake Bach for tests, so layouts and focus are tested without Wayland.
- Layouts as small pure parts with their own memory per workspace and one shared list of commands: dwindle and master first, floating above any layout. A third, scrolling, puts the windows into one strip that can be wider than the screen (ADR 0431).
- Window states: floating, fullscreen, maximize, fake fullscreen (the app believes it is fullscreen inside its tile), pin.
- Focus follows the mouse by default, click to focus as a setting. The mouse goes with a focus that the keys change (ADR 0370). A new window takes focus. An app takes focus only with a valid activation token; otherwise it is marked urgent and a key jumps to it.
- Keys: i3's default key set (Mod+Enter opens a terminal), every key overridable; press, release and repeat; modes, with the current mode's name shown the i3 way.
- Mouse: Mod+left drag moves a window, also to another screen, where a tile tiles again (ADR 0279), Mod+right drag resizes it, a tile in its place (ADR 0589).
- Dialogs float centred over their parent; popups and menus stay Bach's.
- Gaps and a solid border on the focused window (the protocol's plain borders).
- A fullscreen window gets no effects and no animation, and a popup cannot take its focus.

**Exit criteria:** A person can work in `bach-wm` with dwindle, master and floating windows on a laptop with three screens; killing `bach-wm` leaves every app and window in place under safe mode, and it comes back with the same layout.

### W2: Workspaces and monitors

**Goal:** Keep workspaces usable as monitors connect and disconnect.

- One set of workspaces numbered across all monitors, each living on one monitor, so Super+3 always means the same place; made on first use, empty ones vanish; `wm.kdl` can tie workspaces to a monitor by its name from `config.kdl`.
- A monitor that leaves: after Bach's grace period its workspaces move to a remaining monitor with the same numbers and windows. Each remembers its home monitor by identity, not port, and goes home when that monitor returns, after a minute or after hours, across a `bach-wm` restart and a reboot. A workspace moved by hand meanwhile stays where it was put.
- Workspace back and forth (Super+Tab).
- Bars see the workspaces through `ext-workspace-v1` (number, monitor, shown, urgent, hand-set name), served by Bach from what `bach-wm` tells it (M7 step 7). No standard protocol says which windows are on which workspace, so that list is given only by `bach-wm`'s own event stream (W3) until one exists.
- How a workspace is shown is the bar's job: `bach-wm` sends reliable data and no formats or icons.

**Exit criteria:** On the laptop with its dock, unplugging and replugging the dock in any order puts every workspace back on its home monitor; waybar shows the workspaces correctly throughout.

### W3: Rules, settings and commands

**Goal:** Everything set in one file, and scripts can ask and command.

- Window rules: match app id and title patterns, X11 or not, dialog or main window, and "at startup" (the first minute after login); exclusions. Set floating, size, position, workspace, monitor by name, fullscreen or maximize, pin, opacity, each effect, no focus, and "remember" (a floating window opens where it was last left). Every matching rule applies in file order, the later wins. Placement applies when a window opens; looks apply live.
- `wm.kdl` read again on save; a broken save keeps the old settings and says why.
- `bach-wm msg`, in the style of `i3-msg`, with JSON answers; an event stream; `bach-wm check FILE`; a command that shows a window's id, title and the rules that hit it. `bachctl` stays compositor-only.
- Autostart: a once-per-login list, not run again when `bach-wm` restarts, and an every-start list. `bach-wm` exports the session's environment to systemd and D-Bus.
- The keyboard layout stays global; there is no layout per window.

**Exit criteria:** A real Hyprland setup is written as `wm.kdl`, `bach-wm check` accepts it, and a script can follow the event stream.

### W4: The daily extras

**Goal:** The things people use every day on top of tiling.

- i3's scratchpad and named scratchpads.
- Simple alt-tab, jump to the urgent window, picture-in-picture by rule.
- Window swallowing: a terminal that starts a graphical app gives its tile to that app; a setting and a rule say which apps swallow.
- Three-finger swipe up and down between workspaces and to the side along the strip of the scrolling layout, following the fingers (M7 step 8, ADR 0432); other gestures can be set up.
- An overview of all workspaces, small and live, one above the other, by a key or four fingers (ADR 0439, 0440), with the number and the name of each workspace, the icon and the name of each app, and a frame around what the screen shows of a row (ADR 0441, 0442), typing to find a window (ADR 0443), an empty workspace at the end of each screen (ADR 0444), and windows that the mouse drags from one workspace to another, to any place there (ADR 0445).
- A small map of the workspace in the bar, for all three layouts: a plug-in for waybar that uses `bach-wm msg` alone (ADR 0434).
- Workspace names from a separate program, `bach-wm-autoname`, with its own `~/.config/bach/autoname.kdl` (format, icons by app id or title, focused template, deduplication, maximum icons, fullscreen marker). It subscribes to "watch workspaces" (a full versioned snapshot per change, merged over about 50 ms, the latest only for each subscriber, fields chosen by the subscriber, or a ping only) and sets names with one command tagged with the version, which is ignored when stale. A name set by hand wins; the program's names vanish when it exits.

**Exit criteria:** Each extra works on a laptop as it does in a Hyprland setup.

### W5: Looks

**Goal:** Let `bach-wm` choose window effects and Bach draw them.

- The protocol's part for looks, per window: corner radius, border width with a colour or gradient, shadow, glow, dimming of unfocused windows, opacity, blur (only the wallpaper by default, real blur as an option). `ext-background-effect-v1` for apps that ask for blur behind them.
- `bach-core` draws them with the GPU, with an opaque and simpler fallback when it draws with the CPU, and drops them for a fullscreen window and under load first (ADR 0013, priority 6). Window share cuts a window to its real edges, without its shadow.
- Every effect is configurable in `wm.kdl`: on or off, size, colour, strength, and per window through rules.

**Exit criteria:** The laptop shows corners, gradient borders, shadows and wallpaper blur at the screens' full refresh rate; a fullscreen game gets none of them.

### W6: Animations

**Goal:** Motion that feels alive and never holds anything up.

- The protocol's part for animations: for each change in a fixed list (window open, close, move and resize, workspace switch, fade, border colour) `bach-wm` says spring (the default), curve or off, and a style (fade, pop-in, slide). One switch turns every animation off; a reduced-motion setting.
- `bach-core` draws the motion on its own frames, without a round trip per frame. The committed layout is always the destination; any failure, missed deadline or loss of `bach-wm` jumps to it. Animations are dropped first under load. No custom shaders.

**Exit criteria:** On the laptop every listed animation runs at the screens' refresh rate; killing `bach-wm` in the middle of a workspace switch leaves every window at its committed place.

### W7: Daily driver

**Goal:** Use Bach and `bach-wm` as the primary laptop desktop.

- The usual tools work: waybar, swaync, rofi, wlogout, a locker and idle tool, a wallpaper tool, nm-applet, blueman, a polkit agent, kanshi. Layer shell comes from the compositor's M8.
- A week of daily use with the black boxes of Bach and `bach-wm` kept; every crash or hang found gets a regression test.

**Exit criteria:** Complete a week of daily work on the laptop without switching back to another compositor.

## Later

In rough order, each decided when it comes:

- Scrolling layout (niri-style columns).
- Wobbly windows and motion blur, built on W5 and W6.
- Overview of every workspace, alt-tab with window previews.
- Tabbed groups.
- Layout programs outside `bach-wm`, with dwindle as the fallback when one misses its deadline.
- Restoring apps after a reboot through the session management protocol.
- Resizing tiles by the gap between them, without a key.
- Touch and pen gestures, a magnifier.

## What bach-wm asks of Bach

The design talks found things only Bach can do. Those not already in a milestone:

| Ask | Where |
|---|---|
| Rounded corners, borders, shadows, glow, blur, dimming, opacity | W5 |
| Animations `bach-wm` declares | W6 |
| M6's safe-mode keys belong to `bach-wm` while it is in control | M7 step 4 |
| Monitor identity, names, a known monitor's return, area left by bars | M7 step 7 |
| Workspaces for bars through `ext-workspace-v1` | M7 step 7 |
| Hiding a window from capture, sharing one workspace, window capture cut to the window's edges, a sign while anything captures, a test on an Intel plus NVIDIA laptop | M7 step 8 and M8's capture |
| Tearing for a fullscreen game, pointer lock and relative motion, variable refresh only while a game is fullscreen | Not scheduled yet |
| X11 apps on scaled screens: right size and blurry by default, a per-monitor setting for sharp | M8's XWayland |
| A setting that hands where screens sit to screen tools such as kanshi, their changes kept at once, blips hidden from them, maker, model and serial told; `bachctl status` says when a tool's change was put back | Not scheduled yet |
| `profile` blocks in `config.kdl` for a named set of monitors (on or off, mode, scale, position, matched by name or serial), also saved and switched with `bachctl` | Built, ADR 0560, 0561 |
| A pen tablet mapped to one monitor | Built for the monitor in use, ADR 0730, and for one or a part of one that a person chooses with `bach-tablet`, ADR 0731, 0732 |
