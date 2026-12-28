//! What someone looks for, in one line: `w_ar_|w_pi_ type:model in:packs size:>1mb`.
//!
//! - Words are parts of a name or of a hash, and all of them have to fit. `a|b` is one of the two. A word with `*` or `?`
//!   is a whole name, in which they stand for any letters or for one. A word with a slash is a part of the whole path.
//! - `/…/` is a regular expression for the name.
//! - `type:` is an ending or a sort of file (`model`, `texture`, `sound`, `film`, …), `in:` a part of the path of the archive
//!   or folder, `size:` the unpacked size: `>1mb`, `<10k`, `1k..2k`. `is:unnamed` are files whose name is not known.
//!
//! What only looks like one of these is a word like any other.

use nyxara_core::error::{Context, Result};
use nyxara_core::kind;
use regex::{Regex, RegexBuilder};

#[derive(Debug)]
pub enum Name {
    /// Somewhere in the name, or in the hash if these can be digits of one.
    Part(String),
    /// Somewhere in the path.
    Path(String),
    /// The whole name, with `*` and `?`.
    Whole(String),
    Pattern(Regex),
}

#[derive(Debug, Default)]
pub struct Query {
    /// All of these have to fit, each in one of its ways.
    pub names: Vec<Vec<Name>>,
    /// Endings, one of which the file has to have.
    pub endings: Vec<String>,
    /// Parts of the path of its folder, all of them.
    pub within: Vec<String>,
    pub least: Option<u64>,
    pub most: Option<u64>,
    /// Only files with a known name, or only the others.
    pub named: Option<bool>,
}

impl Query {
    pub fn read(line: &str) -> Result<Query> {
        let (line, mut query) = (line.trim(), Query::default());
        if let Some(pattern) = between_slashes(line) {
            query.names.push(vec![Name::Pattern(regular(pattern)?)]); // it can have spaces in it
            return Ok(query);
        }
        for word in line.split_whitespace() {
            if !query.filter(word) {
                let one = |part: &str| Ok(match between_slashes(part) {
                    Some(pattern) => Name::Pattern(regular(pattern)?),
                    None if part.contains(['*', '?']) => Name::Whole(part.to_string()),
                    None if part.contains(['/', '\\']) => Name::Path(part.replace('\\', "/")),
                    None => Name::Part(part.to_string()),
                });
                let whole = between_slashes(word).is_some(); // a | in a regular expression is its own
                let parts: Vec<&str> = if whole { vec![word] } else { word.split('|').filter(|part| !part.is_empty()).collect() };
                if !parts.is_empty() {
                    query.names.push(parts.into_iter().map(one).collect::<Result<_>>()?);
                }
            }
        }
        Ok(query)
    }

    /// Takes `word` in if it is a filter.
    fn filter(&mut self, word: &str) -> bool {
        let Some((what, value)) = word.split_once(':').filter(|(_, value)| !value.is_empty()) else { return false };
        match &what.to_ascii_lowercase()[..] {
            "type" => self.endings.extend(value.split('|').filter(|value| !value.is_empty()).flat_map(kind::endings)),
            "in" => self.within.push(value.replace('\\', "/")),
            "size" => match range(value) {
                Some((least, most)) => (self.least, self.most) = (least.or(self.least), most.or(self.most)),
                None => return false,
            },
            "is" => match &value.to_ascii_lowercase()[..] {
                "unnamed" => self.named = Some(false),
                "named" => self.named = Some(true),
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty() && self.endings.is_empty() && self.within.is_empty() && self.least.is_none() && self.most.is_none() && self.named.is_none()
    }

    /// The first plain word: a name that is this or starts with it is the best one.
    pub fn best(&self) -> Option<&str> {
        self.names.iter().flatten().find_map(|name| if let Name::Part(part) = name { Some(&part[..]) } else { None })
    }
}

fn between_slashes(word: &str) -> Option<&str> {
    word.strip_prefix('/')?.strip_suffix('/').filter(|pattern| !pattern.is_empty())
}

fn regular(pattern: &str) -> Result<Regex> {
    RegexBuilder::new(pattern).case_insensitive(true).size_limit(1 << 20).build().with_context(|| format!("/{pattern}/ is not a regular expression"))
}

/// `>1mb`, `<10k`, `1k..2k`, or a size itself.
fn range(value: &str) -> Option<(Option<u64>, Option<u64>)> {
    if let Some((least, most)) = value.split_once("..") {
        return Some((Some(size(least)?), Some(size(most)?)));
    }
    match value.split_at_checked(1)? {
        (">", least) => Some((Some(size(least)?), None)),
        ("<", most) => Some((None, Some(size(most)?))),
        _ => size(value).map(|size| (Some(size), Some(size))),
    }
}

fn size(text: &str) -> Option<u64> {
    let text = text.trim_start_matches('=').to_ascii_lowercase();
    let digits = text.trim_end_matches(|letter: char| letter.is_ascii_alphabetic());
    let unit = match text[digits.len()..].trim_end_matches('b') {
        "" => 0,
        "k" => 10,
        "m" => 20,
        "g" => 30,
        _ => return None,
    };
    let number: f64 = digits.parse().ok().filter(|number: &f64| number.is_finite() && *number >= 0.0)?;
    Some((number * (1u64 << unit) as f64) as u64)
}

#[cfg(test)]
mod tests {
    use nyxara_index::query::*;

    fn said(line: &str) -> String {
        let query = Query::read(line).unwrap();
        let name = |name: &Name| match name {
            Name::Part(part) => part.clone(),
            Name::Path(path) => format!("path {path}"),
            Name::Whole(whole) => format!("whole {whole}"),
            Name::Pattern(pattern) => format!("pattern {pattern}"),
        };
        let names: Vec<String> = query.names.iter().map(|any| any.iter().map(name).collect::<Vec<_>>().join(" or ")).collect();
        format!("{} [{}] [{}] {:?}-{:?} {:?}", names.join(", "), query.endings.join(" "), query.within.join(" "), query.least, query.most, query.named)
    }

    #[test]
    fn a_line_says_what_is_looked_for() {
        for (line, meaning) in [
            ("  car hi ", "car, hi [] [] None-None None"),
            ("w_ar|w_pi|", "w_ar or w_pi [] [] None-None None"),
            ("jacket_*_u lang/american", "whole jacket_*_u, path lang/american [] [] None-None None"),
            ("/^prop_.* (a|b)$/", "pattern ^prop_.* (a|b)$ [] [] None-None None"),
            ("x /a|b/", "x, pattern a|b [] [] None-None None"),
            ("type:film|.zcd IN:levels in:map size:>1.5kb size:<2M", " [bk2 zcd] [levels map] Some(1536)-Some(2097152) None"),
            ("size:10..1k is:unnamed", " [] [] Some(10)-Some(1024) Some(false)"),
            ("size:big is:blue a:b type: |", "size:big, is:blue, a:b, type: [] [] None-None None"),
        ] {
            assert_eq!(said(line), meaning, "{line}");
        }
        assert!(Query::read(" | ").unwrap().is_empty() && !Query::read("is:named").unwrap().is_empty());
        assert!(Query::read("/(/").unwrap_err().to_string().contains("/(/ is not"));
        assert_eq!(Query::read("*x type:zdr car").unwrap().best(), Some("car"));
    }
}
