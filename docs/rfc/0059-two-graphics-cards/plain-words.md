# RFC 0059 in plain words: monitors on both graphics chips

## The trouble

Many laptops have two graphics chips: a small one inside the processor that saves power, and a strong one beside it. The built-in panel hangs on the small chip. The sockets for outer monitors often hang on the strong one.

Today Bach drives one chip. So on such a laptop the built-in panel works and the monitors stay dark.

## What is going to change

**Every monitor lights, whichever chip it hangs on.** All of them belong to one desktop, as now: windows move from one to the other, profiles and the lock work everywhere.

**One chip draws everything.** That is the one with the built-in panel, and on a desktop computer one with a monitor. For a monitor on the other chip, the finished picture is copied over, and only the part that changed.

**That choice can be swapped.** Which way is the best is not known before it is measured. So one small function says who draws a monitor, and the rest of Bach may not count on one answer for all. Another way can then be tried without changing everything.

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
- **A chip's driver can hang deep inside the system.** Then no program can take the last picture off its monitors, not even the lock, whichever desktop you use. Nobody can use your session, because keyboard and mouse go to the lock. But that monitor can go on showing your mail until somebody switches it off. Today everything stands still when that happens, so you notice it. With two chips the rest goes on. So Bach's own lock screen tells you in words. Another lock program may not.
- **After such a hang you can go on working, but the next login may need a restart.** When you log out, the login screen may not come back, and then the computer has to be restarted.
- **Everything here was read and not tried yet.**

## What it means for remote desktops

Sessions that you use from another computer come later. This plan helps them. With one drawing chip it is clear who draws a screen that has no monitor at all. And the finished picture, which goes to the other chip here, is exactly what has to go to the other computer there.

## The steps

1. Bach learns to keep two chips apart. Nobody notices anything.
2. **All monitors light,** and an unused chip sleeps. The processor carries the pictures over. That costs some of its time.
3. The chip with the monitor copies the pictures itself. This is measured against step 2 and kept only if it is better.

After that the measurements say what comes next. Step 2 is good enough for a release when 95 of 100 refreshes show a new picture and none stands for longer than a tenth of a second, on monitors of up to 60 Hz. The goal is higher: nobody should be able to tell on which chip a monitor hangs.

## What is not decided

These come later, each after a discussion of its own. First a pointer that needs no drawing, and full-screen games straight to the monitor: both save work on every computer. Then letting a chip draw its own monitors, choosing the chip without a new login, graphics cards in a box outside, and docks that send pictures over USB.

## Five questions, and how they were settled

1. Is one drawing chip right, although KDE goes the other way? Yes, as the first step.
2. Is step 2 released before step 3 is done? Yes.
3. Does the setting take words such as `nvidia`? No, only the address of a chip, which `bachctl status` shows.
4. Are "95 of 100 refreshes show a new picture" and "no picture stands for longer than a tenth of a second" the right line? For the release, yes. It is not the goal.
5. When a monitor cannot be covered, does Bach's lock screen say so in words? Yes.
