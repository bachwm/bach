use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

use bach_signs::icons::{Folder, Folders, Icons};
use bach_signs::{App, Sign, Signs};

const SHIPPED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../share/bach/icons");

pub struct Place(PathBuf);

impl Place {
    pub fn new() -> Place {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("bach-map-{}-{number}", std::process::id());
        let place = env::temp_dir().join(name);
        fs::create_dir(&place).unwrap();
        Place(place)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn icons() -> Icons {
    Icons::of(Folders {
        own: Arc::default(),
        shipped: Arc::new(Folder::at(Path::new(SHIPPED)).unwrap()),
    })
}

pub fn sign_of(app: &str, title: &str) -> Sign {
    let runs = &[];
    Signs::default().of(App { app, title, runs }, &icons())
}
