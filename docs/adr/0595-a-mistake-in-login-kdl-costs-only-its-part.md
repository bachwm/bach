# 0595: A mistake in `/etc/bach/login.kdl` costs only the part it stands in

Status: Accepted

## Context

The login needs settings of its own: which login program to start, whether the last name may be shown, the keyboard layout, the monitors. RFC 0055 puts them into `/etc/bach/login.kdl`, since nobody has logged in yet whose `config.kdl` Bach could read.

For `config.kdl` the rule is all or nothing: a file with a mistake is never used, and Bach goes on with the last settings that worked, of which it keeps a copy (ADR 0044). At the login that rule would be wrong. There is no person whose copy it could be, and the way back is worse: with the built-in settings, somebody who writes `layout "de"` and has a typing mistake in the block for a monitor cannot type their password any more, because the keys are American again.

## Decision

1. **`bach_config::login` reads the file.** It always gives settings, and beside them the list of mistakes, each with its line.
2. **A mistake costs only the part it stands in.** The parts are the `login` block, everything about the monitors together (`name` and `output`), and each other setting or block by itself. A part with a mistake is left out as if it were not there. A missing version line is a mistake that costs nothing else. Only a file that cannot be read as KDL at all, for example because a bracket is missing, is left out as a whole.
3. **The monitors are one part,** because their lines refer to each other: a mirror names another monitor, and a name stands for several. Half of them could mean something nobody wrote.
4. **In doubt no name is shown.** After any mistake in the `login` block, or when the file cannot be read, Bach neither shows who logged in last nor keeps it. That costs a person the typing of their name. The other way round, a mistake would show a name that somebody wanted hidden.
5. **The `login` block has three lines:** `program`, `contract` and `show-last-name`. `contract` can only be `"login 1"` and may be left out. `program "bach-login"` without arguments is the same as no line.
6. **The other settings are read by the code for `config.kdl`,** so they look and behave the same. The RFC named four. Three more come with them: `mouse`, which came later and holds the setting for a left hand, `name`, so that blocks copied from a person's file still mean the same monitors, and `lid-closed-panel`, because a laptop whose lid counts as closed by mistake would otherwise never show its login.
7. **Everything else is a mistake,** and Bach says what the file holds: a window manager, a terminal, a lock, X11 apps, profiles and the grace period belong to a session.
8. **It has a template,** `share/bach/templates/login.kdl`, under the rules of ADR 0580.

## Consequences

- Nobody reads the file yet. `bach-core --login` will, and `bachctl login check` will name its mistakes; both come next.
- Whether the file itself may be trusted, for example who may write it, is not for this reader. `bach-core --login` looks at that when it opens the file.
- A mistake inside the `keyboard` block still costs the layout, since it is the same part. A person can then use another console, or `Ctrl+Alt+Shift+Return` for the text login, which has the keys of the text console.
- No new dependency. Tests: each part with a mistake beside parts without one, every case in which no name may be shown, the settings that are refused, and the template.

## In plain words

The login screen has one settings file for the whole computer. It says for example which keyboard layout you type your password in, and whether the login shows who was here last.

If you make a mistake in it, Bach drops only the piece with the mistake and uses the rest. So a wrong number in the part about a monitor does not take away your German keyboard on the one screen where you have to type a password.

One thing is stricter: when Bach cannot tell what you wanted to say about names, it shows none.
