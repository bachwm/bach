pub const SHELLS: &[&str] = &[
    "sh", "bash", "zsh", "fish", "dash", "ksh", "nu", "xonsh", "elvish", "tcsh", "pwsh",
];

pub const RUNNERS: &[&str] = &[
    "python", "node", "bun", "deno", "ruby", "perl", "lua", "php",
];

pub struct Wrapper {
    pub program: &'static str,
    pub letters: &'static str,
    pub words: &'static [&'static str],
}

const fn wrapper(
    program: &'static str,
    letters: &'static str,
    words: &'static [&'static str],
) -> Wrapper {
    Wrapper {
        program,
        letters,
        words,
    }
}

pub const WRAPPERS: &[Wrapper] = &[
    wrapper(
        "sudo",
        "CDRTUaghprtu",
        &[
            "auth-type",
            "chdir",
            "chroot",
            "close-from",
            "command-timeout",
            "group",
            "host",
            "login-class",
            "other-user",
            "prompt",
            "role",
            "type",
            "user",
        ],
    ),
    wrapper("doas", "Cau", &[]),
    wrapper("env", "CSu", &["chdir", "split-string", "unset"]),
    wrapper("nice", "n", &["adjustment"]),
    wrapper("time", "fo", &["format", "output"]),
    wrapper(
        "strace",
        "EIOPSXabeopsu",
        &["attach", "env", "output", "trace", "user"],
    ),
    wrapper("watch", "nq", &["equexit", "interval"]),
];

pub const OF_A_SHELL: Wrapper = wrapper("", "oO", &["init-file", "rcfile"]);

pub const DOORS: &[&str] = &["tmux", "zellij", "screen", "ssh", "mosh", "mosh-client"];
