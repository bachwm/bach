# 0260: How big X11 apps are

Status: Accepted

## Context

A scale of 1.5 on a 4K monitor means that everything there is drawn 1.5 times as big. Wayland apps are told this number for each monitor. X11 has no such number: an X11 app draws in pixels, and `xwayland-satellite` decides how its pixels become a window on Bach's desktop. Many X11 apps, Chrome and those made with GTK or Qt among them, read a text size that is meant for the whole X11 screen and draw bigger by it. Very old ones, such as `xterm` with its default font, draw the same pixels whatever they are told.

Before this, `xwayland-satellite` told all X11 apps the smallest scale of the monitors, and turned a window's pixels into desktop units by the scale of the monitor the window was on. With one monitor that is right. With a 4K monitor at 1.5 beside a 1920x1080 one at 1, apps drew for scale 1, and a window on the 4K monitor was then a third too small to read, sharp but tiny. Moving a window to the other monitor changed its size, and a menu could open in the wrong place.

## Options considered

- **The smallest scale for all, as before.** Everything is tiny on the 4K monitor. Rejected.
- **Each window by the scale of its monitor, and the apps told so.** X11 has one text size for all monitors, so apps cannot follow. Rejected.
- **The largest scale for all.** Apps draw for the finest monitor. There each of their pixels is one pixel of the screen, so they are sharp. On the other monitor the picture is made smaller, which keeps it readable and at the right size. Very old apps, which ignore the text size, are a third too small at 1.5, on every monitor. Chosen as the default.
- **No scale at all.** Every X11 app draws for scale 1 and Bach makes the picture bigger. Every app, the very old ones too, has the right size on every monitor, and all of them are a little blurry where the scale is not 1. Kept as a setting.

The last one was the first plan. Pictures of both decided for the third as the default.

## Decision

1. **All X11 windows share one scale: the largest of the monitors that are there.** `xwayland-satellite` tells apps the text size for it, and turns every window's pixels into desktop units by it, whichever monitor the window is on. So a window keeps its size and its menus their places when it moves to another monitor. X11 cannot count further than 32,767 pixels, so when the monitors side by side would need more, the shared scale is made smaller until they fit, also below 1. The text size that apps are told follows it there too.
2. **X11 apps see the monitors laid out in that scale.** Each monitor is as large as its pixels times the shared scale over its own scale, so the one with the largest scale has exactly its own pixels. It stands where the monitor beside it ends, so that two monitors that touch share no column of pixels and leave none out, whatever is rounded. A monitor that it meets only at a corner has no say in that. When a monitor touches two others that end a pixel apart after rounding, one column may be left out, and none is shared. A turned monitor is turned for X11 apps too. All of them are laid out anew whenever a monitor comes, goes or changes. A window that fills such a monitor counts as fullscreen, and a fullscreen window as large as its monitor has exactly the pixels that X11 apps are told the monitor has, whatever is rounded, from the moment it is on that monitor.
3. **A monitor's scale is measured,** from its mode and its size on Bach's desktop, and rounded to 1/120, which is how finely Wayland says a scale. That is known before any window opens. What a window is told, and the whole number of `wl_output`, count only where no monitor was ever measured. What a monitor says counts once it has said all of it, which Wayland marks with `done`: a new mode is never measured against an old size, and a new monitor is no part of the X11 desktop before its first `done`.
4. **When the shared scale changes,** because a monitor comes, goes or gets another scale, every open window and menu keeps its size on Bach's desktop, and a menu its place beside its window. That size is remembered as Bach gave it and not worked out from the pixels, so it comes back to the unit however often the scale changes. The app is told the size and the place in pixels that this now is. Where a window listens for the pointer, and the picture of the pointer, follow at once and not with the app's next picture. While no monitor is there, the scale stays as it was, and so it does until the next one is measured.
5. **The pointer keeps its size over X11 windows.** Its picture and the spot in it that points are divided by the shared scale. A picture whose size `xwayland-satellite` cannot know, because it does not lie in shared memory, stays as it is; `Xwayland` sends none.
6. **An X11 window with a shape of its own listens for the pointer in that shape at every scale.** The rectangles of the shape are divided by the shared scale, and rounded so that no part of it is lost.
7. **The setting `x11-apps` in `config.kdl` chooses between the two looks:** `x11-apps sharp`, which is the default, and `x11-apps right-size`, which makes the shared scale 1. Bach hands the choice to the program as `XWLS_ONE_SIZE`, `0` or `1`, when it starts it. A change in the file counts from the program's next start, and Bach says so when the program runs. When the change is taken back before that, Bach says that the apps keep the look they have. The program goes on running between X11 apps, so that is usually the next login.
8. **All of this is the sixth patch of Bach's own build** (`vendor/xwayland-satellite/06-one-scale.patch`, ADR 0257). The installed `xwayland-satellite` keeps its own behaviour and does not know the setting. When Bach has only that one and the file names a look, Bach says that the setting does nothing with it.

## Consequences

- With one monitor nothing changes in "sharp", except for the pointer and the windows with a shape.
- On a monitor with a smaller scale than the largest, X11 apps are drawn bigger than needed and made smaller. Text there is a little softer than that of a Wayland app.
- A fullscreen game sees such a monitor with more pixels than it has, for example 2880x1620 for one of 1920x1080 beside a 4K one at 1.5, and draws that many. On the monitor with the largest scale it sees exactly the pixels that are there.
- A desktop wider or higher than 32,767 pixels in the largest scale, for example three monitors of 3840 pixels at 1 and one at 3, shows X11 apps at a smaller scale than its finest monitor, and there they are a little blurry.
- When the only monitor with the largest scale goes, X11 apps are told the smaller text size. An app that reads it only at its start looks right again once it is started again.
- GTK's file dialog opens larger than usual the first time in "sharp" at a scale like 1.5, because GTK counts the text size twice for the first size of that dialog. It does the same on any X11 screen with such a text size, and it remembers the size it is given afterwards.
- A menu stays with its window. Before this, a menu that reached over to another monitor was moved for the X11 app by the distance between the two monitors, although it was drawn in the right place.
- Tests in the patch: the layout and the size of the monitors, turned ones, ones that touch at a side or a corner, desktops too wide for X11 and other modes among them; the measured scale and its rounding; a monitor that is told in parts, and one that comes back after all were gone; windows, menus and fullscreen when the scale changes; the pointer's size, for a mouse and for a drawing tablet; windows with a shape; and two with a real `Xwayland`. Tests in Bach: the setting's words, what the program is started with before and after a change, and what is said with the installed program.
- Tried by hand in both looks on two imaginary monitors, 3840x2160 at 1.5 and 1920x1080 at 1: Chrome with its menus and with dragging across the monitors, `xterm`, and draw.io with drawing, menus and moving between the monitors. That is no test in the repository.

## In plain words

Older apps draw in plain pixels and do not know that your 4K monitor shows everything 1.5 times as big. Until now they came out too small there, next to a normal monitor. Now they all draw for the finest monitor you have. On it they are sharp and as big as they should be. On the other monitor Bach shows the same picture made smaller, so it is as big as it should be there too. Only very old programs such as `xterm`, which never listen to any size, stay a third too small; for those you can write `x11-apps right-size` in the settings, which makes every older app exactly the right size, but a little blurry.
