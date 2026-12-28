//! What is in `docs` is what Nyxara itself uses.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The folder with everything to read, and the main folder. Nothing outside of the full source.
fn docs() -> Option<(PathBuf, PathBuf)> {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Some((top.join("docs"), top)).filter(|(docs, _)| docs.is_dir())
}

#[test]
fn the_licences_to_read_are_those_in_the_program() {
    let Some((docs, top)) = docs() else { return };
    let text = |path: PathBuf| fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display())).replace('\r', "");
    let program = text(top.join("assets/THIRD_PARTY_NOTICES.txt"));
    // On GitHub the documents can be in the main folder.
    let page = text([&docs, &top].map(|folder| folder.join("THIRD_PARTY_NOTICES.md")).into_iter().find(|file| file.is_file()).expect("no THIRD_PARTY_NOTICES.md"));
    let lines: HashSet<&str> = page.lines().map(str::trim).collect();
    let bar = "=".repeat(80);
    let (_, libraries) = program.split_once(&bar).unwrap();
    let missing: Vec<&str> = libraries
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && *line != bar && !lines.contains(line) && !page.contains(&line.replacen("  ", " — ", 1)))
        .collect();
    assert!(missing.is_empty(), "run npm run notices: {missing:?}");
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
    let Some((docs, _)) = docs() else { return };
    let list: BTreeMap<String, Vec<String>> = cells(&fs::read_to_string(docs.join("words.csv")).unwrap()).into_iter().skip(1).map(|row| (row[0].clone(), row[1..].to_vec())).collect();
    let own: BTreeMap<String, Vec<String>> = nyxara_manager::words::all().iter().map(|row| (row[0].clone(), row[1..].to_vec())).collect();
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
    for row in nyxara_manager::words::all() {
        assert!(seen.insert(&row[0]), "twice: {}", row[0]);
        for text in &row[1..] {
            assert!(!text.trim().is_empty() && text.matches('{').count() == text.matches('}').count() && marks(text).is_subset(&marks(&row[0])), "{text}");
        }
    }
}
