# 0652: Planted bugs once a night, one for each rule

Status: Accepted. Rule 1 is superseded by 0587.

Supersedes 0112, and in part 0017, 0024, 0103 and 0180.

## Context

Two checks break Bach on purpose and want a test to notice (ADR 0017, 0024). They are the only proof that the tests can fail, so they stay. But they have grown:

- The lists hold 888 entries for the model and 206 for the VM test. Many are variants of one rule, such as three ways to get the same comparison wrong.
- Both start after each merge as well (ADR 0180). A run for the model takes about two hours and holds one of the four runners that every pull request needs, and a newer merge drops the waiting one more often than not. On the night of this record two such runs held two of the four runners, and a pull request with all its tests passed waited for a runner for its last job, which takes seconds.
- To choose the bugs of one merge for the VM test there are a script, a job and 400 lines with their tests.
- The nightly VM run was red on four of the last five nights on which it ended. Its message did not say whether a bug was missed or the machine had not finished.

## Decision

1. **Both run every night and by hand from Actions, always with the whole list.** Nothing starts them after a merge or on a pull request.
2. **The lists hold one entry for each rule.** A rule is something that Bach promises, such as "a mode that failed is tried again later". It is not each condition in the code that keeps the promise. So a test can lose one of several ways to notice a broken promise without a red night. That loss is wanted: a list with every condition takes hours each night and an edit at every change of the code. A new entry is added only when none covers the rule. A pull request that takes one out names the entry that covers the same rule, or says that the behaviour itself is gone. An entry never goes because it is red.
3. **Every entry about the lock, the guard, the login, a sleep, a sandbox or an app that floods Bach stays,** also when it is a variant.
4. **A red run says which kind it is.** "Not noticed" means that a test lost its teeth: it stays open until somebody knows why. "Without an answer" means that the run for this bug ended in another way, such as by its time limit, and says nothing about the tests. The check goes on with the next entry after either. A program that a run leaves behind gets no rule of its own. Such a run is without an answer, so the night is red in any case, and what the entries behind it said counts once they were run again. Before, the first run without an answer ended the check for the model, and nobody saw that every entry behind it was skipped: from pull request 368 to 402 that was so after entry 367.

## Considered

- **Only the changed files' bugs after each merge, for both lists.** It keeps the code for choosing, and the runners are still busy in the hour when most merges come.
- **Dropping the check.** Then nobody learns that a test passes whatever Bach does.

## Consequences

- A test that lost its teeth is noticed the next morning.
- The runners are free during the day.
- The list for the model went from 888 entries to 438 and the one for the VM test from 207 to 185. RFC 0058 had guessed about 300 and about 80. Every entry goes back in when somebody finds that its promise has no other. Decision 3 keeps the rest: 93 entries of the first list and about 85 of the second are about the lock, the login and sleep alone.

## In plain words

To see whether our tests work, a check breaks Bach on purpose, once for each entry of two lists, and looks whether a test complains. It did that after every merge and blocked the machines that all other work waits for. Now it does it once a night, with one break for each rule instead of several. All breaks that have to do with the lock, the login and other security stay.
