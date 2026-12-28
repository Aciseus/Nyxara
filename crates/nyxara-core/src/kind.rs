//! What sort of file something is, by its ending: `type:model` in a search means the endings of `model`.

/// The sorts, each with other words for it and the endings of its files.
const KINDS: [(&str, &[&str], &[&str]); 14] = [
    ("archive", &["rpf"], &["rpf"]),
    ("model", &["mesh", "drawable", "fragment"], &["zdr", "zdd", "zft"]),
    ("texture", &["picture", "image"], &["ztd", "texture", "ttpf", "dds", "png", "jpg", "ico"]),
    ("animation", &["clip", "anim"], &["zcd", "zascd", "zas", "mrf"]),
    ("sound", &["audio", "music"], &["awc"]),
    ("film", &["video", "movie", "bink"], &["bk2"]),
    ("text", &["language"], &["zldbmt", "txt"]),
    ("data", &["meta", "metadata"], &["zmt", "zkit", "xml", "meta", "json", "dat", "ini"]),
    ("map", &["placement"], &["zmap", "ztyp", "zpm", "zhdat"]),
    ("collision", &["bound"], &["zbn", "zbft"]),
    ("navigation", &["nav", "navmesh", "cover"], &["znv", "zcov"]),
    ("effect", &["shader", "particle"], &["zfc", "zlfc", "zpt", "fxdb"]),
    ("script", &["code"], &["zscript"]),
    ("interface", &["ui", "menu"], &["gfx"]),
];

/// The sort of a file, from the ending of its type or, if it has no type, the one in its name.
pub fn of(ending: Option<&str>, name: &str) -> Option<&'static str> {
    let ending = ending.or_else(|| Some(name.rsplit_once('.')?.1))?.to_ascii_lowercase();
    KINDS.iter().find(|(_, _, endings)| endings.contains(&&ending[..])).map(|kind| kind.0)
}

/// The endings that a word for a sort of file means. A word that is none stands for an ending itself.
pub fn endings(word: &str) -> Vec<String> {
    let word = word.to_ascii_lowercase();
    let one = word.strip_suffix('s').unwrap_or(&word);
    let known = KINDS.iter().find(|(name, others, _)| [&word[..], one].iter().any(|word| name == word || others.contains(word)));
    known.map_or_else(|| vec![word.trim_start_matches('.').to_string()], |kind| kind.2.iter().map(|ending| ending.to_string()).collect())
}

#[cfg(test)]
mod tests {
    use nyxara_core::kind::*;

    #[test]
    fn endings_have_a_sort_and_words_have_endings() {
        assert_eq!((of(Some("zdr"), "x"), of(None, "a/intro.BK2"), of(None, "x"), of(Some("odd"), "x.txt")), (Some("model"), Some("film"), None, None));
        assert_eq!((endings("Models"), endings("video"), endings(".zdr"), endings("odd")), (vec!["zdr".into(), "zdd".into(), "zft".into()], vec!["bk2".into()], vec!["zdr".to_string()], vec!["odd".to_string()]));
        let mut all: Vec<_> = KINDS.iter().flat_map(|kind| kind.2).collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
    }
}
