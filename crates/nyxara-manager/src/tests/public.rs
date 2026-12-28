//! What the public repository holds is what Nyxara itself uses.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The main folder, and the public part in it. Nothing outside of the full source.
fn folders() -> Option<(PathBuf, PathBuf)> {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Some((top.clone(), top.join("docs/public_repo"))).filter(|(_, public)| public.is_dir())
}

/// After a pull request is merged on GitHub, copy the file from there to its place in the source.
#[test]
fn the_public_copies_are_the_same() {
    let Some((top, public)) = folders() else { return };
    let text = |path: PathBuf| fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display())).replace('\r', "");
    for (one, other) in [("code/places.rs", "crates/nyxara-manager/src/places.rs"), ("mod.schema.json", "mod.schema.json"), ("docs/guide.md", "docs/guide.md"), ("THIRD_PARTY_NOTICES.txt", "assets/THIRD_PARTY_NOTICES.txt")] {
        assert!(text(public.join(one)) == text(top.join(other)), "docs/public_repo/{one} and {other} are not the same");
    }
}

/// The cells of a file with commas between them; a cell in quotes can have commas, and two quotes for one.
fn cells(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut letters = text.trim_start_matches('\u{feff}').chars().filter(|letter| *letter != '\r').peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '"' if quoted && letters.peek() == Some(&'"') => cell.extend(letters.next()),
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            other => cell.push(other),
        }
    }
    rows
}

#[test]
fn translators_have_every_sentence_and_nothing_is_said_differently() {
    let Some((_, public)) = folders() else { return };
    let list: BTreeMap<String, Vec<String>> = cells(&fs::read_to_string(public.join("translations/words.csv")).unwrap()).into_iter().skip(1).map(|row| (row[0].clone(), row[1..].to_vec())).collect();
    let own: BTreeMap<String, Vec<String>> = crate::words::all().iter().map(|row| (row[0].clone(), row[1..].to_vec())).collect();
    let missing: Vec<&String> = own.keys().filter(|text| !list.contains_key(*text)).collect();
    let gone: Vec<&String> = list.keys().filter(|text| !own.contains_key(*text)).collect();
    let other: Vec<&String> = own.iter().filter(|(text, row)| list.get(*text).is_some_and(|there| there != *row)).map(|(text, _)| text).collect();
    assert!(missing.is_empty() && gone.is_empty() && other.is_empty(), "not in words.csv: {missing:#?}\nonly there: {gone:#?}\ndifferent: {other:#?}");
}

/// `{a}` in a translation stands for something that the English sentence has too.
#[test]
fn translations_keep_what_stands_for_something() {
    let marks = |text: &str| pattern!(r"\{([A-Za-z])[^{}]*\}").captures_iter(text).map(|found| found[1].to_string()).collect::<HashSet<_>>();
    let mut seen = HashSet::new();
    for row in crate::words::all() {
        assert!(seen.insert(&row[0]), "twice: {}", row[0]);
        for text in &row[1..] {
            assert!(!text.trim().is_empty() && text.matches('{').count() == text.matches('}').count() && marks(text).is_subset(&marks(&row[0])), "{text}");
        }
    }
}
