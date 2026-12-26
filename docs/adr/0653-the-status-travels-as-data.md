# 0653: The status travels as data, and its sentences are made in one place

Status: Accepted. Supersedes in part 0401 (point 8, for the status alone), 0452 (points 9 and 10, and in point 8 that a file which Bach could not use at its start counts in an open session although nobody could be asked), 0454 (the number of the others in point 1), and 0550 and 0551 (that both builds are named, for a Bach whose status cannot be read). `bach-control` stays as it is.

## Context

RFC 0058, step 5. `bachctl status` got finished English sentences from Bach. `bachctl doctor` and `bachctl lock check` then took these sentences apart again, looking for words such as "would fail". So a better wording in the compositor could break a check of the lock in another program, and no compiler could see it.

## Decision

1. **A crate `bach-status` holds the status: its types and its sentences.** Bach fills the types. `bachctl` makes the text from them. The text for people stays as it was, but for two words, which stand under the consequences. The crate has no I/O and knows neither Smithay nor the model.
2. **On the socket the status is one line of JSON**, and after it the line `end of status` as before. `status` and `lock check` answer like this. It is private between Bach and `bachctl`. Other programs have `bach-control`, which stays apart: it is a promise to others and must not change with our types, and it must not wake a watcher for numbers that change with every frame.
3. **`serde` and `serde_json` write and read it.** They are new for the compositor, though `serde` was already there through `zbus`. Bach only writes with them. It never reads JSON that somebody sent through them, so nothing from outside reaches this code. A writer of our own would be some hundred lines more, and a second list of all fields that can go wrong.
4. **`bachctl` takes a status whole or not at all.** It writes what it read out again and compares. A missing field, an unknown one or a word that it does not know makes the whole answer unreadable.
5. **There is no number for the version of this format.** After an update the Bach of before runs until the next login. When its status looks different, `bachctl` says that this Bach is of another version, and to save the work, leave Bach and start it again. The doctor and `lock check` then say "not known" and never "fine".
6. **The doctor asks the fields, never the words.** `bach-status` also gives the text as lines, and each line knows what it is about (`About`) and whether it is a trouble. The doctor judges by these and by the fields, and shows the sentence as it is. So no name of an app and no argument of a lock program can look like a trouble or like a cure, and point 10 of ADR 0452, which put such names in backquotes for that reason, is needed for people only. One rule goes for this: a file of Bach's own that could not be used when Bach started was known by a phrase in the reason. What Bach found of it is now treated like everything else that it found, and the one advice for all of them names the new login as well.

RFC 0058 wanted the JSON of `bach-control` as the only form. Point 2 says why that is not done: about twenty numbers and reasons that only we show would become a promise to everybody.

## Consequences

- One library in the compositor makes the compiler unable to tell the type of an empty list in some tests. They now ask whether the list is empty.
- `bachctl status` of a new build shows nothing of an old Bach that still runs, where it showed its text before. The advice stands there instead.
- For the same reason nothing names the version of such an old Bach any more. The advice is the same whichever version it is. Where the status can be read and only the versions differ, `bachctl` and the doctor name both as before.
- An answer stays under the 64 KiB of ADR 0047. Of the apps that keep the screens on, Bach sends at most nine for each list, with the letters that are shown. So a crowd of them cannot make the status too long to be read. The text names eight as before, and then says "others" where it said how many.
- When Bach has given up on the window manager and its starter is gone too, the word `degraded:` stands once in that line and no longer twice.
- When the session is open and Bach could not be asked anew, a file that it could not use at its start is told as "not checked, may be repaired by now", although only a new login repairs it. So the doctor does not promise then that Bach's own lock takes the place of a missing program: it says that this is not known. While the session is locked, everything that Bach found counts as before.
- A new field needs a place in one type and one sentence beside it.
- Tests: each field in turn is taken away and the status must be unreadable; a status with everything in it comes back the same; a Bach of another version is never called fine.

## In plain words

`bachctl status` tells you in plain sentences how Bach is doing. Bach itself used to write these sentences, and our checking tool read them like a person would, looking for certain words. Now Bach sends plain facts, and one place turns them into sentences.

You see the same text as before. One thing is different: after an update, until you log out and in again, `bachctl status` asks you to restart Bach, because the old Bach still speaks the old way.
