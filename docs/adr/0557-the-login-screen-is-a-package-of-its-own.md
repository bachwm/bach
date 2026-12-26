# 0557: The login screen is a package of its own

Status: Accepted. Builds step 7 of RFC 0054. Adds to 0552, 0553 and 0559.

## Context

Bach's login has two forms: a drawn screen and plain text. `sudo bachctl login setup gui` or `tui` makes one of them the login of a computer (ADR 0601). RFC 0054 settled that the drawn one is a package of its own, because it is for the whole computer and not only for people who use Bach.

A login that is in use can be broken by removing a package. greetd would then start a script that is not there any more, and no login would come up at the next start. `pacman` does not know this, since no package needs another there.

## Decision

**`bach-login` holds one program, and its licences.** It needs `bach` of the same version and release, because both programs speak with each other in words that hold only within one build. It needs greetd. The text login, the script that greetd starts and the PAM file are in `bach`. The folder in which the login keeps who logged in last is made by `login setup`.

**`bach-desktop` needs `bach-login`.** So one command, `sudo pacman -S bach-desktop`, brings all that a complete desktop has, and the login screen stays off until somebody turns it on.

**Installing turns nothing on.** Each of the two packages, `bach` and `bach-login`, prints one line that names the command.

**`bach` cannot be removed while its login is the login of the computer.** The hook of ADR 0553 already runs when `bach` goes. `bachctl may-go` now also looks at two files: the link that says which login manager comes, and greetd's settings. When the link leads to greetd and the settings name our script, it refuses and says how to turn on another login or turn this one off. It looks at nothing else. When one of the two cannot be read, nothing is removed.

**`bach-login` and greetd can be removed at any time.** Without `bach-login` the script shows the text login, as it does when the drawn one fails. Whoever removes greetd removes a login manager, as with any other, and the consoles are still there.

**The trial in the virtual computer has three more cases** (P.18, P.21 and P.23 of the RFC). `login` starts from a computer with a console and nothing else, and with `bach` alone. It wants `login setup` refused where it must be, with nothing changed. Then it sets up the text login without `bach-login`, installs the rest, and changes between the two forms, each time with a restart and a login. It removes `bach-login`, after which the text login must come by itself, and at last breaks that one too: the script must then wait for Enter, and greetd must not start it over and over. `from-gdm` and `from-sddm` do the changes on a computer with that login, and then bring it back in the way that `login setup` names in its warning: by hand.

## Consequences

- greetd that was turned off, but still runs until the next start, does not hold up the removal. After the next logout of that computer there may be no login on console 1 until it is restarted.
- Someone who wrote our script into greetd's settings by hand is protected as well.

## In plain words

Bach's login screen is now a package called `bach-login`. Installing it changes nothing. You turn it on with `sudo bachctl login setup gui`.

While Bach's login is on, `pacman` does not let you remove Bach, because you would have no login at the next start. It tells you how to turn on another one first.
