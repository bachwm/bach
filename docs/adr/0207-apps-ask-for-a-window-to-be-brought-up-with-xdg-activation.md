# 0207: Apps ask for a window to be brought up with xdg-activation

Status: Accepted; since 0261 an activation made before the first commit of its window waits for that commit, trusted for 10 seconds at most and never across a lock

## Context

M7 step 7 gives the window manager the "windows, more" part of ADR 0190: an app asking for one of its windows to come forward. The standard way is the Wayland protocol `xdg-activation-v1`: an app asks Bach for a token, hands it on, for example to the browser that opens a link clicked in a chat app through the environment variable `XDG_ACTIVATION_TOKEN`, and the app that gets the token asks Bach to activate one of its windows with it. Without a rule, any app could take the keyboard from the user at any moment; with no support at all, a link clicked in one app opens in a browser window that stays hidden behind the others.

Smithay keeps the tokens and asks the compositor about each one when it is made and when it is used. Bach already knows which app holds the keyboard and which presses each app heard (ADR 0160, 0166).

## Decision

1. **Every app may use it**, sandboxed ones too (ADR 0172): a token only asks; Bach decides what it means.
2. **A token is trusted** when it was made by the app that held the keyboard, with the serial of the latest key press or click that app heard, at most 10 seconds after that press, while the session was not locked, and it is used at most 10 seconds after it was made while the session is still not locked. When the session locks, Bach forgets every trusted token, so none crosses a lock. Any other token is untrusted, a token without a serial included.
3. **A token works once.** Bach keeps at most 64; when a new one is made, tokens older than 10 seconds are forgotten, and then, while 64 remain, the oldest untrusted one goes first, then the oldest trusted one. A token Bach no longer keeps does nothing.
4. **With no window manager in control**, a trusted activation brings the window up: it goes on top of the stack with its family, hidden windows of that family are shown again (as Super+Tab does, ADR 0194), and the keyboard goes to the topmost drawn window of it. An untrusted activation does nothing.
5. **With a window manager in control**, Bach brings nothing up. The window is told `activation_requested`, trusted or untrusted, at the start of the next manage round, once however often it was asked during a round, trusted when any of those asks was. The window manager decides: focus it, show it, put it on top, mark it as wanting attention, or ignore it.
6. **Nothing is recorded in the black box** for an activation: it is ordinary and frequent, like a click.
7. Wire tests cover each rule; planted bugs in the model check that a window brought up takes the keyboard from one safe mode kept for another.

## Consequences

- `bach-core`: `wayland/activation.rs` (Smithay's `XdgActivationState`, offered from `Server::new`), the seat's `latest_press_of` and `keyboard_focus`, the shell's `brings_up`, `Ask::Activate` and the window event `activation_requested` with the enum `activation` in `protocol/bach-wm-v1.xml`. Tokens and the objects that make them count in each app's allowance (ADR 0120). Wire tests in `wayland/activations.rs` and `wayland/locking.rs`.
- `bach-model`: `Windows::bring_up`, which Super+Tab's `next_up` now uses too.
- Carried from ADR 0206's review: the rounds keep up to 32 held places, as many as they keep spots, so 16 held places and a spot whose screen is not lit yet all stay held.
- Urgency without a token (an app wanting attention) and X11 apps come with M8's XWayland.

## In plain words

When you click a link in one app, the browser that opens it can now bring its window forward, but only because you just clicked in the app that had the keyboard. An app cannot jump in front of you on its own. While a window manager runs, Bach only tells it that the app asked, and whether you did; the window manager decides what to do.
