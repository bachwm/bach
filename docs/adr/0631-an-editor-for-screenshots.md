# 0631: The screenshot tool draws on its pictures itself

Status: Accepted, partly superseded by 0632 (rule 2: there are more tools now, and widths)

## Context

"Edit" on the card of `bach-screenshot` opened `swappy` (ADR 0630), another program with another look. Something very simple of our own, in Bach's look, should follow once the tool works with `swappy`. Two mockups showed the editor on the screen itself (A) and in a window of its own (B).

## Decision

1. **One draws where the picture stands.** "Edit" brings back the dimmed screen from which the picture was taken, with the picture bright at its place and in its real size. This one was taken.
2. **Five tools and four colours, no more:** arrow, box, pen, text and blur, on the keys A, B, P, T and X; red, yellow, green and white, on 1 to 4. Ctrl+Z takes the last thing back. There are no layers, sizes, cropping or settings.
3. **The tools stand in a bar below the picture,** above it when there is no room below, and over its lower edge when there is none on either side. Each button shows its key. In Hebrew the bar is mirrored.
4. **Enter or "Done" saves the drawn picture as a second file,** named like the first with `_drawn`, and copies it. The first file is never changed. The card then comes back for the new picture. When nothing was drawn, nothing is saved, and when everything is taken back later, the first file counts again and no third one is made.
5. **Escape or the cross goes back to the card and drops what was drawn since.** While one types, Escape drops only the text and Enter keeps it. The right button drops what is being drawn.
6. **A drawing can be continued.** "Edit" on the card of a drawn picture shows its pieces again, to add to or to take back.
7. **What is blurred is gone from the new file.** An ordinary blur or mosaic can often be undone when one knows the font, and a large digit stays readable under any of them. So ours only looks like a blur: it is a grey mist that is always the same and takes nothing from the picture. It hides what was drawn below it too. The first file still has everything.
8. **While one draws no other picture can be taken.** The key Print does nothing then, as while one picks. When the monitor goes or gets another size meanwhile, the drawing is saved.
9. **`swappy` is no longer needed,** and the packages no longer name it.

## Considered

- **A window of its own.** Other windows stay usable meanwhile, but a big picture has to be shown smaller, and it takes a tile.
- **A black bar instead of a blur.** Just as safe, but the picture looks censored.
- **A blur made of the colours of the picture.** It fits in better. But any colour that comes from the hidden part says something about it, and a large letter can still be seen.
- **Keeping `swappy` as a choice.** The file is there, so anyone can open it with any program.

## Consequences

- While the card is shown the program keeps the picture of the whole monitor, about 33 MB for a 4K one. While one draws on the whole of such a monitor it holds up to about 230 MB, counting the pictures it hands to Bach. All of it goes with the card.
- A held key does not repeat while one types.
- Tests: each piece alone, in part and as a whole; the board with its undo; the bar in both directions; and the whole program against Bach's real server with drawing, text, undo, a second start, a scaled monitor and one that changes its size.

## In plain words

Click "Edit" on the card and draw right on the picture: an arrow, a box, a line, a few words, or a blur over what nobody should read. Press Enter and the picture with the drawing is saved beside the first one and already copied.
