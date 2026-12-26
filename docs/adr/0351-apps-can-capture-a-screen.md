# 0351: Apps can capture a screen

Status: Accepted

## Context

OBS and every other recorder on Wayland ask a desktop portal for a screen, and the portal's backend asks the compositor. Bach offered no protocol for that, so OBS showed nothing. ADR 0240 gave `bachctl` a screenshot of its own and left capture by apps for later, with the question of who may capture.

There are three protocols in use: `wlr-screencopy`, which is no longer developed, Hyprland's own, and `ext-image-copy-capture-v1`, which is the common one now. `xdg-desktop-portal-wlr` speaks the last one from 0.8 on, for screens and for windows. Smithay has code for it, but a client can end the compositor through it (a second session for one pointer panics), it has no limits, and Bach's rules on hidden windows and locks have no place there.

## Decision

1. Bach offers `ext_output_image_capture_source_manager_v1` and `ext_image_copy_capture_manager_v1`, with `--tty` only, in code of its own (`wayland/capture.rs`). A screen can be captured; a single window not yet. Bach writes no portal backend of its own: `xdg-desktop-portal-wlr` 0.8 or later is the one to install.
2. Any app of the person that comes from no sandbox may capture, without a question from Bach, as with the other powerful globals (ADR 0172). Such an app can already read the person's files and memory. An app from a sandbox such as Flatpak does not see the two globals and has to go through the portal, which asks the person which screen to share. `bachctl status` says which screens are captured now, and the black box records when that changes, without the app's name. Each screen counts as captured for one second after its last capture, so that a single short capture is recorded too, and one that repeats many times a second does not fill the black box.
3. An app gets the screen as Bach draws it, at the size and turn the monitor gets it in, not a copy of the buffer sent to the monitor. Right after a screen's frame Bach draws the same list of pictures once more into the app's buffer. So the pointer can be in the capture or not, as the app asks, and what may not be seen is left out:
   - A window that the window manager hides from capture (ADR 0210) is a black rectangle, with its menus and all its parts, also while it closes. What the person drags is left out while such a window is shown. While such a window is shown on any screen and a screen is captured, blurs show the wallpaper instead of what lies behind, so that no colour of the hidden window shines through, also behind a window that is closing.
   - While the session is locked a capture is black, on every screen, whatever the lock program shows.
4. A capture is drawn onto the app's buffer: memory (`wl_shm`) always, a picture of the graphics card (`linux-dmabuf`) while the card draws and can both draw and read its format. An app's picture of the card is drawn onto only once nothing reads or writes it any more, which Bach asks without waiting; until then the capture waits for a later frame. Bach tells the app `ready` only when the card has finished. It never waits for the card (ADR 0111): it looks at a fence from a timer, and a capture that takes longer than a screen's frame may take is `failed`. A capture that ended meanwhile, because its screen went, its app took it back or its buffer is gone, is thrown away and nothing is written into the app's memory. A capture that reads a picture an app drew with the card makes the frames after it wait as long as a screen's frame that reads one (ADR 0245).
   The time told with a capture is the screen's next refresh, counted from its last one as the kernel dated it, which is when the monitor is due to show the same picture. Bach does not hold `ready` back until the kernel says so: a recorder would then get each picture one refresh later, and a frame that the card refuses would end the recording, since `xdg-desktop-portal-wlr` gives up at the first failed capture. When no refresh is known, or the last was over a second ago, it is the time of drawing.
5. A captured screen in memory is copied into the app's file by `wayland/filled.rs`, row by row. That needs one `unsafe` block, after the offset, the stride, the rows and the length of the file were checked. It is the third file in `bach-core` with `unsafe` code. Smithay guards the write against a file that the app makes shorter meanwhile.
6. A session belongs to one lit screen. When that screen goes, is switched off or is mirrored, the session is told `stopped` and its open capture fails. It never goes on with another monitor, also not with one that gets the same place. When the screen gets another mode, or the card starts or stops drawing, the session is told the new sizes and formats, and a capture into a buffer that no longer fits fails with `buffer_constraints`, so that the app makes a new one.
7. A capture of the pointer alone is answered with a session that stops at once. No recorder in use needs it, and the pointer can be asked for as part of the screen.
8. An app may hold at most 32 captures, sessions and sources together (ADR 0120). With one frame of a screen at most four captures are drawn, the oldest first; the rest wait for the next frame. An app that breaks a rule of the protocol is let go with the protocol's error.

9. While a screen is captured and the session is not locked, Bach does not switch the screens off for idling, and idle tools hear that the person is there, as while an app shows a film (ADR 0170). Otherwise a recording nobody types into would end by itself after ten minutes.

## Consequences

- OBS can record and share a screen once `xdg-desktop-portal-wlr` is installed; `share/xdg-desktop-portal/bach-portals.conf` names it for Bach's sessions (ADR 0265). So can browsers.
- Drawing a captured screen twice costs the card up to twice the work while someone captures, and nothing otherwise. A capture into memory of a 4K screen copies 33 MB on Bach's main loop, some milliseconds each time; the graphics card's pictures need no copy, and OBS uses those.
- Every captured frame is told as changed as a whole.
- A recording ends when its screen is unplugged, is switched off or the computer goes to sleep, and has to be started again.
- Place numbers that Bach draws on an empty desktop are in the recording, as on the screen.
- Whole windows can be captured with the same code later, once Bach lists its windows to such tools.
- The VM test records with `cargo xtask wayland-capture`: with the CPU, with the card into memory and into a picture of the card, over a lock (black only) and over the unplugging of the screen (told once). Three planted bugs check that it notices.

## In plain words

Recorders such as OBS can now get the picture of a screen from Bach. Bach draws the screen a second time, straight into the recorder's own picture, instead of handing over what the monitor got. That way it can leave things out: a window you marked as private is a black box in the recording, and a locked session is black.

Programs you installed normally can record without a question from Bach. Programs in a sandbox, such as Flatpak apps, have to ask through the desktop's sharing dialog, where you pick the screen. When you unplug the monitor being recorded, the recording ends; Bach never quietly goes on with a different one. While something records, the screens do not switch off by themselves.
