# RFC 0057 in plain words: a main screen

## Choosing a main screen

When you unplug a monitor, its workspaces move to the main screen. If you have not chosen one, Bach uses the screen that has been connected the longest.

For example, dock a laptop with two external monitors. Choose the larger monitor as main. When you unplug the smaller one, its workspaces move to the larger monitor even though the laptop panel was connected first.

## What follows the main screen

**Things that have no better place go there.**

- When a monitor leaves, its workspaces go to the main screen. When it returns, they go home.
- After a login, the focus and the mouse start there. The workspace you see there is the lowest one you tied to that screen. If you tied none, it is the lowest one that was there before. If there was none either, it is the lowest one that is free, such as workspace 1 at the very first login.

## What does not change

- **New windows and launchers open on the screen you are working on.** Not on the main one.
- **Everything that has a place keeps it.** If you tied workspaces 1 to 4 to the big Dell in `wm.kdl`, they live there. If you moved a workspace by hand, it stays where you put it.
- **Naming another main screen moves nothing.** Only while you log in does everything gather on it. After that it only counts the next time something needs a place. So a workspace that already landed on the laptop stays there until its monitor returns or you move it with Super+Ctrl and a direction.
- The lock screen still shows its password field where your mouse is.

## When the main screen itself is gone

Another one stands in: the next one you named, or the one that has been there longest. When your main screen comes back, it is the main one again.

You can have several favourites. Choose the Dell at home and the LG at work, and each is the main screen where it is. If both are ever there, the one you chose last counts.

## How you set it

- **In the settings window:** select a monitor and click "Make main". If a monitor is the main one only because nobody chose, or because your favourite is away, the window says "This one for now", and you can still choose it.
- **In a terminal:** `bachctl output big main yes`
- **In `config.kdl`:** `main-screen "big"`, or `main-screen "big" "small"` for an order.
- **In a screen profile,** so "Desk" and "Movie" can have different ones. Changing something else in "Desk", such as a scale, never changes its main screen.

As with every change of the screens, Bach asks whether to keep it.

## Who does what

Bach works out which screen is the main one and tells the window manager. `bach-wm` then puts the workspaces there. So another window manager, or somebody else's settings window, can use it as well as ours do.

## Where to find the setting

1. The `config.kdl` file.
2. `bachctl` and the interface for other programs.
3. The display settings window.
4. The login screen's own settings file.

## Two questions, and their answers

1. **Should "Make main" ask "Keep these settings?" like every other change?** Yes, so that all changes work the same way. It is one more click, although nothing can go dark here.
2. **If you move a workspace by hand while its monitor is unplugged, does it go back when the monitor returns?** No. Moving it gives it a new home.
