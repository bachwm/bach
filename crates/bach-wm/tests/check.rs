#[cfg(test)]
mod check {
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const WAIT: Duration = Duration::from_secs(10);

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bach-wm-check-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn check(args: &[&str], config_home: &Path) -> (Option<i32>, String) {
        let words: Vec<&str> = ["check"].iter().chain(args).copied().collect();
        asked(&words, config_home)
    }

    fn asked(words: &[&str], config_home: &Path) -> (Option<i32>, String) {
        let mut checker = Command::new(env!("CARGO_BIN_EXE_bach-wm"))
            .args(words)
            .env("XDG_CONFIG_HOME", config_home)
            .env("XDG_CONFIG_DIRS", config_home.join("system"))
            .env_remove("XDG_RUNTIME_DIR")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = checker.stdout.take().unwrap();
        let reader = std::thread::spawn(move || {
            let mut said = String::new();
            out.read_to_string(&mut said).unwrap();
            said
        });
        let until = Instant::now() + WAIT;
        while checker.try_wait().unwrap().is_none() {
            if Instant::now() > until {
                checker.kill().unwrap();
                checker.wait().unwrap();
                panic!("bach-wm check did not end");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        (checker.wait().unwrap().code(), reader.join().unwrap())
    }

    #[test]
    fn check_says_fine_or_what_is_wrong() {
        let home = scratch("home");
        let (code, said) = check(&[], &home);
        assert_eq!(code, Some(0), "{said}");
        assert!(said.contains("does not exist"), "{said}");
        std::fs::create_dir_all(home.join("bach")).unwrap();
        let file = home.join("bach/wm.kdl");
        std::fs::write(&file, "version 1\nkeys { bind \"Mod+h\" focus left; }\n").unwrap();
        let (code, said) = check(&[], &home);
        assert_eq!(code, Some(0), "{said}");
        assert!(said.ends_with("wm.kdl: fine\n"), "{said}");
        let broken = home.join("broken.kdl");
        std::fs::write(&broken, "version 1\nfocus never\n").unwrap();
        let (code, said) = check(&[broken.to_str().unwrap()], &home);
        assert_eq!(code, Some(1), "{said}");
        assert!(said.contains("broken.kdl:2:"), "{said}");
        let mixed = home.join("mixed.kdl");
        std::fs::write(
            &mixed,
            "version 1\ngaps outer=201\nkeys { unbind \"Mod+F5\"; }\n",
        )
        .unwrap();
        let (code, said) = check(&[mixed.to_str().unwrap()], &home);
        assert_eq!(code, Some(1), "{said}");
        assert!(
            said.contains("mixed.kdl:2:") && said.contains("mixed.kdl:3:"),
            "{said}"
        );
        let (code, _) = check(&[home.join("absent.kdl").to_str().unwrap()], &home);
        assert_eq!(code, Some(1));
    }

    #[test]
    fn own_settings_begin_as_a_copy_of_the_default() {
        let home = scratch("own");
        let own = home.join("bach/wm.kdl");
        let (code, said) = asked(&["own-settings"], &home);
        assert_eq!(code, Some(1), "{said}");
        assert!(said.contains("/usr/share/bach/templates/wm.kdl"), "{said}");
        assert!(!own.exists());

        let default = home.join("system/bach/wm.kdl");
        std::fs::create_dir_all(default.parent().unwrap()).unwrap();
        std::fs::write(&default, "version 1\ngaps inner=900\n").unwrap();
        let (code, said) = check(&[], &home);
        assert_eq!(code, Some(1), "{said}");
        assert!(said.contains("system/bach/wm.kdl:2:"), "{said}");
        std::fs::write(&default, "version 1\ngaps inner=9\n").unwrap();
        let (code, said) = check(&[], &home);
        assert_eq!(code, Some(0), "{said}");
        assert!(said.ends_with("system/bach/wm.kdl: fine\n"), "{said}");

        let (code, said) = asked(&["own-settings"], &home);
        assert_eq!(code, Some(0), "{said}");
        assert_eq!(
            std::fs::read(&own).unwrap(),
            std::fs::read(&default).unwrap()
        );
        std::fs::write(&own, "version 1\n").unwrap();
        let (code, said) = asked(&["own-settings"], &home);
        assert_eq!(code, Some(1), "{said}");
        assert_eq!(std::fs::read(&own).unwrap(), b"version 1\n");
        let (code, said) = check(&[], &home);
        assert_eq!((code, said.contains("system")), (Some(0), false), "{said}");
    }

    #[test]
    fn a_mistake_longer_than_a_pipe_holds_is_told_whole() {
        let home = scratch("long");
        let name = "x".repeat(96 * 1024);
        let long = home.join("long.kdl");
        std::fs::write(&long, format!("version 1\n{name} 1\n")).unwrap();
        let (code, said) = check(&[long.to_str().unwrap()], &home);
        assert_eq!(code, Some(1));
        assert!(said.contains(&name));
    }

    #[test]
    fn a_pipe_in_the_files_place_is_refused_at_once() {
        let home = scratch("pipe");
        std::fs::create_dir_all(home.join("bach")).unwrap();
        let made = Command::new("mkfifo")
            .arg(home.join("bach/wm.kdl"))
            .status();
        assert!(made.unwrap().success());
        let (code, said) = check(&[], &home);
        assert_eq!(code, Some(1), "{said}");
        assert!(
            said.ends_with("wm.kdl: cannot be read: it is not a file\n"),
            "{said}"
        );
    }

    #[test]
    fn other_words_get_the_usage() {
        let out = Command::new(env!("CARGO_BIN_EXE_bach-wm"))
            .arg("run")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&out.stderr).contains("usage: bach-wm"));
    }
}
