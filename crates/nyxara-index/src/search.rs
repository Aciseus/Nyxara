//! Looks things up in an index. There are more than a million files and ten million texts, so all processors look at a
//! part of them each.

use nyxara_core::error::Result;
use nyxara_index::query::{Name, Query};
use nyxara_index::store::look;
use rayon::prelude::*;
use regex::Regex;
use rusqlite::functions::FunctionFlags;
use rusqlite::types::Value;
use rusqlite::{params_from_iter, Connection, Row};
use std::cmp::Ordering;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub folder: String,
    pub name: String,
    pub ending: String,
    pub size: u64,
    pub stored: u64,
    pub at: u64,
    pub hash: String,
    pub known: bool,
    /// 2 for the very name that was looked for, 1 for one that starts with it.
    rank: i64,
}

/// The archives with sound banks, whose files have neither names nor types.
const SOUND_BANKS: &str = "audio.rpf/sfx/%";

/// A text for LIKE in which nothing stands for something else.
fn literal(text: &str) -> String {
    text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// Conditions of a question, with their values.
#[derive(Default)]
struct Conditions {
    all: Vec<String>,
    values: Vec<Value>,
}

impl Conditions {
    /// Puts a value in and gives its place in the question.
    fn value(&mut self, value: impl Into<Value>) -> String {
        self.values.push(value.into());
        format!("?{}", self.values.len())
    }

    fn like(&mut self, what: &str, pattern: String) -> String {
        format!("{what} LIKE {} ESCAPE '\\'", self.value(pattern))
    }

    fn any(&mut self, ways: Vec<String>) {
        self.all.push(format!("({})", ways.join(" OR ")));
    }
}

/// Asks `question` for equal parts of the rows of `table`. Its last two values are the first and the last row.
fn in_parts<T: Send>(file: &Path, table: &str, prepare: impl Fn(&Connection) -> Result<()> + Sync, question: &str, values: &[Value], read: impl Fn(&Row) -> rusqlite::Result<T> + Sync) -> Result<Vec<Vec<T>>> {
    let last: i64 = look(file)?.query_row(&format!("SELECT coalesce(max(rowid), 0) FROM {table}"), [], |row| row.get(0))?;
    let parts = rayon::current_num_threads().max(1) as i64;
    let each = last / parts + 1;
    (0..parts).into_par_iter().map(|part| {
        let base = look(file)?;
        prepare(&base)?;
        let values = values.iter().cloned().chain([Value::from(part * each + 1), Value::from((part + 1) * each)]);
        let rows = base.prepare(question)?.query_map(params_from_iter(values), &read)?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }).collect()
}

/// Whether a regular expression fits a name, with the ending of its type or without: `/^car_hi$/` is `car_hi.zft` too.
pub(crate) fn fits(pattern: &Regex, name: &str) -> bool {
    pattern.is_match(name) || name.rsplit_once('.').is_some_and(|(own, _)| pattern.is_match(own))
}

/// The files that fit, the best first, and whether there are more than `most`. `below` is a folder or an archive.
pub fn files(file: &Path, query: &Query, below: &str, most: usize) -> Result<(Vec<Hit>, bool)> {
    let mut conditions = Conditions::default();
    let mut patterns = Vec::new();
    for any in &query.names {
        let mut ways = Vec::new();
        for name in any {
            match name {
                Name::Part(part) => {
                    ways.push(conditions.like("e.name", format!("%{}%", literal(part))));
                    let digits = part.strip_prefix("0x").unwrap_or(part);
                    if digits.len() >= 4 && digits.bytes().all(|letter| letter.is_ascii_hexdigit()) {
                        ways.push(conditions.like("e.hash", format!("%{digits}%")));
                    }
                }
                Name::Path(path) => ways.push(conditions.like("(f.path || '/' || e.name)", format!("%{}%", literal(path)))),
                Name::Whole(whole) => {
                    let pattern = literal(whole).replace('*', "%").replace('?', "_");
                    ways.push(conditions.like("e.name", pattern.clone()));
                    ways.push(conditions.like("e.name", pattern + ".%")); // without the ending of its type
                }
                Name::Pattern(pattern) => {
                    ways.push(format!("fits_{}(e.name)", patterns.len()));
                    patterns.push(pattern.clone());
                }
            }
        }
        conditions.any(ways);
    }
    if !query.endings.is_empty() {
        let mut ways = Vec::new();
        for ending in &query.endings {
            let value = conditions.value(ending.clone());
            ways.push(format!("e.type = {value}"));
            let named = conditions.like("e.name", format!("%.{}", literal(ending)));
            ways.push(format!("(e.type = '' AND {named})"));
            if ending == "awc" {
                ways.push(format!("(e.type = '' AND f.path LIKE '{SOUND_BANKS}')"));
            }
        }
        conditions.any(ways);
    }
    for part in &query.within {
        let condition = conditions.like("path", format!("%{}%", literal(part)));
        conditions.all.push(format!("e.folder IN (SELECT id FROM folders WHERE {condition})"));
    }
    if !below.is_empty() {
        let (own, inside) = (conditions.value(below.to_string()), conditions.like("path", format!("{}/%", literal(below))));
        conditions.all.push(format!("e.folder IN (SELECT id FROM folders WHERE path = {own} OR {inside})"));
    }
    for (size, sign) in [(query.least, ">="), (query.most, "<=")] {
        if let Some(size) = size {
            let value = conditions.value(i64::try_from(size).unwrap_or(i64::MAX));
            conditions.all.push(format!("e.size {sign} {value}"));
        }
    }
    if let Some(named) = query.named {
        conditions.all.push(format!("e.known = {}", i64::from(named)));
    }
    let rank = match query.best().map(literal) {
        Some(best) => {
            let (own, start) = (conditions.like("e.name", best.clone()), conditions.like("e.name", format!("{best}%")));
            let typed = conditions.like("e.name", format!("{best}.%"));
            format!("CASE WHEN {own} OR {typed} THEN 2 WHEN {start} THEN 1 ELSE 0 END")
        }
        None => "0".to_string(),
    };
    let limit = conditions.value(most as i64 + 1);
    let count = conditions.values.len();
    conditions.all.push(format!("e.rowid BETWEEN ?{} AND ?{}", count + 1, count + 2));
    let question = format!(
        "SELECT f.path, e.name, e.type, e.size, e.stored, e.offset, e.hash, e.known, {rank} AS rank FROM entries e JOIN folders f ON f.id=e.folder \
         WHERE {} ORDER BY rank DESC, e.known DESC, length(e.name), e.name LIMIT {limit}", conditions.all.join(" AND "));
    let prepare = |base: &Connection| {
        for (number, pattern) in patterns.iter().cloned().enumerate() {
            base.create_scalar_function(&format!("fits_{number}")[..], 1, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
                move |value| Ok(value.get_raw(0).as_str().is_ok_and(|name| fits(&pattern, name))))?;
        }
        Ok(())
    };
    let mut hits: Vec<Hit> = in_parts(file, "entries", prepare, &question, &conditions.values, |row| Ok(Hit {
        folder: row.get(0)?, name: row.get(1)?, ending: row.get(2)?, size: row.get::<_, i64>(3)? as u64, stored: row.get::<_, i64>(4)? as u64,
        at: row.get::<_, i64>(5)? as u64, hash: row.get(6)?, known: row.get(7)?, rank: row.get(8)?,
    }))?.into_iter().flatten().collect();
    hits.par_sort_by(better);
    let more = hits.len() > most;
    hits.truncate(most);
    Ok((hits, more))
}

fn better(one: &Hit, other: &Hit) -> Ordering {
    other.rank.cmp(&one.rank).then(other.known.cmp(&one.known)).then(one.name.len().cmp(&other.name.len()))
        .then_with(|| one.name.cmp(&other.name)).then_with(|| one.folder.cmp(&other.folder))
}

/// Path, language as it is stored, key, label and text.
pub type Said = [String; 5];

/// The texts with these words in them, in their label or in their key. `languages` are as they are stored; none means all.
pub fn texts(file: &Path, words: &str, languages: &[String], most: usize) -> Result<Vec<Said>> {
    let mut conditions = Conditions::default();
    if !words.is_empty() {
        let pattern = format!("%{}%", literal(words));
        let ways = ["text", "label", "key"].map(|what| conditions.like(what, pattern.clone()));
        conditions.any(ways.into());
    }
    if !languages.is_empty() {
        let places: Vec<String> = languages.iter().map(|language| conditions.value(language.clone())).collect();
        conditions.all.push(format!("+language IN ({})", places.join(", "))); // the +: by row, not by the index of languages
    }
    let limit = conditions.value(most as i64);
    let count = conditions.values.len();
    conditions.all.push(format!("rowid BETWEEN ?{} AND ?{}", count + 1, count + 2));
    let question = format!("SELECT path, language, key, label, text FROM texts WHERE {} LIMIT {limit}", conditions.all.join(" AND "));
    let parts = in_parts(file, "texts", |_| Ok(()), &question, &conditions.values, |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?]))?;
    Ok(parts.into_iter().flatten().take(most).collect())
}
