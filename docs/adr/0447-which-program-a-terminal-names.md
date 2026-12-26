# 0447: Which program a terminal names

Status: Accepted

## Context

The icon of a terminal is the program in front in it (ADR 0437). Plain `nvim` in kitty, without `tmux`, showed the terminal's icon. Three cases came out:

- **A session started from a text console.** Every program that Bach starts inherits that console, and kitty keeps two helpers, `kitten`, on it. The bar took the console for a second terminal in the same kitty, with Bach in front in it. So the title had to decide, and it names no program at its beginning. This hit every program in a terminal of such a session.
- **A terminal with several programs in one process:** a split, a second tab, or a second window that the same process opened. There the first word of the title decides which one is meant. But an editor that sets the title writes its own name at the end: `x.lua (~/bach) - Nvim`. With kitty 0.51 and nvim 0.13, nvim beside a shell in a split had the terminal's icon.
- **A script in front:** a shell that runs a script, or the commands of `sh -c`, is in front as long as it waits for the program that it started. So `tmux` or vim started by a script was seen as the shell, and the first word after `-c` as the name of a script.

## Options considered

- **Asking kitty which of its windows has the focus.** Only kitty has that way, and it must be allowed first. Rejected, as in ADR 0437.
- **Taking the only program that is no shell** when a terminal has several. The shell beside it would then get that program's icon while the person works in the shell. Rejected.
- **Reading the end of the title too,** and following a shell to the program it waits for. Chosen.

## Decision

1. **The terminal device that the terminal program itself belongs to is none of its windows.** A child on it is a helper and is passed over; each window has a device of its own.
2. **When the first word of the title names none of the programs in a terminal, the part after its last ` - ` is read:** a program that is a word of it is meant. The first word still comes first. When programs with different icons fit, the word that they fit counts itself, as in ADR 0437, and when they fit different words, the terminal's icon stays. Two words that fit one program, such as `codex node`, mean that program. When the programs are not known, or behind `ssh` and `tmux`, that last part counts only when it is one word.
3. **A shell with a script, with `-c` or in a part of another shell is followed** to the last program it started in the same group in front, at most eight steps deep. The script's own name still comes first, then the program, then the shell.
   Only the program itself counts here, after `sudo` and the like, and not a shell's name among its arguments.
4. **A shell at its prompt is not followed:** a shell that leads its terminal and got no script is what the person sees.
5. **What follows `-c` is no name of a script.**

## Consequences

- A split or a tab whose title names no program, in front or at the end, still has the terminal's icon.
- A shell in a folder whose name ends like ` - vim` would be taken for vim when vim runs beside it.
- Of a pipeline inside a script the last program counts.

## In plain words

The bar asks which program runs in a terminal window. When Bach was started from a text console, it found two answers for each kitty window, Neovim and Bach itself, could not decide, and showed a plain terminal. Now it leaves that console out.

If you split a terminal window and have Neovim on one side and a shell on the other, the bar could not tell which of the two you are in, and showed a plain terminal. Neovim does say its name, at the end of the window's title, and now the bar reads that too. And a program that you start through a script of your own gets its icon as well.
