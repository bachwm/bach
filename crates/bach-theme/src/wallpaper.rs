use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;

use bach_theme::LOOKS_EVERY;

#[derive(Default)]
pub struct Wallpaper {
    wanted: PathBuf,
    hangs: Option<Child>,
}

impl Wallpaper {
    pub fn shows(&mut self, picture: PathBuf, say: impl Fn(&str)) {
        if picture == self.wanted {
            return;
        }
        let new = Command::new("swaybg")
            .args(["--mode", "fill", "--image"])
            .arg(&picture)
            .stdin(Stdio::null())
            .spawn();
        self.wanted = picture;
        match new {
            Ok(mut new) => {
                sleep(LOOKS_EVERY);
                match new.try_wait() {
                    Ok(Some(_)) => say("swaybg ended: the wallpaper stays as it was"),
                    _ => {
                        if let Some(mut old) = self.hangs.replace(new) {
                            let _ = old.kill();
                            let _ = old.wait();
                        }
                    }
                }
            }
            Err(error) => say(&format!("cannot start swaybg: {error}")),
        }
    }
}
