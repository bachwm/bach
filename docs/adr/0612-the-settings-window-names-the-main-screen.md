# 0612: The settings window names the main screen

Status: Accepted, the size of the wide window in rule 6 superseded by 0715

## Context

Any program can name the main screen over `bach-control 1` (ADR 0611). RFC 0057 leaves the settings window to a step of its own, after pictures. Pictures settled the look.

## Decision

1. **The selected monitor gets a last line, "Main screen",** as wide as all the others together, because it also says what a main screen is for: "When you unplug a screen, its workspaces move to the main one." In one column there is no room for that, and the line says which screen is the main one instead. When the settings file names this monitor, the line says that, as every other line does.
2. **Its button "Make main" is there whenever naming this monitor would change something.** So it is there for every monitor that is not the main one, and for one that only stands in or was never chosen: that one says "This one, for now". A monitor that was chosen says "This one" and has no button.
3. **The line is there only when there is a choice:** with two or more screens on the desktop, for a monitor that is one of them, and when Bach tells of a main screen, which an older one does not.
4. **The picture marks the main screen with the word "Main" in its corner,** unless the screen is drawn too small for it beside its name.
5. **It asks as every change does.** When nothing else is on trial, the question is "Use Dell S3221QS as the main screen?" and says what that means, and with a saved profile in use, that Keep saves it there, or with one of the settings file, that it ends when the file is saved or Bach starts anew (ADR 0484 rule 3). Together with other changes or a switch of the profile it is one more word in their list.
6. **The window is 78 units higher,** 1100 by 792 and 620 by 1026 in place of the sizes in ADR 0481 rule 4. It has that size also when the line is not there, so that nothing jumps when another monitor is selected or plugged in.

## Considered

- **A mark to click in the picture.** Nobody would find it, and the picture is for dragging.
- **A list of all monitors in one field, outside the selected one.** Everything else below the picture belongs to the selected monitor.
- **A window that grows with the line.** A window that is tiled cannot, and one that floats would jump at each click on a monitor that has no line.

## Consequences

- Nothing in Bach changes.
- With one monitor the window has an empty strip at its bottom.
- On a screen lower than 792 units the window is drawn a little smaller than before.
- Tests: the line, the mark and the question in three languages on both boards, and the whole program against Bach's server with the keyboard alone and a stand-in for the socket. The VM test opens the window on one screen, where the line is not there.

## In plain words

Click a monitor in the settings window and then "Make main". The window asks whether to keep it, like for any other change. The picture shows which monitor is the main one. If it says "This one, for now", nobody chose it or your favourite is unplugged, and you can still choose this one.
