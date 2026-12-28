//! Two mods change the same text file: where they differ, and a file put together from the parts that were picked.

use nyxara_manager::util::cut;
use serde::Serialize;
use std::collections::HashMap;
use std::ops::Range;

const MOST_BYTES: usize = 2_000_000;
const MOST_LINES: usize = 20_000;
const MOST_ROWS: usize = 400;

/// One place where the two files differ.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    pub name: String,
    pub one: String,
    pub two: String,
}

/// The file as text, or nothing when it cannot be compared line by line.
pub fn text_of(data: &[u8]) -> Option<&str> {
    if data.len() > MOST_BYTES || data.contains(&0) {
        return None;
    }
    std::str::from_utf8(data).ok().filter(|text| text.matches('\n').count() < MOST_LINES)
}

fn lines(text: &str) -> Vec<&str> {
    let (mut found, mut start, bytes) = (Vec::new(), 0, text.as_bytes());
    for at in 0..bytes.len() {
        if bytes[at] == b'\n' || bytes[at] == b'\r' && bytes.get(at + 1) != Some(&b'\n') {
            found.push(&text[start..=at]);
            start = at + 1;
        }
    }
    if start < text.len() { found.push(&text[start..]); }
    found
}

/// A part of both files: the same in both, or different.
struct Part {
    same: bool,
    one: Range<usize>,
    two: Range<usize>,
}

/// The longest run of lines that both have within these ranges.
fn longest(one: &[&str], places: &HashMap<&str, Vec<usize>>, first: &Range<usize>, second: &Range<usize>) -> (usize, usize, usize) {
    let (mut best, mut before) = ((first.start, second.start, 0), HashMap::<usize, usize>::new());
    for at in first.clone() {
        let mut now = HashMap::new();
        for &other in places.get(one[at]).map_or(&[][..], Vec::as_slice).iter().filter(|other| second.contains(other)) {
            let length = other.checked_sub(1).and_then(|left| before.get(&left)).copied().unwrap_or(0) + 1;
            now.insert(other, length);
            if length > best.2 {
                best = (at + 1 - length, other + 1 - length, length);
            }
        }
        before = now;
    }
    best
}

fn parts(one: &[&str], two: &[&str]) -> Vec<Part> {
    // other line ends are no difference
    let (one, two): (Vec<&str>, Vec<&str>) = (one.iter().map(|line| line.trim_end()).collect(), two.iter().map(|line| line.trim_end()).collect());
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, line) in two.iter().enumerate() {
        places.entry(line).or_default().push(at);
    }
    let (mut runs, mut open) = (Vec::new(), vec![(0..one.len(), 0..two.len())]);
    while let Some((first, second)) = open.pop() {
        let (a, b, length) = longest(&one, &places, &first, &second);
        if length > 0 {
            runs.push((a, b, length));
            open.push((first.start..a, second.start..b));
            open.push((a + length..first.end, b + length..second.end));
        }
    }
    runs.sort();
    runs.push((one.len(), two.len(), 0));
    let (mut found, mut a, mut b): (Vec<Part>, _, _) = (Vec::new(), 0, 0);
    for (first, second, length) in runs {
        if a < first || b < second {
            found.push(Part { same: false, one: a..first, two: b..second });
        }
        (a, b) = (first + length, second + length);
        if length > 0 {
            match found.last_mut().filter(|part| part.same) {
                Some(part) => (part.one.end, part.two.end) = (a, b),
                None => found.push(Part { same: true, one: first..a, two: second..b }),
            }
        }
    }
    found
}

fn label(mine: &[&str], other: &[&str], line: usize) -> String {
    for text in mine.iter().chain(other) {
        let tag = pattern!(r"<\s*/?\s*([\w:.-]{1,60})").captures(text);
        let name = pattern!(r#"(?i)\b(?:name|key|id)\s*=\s*["']([^"']{1,60})["']"#).captures(text)
            .or_else(|| if tag.is_some() { None } else { pattern!(r"^\s*([\w.\[\]-]{1,60})\s*[=:]").captures(text) });
        if let Some(found) = name.or(tag) {
            return found[1].into();
        }
    }
    format!("Line {}", line + 1)
}

/// The part that matters of a few lines: the value alone when there is only one.
fn show(lines: &[&str]) -> String {
    let text = lines.iter().take(4).map(|line| line.trim()).filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n");
    if text.is_empty() {
        return "Not in this one".into();
    }
    if lines.len() == 1 {
        let inside = || pattern!(r"^<([\w:.-]+)[^>]*>([^<]+)</([\w:.-]+)>$").captures(&text).filter(|found| found[1] == found[3]).map(|found| found[2].to_string());
        let value = pattern!(r#"\bvalue\s*=\s*["']([^"']*)["']"#).captures(&text).map(|found| found[1].to_string()).or_else(inside)
            .or_else(|| pattern!(r"^[\w.\[\]-]+\s*[=:]\s*(.+)$").captures(&text).map(|found| found[1].to_string()));
        if let Some(value) = value {
            return cut(value.trim(), 120).into();
        }
    }
    let short = cut(&text, 200);
    format!("{short}{}", if lines.len() > 4 || short.len() < text.len() { "…" } else { "" })
}

/// Every difference. Nothing when there are too many to go through by hand.
pub fn rows(one: &str, two: &str) -> Option<Vec<Row>> {
    let (one, two) = (lines(one), lines(two));
    let found: Vec<Row> = parts(&one, &two).into_iter().filter(|part| !part.same).map(|part| {
        let (mine, other) = (&one[part.one.clone()], &two[part.two]);
        Row { name: label(mine, other, part.one.start), one: show(mine), two: show(other) }
    }).collect();
    (found.len() <= MOST_ROWS).then_some(found)
}

/// The file with, at each difference, the lines of the first or, where `picked` says so, of the second.
pub fn combine(one: &str, two: &str, picked: &[bool]) -> String {
    let (first, second, mut left, mut out) = (lines(one), lines(two), picked.iter(), String::new());
    for part in parts(&first, &second) {
        let chosen = if !part.same && *left.next().unwrap_or(&true) { &second[part.two] } else { &first[part.one] };
        for line in chosen {
            out.push_str(line);
            if !line.ends_with(['\n', '\r']) { out.push('\n'); }
        }
    }
    if !one.ends_with('\n') && !two.ends_with('\n') && out.ends_with('\n') { out.pop(); }
    out
}
