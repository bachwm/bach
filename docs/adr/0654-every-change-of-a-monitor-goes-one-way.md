# 0654: Every change of a monitor goes one way

Status: Accepted. Supersedes in part 0144 and 0176.

## Context

RFC 0058, step 6. Three ways lead to a change of a monitor while Bach runs: `bachctl output` (ADR 0144), screen tools such as `wlr-randr` (ADR 0176), and programs on `bach-control` such as the settings window (ADR 0403). Each found the monitor, checked the setting and recorded the change in code of its own. The check for two monitors with one name stood there three times, with two texts, and only programs were also refused a mirror of such a monitor.

## Decision

1. **Each way only translates its words into wishes.** A wish is a place and a setting. A mirror names the copied monitor by the name that the monitor itself has.
2. **`Driver::would_change` checks a whole list of wishes, and `Driver::change` records it.** Both take all of the list or nothing. A screen tool's `test` stops after the check. The answer to a list with a mistake is one refusal, with the number of its wish for programs. When several wishes are wrong, any of them may be the one that is named.
3. **The rules are the same for all.** So `bachctl output WHO mirror NAME` is refused too when two monitors are called NAME, as it already was for programs. Before, Bach copied the one with the lower place.
4. **Every change is told in the log and in the black box with who made it:** `bachctl`, `a screen tool` or `a program`.
5. **A profile is not such a change.** It brings settings that Bach read and checked already, and it replaces the arrangement in place of laying something over it. It keeps its own way in, and shares the trial, as before (ADR 0561).

## Consequences

- A new check, or a new kind of setting, is written once.
- A review of who can change a monitor reads one function.

## In plain words

You can change a monitor with `bachctl`, with a tool like `wlr-randr`, or in the settings window. Until now each of these had its own code that checked whether the change is allowed.

Now there is one check for all three. For you two things change. Bach's log now also says when `bachctl` changed something. And `bachctl output 3 mirror NAME` is refused when two monitors are called NAME, because Bach cannot know which of them you mean. Before, it chose one.
