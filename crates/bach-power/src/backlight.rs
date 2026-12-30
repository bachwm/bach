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
        for Light { name, now, full } in lights(folder) {
            let ours = self.0.get(&name).filter(|set| set.to == now);
            let before = ours.map_or(now, |set| set.before);
            let to = (full.saturating_mul(percent) / 100).max(1).min(before);
            if to != now {
                sets(&name, u32::try_from(to).unwrap_or(u32::MAX))?;
            }
            self.0.insert(name, Set { before, to });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::PathBuf;

    use super::*;

    struct Panel(PathBuf);

    impl Panel {
        fn new(name: &str) -> Panel {
            let folder = format!("bach-power-backlight-{}-{name}", std::process::id());
            let folder = std::env::temp_dir().join(folder);
            std::fs::create_dir_all(folder.join("intel_backlight")).unwrap();
            let panel = Panel(folder);
            panel.puts("max_brightness", 400);
            panel
        }

        fn puts(&self, name: &str, value: u64) {
            let file = self.0.join("intel_backlight").join(name);
            std::fs::write(file, format!("{value}\n")).unwrap();
        }

        fn is_at(&self) -> u64 {
            number(&self.0.join("intel_backlight"), "brightness").unwrap()
        }

        fn goes_to(&self, backlight: &mut Backlight, percent: u64) -> u64 {
            let sets = |name: &str, to: u32| {
                assert_eq!(name, "intel_backlight");
                assert_ne!(u64::from(to), self.is_at());
                self.puts("brightness", to.into());
                Ok(())
            };
            backlight.goes_to(&self.0, percent, sets).unwrap();
            self.is_at()
        }
    }

    impl Drop for Panel {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_dimmed_screen_gets_its_brightness_back_however_often_it_was_dimmed() {
        let (panel, mut backlight) = (Panel::new("back"), Backlight::default());
        panel.puts("brightness", 360);
        for (percent, now) in [(70, 280), (50, 200), (60, 240), (100, 360), (70, 280)] {
            assert_eq!(panel.goes_to(&mut backlight, percent), now);
        }
    }

    #[test]
    fn a_brightness_chosen_by_hand_stays_and_a_dark_screen_gets_no_brighter() {
        let (panel, mut backlight) = (Panel::new("hand"), Backlight::default());
        panel.puts("brightness", 360);
        assert_eq!(panel.goes_to(&mut backlight, 70), 280);
        panel.puts("brightness", 300);
        assert_eq!(panel.goes_to(&mut backlight, 100), 300);
        panel.puts("brightness", 90);
        assert_eq!(panel.goes_to(&mut backlight, 70), 90);
        assert_eq!(panel.goes_to(&mut backlight, 100), 90);
        panel.puts("max_brightness", 7);
        panel.puts("brightness", 7);
        assert_eq!(panel.goes_to(&mut backlight, 10), 1, "never quite dark");
    }

    #[test]
    fn a_brightness_that_nobody_set_is_not_remembered() {
        let (panel, mut backlight) = (Panel::new("failed"), Backlight::default());
        panel.puts("brightness", 360);
        let asked = Cell::new(0);
        let refused = backlight.goes_to(&panel.0, 70, |_, to| {
            asked.set(to);
            Err("another session is in front".to_string())
        });
        assert_eq!((refused.is_err(), asked.get()), (true, 280));
        assert_eq!(panel.goes_to(&mut backlight, 70), 280);
        assert_eq!(panel.goes_to(&mut backlight, 100), 360);
        assert!(is_there(&panel.0) && !is_there(&panel.0.join("nowhere")));
    }
}
