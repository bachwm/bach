use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

pub struct Stage {
    program: &'static str,
    example: &'static str,
}

pub const LOCK: Stage = Stage {
    program: "bach-lock",
    example: "lock-stage",
};
pub const LOGIN: Stage = Stage {
    program: "bach-login",
    example: "login-stage",
};

impl Stage {
    fn parts(&self) -> [&'static str; 11] {
        [
            "build",
            "--release",
            "--locked",
            "-p",
            "bach-guard",
            "--example",
            "stage-guard",
            "-p",
            "bach-lock",
            "--bin",
            self.program,
        ]
    }

    fn opens(&self) -> [&'static str; 7] {
        [
            "run",
            "--release",
            "--locked",
            "-p",
            "bach-core",
            "--example",
            self.example,
        ]
    }
}

pub fn run(root: &Path, stage: &Stage, words: &[String]) -> Result<(), String> {
    let cargo = |args: &[&str]| {
        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .args(args)
            .arg("--manifest-path")
            .arg(root.join("Cargo.toml"));
        cargo
    };
    let built = cargo(&stage.parts())
        .status()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    if !built.success() {
        return Err("the parts of the stage cannot be built".to_string());
    }
    let error = cargo(&stage.opens()).arg("--").args(words).exec();
    Err(format!("cannot run cargo: {error}"))
}
