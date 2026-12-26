import json
import os
import re
import shlex
import sys

READ_COMMANDS = {
    "cat", "head", "tail", "wc", "ls", "stat", "du",
    "grep", "egrep", "fgrep", "cut", "tr", "diff", "cmp",
    "jq", "column", "nl", "echo", "printf", "true", "pwd", "which", "realpath", "dirname", "basename",
    "sha256sum", "md5sum", "hexdump", "od",
}

GIT_READ = {
    "diff", "log", "show", "status", "blame", "ls-files", "ls-tree", "grep",
    "rev-parse", "merge-base", "describe", "shortlog", "cat-file", "branch", "tag",
}

GIT_FORBIDDEN = ["--output", "--ext-diff", "--textconv", "--open-files-in-pager", "--config-env", "--exec-path"]

GIT_LISTING = {
    "branch": {"-a", "--all", "-r", "--remotes", "-v", "-vv", "--verbose", "--list", "--show-current", "--no-color"},
    "tag": {"-l", "--list", "-n"},
}

CARGO_READ = {"check", "test", "clippy", "build", "deny", "tree", "metadata", "fmt", "doc", "bench"}

CARGO_FORBIDDEN = ["--manifest-path", "--config", "--fix", "--target-dir", "--logfile"]

CLIPPY_LINT = re.compile(r"-[DWAF]([a-z_:]+)?|[a-z_:]+", re.ASCII)

CARGO_CHANGING = {"fix", "init"}

CARGO_FMT = {"--all", "--check", "-v", "--verbose"}

ENV_OK = re.compile(r"(RUST_BACKTRACE|NO_COLOR|CARGO_TERM_COLOR|PROPTEST_CASES)=[A-Za-z0-9]*", re.ASCII)

ASSIGNMENT = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*=", re.ASCII)

FIND_FORBIDDEN = {"-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fprintf", "-fls"}

SORT_FORBIDDEN = ["--output", "--compress-program"]

RG_FORBIDDEN = ["--pre", "--hostname-bin"]

SPLIT = re.compile(r"\|\||&&|\||;|\n|&|\(|\)")

WORD_START = r"(?<![^ \t\n|;&()<>])"

WORD_END = r"(?![^ \t\n|;&()<>])"

HARMLESS_REDIRECT = re.compile(
    "(?:" + WORD_START + "[0-9])?>&[0-9]" + WORD_END + "|(?:&|" + WORD_START + "[0-9])?>[ \t]*/dev/null" + WORD_END
)

FILE_REDIRECT = re.compile("(?:" + WORD_START + "[0-9])?>>?[ \t]*([^ \t\n|;&()<>]+)")

EXPANDS = set("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_@*#?!$-'\"({[")

EXPANDS_IN_QUOTES = EXPANDS - {"'", '"'}

PATTERNS = set("*?[")

PLAIN_PATH = re.compile(r"[A-Za-z0-9_./-]+", re.ASCII)

HIDDEN = "\x01"


class Refused(Exception):
    pass


def deny(reason):
    raise Refused(reason)


def project_dir():
    return os.path.realpath(os.environ.get("CLAUDE_PROJECT_DIR") or os.getcwd())


def parse_args(argv):
    mode = None
    write_paths = []
    run_extra = []
    for arg in argv:
        if arg.startswith("--write="):
            write_paths += [p for p in arg[len("--write="):].split(",") if p]
        elif arg.startswith("--run="):
            run_extra += [p for p in arg[len("--run="):].split(",") if p]
        else:
            mode = arg
    return mode, write_paths, run_extra


def inside(target, base):
    return target == base or target.startswith(base + os.sep)


def under_write_paths(target, allowed):
    root = project_dir()
    return any(inside(target, os.path.realpath(os.path.join(root, prefix))) for prefix in allowed)


def check_path(path, allowed, base):
    if not PLAIN_PATH.fullmatch(path):
        deny("the path of a written file must be plain, without quotes, variables or patterns; refused " + path)
    target = os.path.realpath(os.path.join(base, path))
    if not under_write_paths(target, allowed):
        deny("this agent may only write under " + ", ".join(allowed) + "; refused " + path)


def vouch(folder, write_paths):
    if not inside(folder, project_dir()):
        deny("a shell outside the project is not allowed for this agent")
    if under_write_paths(folder, write_paths):
        deny("a shell inside a folder this agent may write is not allowed")


def stays(words, cwd):
    if len(words) != 2 or not PLAIN_PATH.fullmatch(words[1]) or not (words[1] == "." or words[1].startswith("/")):
        return False
    return os.path.realpath(words[1] if words[1] != "." else cwd) == cwd


def long_option(word, names):
    if not word.startswith("--") or len(word) < 3:
        return False
    name = word.split("=")[0]
    return any(full.startswith(name) or name.startswith(full) for full in names)


def short_option(word, letter):
    return word.startswith("-") and not word.startswith("--") and letter in word


def operands(rest):
    found = []
    plain = False
    for word in rest:
        if plain or word == "-" or not word.startswith("-"):
            found.append(word)
        elif word == "--":
            plain = True
    return found


def check_git(rest):
    if rest[:1] == ["--no-pager"]:
        rest = rest[1:]
    sub = rest[0] if rest else ""
    if sub not in GIT_READ:
        deny("git " + sub + " is not allowed for this agent; the subcommand comes first")
    if any(short_option(w, "O") or long_option(w, GIT_FORBIDDEN) for w in rest):
        deny("git with --output, --ext-diff, --textconv or -O is not allowed for this agent")
    if sub in GIT_LISTING and any(w not in GIT_LISTING[sub] for w in rest[1:]):
        deny("git " + sub + " may only list for this agent")


def check_cargo(rest, run_extra):
    if any(w == "-C" or w.startswith("-Z") or long_option(w, CARGO_FORBIDDEN) for w in rest):
        deny("cargo with --manifest-path, --config, --target-dir, --logfile, -Z, -C or --fix is not allowed for this agent")
    sub = rest[0] if rest else ""
    if sub == "clippy" and "--" in rest and any(not CLIPPY_LINT.fullmatch(w) for w in rest[rest.index("--") + 1:]):
        deny("cargo clippy takes only lint levels after -- for this agent")
    if sub == "fmt" and ("--check" not in rest or any(w not in CARGO_FMT for w in rest[1:])):
        deny("cargo fmt is allowed only as cargo fmt --all --check for this agent")
    if sub == "deny" and any(w in CARGO_CHANGING for w in rest):
        deny("cargo deny may only check for this agent")
    if sub in CARGO_READ:
        return
    if sub == "run" and "cargo run" in run_extra:
        return
    if sub == "xtask" and "cargo xtask" in run_extra:
        return
    deny("cargo " + sub + " is not allowed for this agent")


def check_segment(words, run_extra):
    while words and ASSIGNMENT.match(words[0]):
        if not ENV_OK.fullmatch(words[0]):
            deny("setting " + words[0].split("=")[0] + " is not allowed for this agent")
        words = words[1:]
    if not words:
        deny("a bare variable assignment is not allowed for this agent")
    head = words[0]
    rest = words[1:]
    if head in READ_COMMANDS:
        return
    if head == "rg":
        if any(long_option(w, RG_FORBIDDEN) for w in rest):
            deny("rg with --pre or --hostname-bin is not allowed for this agent")
        return
    if head == "sort":
        if any(short_option(w, "o") or long_option(w, SORT_FORBIDDEN) for w in rest):
            deny("sort may not write a file or start a program for this agent")
        return
    if head == "uniq":
        if len(operands(rest)) > 1:
            deny("uniq may not write a file for this agent")
        return
    if head == "sed":
        if rest[:1] != ["--sandbox"]:
            deny("sed is allowed only with --sandbox as its first argument for this agent")
        if any(short_option(w, "i") or long_option(w, ["--in-place"]) for w in rest):
            deny("sed -i is not allowed for this agent")
        return
    if head == "find":
        if any(w in FIND_FORBIDDEN for w in rest):
            deny("find with -exec/-delete is not allowed for this agent")
        return
    if head == "git":
        check_git(rest)
        return
    if head == "cargo":
        check_cargo(rest, run_extra)
        return
    for allowed in run_extra:
        parts = allowed.split()
        if parts and parts[0] not in {"cargo", "git"} and words == parts:
            return
    deny("command '" + head + "' is not on this agent's allowlist")


def hide_quoted(command):
    bare = []
    quote = None
    index = 0
    while index < len(command):
        char = command[index]
        following = command[index + 1: index + 2]
        if char < " " and char not in "\n\t" or char == "\x7f":
            deny("control characters are not allowed for this agent")
        if quote is None:
            if char == "\\":
                if not following or following == "\n":
                    deny("a line continued with a backslash is not allowed for this agent")
                bare += [HIDDEN, HIDDEN]
                index += 2
                continue
            if char == "$" and following and following in EXPANDS:
                deny("variables, command substitution and $ quoting are not allowed for this agent")
            if char == "`":
                deny("command substitution is not allowed for this agent")
            if char in {"'", '"'}:
                quote = char
                bare.append(HIDDEN)
            elif char in PATTERNS:
                deny("a file name pattern outside quotes is not allowed for this agent")
            elif char > "~":
                deny("a character outside plain ASCII is allowed only inside quotes for this agent")
            else:
                bare.append(char)
        elif quote == "'":
            if char == "'":
                quote = None
            bare.append(HIDDEN)
        else:
            if char == "\\" and following:
                if following == "\n":
                    deny("a line continued with a backslash is not allowed for this agent")
                bare += [HIDDEN, HIDDEN]
                index += 2
                continue
            if char == "`" or (char == "$" and following and following in EXPANDS_IN_QUOTES):
                deny("variables and command substitution are not allowed for this agent")
            if char == '"':
                quote = None
            bare.append(HIDDEN)
        index += 1
    if quote is not None:
        deny("could not parse the command")
    return "".join(bare)


def blank(text, start, end):
    return text[:start] + " " * (end - start) + text[end:]


def check_bash(command, write_paths, run_extra, cwd):
    if not isinstance(command, str):
        deny("could not parse the command")
    cwd = os.path.realpath(cwd if cwd is not None else os.getcwd())
    vouch(cwd, write_paths)
    bare = hide_quoted(command)
    if "<(" in bare or ">(" in bare or "{" in bare or "}" in bare:
        deny("process substitution and brace expansion are not allowed for this agent")
    if re.search(r"(?<!<)<<(?!<)", bare) or "<>" in bare:
        deny("here documents and <> are not allowed for this agent")
    if "#" in bare:
        deny("a # outside quotes is not allowed for this agent")
    for found in HARMLESS_REDIRECT.finditer(bare):
        command = blank(command, found.start(), found.end())
        bare = blank(bare, found.start(), found.end())
    targets = []
    for found in FILE_REDIRECT.finditer(bare):
        targets.append(command[found.start(1): found.end(1)])
        command = blank(command, found.start(), found.end())
        bare = blank(bare, found.start(), found.end())
    if ">" in bare:
        deny("this kind of redirect is not allowed for this agent")
    segments = []
    start = 0
    for found in list(SPLIT.finditer(bare)) + [None]:
        end = found.start() if found else len(command)
        try:
            words = shlex.split(command[start:end])
        except ValueError:
            deny("could not parse the command")
        if words:
            segments.append(words)
        start = found.end() if found else end
    for target in targets:
        if not write_paths:
            deny("redirecting output to a file is not allowed for this agent")
        check_path(target, write_paths, cwd)
    for words in segments:
        if words[0] != "cd":
            check_segment(words, run_extra)
        elif not stays(words, cwd):
            deny("cd is not allowed for this agent: the shell stays in " + cwd + ", give paths instead")


def check(argv, data):
    mode, write_paths, run_extra = parse_args(argv)
    tool = data.get("tool_name", "")
    tool_input = data.get("tool_input") or {}
    if tool == "Bash" and mode in {"bash", "all"}:
        check_bash(tool_input.get("command", ""), write_paths, run_extra, data.get("cwd") or None)
    elif tool in {"Write", "Edit", "MultiEdit", "NotebookEdit"} and mode in {"write", "all"}:
        path = tool_input.get("file_path") or tool_input.get("notebook_path") or ""
        if not write_paths:
            deny("this agent may not write files")
        target = os.path.realpath(os.path.join(project_dir(), path))
        if not under_write_paths(target, write_paths):
            deny("this agent may only write under " + ", ".join(write_paths) + "; refused " + path)


def main():
    try:
        check(sys.argv[1:], json.load(sys.stdin))
    except Refused as refused:
        sys.stderr.write("agent_guard: " + str(refused) + "\n")
        sys.exit(2)
    except Exception as error:
        sys.stderr.write("agent_guard: refused, the guard itself failed: " + repr(error) + "\n")
        sys.exit(2)
    sys.exit(0)


if __name__ == "__main__":
    main()
