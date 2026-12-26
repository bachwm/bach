# 0107: A screen whose frames keep failing is set up again

Status: Accepted

## Context

M4 asks that a failed buffer allocation and a failed rendering operation do not crash Bach and are recovered from (roadmap T4.04, T4.06). Bach draws on the CPU into buffers the display card gives it, and gets them at two moments: the first when a screen is set up, the others during the screen's first frames.

What exists already:

- A buffer that cannot be had while a screen is set up fails that lighting. The model tries again with backoff (ADR 0008 rule 7) and the screen is put aside once its quick retries are used up (ADR 0102).
- A frame that cannot be drawn or shown, whatever the reason, is given up and tried again a second later (`flip::Pacer`). Nothing panics. But the model never hears of it: a screen whose every frame fails stays "lit" forever while it shows a frozen picture or none, and nothing but a replug or a VT switch gives it new buffers.

## Decision

1. **Three refused frames in a row mean the screen keeps failing.** The count starts again with every frame that is shown. Frames are tried a second apart, so this takes about two seconds.
2. **Such a screen is set up again, like a stalled one** (ADR 0101): Bach tells the model with the same event, the model switches the screen off and lights it again with backoff, and Bach draws nothing more on the old screen. A new lighting gets new buffers and a new surface. If the model does not take it (the session is away, another change of that screen is in flight), the frames go on being tried once a second, and each further refusal asks again.
3. **Repeated failure leads to being put aside.** New starts that follow each other within the rescan interval add up (ADR 0101), so a screen that fails again right after every new start is put aside (ADR 0102), tried again every few seconds, and can be tried at once with `bachctl output retry` (ADR 0106).
4. **Bach says why.** The status and the black box give "its frames keep failing" with the last failure, for example that a buffer could not be allocated. The status gives it from the moment the screen is switched off, also while Bach does not know yet whether it is lit again; the black box entry about the new start names the screen, its connector and the last failure, so two screens that fail together can be told apart afterwards.
5. **What Bach cannot recover.** Memory that runs out when a buffer's pages are first written is the kernel's to handle; a program gets no error it could answer.

## Consequences

- No new timing: the one-second retry of a refused frame stays as it is.
- Tests: the pacer says so at the third refusal in a row and at every later one, starts counting again after a shown frame, and draws nothing once given up. The driver switches a screen whose frames keep failing off and lights it again, gives the reason, and puts it aside when it fails after every new start.
- VKMS never refuses a frame or a buffer, so the VM test cannot show this, and the lines in `tty.rs` that join the pacer to the driver are covered by no test. They are the same shape as the stall's.
- GPU drawing (M4's last step) will bring its own allocations and its own lost context; this rule then covers their failed frames too.

## In plain words

Sometimes Bach cannot draw a frame for a screen, for example because the graphics card has no memory left for a new buffer. Until now Bach just tried again a second later, forever, and the screen kept showing its last picture.

Now, when three frames in a row fail, Bach treats the screen as broken: it switches it off and sets it up from scratch, with fresh buffers. If that keeps failing, the tries get slower, the screen ends up "put aside" in `bachctl status` with the reason, and the other screens go on as if nothing happened. Bach itself never crashes over it.
