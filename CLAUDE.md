# Bach

A reliability-first Wayland compositor in Rust, built on Smithay. The goal: a change in physical displays never, by itself, costs the graphical session or its applications. The plans are `docs/bach-roadmap.md` and, for the window manager, `docs/bach-wm-roadmap.md`.

This file is a map, the rules and the commands, and stays under 2,500 words (ADR 0650). A new feature does not go in here. It changes only when a crate comes, goes or gets another purpose, when a rule changes, or when a command does.

## Where a fact stands

| Fact | Place |
|---|---|
| What a setting does | its template in `share/bach/templates` |
| What another program can rely on | `docs/interfaces.md` |
| Why something is as it is | the ADR. `git log --format=%s -- FILE` names those of a file, `git grep -l WORD docs/adr` those of a subject |
| A larger design | `docs/rfc` |
| What only a person can judge | `scripts/hands-on.md` |
| How the VM test works and what it tries | `docs/ci/vm-test.md` |
| What CI runs and what a person runs | ADR 0587 |
| What changed for the people who use Bach | `CHANGELOG.md` |
| Packages and releases | `packaging/README.md`, `docs/release.md` |
| Why a library is copied, and when the copy can go | `vendor/README.md` |

## The crates

**The compositor**
- `bach-core`: the program `bach`. The only crate that talks to Smithay and to hardware. `backend/` has the screens, the graphics card and the devices, `adapter/` carries out what the output model decides, `wayland/` serves apps, `wayland/wm/` the window manager and `wayland/life/` the programs that Bach starts, such as the lock. `control/` is the socket, `settings/` the settings file, `starter/` the process that starts programs, `blackbox` the record of what happened. Its library makes public only what a host of its Wayland server needs (ADR 0130).
- `bach-model`: the pure rules of the compositor: monitors, places, layouts, modes, windows, input, motion, the window manager's rounds, and the lives of the lock, the login and the window manager. No Smithay, no hardware, no I/O.
- `bach-config`: reads every settings file into typed settings or a list of errors, with its own bounded parser for a part of KDL 2. Pure, without a dependency.

**The window manager**
- `bach-wm-model`: its pure rules: workspaces, the three layouts, floating windows, scratchpads, window rules, the overview. No Wayland, no I/O. It takes its settings as `bach-config` reads them and depends on nothing else.
- `bach-wm`: the program. It speaks Bach's own protocol `bach-wm-v1` (`crates/bach-core/protocol/bach-wm-v1.xml`), starts programs and answers `bach-wm msg`. Its second program, `bach-wm-autoname`, names workspaces after their apps.

**Lock and login**
- `bach-guard`: checks passwords through PAM and is the only one that can tell Bach to open a lock whose program speaks `guarded 1`, as ours does. A `plain` lock program opens its lock itself. It is also the text login and the guard of the drawn login.
- `bach-lock`: the lock screen and, as a second program, the login screen `bach-login`. It speaks `guarded 1` or `login 1` like any other such program and has no other way to talk to Bach.
- `bach-secret`: the one buffer in which a password is held.

**Programs for people**
- `bachctl`: the command line tool, with the doctor. It never links `bach-core`.
- `bach-settings`: the settings window, for the monitors and the theme.
- `bach-screenshot`: takes a window, an area or a monitor, and draws on the picture.
- `bach-logout`: the menu to lock, log out, sleep, restart or shut down.
- `bach-power`: puts an unused computer to sleep and watches the battery.
- `bach-map`: the workspaces and their map as a plug-in for waybar. Building it needs no GTK.
- `bach-crab`: a small game in the terminal.

**Shared by them**
- `bach-look`: the font, text and shapes of our programs. `bach-theme`: finds the colours they draw with and notices when the person changes them; its program tells other people's apps to be dark or light. `bach-signs`: icons of apps. `bach-keys`: what a key types. `bach-locale`: times, dates, numbers and the texts in each language. `bach-version`: the version and the commit. `bach-window`: the pictures of a window and its wait for Bach. `bach-file`: where a settings file lies, how it is read and how a save is noticed. `bach-status`: what Bach tells `bachctl` about itself, with the sentences for people.

**For tests and tools**
- `bach-test`: the fake backend, the test harness and the list of planted bugs. `bach-wlcs`: lets the conformance suite WLCS run Bach's server.
- `xtask`: everything behind `cargo xtask`: the VM test, planted bugs, WLCS, archives for packages and the small test programs.

**Beside the crates:** `share/` is what a package installs, `packaging/` the recipes, `examples/` programs that use only `docs/interfaces.md`, `scripts/` what a person runs by hand, `vm/` the kernel options and planted bugs of the VM test, `.claude/agents` the project's agents, limited by `.claude/hooks/agent_guard.py`.

## Commands

The quick gate in CI runs exactly this. Run it before pushing:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo xtask check-deps
python3 -B -m unittest discover -s .claude/hooks -p 'test_*.py'
cargo deny check
```

- `cargo xtask vm-test`: Bach on imaginary screens in ten VMs, always all of them. It needs `/dev/kvm` to be fast. `cargo xtask wlcs`: the conformance suite. CI runs the quick gate and WLCS on each pull request with code. One that changes only `.md` files runs neither, unless the file is under `.claude/` or in `.github/documents-read-by-tests` (ADR 0184). The job `CI result` is the one to read.
- `scripts/full-checks.sh`: everything, for a strong computer of your own: the quick gate's tests, WLCS, the VM test, the long random test of the lock and both lists of planted bugs (ADR 0587). With `quick` it stops after the VM test. Run that before merging a change of the display, the input, the lock or the VM test itself.
- `cargo xtask plant-bugs` and `plant-vm-bugs`: break Bach on purpose and want a test to notice. CI does not run them; `scripts/full-checks.sh` does (ADR 0587). After a change of a file that a planted bug names, run `cargo test -p xtask --test plant` and `cargo test -p xtask --lib plant_vm`.
- `cargo xtask long-run MINUTES`: Bach drawing in a VM for 15 to 1440 minutes, started by hand.
- The random test of the locked session runs every night with a new seed. Play a failed one again with `BACH_RESTLESS_AGAIN=SEED`, and add its seed to the fixed ones with the repair (ADR 0462).
- `cargo xtask satellite`: Bach's build of `xwayland-satellite`. `cargo xtask source FOLDER`: the archive for packages.
- `cargo xtask lock-stage` and `login-stage`: the lock and the login in a window, with the password `bach`.
- `cargo run --release -p CRATE --example pictures FOLDER`: what `bach-lock`, `bach-logout`, `bach-settings` or `bach-screenshot` look like, as PNG files. For `bach-lock` a wallpaper may follow the folder.
- `scripts/compare.py --into FILE` measures the compositor that runs, and `--show FILE FILE` compares two such files.

**Running Bach.** `cargo run -p bach-core` opens it as a window inside another session and names its Wayland socket. `bach --tty` from a text console takes over the real screens: `--for SECONDS` (1 to 86400) ends it by itself, `--safe-mode` ignores the person's settings and what Bach remembers, `--draw auto|cpu|gpu` picks who draws. Ctrl+Alt+Backspace quits, except at a lock, and Ctrl+Alt+F1 to F12 change the console, except at a lock whose settings say `console-keys no`. `bach --login` is started by greetd.

**Building** needs `libxkbcommon-dev libudev-dev libseat-dev libinput-dev libpixman-1-dev libdrm-dev libgbm-dev` (Debian and Ubuntu), or `libxkbcommon systemd-libs seatd libinput pixman libdrm mesa` (Arch). The tests also need `dbus-daemon` and Mesa's software renderer (`dbus libegl1 libegl-mesa0 libgles2 libgl1-mesa-dri`; on Arch `dbus mesa`), and WLCS `cmake libboost-dev libgtest-dev libgmock-dev libwayland-dev` (on Arch `cmake boost gtest wayland`). What the VM test needs stands in `docs/ci/vm-test.md`.

## Rules for every session and agent

- Write no code comments unless asked.
- Never run `bach --tty` on a machine whose session someone is using without asking, and give it `--for` when nobody sits in front of the screens.
- The less code and the fewer edge cases, the better. When a rare case needs much code, leave it out and say so. Only security is worth extra code.
- No architectural decision hides inside a PR. A new decision gets an ADR in the same PR (`docs/adr/README.md`). A repair, or a detail inside one file, gets none.
- A change that people who use Bach notice adds one line to `CHANGELOG.md`, in the words of someone who never saw the code: under "Not released yet", or under the newest version while that has no tag (ADR 0586). New settings are named there.
- Describe a feature once, in the place that the table above names. Do not add it to this file.
- A new crate or dependency means an edit to `architecture/dependencies.toml`, which needs an ADR. `cargo xtask check-deps` enforces the file. A new crate takes `license.workspace = true` and a line in this map.
- The crates called pure above stay pure.
- Bach's own tools use only what `docs/interfaces.md` lists (ADR 0400). A change to what Bach offers changes that file in the same PR.
- No panic on external input or on recoverable hardware errors. The workspace lints deny `unwrap`, `expect`, `panic!` and indexing outside tests; do not silence them.
- No `unsafe` without an ADR and review.
- No blocking waits on the main event loop. No unbounded queues, retries or caches.
- Neither the log nor the black box ever holds a password, and the black box no names of programs, monitors or files.
- `bach-core` starts programs only through its starter, a copy of itself launched before Bach opens anything, which checks before every start that it holds no handle a program could keep (ADR 0191, 0032). A lint refuses `std::process::Command::new` anywhere else in `bach-core`. Because of ADR 0032 a test whose client takes a lock from the stand-in logind goes in `xtask/tests/logind.rs` and uses its helpers.
- `bach-core` prints with `says::line`, never with `println!` or `eprintln!`: those end Bach when the other end of the pipe is closed and make it wait for whoever reads (ADR 0088). A lint refuses them outside tests.
- A change to what a settings file takes changes its template in `share/bach/templates` in the same PR: every setting, every value it can have and every key action stands there, explained in plain words, behind `/-` and with the value Bach uses by itself, or under a text that says "Example" (ADR 0580). Tests fail when a setting or a value is missing or a shown value is not true; whether the text is true, they cannot see.
- In `vendor/`, change nothing but the fixes that `vendor/README.md` names.
- Test backends never duplicate production logic.
- Never weaken a test to make it pass. Every reproducible bug gets a regression test where feasible.
- A fix for a bug in the model that the tests missed adds a planted bug to `crates/bach-test/planted-bugs.toml` (ADR 0017), unless an entry there covers the same rule (ADR 0652). When the random test fails, commit the `random.proptest-regressions` file it writes together with the fix.
- A fix for a fault in `bach-core` that the VM test can show adds one to `vm/planted-bugs.toml` in the same way (ADR 0024).
- No test takes over a real screen by itself (ADR 0651).
- Spikes live on `spike/<topic>` branches and are never merged; what they teach goes into an ADR.
- Keep PRs small enough to review in one sitting. Fill the PR template; its plain-words section comes first.
- Open PRs only on the branch you are told to use. No PR is merged without the maintainer's word.
- CI runs on GitHub's own machines. No runner of our own is ever attached: a pull request from a stranger could run its code there.
- What a person reads follows the plain-words skill. ADRs, RFCs and other documents give technical reasons and never say who asked for what.
- Scratch files go in `.claude/scratch/` (gitignored).

## Reviews

- Every PR is reviewed by somebody other than its author, a person or a model that did not write it, until no blocking issue remains at its head.
