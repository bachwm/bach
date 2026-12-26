# 0401: Programs ask Bach for its state and get it as JSON

Status: Accepted, partly superseded by 0653 (point 8: the status for `bachctl` is written by a library)

## Context

RFC 0056 gives other people's programs a control interface, `bach-control`, on the socket that `bachctl` uses. This is its second step: the first line with the version, the request `state`, and the variable that says where the socket is. Hearing about changes (step 3) and making them (step 4) follow.

`bachctl status` answers with text for people, which no program should have to read (ADR 0047).

## Decision

1. **One socket, told apart by the first line** (`control/spoken.rs`). A first line that begins with the word `bach-control` opens a connection that stays for more requests. Any other first line is a one-line request of ADR 0105, answered as before. A connection has the same second for its first line as before; only then does it count among the 8 that ask, which have places of their own.
2. **Bach looks at these connections with its main timer,** which runs every 16 milliseconds anyway and already serves the `bachctl` requests that wait. Each connection gets one request or one piece of an answer at a time, and nothing waits. So a request usually waits up to 16 milliseconds, longer when Bach is busy, and a whole new way to wake the main loop is spared.
3. **A state is made no sooner than 50 milliseconds after the last,** at the next turn of that timer. A request that comes sooner waits for the next one, instead of being given an old one: whoever changed something and asks right after sees the change. All who wait get the same line.
4. **`run` is 64 random bits,** taken from the random start value that Rust's standard library gives its hash tables. It is no secret. It only tells one run of Bach from another.
5. **A monitor's number is given anew whenever Bach cannot be sure that it is the same monitor:** when it comes back after it was gone and has no serial number, when it moved to another socket without one, when another monitor known to Bach looks exactly alike, and when its name comes late or changes. A new number at worst makes a program read the state again. An old number on another monitor could change the wrong screen. When a monitor is swapped so fast that Bach never sees it gone, nothing can tell.
6. **The model counts trials** (`commanded.rs`): `number` grows whenever what is on trial changes, `clock` whenever its clock stops, goes on or starts again. Neither goes back while Bach runs.
7. **The state also tells `safe_mode` and `trouble`** beside where the settings come from, which the RFC's example did not have. Without them a program cannot say why a saved file changes nothing.
8. **Bach writes the JSON itself** (`control/json.rs`), about a hundred lines, as `bach-wm` does. A library was tried as a referee in the unit tests: loading `serde_json` there makes the compiler unable to tell the type of an empty list in over a hundred other tests. So those tests read the JSON with a small strict reader of their own, and the VM test reads what `bachctl state` prints with `serde_json`.
9. **`BACH_SOCKET`** is told to the window manager, the emergency terminal, and the program that `bachctl wm take` runs. Bach's starter takes away one that Bach itself was started with, and `bachctl wm take` one from its own session, so nobody reaches another Bach. `bach-wm` tells it to D-Bus and systemd with the rest. `xwayland-satellite` is not told: how it is started is private.
10. **`bachctl state`** prints the line as it comes. It asks for version 1 unless `--version` says otherwise. `bachctl` goes on finding the socket by `WAYLAND_DISPLAY`: in a Bach that runs in a window inside another, an inherited `BACH_SOCKET` would name the outer one.

## Consequences

- `docs/interfaces.md` describes the interface. Tests compare its examples with real answers and look up every word the state can say, so neither goes out of date unseen.
- The interface is marked as changing until step 4 is in.
- A settings window can already show everything. It cannot change anything yet.
- A program that asks all the time costs Bach at most 20 states a second.

## In plain words

A program can now ask Bach "how are things?" and gets the whole answer in a form that programs read easily: which monitors there are, what each shows, what is on trial, whether the screen is locked. Until now there was only text meant for people. Scripts get the same with `bachctl state`. Each monitor in the answer has a number that is never given to another one, so a later "change number 3" cannot hit a monitor that was plugged in a moment ago.
