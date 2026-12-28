//! The sentences that the program itself says, outside of its page: titles of dialogs, the tray, notes of Windows. The page's own list
//! of words has them too, so every sentence is translated in one place.

use regex::Regex;
use std::sync::LazyLock;

pub const LANGUAGES: [&str; 3] = ["English", "Spanish", "Russian"];

static ROWS: LazyLock<Vec<[String; 3]>> = LazyLock::new(|| rows(include_str!("../../../src/lib/words.ts")));

/// Every sentence with its translations.
pub fn all() -> &'static [[String; 3]] {
    &ROWS
}

/// Every row of `export const WORDS = [['…', '…', '…'], …];`
fn rows(source: &str) -> Vec<[String; 3]> {
    let list = source.split_once("export const WORDS").and_then(|(_, list)| list.split_once("];")).map_or("", |(list, _)| list);
    let (mut texts, mut letters) = (Vec::new(), list.chars());
    while let Some(quote) = letters.find(|letter| matches!(letter, '\'' | '"' | '`')) {
        let mut text = String::new();
        while let Some(letter) = letters.next().filter(|letter| *letter != quote) {
            text.push(match letter {
                '\\' => match letters.next() { Some('n') => '\n', Some(other) => other, None => break },
                other => other,
            });
        }
        texts.push(text);
    }
    texts.chunks_exact(3).map(|row| [row[0].clone(), row[1].clone(), row[2].clone()]).collect()
}

/// The text in that language. What nobody translated stays in English.
pub fn say(language: &str, text: &str) -> String {
    let Some(column) = LANGUAGES.iter().position(|one| *one == language).filter(|column| *column > 0) else { return text.into() };
    for row in ROWS.iter() {
        if row[0] == text {
            return row[column].clone();
        }
        if row[0].contains("{a}") && !pattern!(r"\{[^a]|\(s\)|\[").is_match(&row[0]) {
            let whole = regex::escape(&row[0]).replace(r"\{a\}", "(.+?)");
            if let Some(found) = Regex::new(&format!("(?s)^{whole}$")).ok().and_then(|whole| whole.captures(text)) {
                return row[column].replace("{a}", &found[1]);
            }
        }
    }
    let ends: Vec<usize> = pattern!(r"[.?!]\s+").find_iter(text).map(|end| end.end()).collect();
    if ends.is_empty() {
        return text.into();
    }
    let starts = std::iter::once(0).chain(ends.iter().copied());
    starts.zip(ends.iter().copied().chain([text.len()])).map(|(from, to)| say_one(language, text[from..to].trim_end())).collect::<Vec<_>>().join(" ")
}

fn say_one(language: &str, sentence: &str) -> String {
    if pattern!(r"[.?!]\s+").is_match(sentence) { sentence.into() } else { say(language, sentence) }
}

#[cfg(test)]
mod tests {
    use nyxara_manager::words::*;

    #[test]
    fn the_page_s_words_are_read() {
        assert!(ROWS.len() > 1000, "{}", ROWS.len());
        assert!(ROWS.iter().all(|row| row.iter().all(|text| !text.is_empty())));
        assert_eq!((say("Spanish", "Browse").as_str(), say("Russian", "Browse").as_str(), say("English", "Browse").as_str()), ("Explorar", "Каталог", "Browse"));
        assert_eq!(say("Spanish", "Nobody translated this"), "Nobody translated this");
    }

    #[test]
    fn quotes_in_a_sentence_end_nothing() {
        assert_eq!(rows(r#"export const WORDS = [['It\'s "so"', "isn't", 'c'],]; const other = [''];"#), [["It's \"so\"", "isn't", "c"].map(String::from)]);
    }
}
