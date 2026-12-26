# 0175: Screen tools see the monitors

Status: Accepted; rule 5 replaced by ADR 0176

## Context

M6 step 10 lets tools like `wlr-randr`, `kanshi` and `wdisplays` see and change Bach's screens through the protocol `wlr-output-management-unstable-v1`. A change from such a tool is the same 15-second trial as a `bachctl output` change (ADR 0144), and sandboxed apps do not get the protocol (ADR 0172). The protocol has two halves. The first tells a tool every monitor ("head"), its modes and how it is shown. The second lets the tool ask for a new arrangement, which is then tested or applied. This ADR covers the first half. The protocol's description comes with Smithay (`smithay::reexports::wayland_protocols_wlr`), so no new dependency is needed.

## Decision

1. **Only with `--tty`, and never to a sandboxed app.** `tty.rs` offers the manager through `Server::offers_heads`. Its `can_view` uses the same check as the lock and the idle watch.
2. **One head for each monitor that is plugged in**, lit or not, named as the kernel names its connector (`DP-1`), described as `<the monitor's name> (<connector>)`, with its physical size when the monitor gives one. A head lists the monitor's modes as the kernel reported them when Bach last placed the monitor, also when the settings switch it off, at most 64; when a lit monitor's own mode is past the 64th, it takes the place of the 64th, so that the head always names its current mode. At most 32 heads are told.
3. **A lit monitor's head is enabled** and tells its current mode, its spot on the desktop, its scale and its transform (turn and flip), as its `wl_output` does (ADR 0134). A monitor that mirrors another is enabled at the copied screen's spot, with its own mode and scale 1. A dark monitor's head is disabled and tells nothing more.
4. **`tty.rs` builds the heads after every turn of the driver** from the monitors' names, the modes the kernel last reported and the lit screens. When they differ from what was told, every head that changed or went away is finished with its modes, every new or changed head is told anew, and each tool then hears `done` with a new serial. A head that did not change is left as it is.
5. **A change asked for is not applied yet.** A configuration made on the serial last told answers `failed` to both `apply` and `test`; one made on an older serial answers `cancelled`, as the protocol says. A configuration answers once: any request after its `apply` or `test` but `destroy` is the protocol error `already_used`, and a head enabled or disabled twice in one configuration is `already_configured_head`. A configuration keeps only the heads its own manager told when it was made, so it holds at most 32; a head of another manager is ignored. One made on the serial last told that leaves out one of those heads is `unconfigured_head`; one made on an older serial is still answered `cancelled`. Changing the screens follows as the second half of step 10.
6. **A tool that sends `stop`** hears each of its heads finished and then `finished` for its manager, and nothing after that.
7. **Each manager counts as a door of its app, and each configuration and configured head as one of its devices** (ADR 0120). Heads and modes are objects Bach makes for the app, which ADR 0171's limit of 4,096 covers. A tool bound below version 3 has no `release`, so Bach lets go of each finished head and mode itself; a newer tool lets go of them itself, and Bach keeps their numbers until then, so that it never gives a new head a number the tool still holds. A configured head has no destructor of its own: Bach lets go of it with its configuration.

## Consequences

- `crates/bach-core/src/wayland/heads.rs` holds the protocol; `backend/tty.rs` builds the heads (`heads_now`) and the driver gives each monitor's modes (`Driver::modes_of`).
- Tests in `wayland/screen_tools.rs` with a raw Wayland client: every monitor with its modes and where the lit ones stand, a changed monitor told anew under a new serial while the others are left alone, a change refused or cancelled, a tool that stops, and the limits. `wayland/sandboxes.rs` checks that a sandboxed app neither sees nor binds the manager.
- Heads do not yet carry `make`, `model` and `serial_number` (protocol version 2), so a `kanshi` profile matches a monitor by its connector or its description.

## In plain words

Screen tools like `wlr-randr` and `kanshi` can now see Bach's monitors: which are plugged in, which modes each has, and where each lit one stands on the desktop. They cannot change anything yet; that comes next, as the same 15-second trial as `bachctl output`. Apps in a sandbox such as Flatpak do not see this at all.
