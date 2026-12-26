# 0388: The guard counts and waits, and Bach keeps the count

Status: Accepted

## Context

The checker of ADR 0387 looks at one password and ends. RFC 0055 puts the guard above it: a process that lives as long as the session is locked, takes passwords from the lock program, counts the wrong ones, makes the person wait, and tells Bach to open. `contracts.md` already fixes the words between the guard and a lock program (`guarded 1`). Open were the words between the guard and Bach, what happens to the count when the guard itself dies, and which clock the waits use.

The RFC asks that no way around the waits exists: not by killing the guard or the lock program, not by closing the lid, and not by cutting off a check before its answer.

## Decision

1. **`bach-guard --lock` is the guard.** Its line to Bach is its standard input: a socket that keeps messages apart. That needs no number of a handle in a variable and so no `unsafe` code. It keeps a copy that no other program inherits and puts nothing in its place, so neither a checker nor a module of PAM ever holds it. It ends when that line closes, and ends its checker first.
2. **The words of that line.** Both ends come from the same build, so it is no contract for others and carries no version.

   | Word | From | Meaning |
   |---|---|---|
   | `here` | Guard | It has started. Always the first message |
   | `lock LOCK SLEEP [NOTE]` | Bach | The number of this lock, the number of the last sleep, and the note of the guard before. Always Bach's first message, and only once |
   | `program N` | Bach | A new line to lock program N comes with it. The line to the program before closes |
   | `sleeps SLEEP` | Bach | The machine sleeps or slept. End what is being checked; SLEEP is the new number |
   | `note NOTE` | Guard | Keep this, and give it to the next guard under the same lock |
   | `yes password LOCK SLEEP` | Guard | The password was right |
   | `broken N WHY` | Guard | Program N broke the contract and has lost its line |
   | `well` | Guard | Every 5 seconds |

   The guard ends with a failure when Bach says anything else.
3. **The note holds the count.** It says how many passwords were wrong, until when the wait lasts, and whether a check runs. The guard sends it before it starts a check, already counted as wrong, and again after the answer. A guard that is told of a check nobody finished sends a new note at once, with the end of the wait that follows, so the next guard waits only what is left of that. A message that was sent stays readable after its sender has died, so the count cannot get lost with the guard. When the note cannot be sent, the check does not start and the guard ends. Bach passes the note on unread. With an opening it is thrown away.
4. **A try counts as wrong from its start until a yes takes it back.** A no, a checker that crashed, one that said two things, one that was cut off after 30 seconds or by a sleep, one whose answer is seen only after those 30 seconds, and a computer that cannot check at all: each keeps its place in the count, and the wait follows.
5. **The waits** are 2 seconds after each of the first four wrong tries, 30 seconds from the fifth on and 5 minutes from the twentieth on. They begin when the check has ended. A new guard waits what is left. When the one before died during a check, it waits the whole time from its own start. The clock is the kernel's boot clock, which goes on during sleep and which nobody can set.
6. **A password counts only after `ask`, and only once.** What comes at another time is thrown away unread and unanswered, also when it is right. So before each `ask` that ends a wait, and before the first word to a new program, the guard throws away all that already lies in the line.
   **A sleep makes everything sent before it worth nothing.** With `sleeps` the guard throws away what lies in the line, and asks a program that stays once more. Otherwise a password that was sent just before the lid closed would be checked after the wake-up and open the session for whoever opens the lid.
7. **One checker at a time.** The next `ask` comes only after the one before has ended. Its texts are passed on while it runs, since a module may say "touch your key". Its answer is judged when it has ended (ADR 0387 rule 3). Everything Bach has said by then is heard first, so an answer that comes together with the news of a sleep counts as wrong.
8. **After a yes the guard waits 3 seconds for Bach to open.** Bach may not open: another console is shown, or a sleep came in between. Then the guard asks for a password again. The try is not counted.
9. **A lock program that breaks the contract loses its line at once,** and Bach hears why, never with what it sent. That covers an unknown word, a wrong form, more than 1,024 bytes, more than 100 messages in a second, and a program that does not read. Ending it is Bach's work.
10. **The password stays in one place in the guard,** in memory that is not written to the swap space. Where the system does not allow a program to keep any memory out of it, the guard says so on its error output and works all the same: refusing would lock the person out for good, and the modules of PAM hold the password in ordinary memory anyway. It is wiped as soon as it was handed to the checker, and before each new message.
11. **`typing` and `empty` are taken and not used yet.** They belong to the finger, which comes last. `finger on` is never said.

## Consequences

- Nothing starts the guard yet. The next step teaches `bach-core` to do so and to open on its word.
- Bach has to read all that a guard said before it starts the next one, and to give the note back. Otherwise a guard that dies would be a way around the waits.
- A guard that cannot start the checker says `unable` for each try, and those count as well.
- The checker is started from the guard's own file, `/proc/self/exe`, so it is the same build also when the file on the disk was replaced meanwhile. Of the environment it gets the language and nothing else.
- When a checker cannot be ended because the kernel holds it, the guard never asks again. `Ctrl+Alt+Shift+Return` does not help then, `bachctl lock take` does. No such case is known for a password.
- Tests: the rules alone with a clock of their own, 21 wrong tries among them (L.33), and 300 random orders of tries, answers, sleeps, new programs and new guards, in which no check may start before the wait of the one before is over and no yes may open for another sleep; the loop with stand-in checkers that say yes twice, crash after a yes, hang, flood or say nothing (L.11, L.28); lock programs that break the contract in each way; what a checker can see; and the real program from both ends. 17 mistakes were built into it on purpose; the tests noticed all that change what a lock program, Bach or an attacker would see.

## In plain words

This is the part that stands between you and a guesser. It takes a password from the lock screen, has it checked, and says to Bach "open" only for a clean yes. After a wrong one you wait 2 seconds, after the fifth in a row 30 seconds, and after the twentieth 5 minutes. Killing programs, closing the lid or restarting the lock screen does not shorten a wait and does not give a free guess, because Bach writes the count down before each password is looked at. It is written and tested on its own. Bach does not use it yet; that is the next step.
