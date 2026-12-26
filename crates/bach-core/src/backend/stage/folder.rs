use std::fs::DirBuilder;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

pub struct Folder(PathBuf);

impl Folder {
    pub fn within(parent: &Path) -> Result<Folder, String> {
        let path = parent.join(format!("bach-stage-{}", std::process::id()));
        DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .map_err(|error| format!("cannot make {}: {error}", path.display()))?;
        Ok(Folder(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn the_folder_is_new_for_its_owner_alone_and_goes_with_the_stage() {
        let folder = Folder::within(&std::env::temp_dir()).unwrap();
        let path = folder.path().to_path_buf();
        assert_eq!(std::fs::read_dir(&path).unwrap().count(), 0);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        let again = Folder::within(&std::env::temp_dir()).map(|_| ());
        assert!(again.unwrap_err().starts_with("cannot make /"));
        std::fs::write(path.join("left"), "by a program").unwrap();
        drop(folder);
        assert!(!path.exists());
    }
}
