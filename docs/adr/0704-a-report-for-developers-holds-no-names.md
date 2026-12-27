# 0704: A report for developers holds no names

Status: Accepted. Supersedes in part 0420 (point 3: `bachctl doctor report` writes a file).

## Context

When Bach fails on somebody's computer, the developers need its version, the system, the state of the setup and the log. Until now a person had to find the black box by hand, and it says in which home folder it lies. What `bachctl doctor` and `bachctl status` print names programs, themes and devices.

An issue at GitHub is public. The report has to be safe to put there, also for somebody who does not read it.

## Decision

1. **`bachctl doctor report [--socket PATH]`** saves a report, prints it with the place of the file, and opens a new issue in the browser. The person drags the file in. Nothing is sent by Bach, and no account or other tool is needed.
2. **The file** is `bach-report.txt` in the folder for documents, which `xdg-user-dir` names, else in `~/Documents`, else in the home folder: the first of them that takes it. A file that is there is never replaced, the next one is `bach-report-2.txt`. It is a `.txt` file because GitHub takes those in issues.
3. **The browser** is opened with `xdg-open`, and only inside a graphical session, because elsewhere `xdg-open` can start a browser in the terminal. The link is printed in any case.
4. **What goes in is chosen, not what stays out:**
   - The doctor's findings that are not `ok`, with the sentence as it stands in the source. Where the doctor puts a name, a path or a reason into it, the report shows the gap, such as `{theme}`. The type of a finding sees to it: a sentence that was put together elsewhere is left out whole.
   - Those fields of Bach's status that hold no names. A new field stays out until somebody adds it.
   - The last 200 entries of each of the two files of the black box, which holds no names of programs, monitors or files by its own rule, without the entries about every single command and look. An entry is cut after 400 letters.
   - The version, distribution, kernel, processor, memory and graphics cards.
5. **At the end the whole text is searched once more** for the name of the account, the name of the computer and every path outside `/dev`, `/etc`, `/proc`, `/sys` and `/usr`. `[user]`, `[computer]` and `[path]` stand there instead. What follows a path in its line goes too, because a folder's name can hold spaces and nobody can tell where it ends.

## Consequences

- Some sentences say less than on the person's own screen: which program is missing, or why the lock would fail. The developers have to ask for it.
- Bach's settings files are not in the report, because they name programs and monitors.
- The issue's template is `.github/ISSUE_TEMPLATE/bug.md`. The link names it, so it keeps its name.

## In plain words

When something is wrong, a person types `bachctl doctor report`. Bach writes everything the developers need into one text file, shows it, and opens the page for a new bug report. The person drags the file in.

The file says which version, graphics card and system it is, what the doctor found and what Bach wrote down last. It does not say who the person is, which programs they use or what their files are called. Where such a name would stand there is a gap.
