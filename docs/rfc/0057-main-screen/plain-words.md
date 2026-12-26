# RFC 0057 in plain words: a main screen

## The problem

You unplug a monitor. Its workspaces have to go somewhere, and today they go to the screen that has been plugged in the longest. You cannot see which one that is, and you cannot change it.

For example, you start the laptop, then put it on the dock with the big and the small Dell. You pull the small Dell's cable. Its workspaces land on the laptop's screen, because the laptop was there first, although the big Dell is right in front of you.

## The idea

You name one screen the main one. **Things that have no better place go there.**

- When a monitor leaves, its workspaces go to the main screen. When it returns, they go home, as today.
- After a login, the focus and the mouse start there. The workspace you see there is the lowest one you tied to that screen. If you tied none, it is the lowest one that was there before. If there was none either, it is the lowest one that is free, such as workspace 1 at the very first login.

If you never name one, workspaces go where they go now: to the screen that has been there the longest.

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

## The order of work

1. The line in `config.kdl`, and all that it does. This already solves the case that started it.
2. `bachctl` and the interface for other programs.
3. The settings window. You see pictures first.
4. The login screen's own settings file.

## Two questions, and their answers

1. **Should "Make main" ask "Keep these settings?" like every other change?** Yes, so that all changes work the same way. It is one more click, although nothing can go dark here.
2. **You move a workspace by hand while its monitor is unplugged. Should it go home when the monitor returns?** Today it stays where you put it. It stays so: "what I moved stays" is easy to remember, and with a main screen you will need to move them less often.
