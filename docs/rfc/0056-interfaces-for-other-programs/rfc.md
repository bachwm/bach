# RFC 0056: Interfaces for other programs

## Status

Accepted on December 23, 2026. All four steps of the plan are built (ADR 0400 to 0403). Its aim: every tool of Bach must be replaceable by someone else's program, which need not work with other compositors, through an interface of good quality. That is a socket with JSON, with six months for old versions, counted from the beta (ADR 0709), with a public alpha before that. Monitors can still be changed while the session is locked, as today.

Each step of the plan gets its own ADR (0400 to 0409 are set aside). It builds on ADR 0047 and 0105 (the `bachctl` socket), ADR 0143 to 0145 (changes on trial and kept), ADR 0148 (which settings a monitor has), ADR 0172 (sandboxed apps) and ADR 0274 (how `bach-wm` lets programs watch it). [RFC 0055](../0055-lock-screen-and-login-manager/rfc.md) keeps the contracts for lock and login programs.

## Summary

1. **A rule:** a tool of Bach's gets nothing from Bach that a replacement cannot get.
2. **A page of interfaces** that says for each one what it promises.
3. **A control interface, `bach-control`,** on the socket `bachctl` uses: a version line, requests in words, answers in JSON, and a way to hear about changes.
4. **One set of rules for versions,** for every interface that is Bach's own.

## Problem statement

- The tools are programs of their own and `bach-core` does not need them. But what they rely on is written down only in ADRs and code.
- The window manager protocol gains requests and events while its version stays 1, and a window manager must come from the same build as Bach (ADR 0238, 0254).
- `bachctl`'s socket answers one request with text for people, and its form is declared unstable (ADR 0047, 0105). A settings window would have to read sentences.
- `wlr-output-management` cannot say that a monitor mirrors another, that a change is on trial and for how long, that it is to be kept, or where a value comes from.

## Goals

- G1. An outsider can write a settings window from the documentation alone, with everything ours can do.
- G2. What is marked stable keeps working with a newer Bach, by the rules under Versions.
- G3. No program can make Bach wait, or make it hold more than a fixed amount.
- G4. A version that does not fit is refused before anything changes, and never keeps the session from being locked.

## Non-goals

- Compatibility of our tools with other compositors, or of `bach-wm-v1` with River (ADR 0190).
- Protection from programs that run as the person.
- Devices such as pen tablets. They join as new parts of the state once Bach supports them.
- Moving the setup of the login session (ADR 0264, 0265, 0275) out of `bach-wm`, and the first stable version of `bach-wm-v1`. Both follow this RFC, each with a design of its own.
- Publishing. The licence was chosen later (ADR 0540).

## Existing implementations and prior art

- **niri** has a socket named in `NIRI_SOCKET`, with one line of JSON for each request and answer, and a stream of events that begins with the whole state. It promises that fields are not renamed or removed, that new ones appear, and that text for people is not stable ([niri: IPC](https://niri-wm.github.io/niri/IPC.html)).
- **`bach-wm msg watch`** (ADR 0274) sends the whole state after a change, one line at a time, and the next only after the reader took the last. This RFC takes that over.

## Proposed design

### The rule

A tool of ours may use only what the page of interfaces lists. When it needs more, the interface is documented and built first. The tools are `bach-wm`, `bach-lock`, `bach-login` and the settings window.

`bachctl` is part of Bach: it ships with it and may use requests of its own. These are the one-line requests of ADR 0105, among them handing over the window manager's connection (ADR 0205) and screenshots (ADR 0240), which both pass an open file along.

The contents of `bach-wm`'s own socket and files belong to `bach-wm`. Another window manager need not offer them, so no other tool of Bach's may depend on them, except programs made for `bach-wm`, such as `bach-wm-autoname`.

**A contract is chosen by its name and version, never by the name of the program that speaks it.** So the lock contract with Bach's guard (RFC 0055) is open to any program the settings name for it, with the same connections and the same recovery from a hang as `bach-lock`. A lock program that speaks only the standard Wayland protocol stays a separate choice.

### The page of interfaces

`docs/interfaces.md` lists each interface with one of three words:

- **stable:** the rules under Versions hold;
- **changing:** documented, but works only with the Bach of the same build;
- **private:** no promise.

| Interface | At first |
|---|---|
| Standard Wayland protocols Bach offers, each with its version and to whom it is offered | stable, as the protocols define them |
| `bach-control` | changing until step 4 is done, then stable |
| `bach-wm-v1` | changing |
| Lock and login contracts | as RFC 0055 decides |
| `config.kdl` | stable, by the stricter rules of ADR 0012 (see Versions) |
| `BACH_SOCKET` | stable, with `bach-control` |
| What `bachctl state` and `bachctl watch` print | as `bach-control` |
| One-line requests of `bachctl` and all other text it prints | private |
| Black box, kept changes, remembered layouts | private |

Before the beta, "stable" means what is written under Versions for the public alpha.

### The control interface

**Finding it.** The socket stays `$XDG_RUNTIME_DIR/bach-<wayland socket>.sock`. Bach tells its full path as `BACH_SOCKET` to every program it starts. When it has no such socket, it takes the variable away, so that nobody reaches another Bach. `bach-wm` tells it to D-Bus and systemd together with the other variables of the session (ADR 0275 rule 5).

`bachctl wm take` starts its program itself, perhaps from another session. So Bach's answer to it names `BACH_SOCKET` beside the variables of ADR 0272 rule 3, `bachctl` passes it on, and it always clears the value it inherited, also when an older Bach names none.

**The first line** is `bach-control 1`. Its answer is one line of JSON:

```json
{"bach-control":1,"speaks":[1],"run":"9f2c61d07be4a853"}
```

`run` is a random name for this run of Bach. Numbers of monitors and trials mean something only within it. A client that opens another connection to use such a number begins it with `bach-control 1 RUN`. If Bach was started anew in between, it refuses with the code `run` and closes the connection, and the client drops what it knew and reads the state again.

A version Bach does not speak is answered, and the connection closed:

```json
{"refused":{"code":"version","text":"this Bach speaks bach-control 1"},"speaks":[1]}
```

A client that knows several versions asks for its newest first and connects again with one of `speaks`. Any other first line is a one-line request of ADR 0105, which stays as it is. A Bach from before this RFC answers the version line with text that is not JSON, by which a client knows it.

**Requests** are lines of words, at most 512 bytes each, and Bach never reads JSON. Each request has exactly one answer, which is one line of JSON of at most 1 MiB. The next request is read once the answer to the last is written.

| Request | Answer |
|---|---|
| `state` | `{"state":{…}}` |
| `watch` | `{"state":{…}}` now. After that the connection takes only `next` |
| `next` | `{"state":{…}}` as soon as the state differs from the last one sent on this connection, which may be at once |
| `change TRIAL` or `change none`, lines `monitor ID SETTING`, `apply` | `{"done":{"trial":7}}` or a refusal |
| `keep TRIAL`, `revert TRIAL` | `{"done":{}}` or a refusal |

A program that watches opens a second connection for its changes, with the `run` of the first.

**A refusal** is `{"refused":{"code":"…","text":"…"}}`, with `"line":N` when one line of a `change` is to blame. The code is for programs and is part of the version. The text is for people and may change. A request Bach does not know gets the code `unknown`, and Bach closes the connection without reading on: the request may be one of several lines that a later Bach understands, and none of those lines may be taken for a request of its own. The client connects again and does without it.

**A request that breaks a limit ends the connection:** a line that is too long, a change with too many lines, or one that is not complete in time. Bach refuses it with the code `limit` when it can still write, closes, and carries out nothing that came after. A change that is only wrong in what it asks is read to its `apply` first, so none of its lines is ever taken for a request.

### The state

```json
{"state":{
  "monitors":[{
    "id":3,"place":1,"name":"DEL-U2720Q-7XYZ","given":"big","port":"DP-1",
    "plugged":true,"standing":"lit","why":null,
    "shows":{"mode":{"width":3840,"height":2160,"mhz":59997},"scale_percent":150,
             "turned":"upright","flipped":false,"x":0,"y":0,"mirrors":null},
    "modes":[{"width":3840,"height":2160,"mhz":59997}],"more_modes":0,
    "settings":[{"setting":"scale","value":"1.5","from":"trial"}]}],
  "more_monitors":0,
  "trial":{"number":7,"left_ms":12400,"clock":2,"stands":false},
  "screens":"on",
  "settings":{"source":"file","safe_mode":false,"trouble":null,"mistakes":0},
  "session":{"locked":false},
  "captured":[],
  "window_manager":"in control"}}
```

- **`id`** is the monitor's number for this interface. No other monitor gets it while Bach runs, and a monitor that takes another's place gets a new one. So a change can never hit a monitor that was plugged in a moment ago in place of the one the person saw. It means nothing after a restart; `name` does.
- **`shows`** is what the monitor shows now, and `null` when it is dark. **`settings`** is what is asked of it, in the words of `config.kdl`, with `from` one of `guess`, `file`, `kept` or `trial`, as in `bachctl config show` (ADR 0148).
- A monitor that is not plugged in is listed while Bach holds its place or a kept change for it. Without a place its `id` is `null`, and it cannot be changed.
- **`locked`** says that apps get no keys and no pointer because of a lock. It is true from the moment a lock is asked for, and stays true when the lock program goes away. It does **not** say that every screen already shows the lock; only the lock program is told that (ADR 0173 rule 4).
- **`left_ms`** is the time left when the line was made. Time passing is no change, so `next` does not answer for it: the client counts down by itself. `stands` says that the clock is stopped (ADR 0143 rule 5). `clock` is a number that changes whenever the clock is stopped, goes on or starts again from 15 seconds, so a client whose own countdown has become wrong is always told, even when it missed the stop. `keep` does not ask for it.
- What cannot be said is `null`. Every number is whole.
- Every name is escaped as JSON asks. A monitor's name is text from a device and is not to be trusted.

For every name with a setting on trial the monitor with the lowest place is always told, so nobody keeps a trial of which a part was left out. These are at most 64, and a second monitor of the same name has the same settings. Of the others with a place, as many are told as make 32 together, lowest place first, then the absent ones with a kept change by name, of which there are never more than 64 (ADR 0143 rule 4). Of each monitor at most 64 modes are told, the one it shows always among them, as for screen tools today (ADR 0175). `more_monitors` and `more_modes` say how many were left out, so a client never takes a missing one for one that is not there.

### Changes

- Lines between `change` and `apply` are read whole before anything is checked. There are at most 256, and they must come within one second. `SETTING` is written as for `bachctl output` (ADR 0144), but `mirror` takes an `id` or `none`.
- Bach stores settings by the monitor's name. When two monitors it knows have the same name, a change of either is refused, and so is a mirror **of** either, with the code `ambiguous`: Bach would copy the one with the lower place, whichever was meant (ADR 0083 rule 4).
- All are checked before one is applied, with the checks a screen tool's change gets (ADR 0176 rule 4). One refused line refuses the whole change, and nothing changes.
- They form one trial, or join the one that runs (ADR 0143 rule 3). `change` names the trial the client saw, or `none`. At `apply` Bach compares it with the trial that runs, and refuses with the code `trial` when it is another. The client then shows the new state and may ask again.
- **A trial gets a new number whenever what is on trial changes and something is left of it:** by another change, from whichever tool, or by a monitor whose place ran out (ADR 0143 rule 6), which leaves its clock as it is. A saved settings file ends the trial, as today. No number is used twice in a run.
- `keep` and `revert` name the number the person saw. With another they are refused with the code `trial`. So a program never joins, keeps or undoes a trial it has not seen as it is.
- A change that puts back what was there before ends the trial (ADR 0143 rule 3). It succeeded, and its answer is `{"done":{"trial":null}}`, as `trial` in the state is then `null`.
- `done` means that Bach took the change, not that the monitor shows it (ADR 0176 rule 6). The state tells what is shown.
- `bachctl keep` goes on to keep whatever is on trial.
- **While the session is locked everything works as when it is open.** Nobody at the keyboard reaches the socket. A program that already runs may arrange the monitors of a dock, and the person may repair a dark screen from another console. `bachctl output` and screen tools behave so today.

### For scripts

`bachctl state` and `bachctl watch` print the state lines of `bach-control` as they come, so a shell script needs no program for sockets. `bachctl` deals with the version line itself: the first line a script reads is a state. `--version N` chooses the version, and **without it they always mean version 1**, also when Bach speaks newer ones, so a script never gets another form unasked. When Bach no longer speaks it, they print nothing, say why on standard error and end with a failure.

While it waits, `bachctl watch` also looks at its own output, and ends as soon as nobody reads it any more, as `bach-wm msg watch` does (ADR 0274 rule 6). So `bachctl watch | head -n 1` gives its place back at once, not at the next change.

## Versions

These rules hold for every live interface of Bach's own that is marked stable, that is, one between two running programs. Files have a rule of their own below.

1. **A version only grows.** Names, values, codes and requests may be added. Nothing is renamed, removed or given another meaning. A client passes over names and values it does not know in what Bach tells it, with one exception: a setting on trial that it does not know, it shows as it stands, by its `setting` and `value`, or it offers no "Keep". Bach refuses what it does not know in a request.
2. **Anything else is a new version.**
3. **From the beta on, Bach speaks the old version for at least six months** after the first release with the new one. During the public alpha it may stop with any release, which the release notes say.
4. **Both sides name their version before anything else.** For `bach-control` that is the first line. For a Wayland protocol it is the version of the global.
5. **A version Bach does not speak is refused before anything changes,** with the ones it speaks.

**`config.kdl` keeps the rules of ADR 0012,** which are stricter: from the beta on, Bach reads every version of the file it has shipped since then (ADR 0709), and a name it does not know is an error. So from then on an upgrade never throws a working file away, and a misspelled setting is never passed over.

**A version never delays or prevents a lock.** The settings name the lock contract and its version. Bach checks that the program fits when it takes the settings in, while the session is open, and `bachctl status` says when it does not. A program that passed that check gets no right from it: at every start it has to meet its contract before it is given the lock. When the session has to be locked, Bach locks it at once, before it starts or asks any program: at a wake-up nobody announced, and at a login that starts locked, there is no open session to ask in. When the program does not fit, then or in the check before, Bach's own lock stands in for it where RFC 0055 allows that. Where it does not, the named program is started all the same, as often as the settings allow, so one that has been installed meanwhile gets its chance. After the last start the session stays locked with no lock program, the screens show what RFC 0055 has for that, `bachctl status` says why, and the person gives the lock to a program from another console. How Bach checks, and who stands in when, belongs to RFC 0055.

## State ownership

| State | Owner |
|---|---|
| Everything told in the state | `bach-core`; the interface only reads it |
| The trial and its number | the output model |
| A monitor's `id` | `bach-core`, beside its place |
| The state last sent on a connection | `bach-core`, for each connection; those who were sent the same one share it |

## Limits

| What | Limit |
|---|---|
| Connections that have not sent their first line | 8 and one second, as in ADR 0105 |
| Connections that ask | 8, beside those of `bachctl`, so tools never lock it out; one more is refused with the code `busy` |
| Time an asking connection may be silent, or leave an answer unread | 10 seconds |
| Connections that listen | 16; one more is refused with `busy` |
| States kept for a listener | The one it was last sent, to compare the next with, without `left_ms` but with `clock`. All who were sent the same one share it, so there are at most 17 |
| How often a new state is made | Once in 50 milliseconds, and only while someone listens or asks |

A listener has no time limit: a stopped script is no mistake, and it costs one line. A listener that goes away frees its place at once.

## Failure scenarios and recovery

| What fails | What happens |
|---|---|
| A client sends half a line, or half a change, and stops | Dropped after its second; nothing changed |
| A client does not read | No more is made for it; Bach goes on |
| The settings window dies during a trial | Bach puts the change back when the time is up |
| Two programs change monitors at once | The second is refused until it has seen the first one's trial. When it then joins, the first can no longer keep the trial by its old number |
| A trial loses a monitor for good | What is left has a new number; the old one keeps nothing |
| The monitor goes away before `apply` | Refused with the code `monitor` |
| The graphics card goes away | The state says that no monitor is lit; the connection stays |
| Bach ends | Connections break, and what a client knew is refused by the next Bach (`run`); the client looks for `BACH_SOCKET` again when it is started again |
| The socket cannot be made | Bach goes on without it, as today (ADR 0047) |

## Security considerations

- Only the same user is answered (ADR 0047), and no program is asked for more. A program that runs as the person can already change `config.kdl` and use `bachctl`.
- **Sandboxed apps** are kept out only as long as their sandbox does not show them the runtime folder. Bach cannot tell such an app from another on this socket. That is so today, and this RFC adds no power that `bachctl` does not give.
- The state reply contains no window titles, app names, keystrokes or pictures. Separate window and logout requests can return titles and app names (see [the interface reference](../../interfaces.md#the-windows)). A request that depends on which window asks, such as "the next button pressed on this tablet", cannot be made here, because the socket does not know the window. It belongs in a Wayland protocol.
- Bach parses only short lines of words, with the code `bachctl output` uses.
- The black box records a change as a tool's, without the monitor's name or the program's.

## Affected invariants

- **INV-10 and INV-11** (a bad client is isolated, everything is bounded): held by the limits above.
- No other invariant changes: every change goes through the same checks and the same trial as `bachctl output`.

## Alternatives considered

- **A Wayland protocol.** It has versions and hides itself from sandboxed apps. But every tool then needs a Wayland library, scripts are left out, and `bachctl` would need one too. So it is the socket.
- **JSON in both directions.** One form for everything. But `bach-core` would read a nested format from other programs, for which it has no parser, where words are enough.
- **A socket of its own.** Cleaner to tell apart, but a second path to find, guard and remove. The first line tells them apart.
- **Single events, such as "monitor 3 went away".** Smaller, but a client that misses one is wrong from then on, and Bach would have to queue them. The whole state is small and always right.
- **Keeping only `wlr-output-management`.** It stays for the tools that know it. It lacks mirrors, trials and where values come from.
- **Finer permissions for each program.** They protect little, since a program that runs as the person can write the settings file.

## Test definitions

| ID | Scenario | Expected | Where |
|---|---|---|---|
| I.01 | Version line with 1, 2, 0, no number and a huge number | 1 is taken, the others refused with `speaks`; nothing changed | Socket test |
| I.02 | Every one-line request of `bachctl` | Answered as before | Existing tests |
| I.03 | Every example in the documentation, read from the file | Answered with the same names and kinds of values | Test over the documentation |
| I.04 | A listener that does not read, during 1,000 changes | It gets the line it was sent and then the latest; Bach's memory stays level | Socket test |
| I.05 | 16 listeners and 8 that ask, then `bachctl status` | Answered; the 17th and the 9th are refused | Socket test |
| I.06 | A change of three lines whose last is wrong | Refused with its line; no trial; nothing changed | Driver test |
| I.07 | A second program joins a trial, then the first keeps with its number; a program that saw no trial changes a monitor after another started one | Both refused; the trial goes on | Driver test |
| I.08 | Another monitor takes the place between `state` and `apply` | Refused with `monitor` | Driver test |
| I.09 | A listener during a trial that runs out | Told the trial and then its end, and nothing each second | Socket test |
| I.10 | A half-sent change | Dropped after a second; nothing changed | Socket test |
| I.11 | Names with quotes, line breaks and control characters | One line of valid JSON | Unit test, random test |
| I.12 | A state with 40 monitors of 80 modes and 64 kept changes of absent ones, read slowly | Whole and valid, below 1 MiB, with the right numbers left out; Bach's loop never waits. Then with 63 absent ones and place 40 on trial, with 33 names on trial, and with 64 on trial and a twin of one plugged in: every name on trial is told | Socket test |
| I.13 | The sample program changes a monitor, keeps it and hears a monitor unplugged; then the same while locked; then it is told a trial with a setting it does not know | Works; the unknown setting is shown as it stands; the session stays locked | VM test |
| I.14 | A program started by Bach, by `bach-wm` and by systemd | Finds `BACH_SOCKET`, and it is this Bach's | VM test |
| I.15 | `bachctl wm take` for one Bach, run inside a session of another; then with a Bach that names no `BACH_SOCKET` | The program is told the first Bach's socket; then none | Test of `bachctl` |
| I.16 | Bach is started anew between the watching and the changing connection, with the same monitor and trial numbers | Refused with `run`; nothing changed | Socket test |
| I.17 | A change that is put back to what was kept | `trial` is `null` in the answer and the state; the old number keeps nothing | Driver test |
| I.18 | Two monitors on trial, one goes and its place runs out | A new number, the same time left; `keep` and `revert` with the old one are refused | Driver test |
| I.19 | A mirror of the second of two monitors with one name | The whole change is refused with `ambiguous` | Driver test |
| I.20 | A change of 257 lines followed by `keep 7` | Connection closed; nothing changed or kept | Socket test |
| I.21 | Two listeners at different speeds; one asks after the state has changed and changed back | Each is told what differs from its own last state; the last one waits. When the screens went off and on during a trial meanwhile, it is told the new `clock` | Socket test |
| I.22 | A lock is asked for while a frame is on its way; the lock program ends | `locked` is true both times | Socket test |
| I.23 | `bachctl watch` with a Bach that speaks 1 and 2, and with one that speaks only 2 | Lines of version 1; a failure and no line | Test of `bachctl` |
| I.24 | A lock program under another name that speaks the guarded contract | Works, and is replaced after a hang, like `bach-lock` | With RFC 0055 |
| I.25 | A lock program whose version does not fit: in saved settings, at a wake-up nobody announced, at a login that starts locked | Told which versions Bach speaks, and not given the lock; in the other two the session is locked before any event or frame. Then Bach's own takes over where RFC 0055 allows it; where it does not, or with none installed, the named program is started until no start is left. Then the session stays locked, says why, and takes a program given by hand | With RFC 0055 |
| I.26 | An unknown first line of a request, followed by `keep 7`, sent at once | `unknown`, connection closed, nothing kept | Socket test |
| I.27 | `bachctl watch \| head -n 1`, 17 times on an idle desktop | Each gets its line | Test of `bachctl` |

## Acceptance criteria

- The sample program uses only what the documentation says and depends on no crate of Bach's.
- `cargo xtask check-deps` refuses `bach-core` as a dependency of any tool outside its tests.
- `docs/interfaces.md` lists every global Bach offers. A test compares it with what a client is told.

## Implementation plan

1. The rule, `docs/interfaces.md` and its test.
2. The version line, `BACH_SOCKET`, `state`, `bachctl state`.
3. `watch`, `next`, `bachctl watch`.
4. `change`, `keep`, `revert`, the sample program and the VM run. `bach-control 1` is then stable.

The settings window starts after step 4 and uses nothing else.

## Licence

- **The licence** is GPL 3 or later for the programs and MIT for the interfaces (ADR 0540).
