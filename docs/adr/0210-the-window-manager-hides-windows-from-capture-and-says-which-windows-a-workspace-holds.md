# 0210: The window manager hides windows from capture and says which windows a workspace holds

Status: Accepted

## Context

M7 step 8 gives the window manager the "sharing" part of ADR 0190: a window hidden from every screen capture, and which windows make up a workspace. Bach captures nothing yet; screenshots and screen sharing come with M8, under ADR 0050's security rules. But what the window manager says about them belongs to its protocol, and bach-wm's rules (W3) need it before M8: a password manager must be hidden from the first capture Bach ever makes.

No standard Wayland protocol lets an app ask to be hidden from capture, so only the window manager can say it, for example by a rule on the app id. niri and Hyprland draw such a window as solid black in a capture.

ADR 0208 left which windows a workspace holds to the window manager alone, and `ext-workspace-v1` has no list of windows. Sharing one workspace, so that the viewer sees its windows wherever and whenever it is shown and nothing else, needs Bach to know that list.

## Decision

1. **The window manager hides a window from capture** with `hide_from_capture` on `bach_wm_window_v1`, and lets captures show it again with `show_in_capture`. Both are render wishes and take effect once the round is shown. Windows are shown in captures unless hidden from them.
2. **What a capture shows (from M8)**: a window hidden from capture, its popups and its subsurfaces are drawn as solid black in every capture of a screen, and a capture of the window itself gives black. The screens themselves show the window as usual.
3. **The mark stays on the window when the window manager goes.** Safe mode keeps it, and the next window manager is told `hidden_from_capture` for that window in the manage round that tells the window. It also stays when safe mode builds its windows anew after a fault in its layout. Only a window manager's `show_in_capture` takes it off. A crash must never uncover a hidden window in a running share.
4. **The window manager puts a window on one of its workspaces** with `set_workspace` on `bach_wm_window_v1`, or on none with null. A window is on at most one workspace. It is a render wish and takes effect once the round is shown.
5. **A window on a workspace that goes is then on none**, as is a window that closes. When the window manager goes, its workspaces go (ADR 0208) and no window is on one. Bars do not see the list.
6. **Bounded**: a window names one workspace, at most 4,096 windows and 256 workspaces exist, and a closed window is forgotten.
7. **Until M8 the marks are only kept**: nothing captures, so nothing is hidden yet, and no workspace is shared.

## Consequences

- `bach-model`: `Wish::Unseen` (a render wish), `Placed::unseen`, `Laid::unseen` and `Window::unseen` in `windows`, kept by safe mode, also through `Windows::hide_from_capture` when it rebuilds its windows, and handed to the next window manager through `standing`; `Windows::unseen` for M8's capture. `Workspaces` keeps which window is on which workspace, applied when a round is shown, with `on` and `windows_on`. Planted bugs check each rule.
- `bach-core`: `protocol/bach-wm-v1.xml` (`hide_from_capture`, `show_in_capture`, the event `hidden_from_capture`, `set_workspace`), `wayland/wm.rs` and `wayland/wm/workspaces.rs`. Wire tests in `wayland/wm_sharing.rs`.
- M8's capture must read `Windows::unseen` for every part it draws and `Workspaces::windows_on` for a shared workspace; its ADR decides how a viewer picks a workspace.
- The test window manager uses neither yet; the VM test does not check them.

## In plain words

The window manager can now mark a window, such as a password manager, so that screen sharing will show it as a black box. Bach keeps that mark even if the window manager crashes. The window manager can also say which windows are on which workspace, so that later one workspace can be shared on its own. Bach cannot share the screen yet; that comes in M8, and these marks will work from its first day.
