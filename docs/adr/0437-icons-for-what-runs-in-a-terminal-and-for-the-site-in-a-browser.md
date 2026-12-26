# 0437: Icons for what runs in a terminal and for the site in a browser

Status: Accepted; where the icons and their names come from (rule 6, 7) changed by 0438, what runs in `tmux` (rule 3) by 0446, helpers, scripts and the end of the title (rule 2, 3) by 0447

## Context

The bar shows an icon for each window (ADR 0436), by the kind of app. With many terminals and browser windows open that says little: four times the same terminal. People write rules of their own for this, for vim, python, node and others in terminals and for well known sites in browsers. The widget should do it out of the box.

A window tells its compositor two things about itself: its app id and its title. Neither names the program in a terminal for certain, and no browser tells the address of its page.

## Options considered

- **Rules in the settings only,** as `bach-wm-autoname` has them. Everybody would have to write the same long list. Kept for what the built-in list lacks.
- **Titles only.** Enough for sites. In a terminal the title is whatever the shell or the program writes there: Claude Code writes what it works on, a plain shell writes nothing. Not enough alone.
- **Asking the terminal,** as kitty and wezterm allow. Each has its own way, and most of them must be allowed first. Rejected.
- **Asking the kernel which program is in front in the window's terminal.** It works for every terminal that is a process of its own. Chosen, with the title behind it.
- **For sites: an extension in the browser.** It would know the address, and would have to be installed and trusted. Rejected.

## Decision

1. **`bach-wm msg` tells each window's `process`,** the number of the process that opened it (ADR 0314), or `null` for an X11 app, where it is not known. It is told to every program, as all of ADR 0273.
2. **The plug-in reads `/proc` itself,** and only for windows of terminals. For each child of the terminal that has a terminal device of its own it takes the program in front there. A program that runs a script, such as `node` or `python`, is known by the script first, then by the name the process gives itself, as Claude Code does, and only then by `node` or `python`; `sudo` and the like by what they start. It looks when a window changes, a moment later once more, and then every two seconds while a terminal is open, since a program can start without a word to anyone. What it reads stays in the bar: it goes nowhere and is not written down.
3. **When several programs are possible,** because the terminal has tabs or one process opens all its windows, the first word of the title decides. If it names several that differ, such as `node` where two tabs run node, the word itself counts. If it names none of them, the window has the terminal's icon. The title also decides when the process is not known, and inside `ssh` and `tmux`, where the program itself is out of reach. A title that begins with the mark of Claude Code, a star or a turning dot, means Claude.
4. **A shell that waits has the terminal's icon.**
5. **A site is known by the title:** by its last part once the browser's own name is taken off, as in `Lofi beats - YouTube`, else by its first. A pull request or a repository on GitHub, and a page of Reddit, are known by the form of their titles. A page whose title does not name its site has the browser's icon.
6. **The icons are the logos of the programs and sites in one colour,** from Simple Icons, whose files are in the public domain (CC0 1.0). `scripts/logos.py` turns its files into the lines of `crates/bach-map/src/logos.txt`; release 16.41.0 is the source, and 13.21.0 for the four that are not in it any more: OpenAI, LinkedIn, Slack and Amazon. The logos are trademarks of their owners and are only used to name them.
7. **Apps with such a logo show it too,** for example Telegram, Slack and Spotify, in place of the kind of rule 6 in ADR 0436.
8. **`"icons"` can name all of these.** `"program:lazygit": "git"` is for a program in a terminal, `"title:*neomutt*": "mail"` for the title of any window, a pattern without either word for an app id as before. The value can also be the name of a logo. A title comes first, then the program or site, then the app. `"program:*": "terminal"` switches the programs off.

## Consequences

- Two seconds can pass until a program without a title of its own shows.
- What runs inside a sandboxed terminal, on another machine or in `tmux` is known only if it is in the title.
- A page can call itself what it likes, so an icon is a hint and no proof of where a page comes from.
- New programs and sites are lines in `known.rs`.

## In plain words

A terminal now shows what runs in it: vim, python, node, Claude, Codex and about thirty others, each with its own logo in one colour. A browser window shows the site of its page, such as YouTube, Gmail or GitHub. You set up nothing for that, and you can add lines of your own for whatever is missing.
