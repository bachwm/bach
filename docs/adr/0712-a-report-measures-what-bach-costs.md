# 0712: A report measures what Bach costs

Status: Accepted. Adds to 0704.

## Context

Somebody whose Bach is slow, or warms up the laptop, can send the report of ADR 0704. It says what is set up and what Bach wrote down, but not how much processor, graphics card and memory Bach uses. `scripts/measure.py` reads that, but it is not installed with Bach.

## Decision

1. **`bachctl doctor report` has a part "Performance".** It counts for 5 seconds:
   - how much of one processor core Bach and those of its helpers that run take,
   - how busy Bach keeps each part of the graphics card, where 100 % is a part that never rests and units of the same kind count as one part,
   - how busy the whole computer is.

   It also says how much memory these programs and Bach's pictures on the card hold, how much the computer has left, and how often in the last hour of the log Bach left effects out because frames came late.
2. **Everything is read from `/proc` and the log.** Bach is asked nothing new and does no extra work for it.
3. **`bachctl doctor` does not measure,** so it does not take longer than before.
4. **There are only numbers, no verdict.** What is much depends on the monitors, the card and on what moves at that moment.
5. **Only our own programs and Xwayland are named,** from a fixed list, so ADR 0704 still holds.
6. **In a terminal a bar shows how far the measuring is.** It goes to the error output, so it is never in a report that is written into a file. It moves only twice a second, because Bach has to draw each step and would measure itself doing so.

## Consequences

- The numbers show the moment of the report. The issue's template asks to run it while Bach is slow.
- What the driver does not tell stays "not known", such as the card's use with NVIDIA's own driver. The same holds when Bach's files in `/proc` cannot be read, and for the effects when the log is not surely the one of the Bach that runs.
- Two cards with the same driver are counted together, and a connection to the card that Bach opens during the 5 seconds counts only for the memory.
- Nothing is played for the measurement, such as moving windows. `scripts/compare.py` does that.

## In plain words

The report for the developers now also says how much of the processor, the graphics card and the memory Bach uses. For that it watches Bach for five seconds, and a bar shows how far it is. If Bach feels slow, make the report while it does.
