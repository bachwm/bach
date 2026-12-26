# 0055: The kernel's answer to the test tells a refusal from a failure

Status: Accepted

## Context

ADR 0054 gave the output model a third answer to a command: refused. The display tested the change, it does not fit, nothing changed. A refused screen steps down to its next mode at once. A failed one waits and asks for the same mode again.

`bach-core` could not give that answer. Its display said done or failed, so on real screens a monitor that does not fit stayed dark and was asked for the same mode again and again.

The two answers must not be mixed up, in either direction.

- A refusal taken for a failure keeps the screen dark although a lower mode would work.
- A failure taken for a refusal puts the screen on a lower mode than it could have, and it stays there until something changes (ADR 0054 rule 5). A glitch must not cost a monitor its resolution.

What the kernel says. A test-only commit is answered with an error number. Read in the DRM core of the pinned kernel (`drm_atomic.c`, `drm_atomic_helper.c`, `drm_atomic_uapi.c`, `drm_dp_mst_topology.c`):

- "invalid" (`EINVAL`) is the answer to a state the hardware cannot do: a mode a connector, encoder or CRTC cannot drive, a link that cannot carry it.
- "no space" (`ENOSPC`) is the answer of a DisplayPort hub or dock whose cable has no room left for one more stream.
- "out of range" (`ERANGE`) is the answer to a picture whose place or scaling is beyond what a plane can do.
- "permission denied" (`EACCES`) means the display is not Bach's at the moment. "No such thing" (`ENOENT`) means a connector or CRTC went away. "Out of memory" (`ENOMEM`) and "interrupted" are passing trouble. "Busy" is what the core gives to a real commit that comes too soon after another, not to a test.

What Smithay shows of it. Before the first frame of a new screen Bach already runs one test through Smithay (`DumbSurface::new`, Smithay's `test_state`). That call hands the kernel's error number back. Smithay's other tests (`use_mode`, `add_connector`, the one inside `commit`) hide it behind one answer, "test failed".

Why that test cannot be the one that decides. Smithay tests only a screen it has already set up, and setting one up hands the mode to the kernel as an object of its own (a property blob). When such a screen is dropped without ever being shown, the pinned Smithay does not take that object back. A screen that is refused goes down its whole list and starts again from the top every 5 seconds (ADR 0054 rule 4), so every rung of every round would leave one object in the kernel until Bach ends. That is growth without a limit.

Two more facts about that test, found in review. The buffer it tested was put aside and the first frame was drawn into another one. And a card without atomic mode setting has no test that changes nothing: there Smithay's "test" sets the mode for real.

## Decision

1. **Bach asks the kernel itself, before it sets anything up for the new screen.** The request is a test-only commit, which changes nothing on any screen (ADR 0054 rule 1 rests on that), of the whole state the screen will have: the connector on its CRTC, the CRTC running at the mode, and the plane showing a buffer of the mode's size, on top of what the other screens show at that moment. It is built to be the request Smithay makes a moment later: the plane is the one Smithay will take (the first free primary plane, found through Smithay's own claims), the buffer is a plain buffer of the same size as Bach's real ones, in the pixel formats Bach draws in and in the same order, and the same properties are set to the same values. A connector that is still set to this CRTC and is not the new screen's is taken off it in the request, as Smithay does. The framebuffer is asked for the way Smithay asks for the real one: first the newer call, which names the pixel format, the plain row-by-row layout, the length of a row and the buffer itself, and only when the kernel says no to that, the older call that knows a depth and a number of bits. So a card that takes only one of the two calls, or that reads the format in the older call differently, meets in the test what it meets a moment later. Bach makes the buffer and its framebuffer with the kernel's plain calls and not through Smithay's types, because those drop their buffer without saying whether that worked (rule 2).

2. **The test leaves nothing behind, whatever its answer.** It hands three things to the kernel: the mode, a buffer, and the framebuffer made of that buffer. Each is taken back before the answer is used, on every path. If one of them cannot be taken back, three things follow.
   - The test counts as failed whatever the kernel said. Then Bach waits before it asks again, and does not go down the list leaving one more behind at every step.
   - Bach keeps in mind what stayed, for that card. Before the next test on that card it tries to take it back again, and while that does not work it hands the kernel nothing more: no new mode, no new buffer, no test. So at most one mode, one buffer and one framebuffer can ever be left with a card, however long the trouble lasts. When the card is closed, the kernel drops all of them and Bach forgets them with the card.
   - Bach forgets what stayed only when taking it back worked, or with the card. No answer of the kernel counts as "it is gone anyway", not even "no such thing": an answer can come from in front of the kernel's own code, where nothing was looked up (next paragraph), so it proves nothing about what is still there.
   - The cost: on a card that never lets Bach take a thing back, no new screen is lit until that card is opened again. Bach says why at every attempt. The screens that are lit stay lit.

   Why any answer can come back at all: a call may be turned down before the kernel's own code for it runs. In the pinned kernel the AMD and the Nouveau drivers wake the card first (`amdgpu_drm_ioctl`, `nouveau_drm_ioctl`), and when that fails they answer with that error and nothing was taken back. A filter on system calls around Bach (seccomp) can answer any call with any error without running it. So the answer to "take this back" is not limited to the few the kernel's core gives, and none of them is proof.

3. **Refused means: the kernel answered that test with "invalid", "no space" or "out of range".** These three say that this state cannot be, which a lower mode may cure. When Bach tries more than one pixel format, every one of them must have been turned down that way.

4. **Everything else is a failure, as before.** That is every other error number, an answer without a number, a plane or a property that cannot be read, a buffer that cannot be made, and everything that goes wrong after the test passed: Smithay's set-up, Smithay's own test with the first frame's buffer, the first real commit. The screen is asked for the same mode again later (ADR 0008 rule 7). So when Bach's test passes and Smithay's then does not, the screen is tried again at the same mode and loses nothing.

5. **The picture Smithay tests is the first one shown.** On a card that can test, the buffer of Smithay's test stays the next one: the first frame is drawn into it and shown from it. On a card that cannot, that test has already put the buffer on the screen, so it counts as the one in use.

6. **A card that cannot test never refuses.** Without atomic mode setting there is no test that changes nothing, so Bach asks nothing beforehand there: its screens fail and never step down.

7. **A refusal is not an error.** Bach says once which mode was turned down, as a remark. It raises no doubt about who owns the display and it does not count as an error of the run. The driver turns again at once, so the next lower mode is asked for without waiting.

8. **What a wrong "invalid" costs.** The kernel also says "invalid" to a request that is wrong in itself. Then every mode of that screen is turned down the same way: the screen stays dark and is asked from the top again every 5 seconds (ADR 0054 rule 4). That is as dark as a failure. A screen can only end at a lower mode if the kernel turned the higher mode down and then let the lower one pass, with nothing else different between the two tests. Then the mode was the reason.

9. **A lit screen that changes its mode is not part of this record.** `bach-core` still answers "still in use" to that, a failure. A screen that stepped down therefore stays at its lower mode when room comes back, and the attempt to go up is reported as a failure. Changing the mode of a lit screen in place, and telling its refusal from its failure, comes later, together with the settings for each monitor: only then can the VM test make a lit screen change its mode. Smithay hides the error number there, so that needs its own rule and its own record.

## Consequences

- `bach-core`: the display's answer to "light this screen" is done, refused (`Unlit::Refused`) or failed (`Unlit::Failed`). The new `backend/trial.rs` holds the test: the rule of the three error numbers (`does_not_fit`), the rule for several pixel formats, the rule that everything handed to the kernel is taken back or kept in mind (`fits`, written against the small trait `Card` so that it can be tested without a kernel; what stayed is kept with the card in `tty.rs`), and the request itself (`new_screen`). `backend/dumb.rs` is back to plain failures; its three buffers in turn are now `Pictures`, which holds rule 5. The driver gives the model `Outcome::Refused`.
- Driver tests, at the fake display: a refused mode is followed by the next lower one in the same instant, with one remark and no error; a screen refused at every mode is asked for each once and no doubt is raised; a failure is tried again at the same mode.
- Tests of `backend/trial.rs`, with a stand-in for the kernel that counts what it was handed: after a pass, a refusal, a failure, a buffer or a framebuffer that cannot be made and an empty list of formats, nothing is left; a mode, a buffer or a framebuffer that cannot be taken back makes the answer a failure, is kept in mind, stops the other pixel formats and every later test until it could be taken back, whatever error the kernel answered with; which error numbers count; one format that went wrong makes the whole answer a failure. The real card's part that can be tested without a kernel is tested too: the newer framebuffer call comes first and the older one only after a no, whose answer then stands; the buffer is described as one plain plane in rows from its start; the older call knows a depth for the two formats Bach draws in; another connector counts as on the CRTC only by its own CRTC setting.
- Tests of `Pictures`: a picture that was only tested is the first one shown; one that the test put on the screen is the one in use.
- The VM test runs the new request for every screen it lights, so a request the kernel does not accept keeps every screen dark there. One planted VM bug holds that: a request that asks for a stretched picture, which the imaginary card turns down as out of range.
- The VM test cannot tell a test from a real commit that is cleaned up a moment later: the screens end lit either way. So "test only" is held by a unit test: `fits` hands the way to ask (`QUESTION`) to the card with every question, the stand-in refuses anything that is not test-only, and the real card passes on what it was handed.
- Still not checked by the VM test: a real refusal followed by a lower mode. The imaginary card never turns a mode down. The kernel drops the modes it cannot do before Bach sees the list, and the imaginary card has no cable to run out of room. The first real check needs hardware that refuses, for example two large monitors behind one dock. Which buffer the first frame used cannot be seen from outside either; `Pictures` is tested by itself.
- Cost: lighting a screen now asks the kernel twice, and reads the names of the properties of one connector, one CRTC and one plane first. That is some dozens of small calls and one buffer of the screen's size, made and dropped, per screen that is lit.
- What stays: the pinned Smithay still leaves one mode object in the kernel for every screen it set up and later dropped, lit or not. That was so before this record, for every monitor that is unplugged and for every screen whose set-up fails after the test. Bach cannot take that object back, because Smithay does not show which one it is. It is small (one mode), it ends with Bach, and the place to fix it is Smithay.
- The fake display of the model's tests keeps, for a CRTC whose change is still under way, the greater of what it shows and what it was asked for, and checks what is really lit by itself (a finding of this record's review).

## In plain words

Bach asks the kernel "would this work?" before it lights a new screen. The kernel answers with a short code. Until now Bach read every code as "something went wrong, try the same again later".

Bach now asks that question first, before it prepares anything for the screen, and takes back what the question needed. So a monitor that is turned down again and again leaves nothing behind.

Now Bach reads the code.

- "This cannot be done" or "no room left": the monitor does not fit at this mode. Bach goes one step down at once. Example: a second 4K monitor on a dock gets a no at 60 pictures a second and is lit at 30.
- Anything else, for example "the display is not yours right now": something went wrong. Bach waits and asks for the same mode again, as before.

Bach prints one line when a mode is turned down. It is not counted as an error.

One part is still missing: a screen that is already lit cannot change its mode yet. So a screen that stepped down stays there even when room comes back. That comes later, with the settings for each monitor.
