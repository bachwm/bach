# 0702: The overview has keys that a person can choose

Status: Accepted

## Context

Inside the overview the keys were fixed (ADR 0440): arrows, Enter and Escape. Every letter began a search at once (ADR 0443). So nobody could go from window to window with `h` `j` `k` `l`, or begin a search with `/`, as in vim. The two wishes exclude each other: a letter either types or does something.

## Options considered

- **When letters type.** **A setting of its own that says how a search begins** can contradict the keys that are bound. Rejected. **The keys decide:** as soon as one key that would type a letter has an action in the overview, a search waits for its own key. Chosen, because no combination is wrong.
- **Where the keys stand.** **A block of a new kind** would need its own rules and errors. Rejected. **`mode "overview"`,** written like every mode: chosen. It is no mode that one goes to, so it needs no way back.
- **What ends the typing.** In vim, Enter ends it, and a second Enter would then go to the window. Mostly one window is left, and the second Enter would be in the way. Rejected. **Enter goes to the window, Escape ends the typing and keeps what was found:** chosen.

## Decision

1. `mode "overview"` in `wm.kdl` adds keys to those that the overview has by itself, replaces them, or takes them away with `unbind`. Every action can stand there. The keys with Ctrl, Alt or Super of the current mode go on working in the overview (ADR 0440), and a key bound here comes before them. `mode "overview"` as an action is refused with a hint to `overview`.
2. While no letter, digit, sign or space without Ctrl, Alt or Super is bound there, everything stays as in ADR 0443. Otherwise letters do what they are bound to, and the others do nothing, until a search begins.
3. The new action `search` begins an empty search, also when another one stands. From outside it opens the overview first. While a search is typed, the bound letters type.
4. Escape ends the typing. What was found stays lit, and a search that found nothing is forgotten. The next Escape closes the overview.
5. `search next` and `search previous` go through what was found, as the arrows do.
6. The field at the top is not drawn before a search begins, and loses its bright edge when the typing ends. It still holds the keyboard, so no letter reaches an app.

## Consequences

- A mode that somebody already called `overview` is now read as the keys of the overview, and a key that went to it is refused with a message.
- A key is matched by the sign it has in the active layout (ADR 0196). Letters work in a Russian or Hebrew layout too, but `/` does not where that key has another sign. The template says so.
- Bach needs nothing new: input waits for the round after a bound key (ADR 0196), so a letter typed right after `/` already belongs to the search.

## In plain words

Think of a remote control with letters on it. Until now every letter was for writing a name. Now you can say that `h` `j` `k` `l` are arrows and `/` is the button "now I write". Press it, and the same letters write again until you press Escape or Enter. If you give the letters no job, nothing changes for you.
