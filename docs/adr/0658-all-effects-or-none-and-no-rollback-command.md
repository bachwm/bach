# 0658: All effects or none, and no rollback command

Status: Accepted, partly superseded by 0711 (rules 1 and 2: animations stay unless the settings say otherwise). Supersedes in part 0149, 0294, 0297 and 0330.

## Context

RFC 0058, step 11, looks for features that cost more code and more rare cases than they give. Both go.

When the graphics card is late, Bach leaves effects out in up to four steps: animations, real blur, all blur, shadows and glows (ADR 0294, 0295, 0297, 0330). It counts for each step whether the last seconds drew it, which of them came back last, and whether a step has anything to give at the moment. Nobody has ever noticed on which step Bach stands.

`bachctl config rollback` brings back the settings before the last good ones (ADR 0149). A file with a mistake never takes effect, and the copy of the last settings that worked is there for a start with a broken file. So the command helps only after a good change that somebody does not like, and an editor undoes that as well. It needs a second copy in the file of the copies, the same two in memory, a swap, and a stamp on everything that is read, so that a save from before a rollback is not taken after it.

## Decision

1. **All effects go together, and all come back together.** After two heavy seconds in a row in which effects were drawn, Bach draws no animations, blurs, shadows and glows. After 10 calm seconds it draws all of them again. When that is too much again, the pause doubles, up to 320 seconds, until a whole calm minute with effects. What counts as late, heavy and calm stays as in ADR 0294. Only the minute is simpler: its 60 calm seconds need not be in a row any more, because on a quiet desktop Bach seldom draws for a minute without a break. Seconds without frames or without effects do not count, and a heavy second starts the minute over.
2. **`bachctl status` says `effects: degraded: animations, blurs, shadows and glows are left out until the graphics card keeps up again`,** or nothing.
3. **While a screen is captured and hidden windows are shown on it, a blur never shows what lies behind a window,** as before. That rule stands by itself and has nothing to do with a late card.
4. **`bachctl config rollback` goes,** and with it the source `rolled back` in the status and in the state.
5. **Bach keeps one copy of the settings that worked.** The file of the copy gets a new format. A copy that an older Bach wrote is not read, and the first start with a good file writes a new one.
6. **`bachctl config reload` stays** as it is.

## Consequences

- A card that is a little too slow for everything shows no shadows, where it might have managed those.
- After the update Bach has no copy until the first start with a good file. A start with a broken file before that uses the built-in settings, which Bach says.
- The VM test asks `config reload` with an unchanged file and wants Bach to say that it read it. The planted bug of the rollback goes.

## In plain words

When the graphics card has too much to do, Bach now switches all the pretty things off at once and switches them on again when there is room. Before, it gave them up one after another, which was a lot of counting that nobody could see.

The command that went back to the settings before the last change is gone. A broken settings file still does no harm: Bach goes on with what it has, and at a start it uses the last settings that worked.
