//! The subtitles of the game's films: a table (`rbf.rs`) for each film says which line is seen from when on and for how long. What
//! the lines say is in the game's texts. For film players they become an `.srt` file.

use nyxara_core::error::{Context, Result};
use nyxara_formats::rbf;
use std::fmt::Write;

const ROOT: &str = "CMovieSubtitleContainer";

pub struct Line {
    /// In seconds.
    pub from: f64,
    pub to: f64,
    /// The label of its text.
    pub label: String,
}

/// The lines of a film in their order, with the name of the block of texts they are in. None if this is another table.
pub fn read(contents: &[u8]) -> Result<Option<(String, Vec<Line>)>> {
    if !contents.windows(ROOT.len()).take(4096).any(|part| part == ROOT.as_bytes()) { return Ok(None); }
    let xml = rbf::to_xml(contents)?;
    let xml = roxmltree::Document::parse(&xml).context("the table's own XML")?;
    let Some(root) = xml.descendants().find(|node| node.has_tag_name(ROOT)) else { return Ok(None) };
    let child = |node: roxmltree::Node, name: &str| -> Option<String> {
        let found = node.children().find(|child| child.has_tag_name(name))?;
        // a number has its sort before it
        let value = found.attribute("value").map(|value| value.split_once(':').map_or(value, |parts| parts.1));
        Some(value.or(found.text())?.trim().to_string())
    };
    let items = |name: &str| root.children().find(|child| child.has_tag_name(name)).into_iter().flat_map(|list| list.children().filter(|item| item.is_element())).collect::<Vec<_>>();
    let said: Vec<(String, f64)> = items("pCutsceneEventArgsList").into_iter().map(|item| (child(item, "cName").unwrap_or_default(), child(item, "fSubtitleDuration").and_then(|time| time.parse().ok()).unwrap_or(0.0))).collect();
    let mut lines: Vec<Line> = items("pCutsceneEventList").into_iter().filter_map(|event| {
        let from: f64 = child(event, "fTime")?.parse().ok()?;
        let (label, time) = said.get(child(event, "iEventArgsIndex")?.parse::<usize>().ok()?)?;
        // others only say that a line ends
        (*time > 0.0 && !label.is_empty()).then(|| Line { from, to: from + time, label: label.clone() })
    }).collect();
    lines.sort_by(|a, b| a.from.total_cmp(&b.from));
    Ok(Some((child(root, "TextBlockName").unwrap_or_default(), lines)))
}

/// As a file for film players. `text` knows what a label says; without it the label is shown.
pub fn to_srt(lines: &[Line], text: impl Fn(&str) -> Option<String>) -> String {
    let time = |seconds: f64| {
        let all = (seconds.max(0.0) * 1000.0).round() as u64;
        format!("{:02}:{:02}:{:02},{:03}", all / 3_600_000, all / 60_000 % 60, all / 1000 % 60, all % 1000)
    };
    lines.iter().enumerate().fold(String::new(), |mut all, (number, line)| {
        let said = text(&line.label).unwrap_or_else(|| line.label.clone());
        let _ = write!(all, "{}\n{} --> {}\n{}\n\n", number + 1, time(line.from), time(line.to), said.trim());
        all
    })
}

#[cfg(test)]
mod tests {
    use nyxara_formats::metadata::subtitles::*;

    #[test]
    fn lines_at_their_times() {
        let xml = "<rbf version=\"1\"><CMovieSubtitleContainer><TextBlockName>CLIP</TextBlockName>
            <pCutsceneEventArgsList><Item type=\"CMovieSubtitleEventArg\"><cName>NONE</cName><fSubtitleDuration value=\"float:0.0\"/></Item><Item type=\"CMovieSubtitleEventArg\"><cName>LINE_01</cName><fSubtitleDuration value=\"float:2.5\"/></Item></pCutsceneEventArgsList>
            <pCutsceneEventList><Item><fTime value=\"float:3661.25\"/><iEventArgsIndex value=\"int:1\"/></Item><Item><fTime value=\"float:1.5\"/><iEventArgsIndex value=\"int:1\"/></Item><Item><fTime value=\"float:9.0\"/><iEventArgsIndex value=\"int:0\"/></Item></pCutsceneEventList>
            </CMovieSubtitleContainer></rbf>";
        let table = rbf::apply(xml).unwrap();
        let (block, lines) = read(&table).unwrap().unwrap();
        assert_eq!((&block[..], lines.len()), ("CLIP", 2));
        let made = to_srt(&lines, |label| (label == "LINE_01").then(|| "Hello.".into()));
        assert_eq!(made, "1\n00:00:01,500 --> 00:00:04,000\nHello.\n\n2\n01:01:01,250 --> 01:01:03,750\nHello.\n\n");
        assert!(read(&rbf::apply("<rbf version=\"1\"><Lines/></rbf>").unwrap()).unwrap().is_none());
    }
}
