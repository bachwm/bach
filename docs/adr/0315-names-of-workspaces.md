# 0315: Names of workspaces

Status: Accepted; 0750 ends the exception for a swallowed window in rule 2

## Context

Bars show the workspaces of `bach-wm` by number. W4 asks for names: set by hand, or by a separate program that names each workspace after the apps on it. The roadmap sketched that program as a subscriber of `watch` that sends names back with a command and a version, so that a late name can be ignored, and whose names vanish when it ends.

## Options considered

- **The sketch: `watch` and a naming command with a version.** Two connections have to be tied together, so that the names go when the program does, and the program has to read JSON. While windows change all the time, every name would be late and ignored. Rejected.
- **`bach-wm` makes the names itself.** Then nobody could name in another way, and the icons of every user would be a matter of the window manager. The roadmap decided against it. Rejected.
- **One conversation**: the program connects, hears how the workspaces stand and answers with their names, again after each change. Chosen.

## Decision

1. **`name-workspace "mail"`** names the workspace in view, from a key or with `bach-wm msg`. Without a name it takes the name back. It wins over a program's name, is kept over a restart in the note (ADR 0238), and goes with its workspace when that is empty and out of view.
2. **`names`** on the socket of `bach-wm` (ADR 0272) begins the conversation. `bach-wm` answers `naming`, then sends a list of the workspaces with the app id, the title and the marks `focused` and `fullscreen` of each window, in plain lines that end with an empty one. A tab or a line break in a title is written as `\t`, `\n` or `\r`, so that nothing of it is lost. A window that another one swallowed is left out.
3. **The program answers each list** with lines `name NUMBER NAME` and an empty line. The answer replaces all names it gave before. The next list comes only after an answer and only when it differs from the last, at most every 50 milliseconds, always with the latest state. That is the way of `watch` (ADR 0274) and uses its code.
4. **An answer counts also when the windows have changed meanwhile**, because the next list follows at once. No version is needed.
5. **One program at a time.** A second one is refused. When the program goes, its names go.
6. **A name is at most 64 bytes** (ADR 0208). A longer one from a program is cut between two letters, because it is made from what is open. A longer one written by hand, in a `bind` line or a command, is a mistake like any other value out of its range (ADR 0233) and is said. An answer longer than 32 KiB, or one that is no list of names, ends the conversation.
7. **A workspace without a name goes by its number.** `bach-wm msg workspaces` tells the name, in JSON as `name`.

## Consequences

- The conversation is between two programs of one build. It is no promise to others yet; scripts have `watch` and `name-workspace`.
- A program that hangs keeps its last names until it ends. It holds up nothing else.

## In plain words

You can give the workspace you look at a name, and the bar shows it. A small program can do that for all workspaces by itself, for example with an icon for each app. Your own name always wins. When the program stops, the plain numbers come back.
