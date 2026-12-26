use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const KEPT: &str = "packaging/licences";
const BEGINNINGS: [&str; 7] = [
    "licence",
    "license",
    "copying",
    "copyright",
    "notice",
    "unlicense",
    "ofl",
];
const VENDORED: &str = "vendor";
const SHOWS: &str = "{p}|{l}";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Library {
    name: String,
    version: String,
    licence: String,
    folder: PathBuf,
}

#[derive(Debug, Default)]
pub struct Notices {
    texts: BTreeMap<String, BTreeSet<String>>,
    without: BTreeSet<String>,
    kept: BTreeMap<String, String>,
    used: BTreeSet<String>,
}

pub fn built_in(
    folder: &Path,
    crates: &[&str],
    more: &[String],
) -> Result<BTreeSet<Library>, String> {
    let mut tree = cargo(folder, "tree", more);
    tree.args(["--edges", "normal,no-proc-macro", "--prefix", "none"]);
    tree.args(["--format", SHOWS]);
    for name in crates {
        tree.args(["--package", name]);
    }
    let tree = says(tree)?;
    let mut metadata = cargo(folder, "metadata", more);
    metadata.args(["--format-version", "1", "--filter-platform"]);
    metadata.arg(format!("{}-unknown-linux-gnu", std::env::consts::ARCH));
    let metadata: serde_json::Value = serde_json::from_str(&says(metadata)?)
        .map_err(|e| format!("cannot read what cargo metadata says: {e}"))?;
    let folders = folders(&metadata)?;
    let vendored = folder.join(VENDORED);
    let mut found = BTreeSet::new();
    for line in tree.lines().filter(|line| !line.is_empty()) {
        let library = library(line, &folders)?;
        if library.folder.starts_with(&vendored) || !library.folder.starts_with(folder) {
            found.insert(library);
        }
    }
    Ok(found)
}

fn cargo(folder: &Path, asks: &str, more: &[String]) -> Command {
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command
        .current_dir(folder)
        .args([asks, "--locked"])
        .args(more);
    command
}

fn says(mut command: Command) -> Result<String, String> {
    let output = command
        .output()
        .map_err(|e| format!("cannot start {command:?}: {e}"))?;
    if output.status.success() {
        String::from_utf8(output.stdout).map_err(|_| format!("{command:?} did not write text"))
    } else {
        Err(format!(
            "{command:?} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn folders(metadata: &serde_json::Value) -> Result<BTreeMap<(String, String), PathBuf>, String> {
    let packages = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or("cargo metadata names no packages")?;
    packages
        .iter()
        .map(|package| {
            let text = |key: &str| {
                package
                    .get(key)
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| format!("cargo metadata has a package without `{key}`"))
            };
            let folder = Path::new(text("manifest_path")?)
                .parent()
                .ok_or("a manifest lies in no folder")?;
            let named = (text("name")?.to_string(), text("version")?.to_string());
            Ok((named, folder.to_path_buf()))
        })
        .collect()
}

fn library(line: &str, folders: &BTreeMap<(String, String), PathBuf>) -> Result<Library, String> {
    let unclear = || format!("cargo tree says what cannot be read: {line}");
    let (package, licence) = line.rsplit_once('|').ok_or_else(unclear)?;
    let mut words = package.split(' ');
    let name = words.next().ok_or_else(unclear)?;
    let version = words
        .next()
        .and_then(|version| version.strip_prefix('v'))
        .ok_or_else(unclear)?;
    let named = (name.to_string(), version.to_string());
    let folder = folders.get(&named).ok_or_else(unclear)?;
    let (name, version) = named;
    Ok(Library {
        name,
        version,
        licence: licence.trim_end_matches(" (*)").to_string(),
        folder: folder.clone(),
    })
}

impl Notices {
    pub fn new(root: &Path) -> Result<Notices, String> {
        let folder = root.join(KEPT);
        let mut kept = BTreeMap::new();
        for path in files(&folder)? {
            let name = path
                .file_stem()
                .and_then(|name| name.to_str())
                .ok_or_else(|| format!("{} has no name that can be read", path.display()))?;
            let text = text(&path)?;
            if !text.trim().is_empty() {
                kept.insert(name.to_string(), text);
            }
        }
        Ok(Notices {
            kept,
            ..Notices::default()
        })
    }

    pub fn add(&mut self, whose: &str, text: &str) {
        let text = text.replace('\r', "").trim_matches('\n').to_string();
        if text.trim().is_empty() {
            self.without.insert(whose.to_string());
            return;
        }
        self.texts
            .entry(text)
            .or_default()
            .insert(whose.to_string());
    }

    pub fn takes(&mut self, libraries: &BTreeSet<Library>) -> Result<(), String> {
        for library in libraries {
            let named = format!("{} {} ({})", library.name, library.version, library.licence);
            let mut own = Vec::new();
            for path in files(&library.folder)? {
                if is_licence(&path) {
                    own.push(text(&path)?);
                }
            }
            own.retain(|text| !text.trim().is_empty());
            if own.is_empty() {
                match self.kept.get(&library.name).cloned() {
                    Some(text) => {
                        self.used.insert(library.name.clone());
                        self.add(&named, &text);
                    }
                    None => {
                        self.without.insert(named);
                    }
                }
                continue;
            }
            for text in own {
                self.add(&named, &text);
            }
        }
        Ok(())
    }

    pub fn written(self) -> Result<String, String> {
        if !self.without.is_empty() {
            let named: Vec<String> = self.without.into_iter().collect();
            return Err(format!(
                "no licence text for {}; put the one of its repository into {KEPT}/NAME.txt",
                named.join(", ")
            ));
        }
        let idle: Vec<&String> = self
            .kept
            .keys()
            .filter(|name| !self.used.contains(*name))
            .collect();
        if !idle.is_empty() {
            return Err(format!(
                "{KEPT} has a text that nothing needs any more: {idle:?}"
            ));
        }
        let mut out = String::from(
            "Bach's programs have the libraries and fonts of others built in.\nEach text below is preceded by the names of those that it came with.\n",
        );
        for (text, whose) in &self.texts {
            out.push_str(&format!("\n{}\n\n", "=".repeat(78)));
            for whose in whose {
                out.push_str(&format!("{whose}\n"));
            }
            out.push_str(&format!("\n{text}\n"));
        }
        Ok(out)
    }
}

fn files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let problem = |e: std::io::Error| format!("cannot read {}: {e}", folder.display());
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).map_err(problem)? {
        let path = entry.map_err(problem)?.path();
        if path.is_file() {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

fn is_licence(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_lowercase)
        .is_some_and(|name| BEGINNINGS.iter().any(|begins| name.starts_with(begins)))
}

fn text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(name: &str, folder: &Path) -> BTreeSet<Library> {
        BTreeSet::from([Library {
            name: name.to_string(),
            version: "1.0.0".to_string(),
            licence: "MIT".to_string(),
            folder: folder.to_path_buf(),
        }])
    }

    fn scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("bach-notices-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        for inner in ["with", "same", "without", KEPT] {
            fs::create_dir_all(folder.join(inner)).unwrap();
        }
        fs::write(folder.join("with/LICENSE-MIT"), "one text\r\n").unwrap();
        fs::write(folder.join("with/README.md"), "read me").unwrap();
        fs::write(folder.join("same/License.txt"), "\none text\n\n").unwrap();
        folder
    }

    #[test]
    fn a_text_is_written_once_under_the_names_of_all_that_brought_it() {
        let root = scratch("once");
        let mut notices = Notices::new(&root).unwrap();
        for name in ["with", "same"] {
            notices.takes(&library(name, &root.join(name))).unwrap();
        }
        notices.add("a font", "another text");
        let mut empty = Notices::new(&root).unwrap();
        empty.add("another font", "\n \n");
        let why = empty.written().unwrap_err();
        assert!(why.contains("no licence text for another font"), "{why}");
        let written = notices.written().unwrap();
        assert_eq!(written.matches("one text").count(), 1, "{written}");
        assert!(
            written.contains("\nsame 1.0.0 (MIT)\nwith 1.0.0 (MIT)\n\none text\n"),
            "{written}"
        );
        assert!(written.contains("\na font\n\nanother text\n"), "{written}");
        assert!(!written.contains("read me"), "{written}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_library_without_a_text_is_an_error_until_one_is_kept_for_it() {
        let root = scratch("without");
        let libraries = library("bare", &root.join("without"));
        let takes = || {
            let mut notices = Notices::new(&root).unwrap();
            notices.takes(&libraries).unwrap();
            notices.written()
        };
        let why = takes().unwrap_err();
        assert!(
            why.contains("no licence text for bare 1.0.0 (MIT)"),
            "{why}"
        );
        fs::write(root.join("without/LICENSE"), "").unwrap();
        fs::write(root.join(KEPT).join("bare.txt"), " \n").unwrap();
        let why = takes().unwrap_err();
        assert!(
            why.contains("no licence text for bare 1.0.0 (MIT)"),
            "{why}"
        );
        fs::write(root.join(KEPT).join("bare.txt"), "found elsewhere").unwrap();
        assert!(
            takes()
                .unwrap()
                .contains("bare 1.0.0 (MIT)\n\nfound elsewhere")
        );
        fs::write(
            root.join(KEPT).join("gone.txt"),
            "of a library that is gone",
        )
        .unwrap();
        let why = takes().unwrap_err();
        assert!(
            why.contains("nothing needs any more") && why.contains("gone"),
            "{why}"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
