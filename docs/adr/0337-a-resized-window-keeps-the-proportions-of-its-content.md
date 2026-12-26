# 0337: A resized window keeps the proportions of its content

Status: Accepted

## Context

ADR 0330 let a window that gets another size glide there with its new picture stretched to the frame of the moment. It said that the text would be a little squeezed for some hundredths of a second, and that this could be looked at again once Bach can copy pictures.

It shows as content that is distorted while windows move, and as blinking. Frames filmed on two imaginary screens show why. A terminal that grows from half a screen to a whole one draws its new picture before the round is shown. From that moment its new picture, 1906 wide, was squeezed into the old frame, 946 wide: half as wide as it should be, at once, and then pulled wide again during the motion. When it shrinks, the same happens the other way around.

Closing windows (ADR 0332) have since brought what was missing: Bach keeps the pieces of each window's last frame on each screen, and can join them into one picture.

## Options considered

- **Stretch the new picture.** This is what looks wrong.
- **Fade from the old picture to the new one, both stretched to the frame**, as Hyprland does. The text is still squeezed, now twice.
- **Show each picture at its own size, cut where the frame ends, and fade from the old one to the new one.** Chosen. Nothing in the window changes its proportions.

## Decision

1. **Bach copies what a window looks like when it is asked for another size**, before the app can hear the request. The copy is one texture made of the pieces of the window's last frame, without its border, shadow, blur and menus. There is at most one for each window and renderer. It counts once in the room that Bach allows its copies (ADR 0332), also while a window that closed still shows it, and is dropped once the window has its new size. No copy is made while windows do not glide, nor while the person drags a window. A copy ends with the motion it was made for, also when the app still owes an answer to a later size, and it is dropped when the app picks a size that nobody asked for: that size is shown at once (ADR 0330 rule 5).
2. **Until the round is shown, the window looks exactly as before.** Its old picture lies in its old frame, whatever the app has drawn since.
3. **During the motion each picture has its own size**, starts at the top left corner of the frame, and is cut where the frame ends, the new one also where the window ends in it, so that nothing is drawn twice. The old picture fades out over the new one in the first half of the time that the pace gives. Where the new picture does not reach, to the right of it and below it, the old one stays until the frame has passed. When one of the two is wider and the other one higher, neither reaches the corner to the right and below: there the last row or column of the old picture is drawn on.
   **An old picture that can be seen through does not fade.** Two see-through pictures over each other cover more than either of them, so the window would turn darker and lighter again. It gives way to the new one at once where that reaches, when the motion starts. Bach knows that a picture cannot be seen through from its format or from what the app says about it.
4. **A picture is made bigger only where the frame is bigger than both**, which happens when a spring overshoots or when there is no old picture: then both are scaled up just enough to fill the frame.
5. **Without a copy** the window shows its new picture alone, by the same rules. This is so when the last frame did not show the window at that size, when an app already draws into the memory that the copy would read, when there is no room, when the graphics card refuses, or when its driver restarted and took the copy with it. While a late app goes on drawing at its old size, the copy is made anew from each picture that is shown, so that it is never older than what was on the screen; when that one cannot be read any more, the copy is let go. Nothing waits for a copy, and a frame never fails for one. A copy shows nothing from outside the part of a picture that an app names (ADR 0241 rule 8): where it is finer than that part, it is made from the part with one more row of its own edge around it, which is freed at once. A copy that cannot be made yet is tried again in the next turn, for at most a second after the size was asked. An app that answers later than a second is shown without one, whenever the round itself is shown, since what it looked like then may be long gone.
6. **A window that is asked again on its way** gets a new copy of all that is seen of it at that moment: the new picture, what the old one still adds beside it, and the fade as far as it has come. It is as large as both. The window shows that until the next round is shown, and fades from it. When the app has not answered by then, the window shows its live picture again, and Bach copies that one instead. When it cannot be made, the first copy goes on. A window that is asked again after a round it did not answer, and that stands still, gets a new copy too, because its app may have drawn something else since.
7. **Windows that open and close are still scaled as a whole** (ADR 0331, 0332). They keep their proportions. A window that is moved, or gets another size, while it still opens goes on growing from the scale it is seen at, and shows its pictures by the rules above, inside the scaled frame. Once it has opened, it is a window like any other.
8. **A window none of whose named part lies on its picture is the whole picture** until a picture holds that part. This says what rule 1 of ADR 0336 left open.
9. **A resized window covers what lies behind it** where its pictures cannot be seen through, so that no blur is made there (ADR 0295 rule 4). The blur that an app asked for behind itself (ADR 0296) goes with the old picture: it stays where it was while that is shown alone, and beside the new picture as long as the old one is seen there. The parts kept for it that make one rectangle together become one, and more than 256 are none, as in ADR 0296 rule 5. Before that limit counts, parts that have no width or no height of their own, and are seen only because their two edges are rounded apart, are left out: losing such a column or row of pixels until the round is shown is better than losing the whole blur. A blur that the window manager asked for is not kept, because it covers the window's frame at every size. While that one takes the place of what the app asked for, the app's parts are kept all the same, and count again when it goes.
10. **What an app's picture shows through a copy counts as shown** (ADR 0413 rule 3), where the copy itself is drawn, and only while the app has given no other picture since. The part that fades out over the new picture, and the edge drawn on into a corner, count for nothing.

This replaces the choice of ADR 0330 to stretch the new picture, and in its rule 6 the sentence about the parts of a stretched window: they are now placed together on the pixels of the picture's own size. Rule 5 there, that a window stays in its old frame until its round is shown, now also holds for what is in the frame.

## Consequences

- Each new size costs one more drawing of the window into a texture, and a texture as large as the window for as long as it takes, about a third of a second. An app that misses the round (200 ms) and goes on drawing at its old size costs one such drawing for each picture it shows, until it answers or its second is over: at most about 48 at 60 pictures a second. An enlarged part of a picture also needs a texture for its edge while the copy is made, inside the same limit of room.
- What an app draws between the request and the round, at most a few tenths of a second as a rule, is not seen until the round is shown.
- A terminal that can be seen through changes to its new lines in one frame, at the start of the motion.
- An app that puts its content in the middle, or at the right, shows that content jump during the fade, because its two pictures differ there. The top left corner stands still, which is where most apps begin.
- An app that draws a shadow of its own outside its window loses it while the window changes size.
- Tests: pixel tests with pictures that have a line in them, which must keep its place and width in every frame, for growing, for shrinking, without a copy, for a window asked again on its way, for one that can be seen through, and for one that gets narrower and higher; and rules in `bach-model` for when a copy is wanted, kept and dropped.

## In plain words

When a window changed its size, Bach used to squeeze or pull its new picture into the frame while that frame was still moving, so for a moment text looked too narrow or too wide. Now nothing is squeezed. The window's edge moves, the content keeps its size and is simply cut off at the edge, and the old content fades gently into the new. A see-through window changes to its new content at once, because a fade would make it darker for a moment.
