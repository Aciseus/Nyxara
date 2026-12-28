//! A mod's page, taken apart: headings with their text, links and descriptions, whatever its layout is.

use serde_json::Value;
use std::collections::HashMap;

/// `&amp;` and its like as the letters they stand for.
pub fn unescape(text: &str) -> String {
    html_escape::decode_html_entities(text).into_owned()
}

/// The words of a piece of a page, without tags and extra spaces.
pub fn plain(text: &str) -> String {
    let text = unescape(&pattern!(r"<[^>]+>").replace_all(text, " "));
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

enum Token {
    Start(String, HashMap<String, String>),
    End(String),
    Text(String),
}

/// The tags and texts of a page, in order. What is inside `script` and `style` is text.
fn tokens(source: &str) -> Vec<Token> {
    let (mut found, mut rest) = (Vec::new(), source);
    while let Some(at) = rest.find('<') {
        if at > 0 {
            found.push(Token::Text(unescape(&rest[..at])));
        }
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.split_once("-->").map_or("", |(_, rest)| rest);
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            rest = rest.split_once('>').map_or("", |(_, rest)| rest);
        } else if let Some(name) = pattern!(r"^</([a-zA-Z][^\s/>]*)[^>]*>").captures(rest) {
            found.push(Token::End(name[1].to_lowercase()));
            rest = &rest[name[0].len()..];
        } else if let Some(start) = pattern!(r#"^<([a-zA-Z][^\s/>]*)((?:[^>"']|"[^"]*"|'[^']*')*)>"#).captures(rest) {
            let name = start[1].to_lowercase();
            let mut values = HashMap::new();
            for one in pattern!(r#"([^\s"'<>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?"#).captures_iter(&start[2]) {
                let value = one.get(2).or(one.get(3)).or(one.get(4)).map_or("", |value| value.as_str());
                values.entry(one[1].to_lowercase()).or_insert_with(|| unescape(value));
            }
            rest = &rest[start[0].len()..];
            if matches!(name.as_str(), "script" | "style") {
                let end = rest.to_ascii_lowercase().find(&format!("</{name}")).unwrap_or(rest.len());
                found.push(Token::Start(name, values));
                found.push(Token::Text(rest[..end].into()));
                rest = &rest[end..];
            } else {
                found.push(Token::Start(name, values));
            }
        } else {
            found.push(Token::Text("<".into()));
            rest = &rest[1..];
        }
    }
    if !rest.is_empty() {
        found.push(Token::Text(unescape(rest)));
    }
    found
}

const SKIP: [&str; 10] = ["script", "style", "svg", "form", "nav", "footer", "template", "noscript", "button", "select"];
const BLOCKS: [&str; 30] = ["p", "div", "section", "article", "ul", "ol", "li", "br", "hr", "table", "tr", "td", "th", "dl", "dt", "dd", "h1", "h2", "h3", "h4", "h5", "h6",
                            "header", "main", "aside", "blockquote", "pre", "span", "figure", "time"];
/// Marks where one short text ends and the next begins, without a new line.
const JOINT: char = '\u{2060}';

#[derive(Default)]
pub struct Link {
    pub to: String,
    pub text: String,
    /// Whether it comes after the title of the page.
    pub inside: bool,
}

#[derive(Default)]
pub struct Page {
    pub meta: HashMap<String, String>,
    pub links: Vec<Link>,
    /// What the page says about itself for search engines.
    pub data: Vec<Value>,
    pub title: String,
    /// Heading and text.
    pub sections: Vec<(String, String)>,
    before: String,
}

impl Page {
    fn add(&mut self, text: &str) {
        self.sections.last_mut().map_or(&mut self.before, |(_, words)| words).push_str(text);
    }

    pub fn read(source: &str) -> Self {
        let mut page = Self::default();
        let (mut skip, mut heading, mut link, mut json) = (0usize, None::<(String, String)>, false, None::<String>);
        let mut items: Vec<Option<u32>> = Vec::new();    // open lists: nothing for bullets, else the next number
        for token in tokens(source) {
            match token {
                Token::Start(tag, mut values) => {
                    let tag = tag.as_str();
                    match tag {
                        "meta" => if let (Some(name), Some(text)) = (values.remove("property").or(values.remove("name")), values.remove("content").filter(|text| !text.is_empty())) {
                            page.meta.entry(name).or_insert(text);
                        },
                        "a" => {
                            page.links.push(Link { to: values.remove("href").unwrap_or_default(), text: String::new(), inside: !page.title.is_empty() });
                            link = true;
                        }
                        "script" if values.get("type").is_some_and(|kind| kind == "application/ld+json") => json = Some(String::new()),
                        _ => {}
                    }
                    if SKIP.contains(&tag) {
                        skip += 1;
                    } else if matches!(tag, "h1" | "h2") {
                        heading = Some((tag.into(), String::new()));
                    } else if heading.is_none() && skip == 0 {
                        if matches!(tag, "ul" | "ol") {
                            items.push((tag == "ol").then_some(1));
                        } else if tag == "li" {
                            let mark = match items.last_mut() {
                                Some(Some(number)) => { *number += 1; format!("{}. ", *number - 1) }
                                _ => "• ".into(),
                            };
                            page.add(&format!("\n{}{mark}", "  ".repeat(items.len().saturating_sub(1))));
                            continue;
                        }
                        match tag {
                            "p" | "h3" | "h4" | "ul" | "ol" | "pre" | "blockquote" => page.add("\n\n"),
                            "span" => page.add("\u{2060}"),
                            _ if BLOCKS.contains(&tag) => page.add("\n"),
                            _ => {}
                        }
                    }
                }
                Token::End(tag) => {
                    let tag = tag.as_str();
                    if tag == "script" {
                        page.data.extend(json.take().and_then(|text| serde_json::from_str(&text).ok()));
                    }
                    if SKIP.contains(&tag) {
                        skip = skip.saturating_sub(1);
                    } else if heading.as_ref().is_some_and(|(open, _)| open == tag) {
                        let text = plain(&heading.take().unwrap_or_default().1);
                        if tag == "h2" { page.sections.push((text, String::new())) } else if page.title.is_empty() { page.title = text }
                    } else if tag == "a" {
                        link = false;
                    } else if matches!(tag, "ul" | "ol") {
                        items.pop();
                    }
                    if skip == 0 && heading.is_none() {
                        if tag == "span" { page.add("\u{2060}") } else if tag != "li" && BLOCKS.contains(&tag) { page.add("\n") }
                    }
                }
                Token::Text(text) => {
                    if let Some(json) = &mut json {
                        json.push_str(&text);
                        continue;
                    }
                    if let Some((_, words)) = &mut heading { words.push_str(&text) } else if skip == 0 { page.add(&text) }
                    if let Some(last) = page.links.last_mut().filter(|_| link) {
                        last.text.push_str(&text);       // also in the trail above the title
                    }
                }
            }
        }
        page
    }

    /// Every short text on the page in order, for labels and the values beside them.
    pub fn lines(&self) -> Vec<String> {
        let all = std::iter::once(self.before.as_str()).chain(self.sections.iter().map(|(_, text)| text.as_str())).collect::<Vec<_>>().join("\n");
        all.split(['\n', JOINT]).map(plain).filter(|line| !line.is_empty()).collect()
    }
}

/// The text of a section the way it looks on the page.
pub fn tidy(text: &str) -> String {
    let text = text.replace([JOINT, '\r'], "").replace('\u{a0}', " ");
    let mut lines: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let line = line.trim_end_matches([' ', '\t']);
        let start = line.trim_start_matches([' ', '\t']);
        lines.push(if start.starts_with('•') { line.into() } else { start.into() });
    }
    let text = lines.join("\n");
    let text = pattern!(r"(?m)^([ \t]*(?:•|\d+\.))[ \t]*\n+").replace_all(&text, "$1 ").into_owned();       // <li><p>text</p></li>
    let mut text = pattern!(r"\n{3,}").replace_all(&text, "\n\n").into_owned();
    loop {                                               // no empty lines between the bullets of a list
        let next = pattern!(r"(?m)^([ \t]*•.*)\n\n([ \t]*•)").replace(&text, "$1\n$2").into_owned();
        if next == text { return text.trim().into(); }
        text = next;
    }
}
