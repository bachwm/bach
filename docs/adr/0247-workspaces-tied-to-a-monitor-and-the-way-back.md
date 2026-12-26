# 0247: Workspaces tied to a monitor, and the way back to the last one

Status: Accepted; since 0270 a tie written later (rule 4) counts when the file is saved

## Context

Since ADR 0246 a workspace lives on the monitor it was made on and goes home to it. Which monitor that is depends on where the person was when they first went there. A Hyprland setup can say it once instead: workspaces 1 to 8 on the 4K monitor, 9 to 16 on the second one, the rest on the laptop. The design of `bach-wm` (Dec 17 to 20, 2026) decided that `wm.kdl` can do the same, with the name `config.kdl` gives a monitor, and that there is a key and a setting to go back to the last workspace, as in i3.

## Decision

1. **`workspaces` in `wm.kdl` ties workspaces to a monitor**: `workspaces 1 2 3 monitor="big"`. The name is the one `config.kdl` gives the monitor with a `name` line, or the monitor's own name (ADR 0059, 0147). The line may stand several times, a workspace number once in the file. A name that no monitor has is no mistake, because the monitor may only be away.
2. **While its monitor is lit, a tied workspace lives there.**
   - Going to it, or sending a window to it, makes it there and not on the screen with the focus.
   - One that was made elsewhere, because the monitor was away or its name was not known yet, goes there as soon as the monitor is lit, by the rules for a monitor that returns (ADR 0246 rule 3).
   - When the settings give a name to another monitor, the workspaces tied to that name go to that one.
   - When several monitors have the name, a workspace stays with the one that is its home, else with the one it is on, else it takes the first. For that `given_name` (ADR 0206) now says the name as `config.kdl` writes it, `big` for each of them. The number Bach adds to tell two of them apart elsewhere, `big-2` (ADR 0147), is not told to the window manager: a second `big` that kept its number while it was alone would not have been found by the name in the file.
   - One whose home is a held screen waits there and moves when that screen is lit again or gone (ADR 0246 rule 6). One that is only a guest there goes to its monitor as soon as that is lit, as a workspace goes home from a held screen.
3. **While its monitor is away, a tied workspace is an ordinary one.** It is made where the person is and moves like any other.
4. **Moved by hand, a tied workspace stays where it was put** (ADR 0246 rule 5), until it is moved by hand to a monitor of that name, whichever it is when several have it, or has no window and vanishes. A tie that is written into the file later moves every workspace that was not moved by hand, at the next start of bach-wm.
5. **What a screen shows when it has no workspace of its own**: the lowest unused number tied to it, else the lowest unused number that is not tied to another lit monitor. When every number is tied to another lit monitor it shows none, and a workspace is not moved by hand away from a screen that would have none to show instead. A screen that shows none does not get the focus while another shows one, so a new window never opens where nobody sees it; a workspace can still be moved there by hand. No workspace is made for a held screen: when the one it shows leaves, it shows another of its own or none, and gets one when it is lit. Windows pinned on a screen that shows none lie over the workspace in view on the screen that took its workspaces and go back when it shows one again, as when it goes (ADR 0246 rule 7).
6. **The way back.** Mod+Tab goes to the workspace that had the focus before this one, on whatever screen it is, and pressed again comes back. When that workspace vanished because it was empty, it is made again, as its own key would. The action is `previous-workspace`. Moving the focus to another screen counts too, by a key or with the mouse. It works the same while no screen is lit: the workspace it leads to is the one the next screen shows.
7. **`back-and-forth yes`** makes the key of the workspace the person is in do the same, as i3's `workspace_auto_back_and_forth` does: Mod+3 while in 3 goes back. The default is `no`, as in i3. A bar that asks for a workspace always gets that one: its request does not go back.
8. **The note (ADR 0238) keeps** which workspaces were moved by hand, `hand WORKSPACE`, and the last workspace, `previous WORKSPACE`.

## Consequences

- `bach-config`'s `wm` module reads the two settings and the action, `bach-wm` listens to `given_name` (ADR 0206), and `bach-wm-model` gets `Settings::ties`, `Settings::back_and_forth` and `Wm::output_given_name`. The random test runs a third of its cases with a few ties, two monitors of one name and `back-and-forth`, and a third with every workspace tied to one name. It checks after each round that every tied workspace is on a monitor of its name unless it was moved by hand, that a screen that shows no workspace does not have the focus while another shows one, and that no pinned window that was in sight vanishes.
- Super+Tab is one of the keys Bach keeps for safe mode, but only while no window manager is in control (ADR 0167, 0196), so bach-wm can have it.
- Like all of `wm.kdl`, ties are read when bach-wm starts. Reading the file again on save is W3.

## In plain words

You can now say in `~/.config/bach/wm.kdl` where your workspaces live, for example:

    workspaces 1 2 3 4 monitor="big"
    workspaces 9 10 monitor="laptop"

Super+3 then always opens on the big monitor, even if you press it while you are on the laptop's screen. If the big monitor is not there, 3 opens where you are and moves over when you plug it in.

Super+Tab jumps back to the workspace you were in before, and pressed again returns.
