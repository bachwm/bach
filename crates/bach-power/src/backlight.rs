use std::collections::BTreeMap;
use std::path::Path;

use crate::supplies::{MOST, number};

pub const FOLDER: &str = "/sys/class/backlight";

struct Light {
    name: String,
    now: u64,
    full: u64,
}

fn lights(folder: &Path) -> impl Iterator<Item = Light> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.take(MOST).filter_map(|entry| {
        let path = entry.path();
        Some(Light {
            name: entry.file_name().into_string().ok()?,
            now: number(&path, "brightness")?,
            full: number(&path, "max_brightness").filter(|full| *full > 0)?,
        })
    })
}

pub fn is_there(folder: &Path) -> bool {
    lights(folder).next().is_some()
}

struct Set {
    percent: Option<u64>,
    before: u64,
    to: u64,
}

#[derive(Default)]
pub struct Backlight(BTreeMap<String, Set>);

impl Backlight {
    pub fn goes_to(
        &mut self,
        folder: &Path,
        percent: u64,
        sets: impl Fn(&str, u32) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut all = Ok(());
        for Light { name, now, full } in lights(folder) {
            let set = self.0.get(&name);
            if set.is_some_and(|set| set.percent == Some(percent)) {
                continue;
            }
            let ours = set.filter(|set| set.to == now);
            let before = ours.map_or(now, |set| set.before);
            let to = (full.saturating_mul(percent) / 100).max(1).min(before);
            let mut set = Set {
                percent: Some(percent),
                before,
                to,
            };
            if to != now
                && let Err(why) = sets(&name, u32::try_from(to).unwrap_or(u32::MAX))
            {
                all = Err(why);
                (set.percent, set.to) = (None, now);
            }
            self.0.insert(name, set);
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    const ONE: &str = "intel_backlight";
    const OTHER: &str = "nvidia_0";

    struct Panels(PathBuf);

    impl Panels {
        fn new(test: &str, names: &[&str]) -> Panels {
            let folder = format!("bach-power-backlight-{}-{test}", std::process::id());
            let panels = Panels(std::env::temp_dir().join(folder));
            for name in names {
                std::fs::create_dir_all(panels.0.join(name)).unwrap();
                panels.puts(name, "max_brightness", 400);
                panels.puts(name, "brightness", 360);
            }
            panels
        }

        fn puts(&self, panel: &str, file: &str, value: u64) {
            let file = self.0.join(panel).join(file);
            std::fs::write(file, format!("{value}\n")).unwrap();
        }

        fn at(&self, panel: &str) -> u64 {
            number(&self.0.join(panel), "brightness").unwrap()
        }

        fn go_to(&self, backlight: &mut Backlight, percent: u64, refuses: &str) -> bool {
            let sets = |name: &str, to: u32| {
                assert_ne!(u64::from(to), self.at(name));
                if name == refuses {
                    return Err("another session is in front".to_string());
                }
                self.puts(name, "brightness", to.into());
                Ok(())
            };
            backlight.goes_to(&self.0, percent, sets).is_ok()
        }
    }

    impl Drop for Panels {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_dimmed_screen_gets_its_brightness_back_however_often_it_was_dimmed() {
        let (panel, mut backlight) = (Panels::new("back", &[ONE]), Backlight::default());
        for (percent, now) in [(70, 280), (50, 200), (60, 240), (100, 360), (70, 280)] {
            assert!(panel.go_to(&mut backlight, percent, ""));
            assert_eq!(panel.at(ONE), now);
        }
    }

    #[test]
    fn a_brightness_chosen_by_hand_stays_and_a_dark_screen_gets_no_brighter() {
        let (panel, mut backlight) = (Panels::new("hand", &[ONE]), Backlight::default());
        for (by_hand, percent, now) in
            [(360, 70, 280), (300, 100, 300), (90, 70, 90), (90, 100, 90)]
        {
            panel.puts(ONE, "brightness", by_hand);
            assert!(panel.go_to(&mut backlight, percent, ""));
            assert_eq!(panel.at(ONE), now);
        }
        panel.puts(ONE, "max_brightness", 7);
        panel.puts(ONE, "brightness", 7);
        assert!(panel.go_to(&mut backlight, 10, ""));
        assert_eq!(panel.at(ONE), 1, "never quite dark");
    }

    #[test]
    fn a_brightness_that_nobody_set_is_not_remembered() {
        let (panel, mut backlight) = (Panels::new("refused", &[ONE]), Backlight::default());
        assert!(!panel.go_to(&mut backlight, 70, ONE));
        assert_eq!(panel.at(ONE), 360);
        panel.puts(ONE, "brightness", 280);
        assert!(panel.go_to(&mut backlight, 100, ""));
        assert_eq!(panel.at(ONE), 280);
        assert!(panel.go_to(&mut backlight, 70, ""));
        panel.puts(ONE, "brightness", 320);
        assert!(!panel.go_to(&mut backlight, 50, ONE));
        for (percent, now) in [(70, 280), (100, 320)] {
            assert!(panel.go_to(&mut backlight, percent, ""));
            assert_eq!(panel.at(ONE), now);
        }
        assert!(is_there(&panel.0) && !is_there(&panel.0.join("nowhere")));
    }

    #[test]
    fn a_screen_that_refuses_holds_no_other_up_and_is_tried_again_alone() {
        for (bad, good) in [(ONE, OTHER), (OTHER, ONE)] {
            let (panels, mut backlight) = (Panels::new(bad, &[ONE, OTHER]), Backlight::default());
            let are_at = |bad_at, good_at| (panels.at(bad), panels.at(good)) == (bad_at, good_at);
            assert!(!panels.go_to(&mut backlight, 70, bad));
            assert!(are_at(360, 280));
            panels.puts(good, "brightness", 320);
            assert!(panels.go_to(&mut backlight, 70, ""));
            assert!(are_at(280, 320), "the brightness chosen by hand stays");
            assert!(!panels.go_to(&mut backlight, 50, bad));
            assert!(are_at(280, 200));
            assert!(!panels.go_to(&mut backlight, 100, bad));
            assert!(are_at(280, 320));
            assert!(panels.go_to(&mut backlight, 100, ""));
            assert!(are_at(360, 320));
        }
    }
}
