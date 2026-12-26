# 0010: The VM test layer runs on virtme-ng, VKMS and a pinned kernel

Status: Accepted, partly superseded by 0018 (what the guest checks)

## Context

The roadmap's testing plan has a kernel layer between the pure model tests and real hardware: Bach driving the real DRM/KMS interfaces of a kernel in a virtual machine, on screens that a script controls. VKMS, the kernel's display driver for imaginary screens, can be set up from configfs since Linux 6.19: how many CRTCs and connectors, which connector may use which CRTC, and whether each connector is plugged in. Changing that last setting while the device runs sends a real hotplug event. VKMS cannot fake a monitor's EDID yet, and has no MST, no GPU and no sleep.

Booting a full distribution image was the other way. virtme-ng with a pinned kernel is smaller and starts faster.

## Decision

- `cargo xtask vm-test` runs the layer anywhere: on the CI machine in CI and on a developer's machine.
- The kernel is Linux v7.3, pinned by tag and commit in `xtask/src/vm.rs`, built by `vng --build` with the options in `vm/kernel.config` (VKMS, configfs, debugfs, VT). It is built once and kept in `~/.cache/bach-vm` (or `$BACH_VM_CACHE`), named by the tag, the commit and a fingerprint of that file, so a change to any of them builds a new one. A kernel source tree and a built image each appear in the cache only once complete: they are made under a temporary name and renamed at the end.
- The cache is bounded: one source tree with its build (about 6 GB, the current pin only) and the four most recently built images (about 13 MB each). The cache folder belongs to the tool: it claims a new or empty folder by writing a marker file into it and refuses any other folder, so pointing `BACH_VM_CACHE` at a folder that holds other files changes nothing in it. A lock file coordinates the runners that share it: a test holds it shared while its VM runs, and building or pruning holds it alone, so nothing in use is removed and one build runs at a time.
- virtme-ng boots that kernel in QEMU with the host's own files, read-only, as the guest's root, so there is no disk image to keep. With `/dev/kvm` it boots in about a second; without it the test still runs, much slower.
- Inside the guest, as root, `xtask vm-guest` sets up VKMS with 2 CRTCs and 3 connectors (2 plugged in), starts systemd-udevd and seatd, runs `bach-core --tty --for 12`, and checks, from the kernel's own DRM state in debugfs, that as many screens are lit as the hardware allows, each on its own running CRTC. It checks which screens are lit, not only how many: exactly the plugged-in connectors, as the kernel reports them. Then it unplugs one, checks from the kernel that the screen it took away was a lit one, and checks that bach-core keeps running and stops cleanly at its time limit; if bach-core is still running 10 seconds after that, the test kills it and fails.
- `vm-test` boots the guest with the kernel argument `bach.vm_test=1`. `vm-guest` refuses to run unless that exact argument is on the kernel command line, it runs as root, and it can list the display devices and finds none before it creates its imaginary ones. That keeps it from taking over a real seat by mistake; it is a guard against accidents, not a security boundary.
- CI runs `cargo xtask vm-test` as its own job next to the quick gate, on the `bach-local` runners. The `bach-ci` container gets `/dev/kvm`, QEMU, virtme-ng, seatd, udev and the kernel build tools (`docs/ci/runners.md`).
- No new crate dependencies: the xtask code uses the standard library.

## Consequences

- The first run already found a bug: CPU drawing on GBM buffers lit nothing on VKMS (ADR 0009). With ADR 0009's fix reverted, `vm-test` fails with "only 0 of 2 screens were lit", so it is that bug's regression test.
- Proper hotplug handling arrives with M1's output model. Until then the test only checks that unplugging does not stop bach-core. M1 extends `vm-guest` with plug and unplug sequences whose results are checked.
- A kernel update can no longer change results unnoticed. Moving to a newer kernel is a deliberate one-line change that rebuilds the cache.
- Real docks, monitors, MST, GPUs and suspend still need physical testing on the laptop and the CI machine.

## In plain words

Bach now has a test that runs it on imaginary screens inside a tiny virtual machine. A script sets up the screens, starts Bach, checks with the kernel itself that every screen it can light is lit, then pulls one out and checks that Bach keeps running. It runs with one command, and in CI on every pull request. Its first run caught a real bug, now fixed.
