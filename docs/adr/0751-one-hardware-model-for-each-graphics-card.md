# 0751: One hardware model for each graphics card

Status: Accepted. Step 1 of RFC 0059.

## Context

`Driver` in `bach-core` held one `Model`, and took each look at the monitors as the whole truth: a monitor that was not in it was gone. With two cards that is wrong twice. A look at one card says nothing about the monitors of the other, and the numbers of their sockets can be equal.

ADR 0011 rule 7 already says that each card has a hardware life of its own, under one layout for the whole desktop.

## Decision

1. **`Driver` holds a list of cards.** Each has a `Model` of its own, and with it all that is known or under way about that card alone: what was last seen on its sockets, its looks, its reset, its retries, its stalls, the errors that wait for an explanation, and whether the seat and the kernel have given it back.
2. **Everything above stays one:** which monitor is which, the places, the arrangement, profiles, the main screen, mirrors, sleep, and whether the screens are asked off.
3. **The desktop is made from what each card last saw.** A new look replaces only what the same card saw before. Nothing waits until all cards have answered.
4. **A monitor's socket is known by its card and its number** (`Socket`). Inside the model of one card the number is enough.
5. **When a look at one card changes what holds on another one, that one looks again.** Another profile can ask for another mode there, and the last monitor that can show a picture stays lit whichever card it hangs on. Only cards with a monitor are asked, and only when the settings in use changed or one of their monitors is to go dark or light up. The look probes no monitor, so it wakes nothing. A look that changes nothing asks nobody, so two cards cannot keep each other busy.
6. **What needs all cards waits for all.** Bach sleeps dark, and is certain of its screens at a lock, only when that is so on every card. The session counts as switched away only while every card is away.
7. **No card in the list is the first or the main one.** The order only makes the numbering of places predictable.
8. **The black box names the card** ("card 2: ...") when there is more than one. With one card its lines stay as they were.

## Consequences

- `bach --tty` still opens one card and gives `Driver` a list of one, so nothing changes for a person.
- The simulated tests run two cards with equal socket numbers, also with a card that never answers and in random order.
- A layout is remembered only while no look is under way on any card, so a card that does not answer delays that. ADR 0753 ends such a wait by taking the card as gone.
- Left out: a monitor whose cable moves from one card to the other before the first card has looked again. For that moment both seem to have it, so it gets a new place and does not find its windows again.
- `Driver` still calls each card and hears the answer in the same breath. Orders and answers that take their time come with ADR 0753.

## In plain words

Bach kept one book about "the graphics card" and everything plugged into it. Now it keeps one book for each card, and a shared one for the desktop. So news from one card no longer makes Bach forget the monitors of the other. You see nothing of it yet: Bach still opens only one card. It is the ground on which the next step lights the monitors of the second one.
