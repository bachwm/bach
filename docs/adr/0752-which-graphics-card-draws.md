# 0752: Which graphics card draws

Status: Accepted. First part of step 2 of RFC 0059.

## Context

Bach drives one graphics card. It took the one that the computer's firmware started with, otherwise the first in order. On a desktop computer that can be the chip inside the processor, on which no monitor hangs. And nobody could choose another card.

RFC 0059 lights the monitors of all cards, and one card draws for all of them. So which one it is has to follow a rule that is known, that a person can overrule, and that can be replaced by another one when the numbers ask for it. On laptops where the second chip shows what the first one drew, other desktops reach only half of the pictures. Both ways have to be measured with one build.

## Decision

1. **One pure function in `bach-model` puts the cards in order** (`who_draws`). It knows what hangs on each card, which one the computer started with and which one the person named. The first card that Bach can open is used. The order is:
   1. the card that the setting names,
   2. the card on which a built-in panel is connected, also when the lid is closed,
   3. a card with a monitor, and among several the one that the computer started with,
   4. the others, that one first again, then by name.
2. **What hangs on a card is read from `/sys/class/drm`.** That opens no card and wakes none. A socket whose state is unknown counts as empty.
3. **The setting is `drawing-card` in `config.kdl`**, with the address of the card on its bus, or `auto`. The numbers in `/dev/dri` can change from one start to the next, the address does not. The setting counts from the next start of Bach. A card that is not there is passed over. Safe mode and the login screen do not read it.
4. **The choice is made when Bach takes a card,** and not again while it has one. A monitor that is plugged in later moves nothing.
5. **`bachctl status` names the address of the card in use, and each other card** with whether a monitor is detected on it. It also says when the card of the setting was passed over.
6. **Who draws will be asked for each screen.** Nothing outside the drawing may count on one answer for all screens. This is INV-16 in the roadmap. While one card is open there is only one answer, so the function gives an order of cards; the next parts of step 2 ask it for a screen.

## Consequences

- Until the next parts of step 2 are there, the card that is chosen is also the only one whose monitors light. On a laptop with two chips, `drawing-card` can light the outer monitors instead of the built-in one.
- On a computer with one card nothing changes.
- Left out for now: waiting for a card whose driver loads late. Today Bach takes the first card that is there, and it did so before.

## In plain words

Some computers have two graphics chips. Bach now picks the one that the laptop's own screen hangs on, otherwise one that has a monitor at all. You can name the other one in the settings. For now only the monitors of that chip light up. Soon all of them will, and then the setting says which chip does the drawing.
