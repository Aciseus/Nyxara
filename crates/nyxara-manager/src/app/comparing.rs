//! A file of the mod that is being made beside the one of the game, in the same form.

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::app::App;
use nyxara_manager::archives::{is_store, Item};
use nyxara_manager::compare::{lines, Line};
use nyxara_manager::disk;
use nyxara_manager::util::{human_size, safe_rel};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Lines before and after a change.
const AROUND: usize = 3;
/// Lines that are sent; nobody reads more, and the page stays quick.
const MOST_LINES: usize = 6000;
/// Texts longer than this are only counted.
const LONGEST: u64 = 24 << 20;

/// The places in the game that a file of the mod can belong to: `a.rpf/b.zdr.glb` to `a.rpf/b.zdr.glb` or `a.rpf/b.zdr`, and
/// `a.rpf/b.ztd/c.png` to `a.rpf/b.ztd` too.
fn owners(place: &str) -> Vec<String> {
    let without = |path: &str| path.rsplit_once('.').filter(|(stem, ending)| !stem.is_empty() && !stem.ends_with('/') && !ending.contains('/')).map(|(stem, _)| stem.to_string());
    let folder = place.rsplit_once('/').map(|(folder, _)| folder.to_string());
    [Some(place.to_string()), without(place), folder].into_iter().flatten().collect()
}

fn kind_of(file: &Path) -> &'static str {
    match disk::ending(file).as_str() {
        ".glb" => "model",
        ".png" | ".dds" | ".jpg" | ".jpeg" | ".bmp" => "picture",
        ".wav" | ".opus" | ".ogg" | ".mp3" | ".flac" => "sound",
        _ => "",
    }
}

/// The file as text, if it is one.
fn text_of(data: &[u8]) -> Option<&str> {
    let plain = !data.iter().take(1 << 16).any(|&byte| byte < 9 || (14..32).contains(&byte));
    std::str::from_utf8(data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data)).ok().filter(|_| plain)
}

impl App {
    /// The file of the game that this file of the mod changes.
    fn changed_item(&self, place: &str) -> Result<Item> {
        for path in owners(place) {
            if let Some(item) = self.manager.file_at(&path)? { return Ok(item); }
            if let Ok(item) = self.item(&path) { return Ok(item); }
        }
        bail!("Your game has no such file. It is new in your mod.")
    }

    /// The game's version of a file of the mod, in the form that the mod has it in.
    fn before(&self, item: &Item, place: &str, holder: &Path) -> Result<PathBuf> {
        let mm = &self.manager;
        let target = holder.join(place);
        if item.path == place {
            disk::make_parent(&target)?;
            mm.save_original(place, &target)?;
            return Ok(target);
        }
        let made = mm.export_file(&item.path, holder, 0)?;
        if target.is_file() {
            return Ok(target);
        }
        // the same picture can be there under another ending, and a replaced one under another name
        let same = |file: &&PathBuf| disk::stem(file) == disk::stem(&target);
        let sort = |file: &&PathBuf| kind_of(file) == kind_of(&target);
        made.iter().filter(sort).find(same).or_else(|| made.iter().find(sort)).cloned().ok_or_else(|| anyhow!("The game's version of this file has another form, so the two can't be compared."))
    }

    /// Both versions of a file: what they are, where the page finds them, and what is different.
    pub fn rpf_compare(self: &Arc<Self>, place: String) -> Result<Value> {
        let place = safe_rel(&place)?;
        let own = self.manager.archives.changes()?.into_iter().find(|one| one.place == place).ok_or_else(|| anyhow!("This file is not in your mod any more."))?;
        if is_store(&place) {
            bail!("Choose a picture inside this texture store.");
        }
        let item = self.changed_item(&place)?;
        let holder = disk::Box::new(&self.manager.paths.tmp(), "compare")?;
        let old = self.before(&item, &place, &holder)?;
        let sizes = [&old, &own.path].map(|file| disk::size(file).unwrap_or(0));
        let mut found = json!({"place": place, "path": item.path, "kind": "bytes", "old": {"s": human_size(sizes[0] as f64)}, "new": {"s": human_size(sizes[1] as f64)}});
        if sizes.iter().all(|size| *size <= LONGEST) || kind_of(&own.path).is_empty() {
            let [a, b] = [disk::read(&old)?, disk::read(&own.path)?];
            found["same"] = (a == b).into();
            if kind_of(&own.path).is_empty() {
                if let Some((a, b)) = text_of(&a).zip(text_of(&b)).filter(|_| sizes.iter().all(|size| *size <= LONGEST)) {
                    let (all, gone, added) = lines(a, b, AROUND);
                    (found["kind"], found["gone"], found["added"], found["more"]) = ("text".into(), gone.into(), added.into(), all.len().saturating_sub(MOST_LINES).into());
                    found["lines"] = all.iter().take(MOST_LINES).map(|line| match line {
                        Line::Same(text) => json!([0, text]),
                        Line::Old(text) => json!([-1, text]),
                        Line::New(text) => json!([1, text]),
                        Line::Left(count) => json!([2, count]),
                    }).collect();
                } else {
                    let at = a.iter().zip(&b).position(|(a, b)| a != b).unwrap_or(a.len().min(b.len()));
                    let other = a.iter().zip(&b).filter(|(a, b)| a != b).count() + a.len().abs_diff(b.len());
                    (found["first"], found["other"]) = (at.into(), other.into());
                }
                return Ok(found);
            }
        }
        // pictures, models and sounds: the page loads both by addresses that last as long as the page shows them
        let shelf = self.manager.paths.tmp().join("compare_view");
        let _ = disk::remove_tree(&shelf);
        disk::make_dir(&shelf)?;
        let kept = [("old", &old), ("new", &own.path)].into_iter().map(|(name, file)| {
            let target = shelf.join(format!("{name}{}", disk::ending(file)));
            disk::copy(file, &target)?;
            Ok(target)
        }).collect::<Result<Vec<_>>>()?;
        let kind = kind_of(&own.path);
        let files = if kind == "picture" { kept.iter().map(|file| self.readable(file).ok_or_else(|| anyhow!("This picture can't be shown."))).collect::<Result<Vec<_>>>()? } else { kept };
        let mark = format!("c{}", nyxara_manager::util::token(8));
        found["kind"] = kind.into();
        for (at, name) in ["old", "new"].into_iter().enumerate() { found[name]["src"] = format!("view/{mark}/{at}").into(); }
        self.show(mark, files);
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use nyxara_manager::app::comparing::*;

    #[test]
    fn a_changed_file_belongs_to_one_of_the_game() {
        assert_eq!(owners("a.rpf/b.zdr.glb"), ["a.rpf/b.zdr.glb", "a.rpf/b.zdr", "a.rpf"]);
        assert_eq!(owners("a.rpf/b.ztd/c.png"), ["a.rpf/b.ztd/c.png", "a.rpf/b.ztd/c", "a.rpf/b.ztd"]);
        assert_eq!(owners("a"), ["a"]);
    }

    #[test]
    fn what_a_file_is() {
        assert_eq!(["a.glb", "a.PNG", "a.opus", "a.xml", "a"].map(|name| kind_of(Path::new(name))), ["model", "picture", "sound", "", ""]);
        assert_eq!((text_of(b"\xEF\xBB\xBFa\tb\n"), text_of(b"a\0b"), text_of(b"\xFF\xFE")), (Some("a\tb\n"), None, None));
    }
}
