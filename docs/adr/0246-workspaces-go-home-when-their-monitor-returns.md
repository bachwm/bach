# 0246: Workspaces go home when their monitor returns

Status: Accepted; since 0610 the main screen takes the place of the first lit one in rules 2 and 6

## Context

The design of `bach-wm` (Dec 17 to 20, 2026) chose Hyprland's workspaces: when a monitor leaves, its workspaces move to a monitor that is still there, and when it returns they go back to it. Until now a screen that left hid its workspaces on the first remaining screen, and they stayed there for good (ADR 0231 rule 4). Someone who undocks a laptop and docks it again had to sort every window by hand.

Bach tells bach-wm which monitor each screen is, by a name made of its maker, model and serial number and not of the socket it is plugged into, and keeps a screen through a cable that wobbles for a few seconds (ADR 0206). That is enough to know a monitor again after an hour, in another socket.

This is the first part of W2 in `docs/bach-wm-roadmap.md`. Tying a workspace to a monitor in `wm.kdl`, the key that goes back to the last workspace, and homes that survive a reboot follow in their own changes.

## Decision

1. **Every workspace has a home: the monitor it was made on.** Only two things change it: the person moves the workspace to another screen by hand (rule 5), or Bach learns the monitor's real name late, and then the home takes that name.
2. **A screen that goes hands its workspaces to the first lit screen that is left**, with their numbers and windows. This happens at the start of the round that tells it, after everything the round tells about screens is known. The workspace the person was in stays in view there and keeps the focus. The others wait hidden. Their homes do not change. With no lit screen left they all wait, also while Bach holds one (rule 6), and the next lit screen shows the one the person was in. A waiting workspace that is asked for meanwhile, by its number or by an app that is brought up, becomes that one: a held screen that had the focus loses it. A dialog that opens for a waiting window waits with it.
3. **When the monitor returns, all its workspaces go back to it**, the ones that are in view elsewhere included.
   - If the person is in one of them, it is shown on its monitor and the focus goes with it, so the person keeps the window they were in.
   - Otherwise the monitor shows the workspace it showed when it left, and the focus stays where it is.
   - A screen that loses the workspace it showed goes back to the one it showed before. When that one had no window and vanished meanwhile, it shows its lowest one that is left, or an empty one.
   - A workspace that was made on the returning monitor, because its own name came late, gives way when it has no window. One with a window stays in view and the others come back behind it.
4. **Another monitor gets none of them.** A projector that is plugged in while the dock is away starts with an empty workspace.
5. **Moving a workspace by hand** is new: Mod+Ctrl with a direction key (j k l ; or an arrow) moves the workspace in view to the next screen that way, shows it there and keeps the focus in it. That screen is its home from then on, so it stays there when its old monitor returns. In `wm.kdl` the action is `move-workspace` with `left`, `down`, `up` or `right`. With no screen that way nothing happens. The screen it leaves shows the workspace it showed before, or an empty one, but never one that was not in view there.
6. **A held screen (ADR 0206) keeps its workspaces and takes none**, by hand or otherwise, since nobody sees what is on it. The direction keys pass over it: they move neither the focus nor a window nor a workspace onto it, and go to the next lit screen beyond it. Its own workspace is not moved by hand either. A workspace that is new, because the person goes to an unused number or sends a window there while the screen with the focus is held, is made on the first lit screen; with none lit nothing happens.
7. **A pinned window (ADR 0236) belongs to the screen it was pinned on.** When that screen goes, the window lies over the workspace in view on the screen that takes its workspaces, without taking the focus, and follows from there like any pinned window, also when the person was not on the screen that went; when the screen returns, it goes back there and lies over the workspace that is shown. A pinned window of the other screen stays on it, also when the workspace under it goes home. Sending a pinned window to another workspace by hand makes the screen of that workspace its own.
8. **The note bach-wm leaves with Bach (ADR 0238) keeps the homes**, so they survive a restart of bach-wm, also while the monitor is away. New lines are `home WORKSPACE MONITOR`, `front WORKSPACE` for the one that the monitor showed when it left, `pin WINDOW MONITOR`, `before WORKSPACE SCREEN` for the one a screen showed before, and, while no screen is lit, `left WORKSPACE` for the one the person was in and `adrift WORKSPACE` for one whose pinned windows wait for a screen. A screen that went during the restart is handled as if it went right after it, and what apps asked during the restart (ADR 0238 rule 3) is done after the workspaces have found their screens. A bach-wm that does not know them skips them, as it does every line it cannot read.
9. **A screen Bach knows no monitor for** has no name, so no workspace has it as its home. Its workspaces stay where they are put.

This replaces what ADR 0231 rule 4 says about a screen that goes and a new one that comes, and what ADR 0238 rule 3 says about a workspace whose screen is not there, and adds to ADR 0236 rule 3 and ADR 0238 rule 1. The rest of the three stands.

## Consequences

- `bach-wm-model`: `Workspace::home` and `front`, `Window::pinned_home`, `Output::before`. At the start of each round workspaces go home first, then every screen is given a workspace to show, then pinned windows go home, then new windows are placed. The random test now takes monitors away, holds them and brings them back under their names, and checks after every round that no workspace is away from a home that is lit. It also checks after every step that a held screen took no workspace, and a second random test darkens the screens, brings a window up and lights them in any order: that window must be in view.
- `crates/bach-wm/tests/bach.rs` plugs monitors at Bach's real server and checks the size an app is told: that of the other monitor while its own is away, its old size when it returns, and no change when a stranger comes.
- An empty workspace that nobody looks at still vanishes, and its home with it. Going to its number again makes it on the screen with the focus.
- A monitor that does not say who it is is known by its socket (ADR 0059), so it is known again only in the same one.
- Two monitors that Bach cannot tell apart, because they are the same model and tell no serial number, share one name. When one of them leaves, its workspaces go to the first lit screen; if that is the twin, they count as at home there and stay.
- After a reboot nothing is known of homes yet. That is a later part of W2.

## In plain words

Each workspace remembers which monitor it was made on. Say workspaces 2, 5 and 6 are on your Dell and you undock. They move to the laptop's screen with all their windows, and the one you were in stays in front of you. An hour later you dock again: 2, 5 and 6 go back to the Dell by themselves, in whatever socket it is, and if you were in 5, you are still in 5, now on the Dell.

If you want a workspace somewhere else, Super+Ctrl and an arrow moves it to the screen on that side. It then lives there and no longer goes back.
