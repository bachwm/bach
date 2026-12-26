# 0009: CPU drawing uses dumb buffers

Status: Accepted, partly superseded by 0018 (bach-core keeps running when no screen can be lit)

## Context

ADR 0007 has the TTY hello world draw with Smithay's pixman renderer into linear GBM buffers. The first run inside a virtual machine, on VKMS (the kernel's display driver for imaginary screens), showed that this only works where the display driver understands buffer layouts (modifiers). VKMS does not, so GBM hands out buffers with an unspecified layout, pixman refuses to write into them, and `bach-core --tty` lit no screen at all. Other drivers without modifier support, such as simpledrm on a machine whose GPU driver has not loaded yet, would fail the same way.

DRM "dumb" buffers are the kernel's own buffers for exactly this job: always linear, meant to be written by the CPU and scanned out, and allocated through the same driver-independent interface wherever the driver supports them (`DRM_CAP_DUMB_BUFFER`). This path needs a little more than that: the buffer is shared with pixman as a dmabuf and mapped through it, and the screen's primary plane has to accept its pixel format. VKMS meets all of it; amdgpu does on the CI machine; i915 is still to be checked.

## Decision

- CPU drawing on real screens writes into dumb buffers. A small surface in `bach-core` (`backend::dumb`) replaces Smithay's `GbmBufferedSurface`: it keeps a swapchain of dumb buffers, shares each one with pixman as a dmabuf, gives it a framebuffer once, and shows it with an atomic commit on the screen's primary plane (a mode set for the first frame, a page flip after that). Pacing, VT switches and stall handling stay as ADR 0007 describes.
- For each screen, XRGB8888 and then ARGB8888 are tried, if the plane offers them in a linear or unspecified layout. A format is taken only once a buffer in it has been allocated, shared with pixman, bound for drawing, given a framebuffer and accepted by the kernel in a test commit of the real plane and mode. If no format passes, the screen is skipped with every reason, and if no screen is left, bach-core stops with an error. On legacy (non-atomic) KMS that test is a real mode set, so the tested buffer is kept as the one on screen and drawing always starts in another.
- Smithay's `backend_gbm` feature is dropped, so building no longer needs libgbm. GPU drawing will bring GBM back with its own ADR.
- No `unsafe`: Smithay maps the buffers.

## Consequences

- `bach-core --tty` now lights the imaginary screens in the VM layer, which is what lets that layer test it.
- The change touches the path that works today on the CI machine (amdgpu), so it is checked there again from TTY3 before merging.
- Dumb buffers are meant for the CPU and may be slower for the GPU to scan out on some hardware. That does not matter for a counter, and GPU drawing will use GBM buffers again.

## In plain words

Bach used to ask the graphics library for its drawing buffers. On drivers that do not describe their buffer layouts, such as the fake display driver in our test VM, those buffers came back in a form the CPU drawing code refuses to touch, so no screen lit up. Bach now asks the kernel directly for plain buffers meant for the processor to draw into, and checks with the screen that it will show them before using them. The VM found this bug on its first run.
