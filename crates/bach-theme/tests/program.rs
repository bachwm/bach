#[cfg(test)]
mod program {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::process::{Child, Command, Output};
    use std::time::{Duration, Instant};

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Home {
            let folder = std::env::temp_dir().join(format!("bach-{name}-{}", std::process::id()));
            for inside in ["run", "bin", "config/bach"] {
                fs::create_dir_all(folder.join(inside)).unwrap();
            }
            for theme in ["adw-gtk3", "adw-gtk3-dark"] {
                fs::create_dir_all(folder.join("data/themes").join(theme).join("gtk-3.0")).unwrap();
            }
            for (tool, does) in [
                ("gsettings", "echo \"$3 $4\" >>\"$HOME/told\""),
                ("pkill", "exit 1"),
                ("busctl", "echo \"$*\" >>\"$HOME/bus\"; exit 1"),
            ] {
                let tool = folder.join("bin").join(tool);
                fs::write(&tool, format!("#!/bin/sh\n{does}\n")).unwrap();
                fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
            }
            Home(folder)
        }

        fn program(&self, words: &[&str]) -> Command {
            let mut program = Command::new(env!("CARGO_BIN_EXE_bach-theme"));
            program
                .args(words)
                .env_clear()
                .env(
                    "PATH",
                    format!("{}:/usr/bin:/bin", self.0.join("bin").display()),
                )
                .env("HOME", &self.0)
                .env("XDG_CONFIG_HOME", self.0.join("config"))
                .env("XDG_DATA_HOME", self.0.join("data"))
                .env("XDG_DATA_DIRS", self.0.join("nothing"))
                .env("XDG_RUNTIME_DIR", self.0.join("run"))
                .env("WAYLAND_DISPLAY", "wayland-7");
            program
        }

        fn runs(&self, words: &[&str]) -> Output {
            self.program(words).output().unwrap()
        }

        fn waits_for(&self, wanted: &str) {
            let begun = Instant::now();
            loop {
                let told = fs::read_to_string(self.0.join("told")).unwrap_or_default();
                if told == wanted {
                    return;
                }
                assert!(begun.elapsed() < Duration::from_secs(20), "{told}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct Ends(Child);

    impl Drop for Ends {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    const DARK: &str = "color-scheme prefer-dark\naccent-color teal\ngtk-theme adw-gtk3-dark\n";
    const LIGHT: &str = "color-scheme prefer-light\naccent-color teal\ngtk-theme adw-gtk3\n";
    const RELOADS_MAKO: &str = "--user call --auto-start=no org.freedesktop.Notifications /fr/emersion/Mako fr.emersion.Mako Reload\n";
    const PAGE: &str = include_str!("../../../docs/interfaces.md");
    const ORANGE: &str = "color-scheme prefer-light\naccent-color orange\ngtk-theme adw-gtk3\n";

    #[test]
    fn apps_are_told_at_the_start_and_after_each_change_until_the_session_ends() {
        let home = Home::new("theme-serves");
        let bach = UnixListener::bind(home.0.join("run/wayland-7")).unwrap();
        fs::write(home.0.join("run/bach-theme-mode"), "light").unwrap();
        let mut serves = Ends(home.program(&[]).spawn().unwrap());
        let (session, _) = bach.accept().unwrap();
        home.waits_for(DARK);
        assert!(home.runs(&["toggle"]).status.success());
        home.waits_for(&[DARK, LIGHT].concat());
        assert!(home.runs(&["file"]).status.success());
        home.waits_for(&[DARK, LIGHT, DARK].concat());
        let file = home.0.join("config/bach/theme.kdl");
        fs::write(file, "version 1\nmode light\naccent \"#ff8800\"\n").unwrap();
        home.waits_for(&[DARK, LIGHT, DARK, ORANGE].concat());
        assert_eq!(
            fs::read_to_string(home.0.join("bus")).unwrap(),
            RELOADS_MAKO.repeat(4)
        );
        drop(session);
        assert!(serves.0.wait().unwrap().success());
    }

    #[test]
    fn a_theme_for_gtk_3_that_is_not_installed_is_not_asked_for() {
        let home = Home::new("theme-gone");
        fs::remove_dir_all(home.0.join("data/themes/adw-gtk3-dark")).unwrap();
        let bach = UnixListener::bind(home.0.join("run/wayland-7")).unwrap();
        let _serves = Ends(home.program(&[]).spawn().unwrap());
        let _session = bach.accept().unwrap();
        let (dark, _) = DARK.split_once("gtk-theme").unwrap();
        home.waits_for(dark);
        assert!(home.runs(&["light"]).status.success());
        home.waits_for(&[dark, LIGHT].concat());
    }

    #[test]
    fn the_parts_of_the_desktop_get_their_colours_in_files_of_their_own() {
        let home = Home::new("theme-parts");
        let shipped = concat!(env!("CARGO_MANIFEST_DIR"), "/../../share/bach/desktop");
        let named = fs::read_to_string(format!("{shipped}/bar.css")).unwrap();
        for (mode, ground, black) in [("dark", "0b0f16", "1c2430"), ("light", "ffffff", "25313c")] {
            let file = home.0.join("config/bach/theme.kdl");
            fs::write(&file, format!("version 1\nmode {mode}\n")).unwrap();
            assert!(home.runs(&["write"]).status.success());
            let written = |name: &str| fs::read_to_string(home.0.join("run/bach-theme").join(name));
            let part = |name: &str| {
                assert!(fs::exists(format!("{shipped}/{name}")).unwrap());
                written(name).unwrap()
            };
            let bar = part("bar.css");
            let colours = written("colours.json").unwrap();
            assert!(
                colours.contains(&format!("\"shade\": \"{mode}\"")),
                "{colours}"
            );
            assert!(bar.contains(&format!("bach_ground #{ground};")), "{bar}");
            if mode == "dark" {
                for line in bar.lines().skip(1) {
                    assert!(named.contains(line), "{line}");
                }
            }
            assert!(part("mako.conf").contains(&format!("background-color=#{ground}")));
            assert!(part("fuzzel.ini").contains(&format!("background={ground}")));
            fs::write(&file, "version 1\nmode grey\n").unwrap();
            assert!(!home.runs(&["write"]).status.success());
            assert_eq!(part("bar.css"), bar);
            assert!(part("kitty.conf").contains(&format!("color0 #{black}\n")));
            assert_eq!(written("colours.json").unwrap(), colours);
        }
        let file = home.0.join("config/bach/theme.kdl");
        fs::write(&file, "version 1\nalways-light \"bar\"\n").unwrap();
        assert!(home.runs(&["write"]).status.success());
        let part = |name: &str| fs::read_to_string(home.0.join("run/bach-theme").join(name));
        assert!(part("bar.css").unwrap().contains("bach_ground #ffffff;"));
        assert!(part("kitty.conf").unwrap().contains("color0 #1c2430\n"));
        assert_eq!(
            fs::read_dir(home.0.join("run/bach-theme")).unwrap().count(),
            5
        );
        let colours = part("colours.json").unwrap();
        assert!(
            PAGE.contains(&format!("```jsonc\n{colours}```\n")),
            "{colours}"
        );
        let light = "version 1\nmode dark\nalways-light \"apps\"\naccent \"#ff8800\"\n";
        fs::write(file, light).unwrap();
        assert!(home.runs(&["write"]).status.success());
        assert!(part("bar.css").unwrap().contains("bach_ground #0b0f16;"));
        let colours = part("colours.json").unwrap();
        for line in [
            "\"shade\": \"light\"",
            "\"background\": \"#eff2f7\"",
            "\"accent\": \"#ff8800\"",
        ] {
            assert!(colours.contains(line), "{colours}");
        }
    }

    #[test]
    fn the_wallpaper_changes_with_the_theme_also_when_the_colours_stay() {
        let home = Home::new("theme-wallpaper");
        let tool = home.0.join("bin/swaybg");
        let shows = "echo \"$$ $*\" >>\"$HOME/told\"\nexec sleep 20";
        fs::write(&tool, format!("#!/bin/sh\n{shows}\n")).unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        let themes = home.0.join("config/bach/themes");
        fs::create_dir_all(&themes).unwrap();
        let aurora = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../share/bach/themes/aurora.kdl"
        );
        fs::copy(aurora, themes.join("sand.kdl")).unwrap();
        for picture in ["aurora-dark.jpg", "sand-dark.jpg"] {
            fs::write(themes.join(picture), "").unwrap();
        }
        let bach = UnixListener::bind(home.0.join("run/wayland-7")).unwrap();
        let mut hangs = Ends(home.program(&["wallpaper"]).spawn().unwrap());
        let (session, _) = bach.accept().unwrap();
        let shown = |count: usize| {
            let begun = Instant::now();
            loop {
                let told = fs::read_to_string(home.0.join("told")).unwrap_or_default();
                if told.lines().count() == count {
                    let last = told.lines().last().unwrap();
                    let (id, words) = last.split_once(' ').unwrap();
                    return (id.to_string(), words.to_string());
                }
                assert!(begun.elapsed() < Duration::from_secs(20), "{told}");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let words = |name: &str| format!("--mode fill --image {}", themes.join(name).display());
        let (first, said) = shown(1);
        assert_eq!(said, words("aurora-dark.jpg"));
        let choice = home.0.join("config/bach/theme.kdl");
        fs::write(choice, "version 1\ntheme \"sand\"\n").unwrap();
        let (second, said) = shown(2);
        assert_eq!(said, words("sand-dark.jpg"));
        let runs = |id: &str| fs::exists(format!("/proc/{id}")).unwrap();
        let begun = Instant::now();
        while runs(&first) {
            assert!(begun.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(runs(&second));
        drop(session);
        assert!(hangs.0.wait().unwrap().success());
        let ended = Command::new("kill").arg(second).status().unwrap();
        assert!(ended.success());
    }

    #[test]
    fn a_mistake_is_named_by_check_and_words_it_does_not_know_are_refused() {
        let home = Home::new("theme-checks");
        assert!(home.runs(&["check"]).status.success());
        let file = home.0.join("config/bach/theme.kdl");
        fs::write(file, "version 1\nmode grey\n").unwrap();
        let checked = home.runs(&["check"]);
        assert!(!checked.status.success());
        let said = String::from_utf8(checked.stderr).unwrap();
        assert!(said.contains("theme.kdl:2"), "{said}");
        assert!(!home.runs(&["grey"]).status.success());
        assert!(!home.runs(&[]).status.success());
    }

    #[test]
    fn its_name_and_version_come_first() {
        let told = Home::new("theme-version").runs(&["--version"]);
        let told = String::from_utf8(told.stdout).unwrap();
        let first = format!("bach-theme {}", env!("CARGO_PKG_VERSION"));
        assert_eq!(told.lines().next(), Some(&*first));
    }
}
