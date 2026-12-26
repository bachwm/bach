# 0027: One last question before Bach stops asking

Status: Accepted

## Context

ADR 0026 says: when the seat gives the display back and the kernel says it is not Bach's, Bach asks the kernel again, at most every tenth of a second, for at most two seconds, and then waits for the seat's next notice.

As built, the asking ended without a last question. Say the last regular question at 1.9 seconds got a "no" and the kernel gave ownership at 1.95 seconds. At 2 seconds Bach gave up without asking, and wrote that the kernel "still" says no. The same happened when Bach's loop was held up for a while between an early "no" and the end.

## Decision

This adds one point to ADR 0026 and changes nothing else in it.

- **When the two seconds are over, Bach asks the kernel one last time before it gives up.** That is on its first tick at or after the end, also when the question before it was less than a tenth of a second ago, and also when the tick comes late.
- **A yes then counts like any other yes.** A no ends the asking: Bach writes its second remark and waits for the seat's next notice. No new two seconds start.
- **A "taken away" notice or a stop still ends the asking at once**, with no last question.

## Consequences

- The two limits of ADR 0026 read: regular questions at most every tenth of a second during the two seconds, plus this one at the end. That is at most about twenty-one questions.
- One more test on the driver: ownership that arrives after the last regular question and before the end is taken up; after a "no" at the end nothing more is asked.

## In plain words

Bach asks "is the screen really mine?" a few times over two seconds. Until now it stopped after two seconds without asking once more. If the answer had turned to "yes" just before the end, Bach missed it. Now it asks one last time, and only then gives up.
