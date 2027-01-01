# 0734: The settings window has a page for the drawing tablet

Status: Accepted, partly superseded by 0735 (rules 1 and 4: the page turns the tablet over the socket and writes no file)

## Context

Where a drawing tablet draws is chosen on the screens with `bach-tablet` (ADR 0732). For which hand it lies, and what its buttons press, stands in `config.kdl` (ADR 0733). Nothing shows which tablet Bach sees or where its pen draws now, and `bach-tablet` is found only by a person who knows its name.

The most common trouble with a tablet is that Linux takes it for a mouse. Then Bach has no tablet, and nothing says so.

## Decision

1. **The settings window has a fourth page, "Pen tablet".** It shows the tablet in its proportions, its name and its size, says where the pen draws, and has a button that starts `bach-tablet`. A switch changes `left-handed`.
2. **The page chooses no area itself.** That is done on the screens, where the person sees what lies there.
3. **It is always in the list,** also when no tablet is plugged in. It then says that a tablet that is plugged in, but not shown, is one that Linux does not know as a tablet.
4. **Bach is the truth for the tablet and its drawing area,** the file for the hand, as on the other pages (ADR 0715, rule 3). A click changes one value in the block `tablet` and nothing else in the file. A missing line goes to the top of the block, and a missing block to the end of the file.
5. **The page only says where the buttons get their keys.** Setting them up there would need Bach to tell the window which button was pressed, and a way to record a shortcut.
6. **A Bach that is older than the window** tells nothing about tablets (ADR 0731). After an update the page then says that one has to log out once, not that there is no tablet.

## Considered

- **A page that comes and goes with the tablet.** A person whose tablet is not found would search for it in vain.
- **A small picture of the screens on which the area is drawn.** It would be a second picker, with less to see than the first.

## Consequences

- `crates/bach-settings/src/tablet.rs` reads and changes the file and starts `bach-tablet`, which it looks for in its `PATH`. Where that program is missing or fails, the last line of the page says so. `bach-config` finds and changes a value inside a block.
- In the narrow window the names of the pages are drawn a little smaller, so that four of them fit beside the list of profiles in each language.
- Left out: whether the pen feels pressure, which is known only once it comes near; how many buttons the tablet has; a picture for each of several tablets, which are named together.
- **Tests.** The page fits in three languages on both boards, with a Bach that tells nothing, without a tablet, with one and with two. The whole program, against Bach's Wayland server, changes `left-handed` in the file and says that the picker is missing.

## In plain words

The settings window has a fourth page: Pen tablet. It shows which drawing tablet Bach sees and where its pen draws, and one button lets you choose another place right on your screens. If you draw with the left hand and have turned the tablet round, you switch that on here.

If your tablet is plugged in and does not show, the page tells you that Linux does not know it as a tablet.
