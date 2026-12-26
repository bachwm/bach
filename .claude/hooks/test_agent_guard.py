import json
import os
import re
import shlex
import subprocess
import sys
import tempfile
import unittest

HOOKS = os.path.dirname(os.path.abspath(__file__))
GUARD = os.path.join(HOOKS, "agent_guard.py")
AGENTS = os.path.join(os.path.dirname(HOOKS), "agents")
HOOK_LINE = re.compile(r"command: 'python3 \"\$\{CLAUDE_PROJECT_DIR\}/\.claude/hooks/agent_guard\.py\" (.*)'$")
UNIT = "python3 -B -m unittest discover -s .claude/hooks -p 'test_*.py'"


def hooks_of(agent):
    found = {}
    with open(os.path.join(AGENTS, agent + ".md")) as text:
        for line in text:
            match = HOOK_LINE.search(line.rstrip())
            if match:
                words = shlex.split(match.group(1))
                found[words[0]] = words[1:]
    return found


class Guard(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.root = os.path.realpath(self.folder.name)
        for name in ("docs", "crates", os.path.join(".claude", "scratch")):
            os.makedirs(os.path.join(self.root, name))

    def tearDown(self):
        self.folder.cleanup()

    def ask(self, args, stdin, started_in=""):
        env = dict(os.environ, CLAUDE_PROJECT_DIR=self.root)
        done = subprocess.run(
            [sys.executable, GUARD] + args,
            input=stdin,
            capture_output=True,
            text=True,
            env=env,
            cwd=os.path.join(self.root, started_in),
        )
        return done.returncode

    def bash(self, command, args=(), cwd=""):
        event = {"tool_name": "Bash", "tool_input": {"command": command}}
        if cwd is not None:
            event["cwd"] = os.path.join(self.root, cwd)
        return self.ask(["bash"] + list(args), json.dumps(event))

    def write(self, path, args=()):
        event = {"tool_name": "Write", "tool_input": {"file_path": os.path.join(self.root, path)}}
        return self.ask(["write"] + list(args), json.dumps(event))

    def allowed(self, command, args=(), cwd=""):
        self.assertEqual(self.bash(command, args, cwd), 0, command)

    def refused(self, command, args=(), cwd=""):
        self.assertEqual(self.bash(command, args, cwd), 2, command)

    def test_reading_and_checking_is_allowed(self):
        for command in (
            "cat CLAUDE.md",
            "git diff main...HEAD | head -50",
            "git log --oneline -5 && git status",
            "git branch --show-current",
            "rg -n 'fn turn' crates",
            "find crates -name '*.rs' | sort | uniq -c",
            "sed --sandbox -n '1,20p' CLAUDE.md",
            "cargo test --workspace --locked 2>&1 | tail -20",
            "cargo clippy --workspace --all-targets --locked -- -D warnings",
            "cargo fmt --all --check",
            "cargo deny check",
            "RUST_BACKTRACE=1 cargo test -p bach-model",
            "cargo build 2>/dev/null; echo done",
            "cargo test &>/dev/null",
            "rg 'foo|bar' crates",
            "rg 'unwrap\\(\\)$' crates",
            "git log --format='%h|%s;%an&%ae' -3",
            "grep -n \"a > b\" CLAUDE.md",
            "echo 'not a `command` and not a $(command)'",
            "git branch -a -vv",
            "git tag --list",
            "sort -u -k2 a",
            "uniq -c a",
            "wc -l < CLAUDE.md",
            "(git status)",
            "git --no-pager log -3",
            "cargo fmt --check",
            "find crates -name '*.rs'",
            "rg -g '*.rs' 'fn [a-z]+\\(' crates",
            "rg 'naïve — café' docs",
            "cargo clippy --workspace --all-targets --locked -- -D warnings -W clippy::pedantic",
            "cargo test -p bach-model -- --nocapture gate",
            "rg \"foo$\" crates",
            "rg 'a$b' crates",
        ):
            self.allowed(command)

    def test_changing_files_or_git_is_refused(self):
        for command in (
            "rm -rf target",
            "mv a b",
            "cp a b",
            "git commit -m x",
            "git push",
            "git checkout main",
            "git branch -D main",
            "git branch --set-upstream-to=origin/main",
            "git branch --unset-upstream",
            "git branch -m other",
            "git tag v1",
            "git tag -d v1",
            "cargo fmt --all",
            "cargo clippy --fix --allow-dirty",
            "cargo deny init",
            "cargo audit fix",
            "cargo nextest run",
            "cargo install cargo-deny",
            "sed --sandbox -i s/a/b/ CLAUDE.md",
            "cargo fmt -- --config-path --check",
            "cargo fmt --check -- --emit files",
            "date -s 2020-01-01",
            "echo x > crates/x",
            "echo x >> CLAUDE.md",
            "cat a | tee b",
            "python3 -c 'print(1)'",
            "bash -c 'rm x'",
            "sh x.sh",
            "xargs rm",
            "/tmp/cat x",
        ):
            self.refused(command)

    def test_a_second_command_cannot_hide_behind_an_allowed_one(self):
        for command in (
            "cat a & rm -rf crates",
            "cat a; rm -rf crates",
            "cat a && rm -rf crates",
            "cat a || rm -rf crates",
            "cat a | sh",
            "cat a\nrm -rf crates",
            "cat $(rm -rf crates)",
            "cat `rm -rf crates`",
            "diff <(rm -rf crates) a",
            "(rm -rf crates)",
            "cat \"$(rm -rf crates)\"",
            "cat \"`rm -rf crates`\"",
            "cat $'\\''; rm -rf crates\ncat '",
            "cat a #'\nrm -rf crates\n'",
            "cat <<EOF\ncat '\nEOF\nrm -rf crates\ncat '",
            "cat 'a' ; rm -rf crates ; cat 'b'",
            "cat a\\\\; rm -rf crates",
            "cat a\rb",
            "cat a\x01b",
        ):
            self.refused(command)

    def test_the_shell_cannot_be_handed_other_words_than_the_guard_read(self):
        for command in (
            "sort --out\\\nput=sorted a",
            "sort \"--out\\\nput=sorted\" a",
            "sort $X a",
            "uniq *.txt",
            "sort crates/?",
            "cat [ab]",
            "cat $[1+1]",
            "echo hello >&1\u00a0file",
            "echo hello\u00a0>crates/x",
            "cat a\u2028rm -rf crates",
            "sort \uff0do x",
            "cat $HOME/x",
            "cat \"$HOME/x\"",
            "cat $1",
            "cat $@",
            "cat ${HOME}",
        ):
            self.refused(command)

    def test_read_commands_cannot_write_or_start_a_program(self):
        for command in (
            "sort -o crates/x a",
            "sort --output=crates/x a",
            "sort --out=crates/x a",
            "sort --o crates/x a",
            "sort --compress-program=sh a",
            "sort --compress=sh a",
            "sort {-o,crates/x} a",
            "tree -o crates/x",
            "tree -R -L 2 -H .",
            "sort -k1o crates/x a",
            "uniq a crates/x",
            "uniq -- a -x",
            "uniq - crates/x",
            "sed --sandbox --in=.bak s/a/b/ CLAUDE.md",
            "git diff --out=crates/x",
            "git diff {--output=crates/x,HEAD}",
            "git log --ext -p",
            "sed -n 'w crates/x' a",
            "sed -e 'w written' -- --sandbox",
            "sed -n --sandbox p a",
            "echo hello >&1file",
            "echo hello 2>&1file",
            "git -C docs/x status",
            "git --git-dir=docs/x log",
            "git -p log",
            "sed -n '1e rm -rf crates' a",
            "find . -delete",
            "find . -exec rm {} +",
            "find . -fprint0 crates/x",
            "rg --pre sh x",
            "rg --hostname-bin=sh x",
            "git diff --output=crates/x",
            "git grep -Osh x",
            "git grep -nOsh x",
            "git -c core.pager=sh log",
            "git log --ext-diff -p",
            "echo x >| head",
            "echo x >&head",
            "cat <>crates/x",
        ):
            self.refused(command)

    def test_environment_is_set_only_from_a_short_list(self):
        self.allowed("RUST_BACKTRACE=1 PROPTEST_CASES=64 cargo test -p bach-test")
        for command in (
            "GIT_PAGER=sh git log",
            "PAGER=sh git log",
            "GIT_EXTERNAL_DIFF=sh git diff",
            "RUSTC_WRAPPER=sh cargo build",
            "PATH=/tmp cat a",
            "LD_PRELOAD=/tmp/x.so cat a",
            "X=../crates/x",
            "NO_COLOR=1",
            "BACH_VM_CACHE=crates/x cargo xtask vm-test",
            "RUST_BACKTRACE=/tmp/x cargo test",
            "RUST_BACKTRACE=1\\ x cargo test",
        ):
            self.refused(command)

    def test_cargo_runs_only_this_workspace(self):
        for command in (
            "cargo build --manifest-path docs/x/Cargo.toml",
            "cargo --config build.rustc-wrapper=sh build",
            "cargo -C docs/x build",
            "cargo -Zunstable-options build",
            "cargo --color test install cargo-deny",
            "cargo +nightly test",
            "cargo build --target-dir crates/x",
            "cargo test -- --logfile crates/x",
            "cargo clippy -- -o crates/x",
            "cargo clippy -- -C linker=sh",
            "cargo -q install cargo-deny",
            "cargo run -p bach-core -- --tty",
            "cargo xtask plant-bugs",
        ):
            self.refused(command)
        self.allowed("cargo xtask check-deps", ["--run=cargo xtask"])
        self.refused("cargo run -p bach-core -- --tty", ["--run=cargo xtask"])

    def test_writing_stays_inside_the_agents_folders(self):
        scratch = ["--write=.claude/scratch"]
        self.allowed("cargo test > .claude/scratch/out.txt 2>&1", scratch)
        for command in (
            "echo x > crates/x",
            "echo x > .claude/scratch/../../crates/x",
            "echo x > /tmp/x",
            "echo x > .claude/scratch/$X",
            "echo x > ~/x",
            "echo x > .claude/scratch/*.txt",
            "echo x > .claude/scratch/?",
            "echo x > '.claude/scratch/x'",
            "echo x > .claude/scratch/a\\ b",
            "echo x > /dev/nullx",
            "cd crates && echo x > .claude/scratch/x",
        ):
            self.refused(command, scratch)
        self.refused("echo x > .claude/scratch/x", scratch, cwd="crates")
        os.symlink(os.path.join(self.root, "crates"), os.path.join(self.root, ".claude", "scratch", "link"))
        self.refused("echo x > .claude/scratch/link/x", scratch)
        self.allowed("cargo test 2>&1 > .claude/scratch/out.txt | tail -3", scratch)

    def test_project_code_runs_only_from_the_workspace(self):
        docs = ["--write=docs", "--run=cargo xtask," + UNIT.replace("'", "")]
        self.allowed("cargo build", docs)
        self.allowed("cargo xtask check-deps", docs, cwd="crates")
        self.allowed(UNIT, docs)
        self.refused("cargo build", docs, cwd="docs")
        self.refused("cargo xtask check-deps", docs, cwd="docs")
        self.refused(UNIT, docs, cwd="docs")
        self.refused("cargo build", docs, cwd="..")
        self.allowed("cargo build", cwd="docs")
        self.refused(UNIT + " -s /tmp", docs)
        self.refused("python3 -m unittest discover -s /tmp", docs)
        self.refused("python3 -c pass", docs)
        self.refused(UNIT)

    def test_the_agents_get_the_rights_their_files_describe(self):
        writers = {"architect": "docs", "strategist": "docs", "evaluator": "docs,.claude/scratch"}
        for agent, folders in writers.items():
            hooks = hooks_of(agent)
            self.assertIn("--write=" + folders, hooks["bash"], agent)
            self.assertEqual(hooks["write"], ["--write=" + folders], agent)
            self.refused("cd docs && cargo build", hooks["bash"])
            self.refused("cd crates && cargo build", hooks["bash"])
            self.refused("cargo build", hooks["bash"], cwd="docs")
            self.allowed("cargo test --workspace --locked", hooks["bash"])
            self.assertEqual(self.write("docs/notes.md", hooks["write"]), 0, agent)
            self.assertEqual(self.write("crates/x.rs", hooks["write"]), 2, agent)
        for agent in ("code-reviewer", "security-expert"):
            hooks = hooks_of(agent)
            self.assertEqual(list(hooks), ["bash"], agent)
            self.refused("echo x > docs/x", hooks["bash"])
            self.refused("git commit -m x", hooks["bash"])
            self.allowed("git diff main...HEAD", hooks["bash"])
        for agent in ("code-reviewer", "evaluator"):
            bash = hooks_of(agent)["bash"]
            self.allowed(UNIT, bash)
            self.allowed("cargo xtask plant-bugs", bash)
            self.refused("cargo run -p bach-core -- --tty", bash)
        self.refused(UNIT, hooks_of("security-expert")["bash"])
        self.assertEqual(hooks_of("coder"), {})

    def test_cd_is_refused_unless_it_goes_nowhere(self):
        for command in (
            "cd crates && ls",
            "cd crates && cargo build",
            "cd /tmp && ls",
            "cd .. && ls",
            "cd ~ && ls",
            "cd - && ls",
            "cd && ls",
            "cd ./crates/.. && ls",
            "cd missing; cd ..; cargo build",
            "(cd crates); cd ..; cargo build",
            "cd crates || cargo build",
            "cd crates",
        ):
            self.refused(command)
        self.refused("cd docs && cargo build", ["--write=docs"])
        self.allowed("cd " + self.root + " && cargo build 2>&1 | tail -3")
        self.allowed("cd . && ls")
        self.allowed("ls; cd " + self.root)
        self.refused("cd " + self.root + "/crates && ls")
        self.refused("cd " + self.root + " && ls", cwd="crates")
        self.allowed("cd " + self.root + "/crates && ls", cwd="crates")
        self.allowed("ls", cwd=None)
        self.refused("cd crates && ls", cwd=None)

    def test_the_shell_must_stand_where_the_guard_can_vouch_for_it(self):
        self.refused("ls", ["--write=docs"], cwd="docs")
        self.refused("git status", ["--write=docs"], cwd="docs")
        self.refused("ls", cwd="..")
        self.allowed("ls", ["--write=docs"], cwd="crates")
        silent = json.dumps({"tool_name": "Bash", "tool_input": {"command": "ls"}})
        self.assertEqual(self.ask(["bash", "--write=docs"], silent, started_in="docs"), 2)
        self.assertEqual(self.ask(["bash", "--write=docs"], silent, started_in="crates"), 0)

    def test_the_write_tool_stays_inside_the_agents_folders(self):
        self.assertEqual(self.write("docs/notes.md", ["--write=docs"]), 0)
        self.assertEqual(self.write("docs/adr/0019.md", ["--write=docs,.claude/scratch"]), 0)
        self.assertEqual(self.write("crates/x.rs", ["--write=docs"]), 2)
        self.assertEqual(self.write("docs/../crates/x.rs", ["--write=docs"]), 2)
        self.assertEqual(self.write("docs-private/x.md", ["--write=docs"]), 2)
        self.assertEqual(self.write("docs/notes.md"), 2)

    def test_other_tools_and_other_modes_pass(self):
        read = json.dumps({"tool_name": "Read", "tool_input": {"file_path": "/etc/hostname"}})
        self.assertEqual(self.ask(["bash"], read), 0)
        bash = json.dumps({"tool_name": "Bash", "tool_input": {"command": "rm -rf crates"}})
        self.assertEqual(self.ask(["write", "--write=docs"], bash), 0)

    def test_a_guard_that_cannot_decide_refuses(self):
        self.assertEqual(self.ask(["bash"], "not json"), 2)
        self.assertEqual(self.ask(["bash"], ""), 2)
        self.assertEqual(self.ask(["bash"], json.dumps({"tool_name": "Bash", "tool_input": {"command": 7}})), 2)
        self.refused("cat 'unclosed")


if __name__ == "__main__":
    unittest.main()
