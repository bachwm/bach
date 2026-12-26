# 0006: Smithay pin and the nested hello world

Status: Accepted

## Context

M0 needs a first program that shows pixels, built on Smithay, that can run as a window inside another compositor's session. ADR 0005 asks for dependencies to change only deliberately.

## Decision

- Smithay comes from git, pinned to revision `96e0fa2652a075a8b83691d8e0ff12faeebf1f14` (master on 15 December 2026), with default features off and only `backend_winit` and `renderer_gl` on. Later steps turn on the DRM, udev and libseat features they need. Only `bach-core` may depend on it.
- `calloop` (the event loop Smithay uses, same version) is a direct dependency of `bach-core`, with its `signals` feature, so Ctrl+C and SIGTERM stop the loop and the program exits cleanly instead of being killed.
- The hello world opens a window through Smithay's winit backend, fills it with a colour and draws the frame counter as seven-segment digits made of plain rectangles, so no font library is needed. A failed frame stops the program with an error message and a non-zero exit code; recovering from rendering failures belongs to later milestones.
- `cargo deny` also accepts the ISC, Zlib and Unicode-3.0 licences, which Smithay's dependencies use. All three are permissive.
- Building needs one system library, `libxkbcommon-dev`. EGL and the window system libraries are loaded at run time.

## Consequences

- A Smithay bump is its own PR that changes the revision here and in `Cargo.toml`.
- CI builds and tests the hello world but cannot show it: there is no screen on the runners. Seeing it is a manual check on a real session.
- The window code sits in `crates/bach-core/src/nested.rs`, so the real-display version in the next step can share the drawing code and replace only how the screen is opened.

## In plain words

We now use a fixed, known version of Smithay, and the first Bach program opens a window that shows a coloured background with a counter that goes up every frame. Ctrl+C or closing the window ends it cleanly.
