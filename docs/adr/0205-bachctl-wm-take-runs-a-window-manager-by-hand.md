# 0205: bachctl wm take runs a window manager by hand

Status: Accepted, partly superseded by 0272 (rule 3 and the consequence about `WAYLAND_DISPLAY`: Bach names its session in its answer and `bachctl` tells it the program)

## Context

ADR 0190 rule 6 promised that a person writing a window manager can run it by hand with `bachctl wm take`, and ADR 0198 rule 9 said what Bach does when such a window manager ends. A window manager reaches Bach only through a connection that Bach made for it (ADR 0198 rule 2), so the program must get such a connection from Bach. The design of M7's step 5 recommended that `bachctl` runs the program itself, so that its output stays in the person's terminal and Ctrl+C reaches it. Handing a socket from one process to another, and leaving it open for a program, needs calls that Rust's standard library makes only with `unsafe`. `bachctl` uses `rustix` for them; `bach-core` already uses it.

## Decision

1. **`bachctl wm take [--socket PATH] PROGRAM [ARGS...]`** asks Bach with the one line `wm take` (ADR 0105). Every word after the program belongs to the program, `--socket` included; a `--socket` of `bachctl` comes right after `take`.
2. **Bach ends the window manager that runs**, configured or taken before, without starting another, makes a fresh socket pair, takes one end as its window manager's connection and sends the other to `bachctl` with its answer, over the control socket, as `SCM_RIGHTS`. From then on `bachctl wm` and `bachctl status` say `taken over by hand`. Bach refuses when it runs no Wayland server, or when the connection cannot be made; then nothing was ended.
3. **`bachctl` runs the program itself** with that end in `WAYLAND_SOCKET`, left open for the program alone, and with the rest of its own environment, so its output stays in the person's terminal. It waits for the program and ends with its exit code, or with 128 and the signal's number when a signal ended it. It runs nothing when Bach refuses, hands over no connection, or answers with something else.
4. **The program is the window manager under every rule of the protocol** (ADR 0193), except that Bach never starts it again and gives it no 10 seconds: it is not Bach's program, and Bach does not know when it starts.
5. **When it ends after it took control**, also by `stop`, Bach starts the configured window manager again with a fresh count of failures. **When it never took control, broke a rule or missed a round**, Bach stays in safe mode until Ctrl+Alt+Shift+R or `bachctl wm restart`, so the person can see what went wrong (ADR 0198 rule 9); `bachctl wm` then says that the one taken over by hand ended before it took control or broke a rule, beside the lines of ADR 0199 rule 1. It ends when its connection closes, also before it bound the protocol. Once it stops or destroys its `bach_wm_v1` object, its connection is offered the protocol no more, so it cannot take the place of the configured one that comes back.
6. **A restart, the emergency key or another `bachctl wm take` lets it go at once**: Bach closes its connection. Its later end starts nothing.
7. **The black box records the take and its end** under the kind `wm`, and never the program: Bach never learns its name.

## Consequences

- `bachctl` may use `rustix` (`architecture/dependencies.toml`), for `recvmsg` and to clear close-on-exec on the handed end. It still never links `bach-core`.
- `bach-core`: `control::Request::WmTake` and `control::Answer`, which carries a handle beside the text; `Life::take_asked`, and `Life` follows the taken connection until it ends or is let go; `Server::connected`. The keeper's `Taken` state (ADR 0198) is now reached.
- Tests: wire tests in `wayland/lives.rs` for each rule above; a control test that the handle arrives beside the text; `bachctl` tests that parse the command, run a program on the handed connection and end with its code, and run nothing on a refusal. The VM test's `--managed` run takes the test window manager by hand with the real `bachctl`, kills it and checks that the configured one comes back; a planted VM bug checks that.
- Ctrl+C in the terminal reaches both `bachctl` and the program, as both stand in the terminal's foreground; `bachctl` then ends without the program's code. The program sees only the `WAYLAND_DISPLAY` of `bachctl`'s environment, so the programs it starts reach Bach only when that names Bach.

## In plain words

A person writing a window manager can now run it in their own terminal with `bachctl wm take ./my-wm`. Bach steps its usual window manager aside and hands `bachctl` a private connection, and `bachctl` runs the program on it. The program's output stays in the terminal. When the program ends normally, the usual window manager comes back. When it crashes before taking over or breaks a rule, Bach stays in its simple safe mode so you can see what went wrong, until you restart.
