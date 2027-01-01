# RFC 0059 in plain words: monitors on both graphics chips

## The trouble

Many laptops have two graphics chips: a small one inside the processor that saves power, and a strong one beside it. The built-in panel hangs on the small chip. The sockets for outer monitors often hang on the strong one.

Today Bach drives one chip. So on such a laptop the built-in panel works and the monitors stay dark.

## What is going to change

**Every monitor lights, whichever chip it hangs on.** All of them belong to one desktop, as now: windows move from one to the other, profiles and the lock work everywhere.

**One chip draws everything.** That is the one with the built-in panel. For a monitor on the other chip, the finished picture is copied over, and only the part that changed.

**If the other chip has trouble, the rest goes on.** Bach talks to it beside its main work. So when it hangs, or takes ten seconds to wake up, only its own monitors wait.

**The lock covers every monitor.** When the session locks, each chip shows black by itself and waits for no other chip. There is one case in which nothing can help. It stands under "What can go wrong".

**The login screen shows on every monitor too.** It uses the same code.

**The strong chip sleeps** when no monitor hangs on it, so the battery lasts as long as before.

## The one setting

Somebody who plays games on a monitor of the strong chip can let that chip draw everything. It is one line in `config.kdl` and counts from the next login. Games then reach the monitor without a detour. The laptop needs more power for that. And when the strong chip hangs, everything stands still and not only its monitors.

Everybody else leaves it alone.

## Why not let each chip draw its own monitors?

It has real advantages. Games reach their monitor without a detour, the chips share the work, and KDE is changing to it.

But apps do not know about it. Nearly all of them draw on one chip. So each window on the other chip's monitor would have to be copied by itself, and each window, menu and video needs a copy with a life of its own. Here it is one finished picture for each monitor. Games would not gain much yet either, because the programs they need for it are only now being released.

It can be added later, monitor by monitor. This plan already builds what it would start from.

## What can go wrong

- **Monitors on an NVIDIA chip may not run smoothly.** On many laptops they show only about half of the pictures, in GNOME, KDE and COSMIC alike. NVIDIA has known of it since 2024 and has repaired a part. Nobody knows yet whether Bach has it too. It is measured early. There are two ways out: Bach draws one picture ahead, or the NVIDIA chip draws everything.
- **A sleeping chip may not notice a new monitor.** With some laptops the monitor then stays dark until something wakes the chip. This is so in every desktop. In Bach, opening the page of the monitors in the settings window wakes it.
- **The strong chip may not fall asleep** again after a monitor was unplugged. Others have seen that. It is checked on a real laptop.
- **A chip's driver can hang deep inside the system.** Then no program can take the last picture off its monitors, not even the lock, whichever desktop you use. Nobody can use your session, because keyboard and mouse go to the lock. But that monitor can go on showing your mail until somebody switches it off. Today everything stands still when that happens, so you notice it. With two chips the rest goes on. So the lock screen should tell you, which is question 5.
- **After such a hang you can go on working, but not log in again.** When you log out, no login screen comes back, and the computer has to be restarted.
- **Everything here was read and not tried yet.**

## What it means for remote desktops

Sessions that you use from another computer come later. This plan helps them. With one drawing chip it is clear who draws a screen that has no monitor at all. And the finished picture, which goes to the other chip here, is exactly what has to go to the other computer there.

## The steps

1. Bach learns to keep two chips apart. Nobody notices anything.
2. **All monitors light,** and an unused chip sleeps. The processor carries the pictures over. That costs some of its time.
3. The chip with the monitor copies the pictures itself. This is measured against step 2 and kept only if it is better.

After that the measurements say what comes next.

## What is not decided

These come later, each after a discussion of its own: full-screen games straight to the monitor, a pointer that needs no drawing, letting a chip draw its own monitors, choosing the chip without a new login, graphics cards in a box outside, and docks that send pictures over USB.

## Five questions

1. Is one drawing chip right, although KDE goes the other way?
2. Should step 2 be released before step 3 is done?
3. Is it enough when the setting takes only the address of a chip, which `bachctl status` shows?
4. Is "95 of 100 refreshes show a new picture" the right line between smooth and not smooth?
5. When a monitor cannot be covered, should the lock screen say so in words?
