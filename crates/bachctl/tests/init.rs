#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const TEMPLATES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../share/bach/templates");
    const FILES: [&str; 5] = [
        "config.kdl",
        "lock.kdl",
        "power.kdl",
        "theme.kdl",
        "autoname.kdl",
    ];

    fn scratch() -> PathBuf {
        let folder = std::env::temp_dir().join(format!("bachctl-init-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("bin")).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_bachctl"), folder.join("bin/bachctl")).unwrap();
        folder
    }

    fn has_a_window_manager(folder: &Path, script: &str) {
        let program = folder.join("bin/bach-wm");
        fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn init(folder: &Path) -> (bool, String, String) {
        let told = Command::new(folder.join("bin/bachctl"))
            .args(["config", "init"])
            .env("XDG_CONFIG_HOME", folder.join("home"))
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (told.status.success(), text(told.stdout), text(told.stderr))
    }

    #[test]
    fn missing_files_are_written_others_stay_and_a_failure_is_told() {
        let folder = scratch();
        has_a_window_manager(
            &folder,
            "[ \"$*\" = own-settings ] && echo ours >\"$XDG_CONFIG_HOME/bach/wm.kdl\"",
        );
        let own = folder.join("home/bach");
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("power.kdl"), "mine").unwrap();
        let (done, said, _) = init(&folder);
        assert!(done, "{said}");
        for name in FILES {
            let found = fs::read(own.join(name)).unwrap();
            if name == "power.kdl" {
                assert_eq!(found, b"mine");
            } else {
                assert_eq!(found, fs::read(Path::new(TEMPLATES).join(name)).unwrap());
            }
        }
        assert_eq!(fs::read(own.join("wm.kdl")).unwrap(), b"ours\n");
        assert_eq!(said.matches(": written\n").count(), 5, "{said}");
        assert!(said.contains("power.kdl: is there already"), "{said}");

        has_a_window_manager(&folder, "echo again; exit 1");
        let (done, said, _) = init(&folder);
        assert!(done && !said.contains(": written"), "{said}");

        fs::remove_file(own.join("wm.kdl")).unwrap();
        has_a_window_manager(&folder, "echo the disk is full; exit 1");
        let (done, _, said) = init(&folder);
        assert!(!done && said.contains("the disk is full"), "{said}");
        fs::remove_dir_all(&folder).unwrap();
    }
}
