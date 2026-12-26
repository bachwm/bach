# 0442: The window manager draws the labels of the overview on a thread of its own

Status: Accepted

## Context

Since ADR 0441 Bach can hang small pictures of the window manager beside the cards and on the windows of an overview, and can draw a frame and round corners. `bach-wm` has to make those pictures: the number and the name of each workspace, and the icon and the name of the app on each window, as in the mockup of the overview.

Until now `bach-wm` drew nothing. It had no fonts, no icons and no surface.

## Options considered

- **The icons.** The bar's plug-in already finds the icon of an app, of the program that runs in a terminal and of the site a browser shows (ADR 0437, 0438). **A second copy of that code in `bach-wm`** would soon know other apps than the bar. Rejected. **A crate that both use**: chosen, `bach-signs`.
- **The letters.** `bach-look` sets text in Manrope for Bach's own lock screen and settings window. The labels use it, so all of Bach's own programs look alike.
- **Where the pictures are made. In the loop that answers Bach's rounds:** reading an icon can take a while, on a slow disk even long, and Bach lets a window manager go that answers a round too late. Rejected. **In a program of its own:** it could fall over alone, but would need a way to hear every change, and a second connection to Bach that only the window manager may have. Rejected for now. **On a thread of `bach-wm`** that gets the newest list of labels and hangs each picture by itself. Chosen. The round never waits for it.
- **When a label is made and goes. With each opening and closing:** the labels would come late each time. Rejected. **Made once and kept until the window or the workspace goes:** chosen. The next overview shows them from its first frame.

## Decision

1. **What a label says.**
   - On a window: the icon and the name of the app, and its title when the window is seen more than 190 units wide. Up to 118 units only the icon stays. A text that is too long ends with "…". A title that the font has too few letters for, such as a Hebrew one, is left out.
   - Above a card: the number in a box, and the name that the workspace was given, without the icons that a bar's naming puts there, or else the name of its layout. A workspace without a window is called "New workspace".
   - The window with the keyboard and the workspace in view are the bright ones.
2. **Look.** Every card has round corners of 11 units. A scrolling workspace has a frame of 2 units, white when its screen shows it and grey otherwise.
3. **The model** (`tags.rs`) says what is to be labelled, only while an overview is seen. `labels.rs` in `bach-wm` keeps one surface for each label, `labels/drawing.rs` draws and knows no Wayland, `labels/painter.rs` is the thread. It draws only what changed.
4. **At most 128 labels**, a quarter of them kept for the cards when there are more windows than fit. The workspace in view and its windows come first. Bach lets a program go that holds too many surfaces or pictures, and allows fewer when it may open only few files itself (ADR 0120). So Bach tells the window manager how many labels it takes, each with a second picture while the first is replaced: `label_room`, a new event in version 2 of `bach-wm-v1`. That is 12 where Bach may open 1,024 files. A Bach of version 1 says nothing, and `bach-wm` then makes no labels.
5. **Icons and what runs in a terminal** are looked for again when an overview opens and when a label changes, the icons at most every 2 seconds, so an icon that a person adds shows in the next overview.
6. **Nothing depends on it.** Without a font, a thread or shared memory there are no labels, and the overview works as before.

## Consequences

- `bach-wm-v1` is at version 2, its first new version, because a window manager that does not know an event cannot be sent it. A window manager built for version 1 binds that and hears nothing new.
- New crate `bach-signs`: `icons.rs`, `shape.rs`, `sign.rs`, `inside.rs` and `known.rs` moved there from `bach-map` as they were, and `ink.rs` is the part of its drawing that puts an icon into a picture. `bach-map` uses it.
- `bach-wm` gets `bach-look`, `bach-signs`, `tiny-skia` and `wayland-protocols` as dependencies, listed in `architecture/dependencies.toml`.
- The icons in the overview do not know the `icons` that a person wrote into the bar's own settings, because those belong to waybar. The files in `~/.config/bach/icons` count for both.
- A release build ends as a whole when any thread of it panics, so an icon file on which the library `resvg` panics would end `bach-wm`. Bach then starts it again and every window is where it was (ADR 0198, 0238). Every shipped icon is read by a test; a file that a person adds is the one risk left, and it is taken.
- A named pipe called `names.json` among the icons no longer holds up who reads them: the file is opened without waiting and only read when it is a plain file. That was promised in the review of ADR 0438.

## In plain words

Someone has to write the paper tags for the photos on the wall. The window manager now has a helper who does only that, at a small desk of its own. The window manager hands over a list, "2 is called mail, this one is Firefox", and goes on with its work. The helper writes only the tags that changed and pins them up. If the helper takes long, the photos move all the same.
