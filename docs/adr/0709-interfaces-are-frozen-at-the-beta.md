# 0709: Interfaces are frozen at the beta

Status: Accepted. Supersedes in part 0012 (rule 2: when older versions of the settings file are read), 0403 (rule 8) and the versions section of RFC 0056.

## Context

Bach is in public alpha. The pages promised that every version of `config.kdl` stays readable, already during the alpha, and called the control socket stable. They counted the six months for an old version of an interface from release 1.0.

The first people outside have only begun to use Bach. What they report may show that a setting, a command or an answer has the wrong name or form. A promise given now would keep such mistakes for good, or be broken.

## Decision

1. **During the public alpha nothing is promised.** Settings, key actions, commands, answers and protocols can change with any release. The changelog names each change that a person has to act on.
2. **The beta freezes them.** What `docs/interfaces.md` calls stable is promised from the first beta release on, and the beta is the oldest version that the promise covers.
3. **The six months** for an old version of a stable interface count from the beta on, not from 1.0.
4. **"Stable" on the page says what will be promised.** During the alpha it means that a change is avoided where it can be.

## Consequences

- The tests that compare the page with the program stay.
- Before the beta, the names are looked through once more. The page then also says what is promised of `wm.kdl`, the other settings files and `bach-wm msg`, and a test reads what earlier releases took.
- Which version number the beta gets is open.

## In plain words

Bach is still being tried out, so the names of settings and commands can change when people find problems with them. The changelog says what to edit. With the beta the names are fixed, and from then on an update does not break your setup.
