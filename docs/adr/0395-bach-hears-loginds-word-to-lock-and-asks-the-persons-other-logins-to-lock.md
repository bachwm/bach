# 0395: Bach hears logind's word to lock, and asks the person's other logins to lock

Status: Accepted

## Context

logind, the system service that knows who is logged in, passes on requests to lock. `loginctl lock-session` sends one, and so does a closed lid when the machine's owner chose `HandleLidSwitchDocked=lock`. Bach heard none of them. It also told nobody that it is locked. Programs ask logind for that: one that opens USB sticks by itself, for example, can wait while the session is locked.

A second desktop or a text console of the same person on another console stays open when Bach locks. Whoever sits down at the machine presses Ctrl+Alt+F3 and is in. RFC 0055 wants Bach to ask that login to lock too, and to name one that does not say that it is locked.

## Decision

1. **logind's `Lock` locks,** as `bachctl lock` does, in front and behind another console. Without a `lock` block it is refused, and Bach says why, at most once a minute.
2. **logind's `Unlock` opens nothing.** Bach says so, at most once a minute. The way back from a broken lock program is `bachctl lock take`, which stays locked.
3. **Bach tells logind whether the session is locked** (`SetLockedHint`), from the moment of the lock and not only once it is shown, also when another program holds the lock. RFC 0055 wanted it only once the lock is shown. But who listens wants to know that nobody sits there, and from the first moment on no key reaches an app. What says that the desktop is out of sight is the answer of `bachctl lock`, which waits for that. Bach tells it again when logind is started anew.
4. **When Bach locks while it has the display, it asks logind to lock the person's other logins.** These are the ones of the same person that sit at a screen of this machine: a login over the network has no such seat and is left alone, so that a lock at the desk does not stop the work somebody does from afar. This narrows RFC 0055, which said "every other session". Behind another console Bach asks nobody, so that two of them cannot go on locking each other.
5. **Bach looks 3 seconds after its lock, and then once a minute until the session is open again,** which of them do not say that they are locked. `bachctl status` names them by their console. A text console is always among them, since it has no lock. A login that logind lists and says nothing else about is named too, since nobody knows that it is locked. What was found stays there after the opening, because that is when a person can read it, and until the next lock.
6. **At most 16 other logins are asked and looked at.** Under one lock, one that got no answer goes before new ones when Bach tries again, and one that comes after 16 were asked waits for the next lock. Whether one can be asked, logind decides: a person may lock their own logins.
7. **This has a thread and connections of its own** (`backend/logins.rs`), apart from the thread that hears about sleep. A logind that answers slowly about logins cannot hold up the notice of a sleep. The main loop leaves its wishes in a small shared place, where a newer one takes the place of the older, and never waits. A wish stays there until it is carried out: when logind refuses it, answers too late or is started anew in between, Bach says so once and tries again after 1 second, then 2, up to every minute, and goes on with the other wishes meanwhile. A new lock and an opening start this count anew. Each other login is asked until logind has answered, and then not again under that lock: one that was missed because logind went away in between is asked through the next logind. When only the answer got lost, a login can hear the word twice. That is better than not at all. At most 16 logins are asked under one lock, however often Bach tries. Opening the session takes back what was not done yet, also in the middle of it, so that no other login is locked for a lock that is over.
8. **Only logind is believed,** by the rules of ADR 0019: by its name on the bus at that time, and only about the login that Bach's own process is in. Bach does not take the person's desktop for its own when logind knows no login for that process: then it asks and hears nothing, and says so.

## Consequences

- A desktop that does not listen to logind stays open. Bach can only say so.
- Two Bachs of the same person on two consoles lock together: the one in front asks, the one behind locks and asks nobody.
- When Bach ends while the session is locked and its console lives on, logind goes on saying "locked" until the next desktop there says otherwise. Bach does not wait at its end for logind's answer.
- Without logind nothing of this happens, and `bachctl status` says already that a sleep does not wait for the lock (ADR 0394).
- Tests: with a private message bus and a made-up logind, that only its word for Bach's own login counts, that a new logind is told again, who is asked and who is left out, the limit of 16, one that does not know Bach, one that refuses the word, one that goes in the middle of an answer, one that carries a word out without saying so, one that goes right after its word to lock, one that has only just come, one that answers only after the session is open again, and a login that cannot be read; the rule of front and back and the times of the looks (`wayland/life/elsewhere.rs`); the lock itself, with and without a `lock` block (`wayland/by_itself.rs`). In the VM test `--unused` a stand-in logind says `Lock` and then `Unlock`, must be told of each lock and opening, and must be asked to lock the other login once for each lock; `bachctl status` must name that login. Two planted bugs: one leaves `Lock` unheard, one asks no other login.

## In plain words

`loginctl lock-session` now locks Bach, and `loginctl unlock-session` does not open it: only your password does. Bach also tells the system when it is locked, so that other programs can take care.

If you are logged in a second time on another console, say on Ctrl+Alt+F3, Bach asks that one to lock as well. It cannot force it. So `bachctl status` tells you which of your other logins did not say that they are locked, and you know what to close.
