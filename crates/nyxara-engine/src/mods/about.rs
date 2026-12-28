//! What a mod says about itself, in the file `nyxara-mod.json` in its folder:
//!
//! ```json
//! { "name": "Quiet Nights", "version": "1.0", "author": "…", "description": "…", "build": "1.0.2.1", "order": 1,
//!   "files": ["common.rpf/data/x.txt"] }
//! ```
//!
//! `build` is the version of the game that it was made for, and `order` the place it wants among the installed mods.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::safe;
use serde_json::Value;
use std::path::Path;

pub const FILE: &str = "nyxara-mod.json";

#[derive(Clone, Debug)]
pub struct About(pub Value);

impl About {
    /// What the mod in `folder` says, if it says something.
    pub fn found(folder: &Path) -> Result<Option<About>> {
        let file = folder.join(FILE);
        if !file.is_file() {
            return Ok(None);
        }
        nyxara_engine::mods::read_json(&file).map(|value| Some(About(value)))
    }

    /// The same for a mod that is to be installed. It has to be right then.
    pub fn read(folder: &Path) -> Result<About> {
        let about = About::found(folder)?.with_context(|| format!("there is no {FILE} in {}, which makes a folder a mod", folder.display()))?;
        about.check(folder)?;
        Ok(about)
    }

    fn text(&self, key: &str) -> &str {
        self.0[key].as_str().unwrap_or_default()
    }

    pub fn name(&self) -> &str {
        self.text("name")
    }

    pub fn is(&self, name: &str) -> bool {
        self.name().eq_ignore_ascii_case(name)
    }

    pub fn version(&self) -> &str {
        self.text("version")
    }

    pub fn build(&self) -> &str {
        self.text("build")
    }

    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.0["files"].as_array().into_iter().flatten().filter_map(Value::as_str)
    }

    /// The place it wants, counted from 0.
    pub fn place(&self) -> Option<usize> {
        (self.0["order"].as_u64()? as usize).checked_sub(1)
    }

    /// Names become paths, and mods can come from anywhere: none may lead out of the mod's folder.
    pub fn check(&self, folder: &Path) -> Result<()> {
        check_name(self.name())?;
        let listed = self.0["files"].as_array().filter(|files| !files.is_empty()).with_context(|| format!("{FILE} lists no files"))?;
        for file in listed {
            let path = file.as_str().with_context(|| format!("{FILE}: {file} is not the path of a file"))?;
            ensure!(safe(path) == path, "{path:?} cannot be the path of a mod's file: it starts in the mod's folder, has / between the folders, and only has names that Windows allows");
            for (end, _) in path.match_indices('/').chain([(path.len(), "")]) {
                let link = folder.join(&path[..end]).symlink_metadata().is_ok_and(|about| about.file_type().is_symlink());
                ensure!(!link, "{path}: {} is a link to another place, but the files of a mod have to be in its folder", &path[..end]);
            }
            ensure!(folder.join(path).is_file(), "{FILE} lists {path}, but there is no such file");
        }
        ensure!(self.0["order"].is_null() || self.place().is_some(), "{FILE}: the order has to be a number from 1 on");
        Ok(())
    }
}

/// A mod gets a folder of its name.
fn check_name(name: &str) -> Result<()> {
    let known = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_' | '.' | ' ');
    let right = !name.starts_with('.') && name.chars().all(known) && safe(name) == name;
    ensure!(right, "{name:?} cannot be the name of a mod: it needs letters and digits, can have - _ . and spaces inside, and must not be one that Windows uses itself, such as CON");
    Ok(())
}

#[cfg(test)]
mod tests {
    use nyxara_engine::mods::about::*;
    use nyxara_engine::tests::Folder;
    use serde_json::json;

    #[test]
    fn only_harmless_names_are_taken() {
        for name in ["Quiet Nights", "a", "v1.0_b-2"] {
            check_name(name).unwrap();
        }
        for name in ["", ".a", "a.", "a ", "a/b", "a\\b", "C:", "nul", "Com1", "é", ".."] {
            assert!(check_name(name).is_err(), "{name}");
        }
        let folder = Folder::new();
        folder.file("m/a.rpf/x.txt", b"x");
        folder.file("secret.txt", b"x");
        let mod_folder = folder.0.join("m");
        let check = |value: Value| About(value).check(&mod_folder);
        check(json!({ "name": "m", "files": ["a.rpf/x.txt"], "order": 1 })).unwrap();
        for path in ["../secret.txt", "a.rpf/../../secret.txt", "/secret.txt", "a.rpf\\x.txt", "C:x", "./a.rpf/x.txt", "a.rpf//x.txt", "a.rpf./x.txt", "a.rpf/x.txt.", "a.rpf/x.txt ", "a.rpf/x.txt:y", "a.rpf/con.txt", ""] {
            let error = check(json!({ "name": "m", "files": [path] })).unwrap_err().to_string();
            assert!(error.contains("cannot be the path"), "{path}: {error}");
        }
        assert!(check(json!({ "name": "m", "files": ["a.rpf/y.txt"] })).unwrap_err().to_string().contains("there is no such file"));
        for value in [json!({}), json!({ "name": "m" }), json!({ "name": "m", "files": [] }), json!({ "name": "m", "files": [1] }),
            json!({ "name": "m", "files": ["a.rpf/x.txt"], "order": 0 }), json!({ "name": "m", "files": ["a.rpf/x.txt"], "order": "first" })] {
            assert!(check(value.clone()).is_err(), "{value}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn links_out_of_the_folder_are_refused() {
        let folder = Folder::new();
        folder.file("m/a.rpf/x.txt", b"x");
        folder.file("other/y.txt", b"x");
        let link = folder.0.join("m/a.rpf/link");
        // needs no rights, unlike a symbolic link
        let made = std::process::Command::new("cmd").arg("/c").arg("mklink").arg("/J").args([&link, &folder.0.join("other")].map(|path| path.to_string_lossy().replace('/', "\\"))).output().unwrap();
        assert!(made.status.success(), "{made:?}");
        let error = About(json!({ "name": "m", "files": ["a.rpf/link/y.txt"] })).check(&folder.0.join("m")).unwrap_err().to_string();
        assert!(error.contains("a.rpf/link is a link to another place"), "{error}");
        let files = nyxara_engine::pack::files_in(&folder.0.join("m")).unwrap();
        assert_eq!(files.iter().map(|(path, _)| &path[..]).collect::<Vec<_>>(), ["a.rpf/x.txt"]);
        std::fs::remove_dir(link).unwrap();
    }
}
