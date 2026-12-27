# Contributing to Bach

Welcome, and thank you for looking in here. Bach gets better with every person who uses it, breaks it, asks about it or repairs it. You don't have to know Rust or Wayland to help.

## Ways to help

- **Try Bach on your computer** and [tell us how it went](https://github.com/bachwm/bach/discussions). Docks, unusual monitors and AMD graphics are especially interesting, and "it just works" is useful news too.
- **Report a bug.** Run `bachctl doctor report`, review the file, then attach it to your [bug report](https://github.com/bachwm/bach/issues/new?template=bug.md). [Security problems](SECURITY.md) go to us privately.
- **Suggest something,** or ask for something on the [roadmap](README.md#roadmap) sooner, in the [discussions](https://github.com/bachwm/bach/discussions).
- **Improve the documentation.** If a sentence confused you, it will confuse others. Small corrections are welcome.
- **Write code.** Bug fixes, tests and features are all welcome.

## Your first pull request

1. For a small fix, just open a pull request. For anything bigger, open an issue or a discussion first, so that we can agree on the idea before you spend your evening on it.
2. [BUILDING.md](BUILDING.md) shows how to build Bach, run it in a window and test it.
3. Keep the pull request to one thing, and say in plain words what it changes and why. If you fix a bug, add a test that would have caught it, where you can.
4. Before you push code, run:

   ```bash
   cargo fmt --all --check
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace --locked
   ```

[CLAUDE.md](CLAUDE.md) has a map of the code and the project's rules, for people as much as for AI tools. You don't need to learn it all first. If something is unclear or a test won't pass, open the pull request anyway and ask. We are glad to help you finish it.

## Licence

You keep the copyright in what you write. Your contribution has the licence of the file that it changes: GPL 3 or later for most of Bach, and MIT or another one for the [parts listed in the README](README.md#licence). There is nothing to sign. Please send only work that you may share under that licence, and name code that comes from elsewhere.
