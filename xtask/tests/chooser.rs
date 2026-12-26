#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const WRITTEN: &str = "# written by Bach's hands-on.sh\n";

    struct Home(PathBuf);

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Home {
        fn new(name: &str) -> Home {
            let folder =
                std::env::temp_dir().join(format!("bach-chooser-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(folder.join("xdg-desktop-portal-wlr")).unwrap();
            Home(folder)
        }

        fn at(&self, name: &str) -> PathBuf {
            self.0.join("xdg-desktop-portal-wlr").join(name)
        }

        fn read(&self, name: &str) -> Option<String> {
            fs::read_to_string(self.at(name)).ok()
        }

        fn runs(&self, bachctl: &str) -> String {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
            let ran = Command::new("bash")
                .arg(root.join("scripts/portal-chooser.sh"))
                .arg(&self.0)
                .arg(bachctl)
                .arg(root.join("share/xdg-desktop-portal-wlr/Bach"))
                .output()
                .unwrap();
            assert!(ran.status.success(), "{ran:?}");
            String::from_utf8(ran.stdout).unwrap()
        }
    }

    #[test]
    fn the_chooser_is_written_with_the_path_of_bachctl_and_written_again() {
        let home = Home::new("written");
        for bin in ["/a/bachctl", "/b b/bachctl"] {
            assert_eq!(home.runs(bin), "");
            let wanted =
                format!("{WRITTEN}[screencast]\nchooser_type=dmenu\nchooser_cmd='{bin}' choose\n");
            assert_eq!(home.read("Bach"), Some(wanted));
        }
        assert_eq!(fs::read_dir(home.at("")).unwrap().count(), 1);
    }

    #[test]
    fn a_shell_finds_bachctl_in_a_folder_with_any_name() {
        let home = Home::new("quoted");
        let folder = home.0.join("Ada's | \\ & $x \"y\" #z");
        fs::create_dir_all(&folder).unwrap();
        let bachctl = folder.join("bachctl");
        std::os::unix::fs::symlink("/bin/echo", &bachctl).unwrap();
        home.runs(bachctl.to_str().unwrap());
        let text = home.read("Bach").unwrap();
        let command = text
            .lines()
            .find_map(|line| line.strip_prefix("chooser_cmd="))
            .unwrap();
        let ran = Command::new("sh").args(["-c", command]).output().unwrap();
        assert_eq!(ran.stdout, b"choose\n", "{command}");
    }

    #[test]
    fn settings_of_the_person_s_own_for_the_portal_stay_in_force() {
        let home = Home::new("own");
        let own = "[screencast]\nchooser_type=simple\nchooser_cmd=mine\n";
        fs::write(home.at("config"), own).unwrap();
        assert!(home.runs("/a/bachctl").contains("picked as it says"));
        assert_eq!(
            (home.read("Bach"), home.read("config").as_deref()),
            (None, Some(own))
        );

        fs::write(home.at("Bach"), format!("{WRITTEN}old")).unwrap();
        assert!(home.runs("/a/bachctl").contains("took "));
        assert_eq!(home.read("Bach"), None);

        fs::write(home.at("config"), "[screencast]\nmax_fps=30\n").unwrap();
        let said = home.runs("/a/bachctl");
        assert!(said.contains("chooser_cmd='/a/bachctl' choose"), "{said}");
        assert_eq!(home.read("Bach"), None);

        fs::write(home.at("Bach"), own).unwrap();
        assert!(home.runs("/a/bachctl").contains("picked as it says"));
        assert_eq!(home.read("Bach").as_deref(), Some(own));
    }
}
