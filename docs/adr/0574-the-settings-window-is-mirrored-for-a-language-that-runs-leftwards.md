# 0574: The settings window is mirrored for a language that runs leftwards

Status: Accepted

## Context

ADR 0573 gave Bach's own programs a Hebrew font and text that runs from right to left, and began with the lock screen, where nearly everything stands in the middle. The settings window has titles, rows, lists and buttons that lead from left to right. A person who reads Hebrew expects them the other way around. The picture of the monitors must not follow: it shows where they stand on the desk.

## Decision

1. **The window is laid out once and mirrored at the end.** `plan.rs` works out every place as for English. Where a shape or a spot to click is written down, its place is counted from the other edge when the language runs leftwards. Both go through one function each, so what is seen and what can be clicked stay together. Two layouts side by side would drift apart.
2. **What stands for a real direction is not mirrored:** the picture of the monitors, and the four buttons that move one. "Left" stays the button on the left.
3. **An arrow key goes where it points.** In a mirrored window Left goes on and Right goes back. Tab keeps its order, which is the order of reading. For the monitors in the picture both follow where these stand, in every language, and no longer the order in which they were plugged in. While a name is typed, the arrows go by the direction of the name, not of the window.
4. **The caret stands where the next letter comes.** `bach-look` says the place of the caret after any letter (`Face::caret`), because after a Hebrew letter that is on its left. This holds in every language, so a Hebrew name typed in an English window is right too.
5. **A list of names keeps its order.** `Texts::list` puts each name in a piece of its own, so that a list that starts with "Dell" still begins on the right in a Hebrew window.
6. **The entry in the launcher** has Hebrew lines as well (ADR 0572).

## Consequences

- A new part of the window is mirrored without a thought. One that shows a real direction has to say so, with `as_it_is`.
- Between a Latin and a Hebrew word in one name the caret has two places that are both right. It stands beside the letter that was typed last.
- In a name that mixes both, an arrow key follows the order of typing, so inside the other language's word the caret moves against the arrow.
- Tests: the places of lists, monitors and move buttons in both directions, the caret in both kinds of window and name, the arrows, and that every Hebrew text finds room in both layouts.

## In plain words

On a Hebrew system the window for the screens is now in Hebrew and leads from right to left. The picture of your monitors stays as they stand on the desk, and "Left" still means left.
