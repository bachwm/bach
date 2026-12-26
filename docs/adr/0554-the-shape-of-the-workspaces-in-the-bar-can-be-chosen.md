# 0554: The shape of the workspaces in the bar can be chosen

Status: Accepted. Builds step 6 of RFC 0054 and adds to 0436.

## Context

The workspaces that `bach-map` draws in Waybar take their colours, font and icons from the person's own settings (ADR 0436, 0438). Their shape is fixed: how round the boxes are, how far apart, how high, how big the icons are and how thick the edge. They should fit the style of any bar.

Whoever wants them also has to know the path of the plug-in, and write it into a file of their own that no update can put right.

## Options considered

- **The rules of `style.css`**, such as `border-radius` for a class of the plug-in. GTK gives a plug-in no way to read most of these values, and a theme's rule for `*` would change the boxes without being asked to. Rejected.
- **Named values in `style.css`**, as for the colours. GTK's named values can only be colours. Rejected.
- **Settings of the module**, beside `shows` and `icons`. Chosen.

## Decision

1. **Five settings of the module, numbers in the units of the bar.** Only with `"shows": "workspaces"`; the map has none of them.

   | Setting | From | To | Without it |
   |---|---|---|---|
   | `radius`, of the corners of a box | 0 | 50 | 8 |
   | `spacing`, between two boxes | 0 | 50 | 6 |
   | `icon-size` | 8 | 64 | 16 |
   | `height`, of a box | 16 | 100 | 8 less than the bar, from 16 to 30 |
   | `edge`, the thickness of the line around the box in focus | 0 | 8 | 1.5 |

2. **The rest follows from them.** A tile of a row has half the radius of its box. It gets wider with its icon, so that the shape of the row stays. The frame of a row is as thick as the edge, from 1 to 2, stands inside it and is never gone, because it says what is on the screen. So the line around a box takes at most a quarter of the box's height above and below, whatever `edge` says.
3. **What was written down counts before what looks best.** A `height` higher than the bar makes the bar higher. An icon that is higher than its box is drawn as high as the box allows.
4. **A value that makes no sense is left out with a line in Waybar's log,** which names the setting, what it can be and what was written. The usual value counts for it, and the other settings count as written.
5. **`/usr/share/bach/waybar/widget.jsonc` describes the module.** It holds the path of the plug-in and every setting, switched off, with its usual value; a test compares these with the program. A person adds the file to the list `include` of their own settings and `cffi/bach-workspaces` to one of the lists of modules. Waybar lets a value of the person's own file win over an included one. The path of the file, the name of the module and the names of the settings are stable.
6. **`packaging/arch/widget/try.sh FOLDER` shows it in Arch's own Waybar.** It installs the package, starts Waybar in a sway without a screen, with a file that has an `include` and modules already and with a stand-in for `bach-wm`, and looks at the pictures: without settings and with the usual ones written down they are the same, each setting changes something, values without sense change nothing and are named in the log, and the other modules stay. It is run by hand, as `try.sh` is.

## Consequences

- Without settings the picture is the same as before, down to each point.
- A new setting of the module goes into `widget.jsonc` and is a promise from then on.
- It stays a widget for horizontal bars.

## In plain words

The workspace buttons in the bar can now be made square or rounder, closer together or further apart, higher or lower, with bigger icons and a thicker edge. Whoever writes nothing sees no difference. To put the buttons into your own bar you add one ready file and one name to Waybar's settings. When you write a value that cannot be, the bar still comes up, and its log says what was wrong.
