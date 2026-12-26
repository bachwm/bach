# 0046: The long run draws in the VM and is looked at every minute

Status: Accepted, partly superseded by 0371 (what Bach does without `--for`)

## Context

The roadmap's test T1.05 asks that Bach draws for 24 hours without a crash and without taking more and more of anything. Nothing ran Bach for longer than two minutes so far.

Three things stood in the way.

- `bach-core --tty --for SECONDS` took at most 3600 seconds (ADR 0007).
- There was no place to run it. No machine with a real screen is free for a whole day.
- Nothing said what "more and more" means. A program takes memory while it starts, and a little more or less from minute to minute. A rule has to tell that apart from a leak.

M1 draws every frame on the CPU into buffers the kernel hands out (ADR 0007, 0009). So in M1 the graphics driver of a real machine has a small part in a long run: it shows finished pictures. What can leak is in Bach itself: memory, open files, threads. Those behave the same on VKMS, the kernel's imaginary screens, in the VM of ADR 0010. The long run on a real driver is M8's seven-day run (T8.06), when Bach draws on the GPU.

## Decision

- **Bach may run for a day.** `--for` takes 1 to 86400 seconds. This replaces the upper limit of one hour in ADR 0007. Without `--for` it still stops after 60 seconds.
- **The long run is a command of its own: `cargo xtask long-run MINUTES`**, from 15 to 1440 minutes. It starts one VM like the VM test's, with two imaginary screens plugged in, and one `bach-core --tty` with the whole time as its limit. Before Bach starts, the kernel must show exactly those two screens as plugged in; with one, or with three, the run does not start. Nothing is plugged, switched or put to sleep during the run: those have their own tests, and a long run that also did them could not say which of the two caused a number to move.
- **Every minute the test takes a look.** A look reads three numbers of Bach from the kernel: the memory it holds (`VmRSS`), its open files and its threads. It also asks the kernel whether both screens are still lit. Each look is printed as it is taken, so a run that is still going can be read.
- **A look that finds a screen dark, or Bach gone, ends the run as failed at once**, with the time.
- **Growth is measured between an early stretch and the last stretch.** A stretch is a tenth of the run, and at least two minutes. The first stretch does not count: Bach is still starting in it. The lowest value in the second stretch is compared with the lowest value in the last. Example for 8 hours: the lowest value between 0:48 and 1:36 against the lowest between 7:12 and 8:00.
  - Memory may be at most 1024 kB higher at the end.
  - Open files and threads may not be higher at all.
  - The lowest value is used so that one high moment does not fail a run. What a leak takes, it never gives back, so a leak raises the lowest value too.
- **Bach must have drawn all the time.** Its last line must say that the time limit stopped it, with no stalled screen and no display error, as in the VM test. It must also name a frame count for each lit screen of at least 30 frames for each second of the run. The imaginary screens ask for 60 a second, so a screen that stood still for half the run without Bach noticing ends below that.
- **A look carries the time at which it was really taken.** The time is read after the numbers. A look that comes 30 seconds or more after its minute is not kept, and the log says so: its numbers belong to a later moment, and written down under the earlier minute they could hide a leak. Example: the test stands still from minute 2 to minute 5 while Bach leaks at minute 4. Three looks taken at minute 5 and written down as minutes 2, 3 and 4 would make the leak look like the starting value.
- **The looks must cover the run.** No two looks may be more than two and a half minutes apart, counted from the start, so one missed look is borne and two in a row fail the run. The last look must be within two minutes of the end, and both stretches must hold a look.
- **It runs on the CI machine's runners, only when someone starts it.** The workflow `Long run` has one input, the minutes: 15, 60, 480 or 1440. It is not part of a pull request's checks. Two lengths can run side by side on two of the four runners.
- **The long run keeps its own copy of the VM's kernel.** The VM test holds the shared kernel cache for as long as its VMs run, which is minutes. A long run holding it for a day would make every pull request that changes the VM's kernel wait for a day. So the long run copies the kernel image into its build folder and lets the cache go before the VM starts. One long run at a time uses a build folder: a second one that finds the first still running there is refused, so that it cannot swap the image under the first. The CI machine's runners each have a build folder of their own.
- **For M1, eight hours decide and 24 hours confirm.** Both are started from the same commit. The 8 hour run answers T1.05's question; the 24 hour run is the roadmap's wording and is read when it ends.

## Consequences

- A long run takes one of the CI machine's four runners for its whole length. Pull requests keep three.
- The numbers are those of a debug build of Bach in a VM. They say that Bach does not grow. They do not say how much memory Bach needs on a real machine.
- The allowance of 1024 kB is a first value. In the first trial of 15 minutes Bach held 10800 kB at every look and drew 59.9 frames a second on each screen. If a healthy run moves more than the allowance, it changes with a new decision; it is not raised to make a run pass.
- A leak inside the kernel or the graphics driver is not seen: the looks read Bach's numbers only. That belongs to M8's run on real hardware.
- A leak slower than the allowance over the whole run passes. Over 24 hours that is less than about 15 bytes a second.
- No Wayland client is connected during the run. When apps can show windows (M5), a long run with a client that keeps drawing is worth more than this one, and this decision is looked at again.
- Nothing puts the long run on a schedule. Whoever changes how Bach draws or waits starts it.
- What a long run showed is written down in the pull request or issue that asked for it.

## In plain words

"Draw for 24 hours and do not grow" needed three things: Bach had to be allowed to run that long, a machine had to be free for a day, and somebody had to say what "grow" means.

Bach now accepts up to one day. The machine is a VM on one of the CI machine's runners, with two imaginary screens. That is honest for M1, because M1 draws every picture on the CPU and the real graphics driver only shows it.

Once a minute the test writes down three numbers: how much memory Bach holds, how many files it has open, how many threads it runs. At the end it compares an early part of the run with the last part. Example: in an 8 hour run, the hour around 1:00 against the last 48 minutes. Memory may be 1 MB higher, the other two not higher at all. Bach must also have ended by its own time limit, with no stalled screen, and with enough frames drawn that it cannot have stood still.

You start it from GitHub's Actions page: workflow "Long run", pick the minutes. It is not run on every pull request.
