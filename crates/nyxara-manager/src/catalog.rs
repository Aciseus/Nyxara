//! The list of mods for the Browse page, made from the lists that mod sites publish for other programs.
//!
//! Nyxara reads sitemaps and single mod pages, and only where the site's robots.txt allows it. Names, pictures and descriptions are
//! shown exactly as the mod's own page gives them. A mod found on several sites is shown once, with every site that has it.

use indexmap::IndexMap;
use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::disk;
use nyxara_manager::html::{self, plain, Page};
use nyxara_manager::net::{self, Ask, Url};
use nyxara_manager::util::{self, cut, read_json, write_json};
use parking_lot::{Condvar, Mutex};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// The name that robots.txt has rules for.
const AGENT: &str = "nyxara";
const USER_AGENT: &str = concat!("Mozilla/5.0 (compatible; Nyxara/", env!("CARGO_PKG_VERSION"), "; +https://github.com/Aciseus/Nyxara)");
const MOST_BYTES: u64 = 6_000_000;
const LIST_SECONDS: f64 = 15.0 * 60.0;
const PAGE_SECONDS: f64 = 24.0 * 3600.0;
/// Requests at the same time, fewer than a browser uses.
const PER_SERVER: usize = 4;
/// Goes up when `read_page` learns something new.
const PAGE_FORMAT: u64 = 3;
/// Where sites keep their list when robots.txt does not say.
const USUAL_LISTS: [&str; 3] = ["/sitemap.xml", "/sitemap_index.xml", "/wp-sitemap.xml"];

pub struct Site {
    pub name: &'static str,
    pub home: &'static str,
    pub host: &'static str,
}

pub const SITES: [Site; 2] = [
    Site { name: "GTA6-Mods.io", home: "https://gta6-mods.io/mods", host: "gta6-mods.io" },
    Site { name: "GTA6-Mods.fr", home: "https://gta6-mods.fr/", host: "gta6-mods.fr" },
];

impl Site {
    /// The name that a mod has in the address of its page. Nothing when the address is not one of a mod.
    pub fn slug(&self, address: &str) -> Option<String> {
        let url = Url::parse(address).ok().filter(|url| same_site(url, self.host))?;
        let found = if self.host == "gta6-mods.io" { pattern!(r"^/mods/([a-z0-9-]+)(/?)$") } else { pattern!(r"^/(?:[a-z]{2}/)?mods?/((?:[a-z0-9-]+/)?[a-z0-9-]+)/?$") }.captures(url.path())?;
        let whole = &found[1];
        let of_mods = if self.host == "gta6-mods.io" { whole != "category" || found[2].is_empty() } else { !whole.starts_with("categor") };
        of_mods.then(|| whole.rsplit('/').next().unwrap_or(whole).to_string())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub title: String,
    /// Name of the site, and the address there.
    pub links: IndexMap<String, String>,
    pub updated: String,
    pub summary: String,
    pub image: String,
    /// False when the title comes from an address.
    pub exact_title: bool,
    // The rest is read from the mod's own page.
    pub author: String,
    pub version: String,
    pub category: String,
    pub downloads: String,
    pub size: String,
    pub published: String,
    /// The cover first, then the gallery.
    pub images: Vec<String>,
    /// Heading and text, in the order of the page.
    pub sections: Vec<(String, String)>,
    /// The site's own address for the download.
    pub download: String,
    /// `owner/name` of the mod's own GitHub project, when the page links to it.
    pub repo: String,
    /// Other GitHub projects the page links to that may be the mod's.
    pub linked: Vec<String>,
    /// Where the page says the files are, such as github.com.
    pub hosted: String,
    /// The site that the information came from.
    pub read_from: String,
}

impl Entry {
    pub fn key(&self) -> String {
        let mut links: Vec<&str> = self.links.values().map(String::as_str).collect();
        links.sort();
        links.join(" ")
    }

    pub fn on_github(&self) -> bool {
        !self.repo.is_empty() && (self.hosted == "github.com" || self.download.is_empty())
    }

    /// The files are on GitHub, but the page does not say where.
    pub fn hidden_project(&self) -> bool {
        self.repo.is_empty() && (self.hosted == "github.com" || self.download.is_empty())
    }

    /// The page's own list of changes, if it has one.
    pub fn changes(&self) -> &str {
        self.sections.iter().find(|(head, _)| pattern!(r"(?i)^(changelog|what.s new|version)").is_match(head)).map_or("", |(_, text)| text)
    }
}

// ------------------------------------------------------------ one entry for each mod
const NOISE: &str = " a an and for of the with in on to by gta gta6 gtavi vi 6 grand theft auto mod mods menu trainer script scripts plugin story mode pc free download new \
                     update edition version hook loader asi open source xbox series vodka larp victory fixed final beta alpha ";
const GENERIC: &str = " realistic better simple custom super ultimate improved enhanced real graphics vehicle vehicles leonida vice city radio weapon weapons player save cheats ";

fn is_in(list: &str, word: &str) -> bool {
    list.contains(&format!(" {word} "))
}

fn words(text: &str) -> Vec<String> {
    use unicode_normalization::UnicodeNormalization;
    let text: String = text.nfkd().filter(char::is_ascii).collect::<String>().to_lowercase();
    let text = pattern!(r"\bv?\d+(?:\.\d+)+\w*").replace_all(&text, " ");      // numbers of versions
    pattern!("[a-z0-9]+").find_iter(&text).map(|word| word.as_str().into()).collect()
}

/// Words that a mod is known by, without taglines such as "Mod Menu & Trainer".
pub fn mod_key(title: &str) -> Vec<String> {
    let start = pattern!(r"\s+[-–—|]\s+|—|[:\[(]").splitn(title, 2).next().unwrap_or("");
    for part in [start, title] {
        let left: Vec<String> = words(part).into_iter().filter(|word| !is_in(NOISE, word)).collect();
        if !left.is_empty() { return left; }
    }
    words(title)
}

/// The same for the name of a file or folder: "BrutalFistfightsVI" is "Brutal Fistfights VI".
pub fn name_key(name: &str) -> Vec<String> {
    let letters: Vec<char> = name.chars().collect();
    let mut spaced = String::new();
    for (at, &letter) in letters.iter().enumerate() {
        let (before, after) = (at.checked_sub(1).map(|at| letters[at]), letters.get(at + 1));
        if letter.is_ascii_uppercase() && before.is_some_and(|one| one.is_ascii_lowercase() || one.is_ascii_digit() || one.is_ascii_uppercase() && after.is_some_and(char::is_ascii_lowercase)) {
            spaced.push(' ');
        }
        spaced.push(if "_.+-".contains(letter) { ' ' } else { letter });
    }
    mod_key(&pattern!(r"(?i)\b(x64|win64|release|main|master|v?\d+( \d+)+)\b").replace_all(&spaced, " "))
}

/// Whether these words could belong to one mod only. "Better Trainer" could be anyone's.
fn telling(key: &[String]) -> bool {
    key.concat().len() >= 5 && key.iter().any(|word| !is_in(NOISE, word) && !is_in(GENERIC, word) && !word.bytes().all(|byte| byte.is_ascii_digit()))
}

fn sorted(key: &[String]) -> Vec<String> {
    let mut key = key.to_vec();
    key.sort();
    key
}

/// The one listed mod that goes by one of these file names. Nothing when there is none, or more than one.
pub fn page_for<'a>(entries: impl IntoIterator<Item = &'a Entry>, names: &[String]) -> Option<&'a Entry> {
    let keys: Vec<Vec<String>> = names.iter().flat_map(|name| [mod_key(name), name_key(name)]).filter(|key| telling(key)).collect();
    let mut found: HashMap<String, &Entry> = HashMap::new();
    for entry in entries {
        let slugs = entry.links.values().map(|link| link.trim_end_matches('/').rsplit('/').next().unwrap_or("").replace('-', " "));
        if std::iter::once(entry.title.clone()).chain(slugs).map(|title| mod_key(&title)).any(|other| keys.iter().any(|key| sorted(key) == sorted(&other) || key.concat() == other.concat())) {
            found.insert(entry.key(), entry);
        }
    }
    if found.len() == 1 { found.into_values().next() } else { None }
}

pub fn same_mod(one: &[String], two: &[String]) -> bool {
    if one.is_empty() || two.is_empty() {
        return false;
    }
    if sorted(one) == sorted(two) || one.concat() == two.concat() {
        return true;
    }
    let (short, long) = if two.len() < one.len() { (two, one) } else { (one, two) };
    // "Kerosene" on one site, "Kerosene Story Trainer" on another.
    short.len() == 1 && short[0].len() >= 5 && !is_in(GENERIC, &short[0]) && long[0] == short[0]
}

/// What mods run on or load with. Their pages link to these as often as to the mod itself.
pub const FOUNDATIONS: [&str; 7] = ["letilav0/vise", "skuza-oss/vodka", "0x000null/vicehook", "acdevkit/kerosene", "gamingwithhomie/larp", "larpcity/larp", "thirteenag/ultimate-asi-loader"];

/// Whether a GitHub project is this very mod, going by its name and its owner. A page also links to what the mod needs.
pub fn is_project_of(repo: &str, title: &str, author: &str) -> bool {
    let (owner, name) = repo.split_once('/').unwrap_or((repo, ""));
    let (mine, its) = (mod_key(title), name_key(name));
    let (one, two) = if its.concat().len() < mine.concat().len() { (its.concat(), mine.concat()) } else { (mine.concat(), its.concat()) };
    if one == two || words(name).concat() == mine.concat() {
        return true;
    }
    if FOUNDATIONS.contains(&repo.to_lowercase().as_str()) {     // "Vise Skate" is not VISE, but "VISE Launcher" by its own maker is
        return owner.eq_ignore_ascii_case(author) && words(title).contains(&name.to_lowercase());
    }
    if one.len() >= 5 && two.contains(&one) && !is_in(GENERIC, &one) {
        return true;
    }
    let (mine, its): (HashSet<_>, HashSet<_>) = (mine.into_iter().collect(), its.into_iter().collect());
    if mine.len().min(its.len()) > 1 && (mine.is_subset(&its) || its.is_subset(&mine)) {
        return true;
    }
    let (owner, author) = (words(owner).concat(), words(author).concat());
    owner.len().min(author.len()) >= 4 && (owner.starts_with(&author) || author.starts_with(&owner))
}

/// Which of the GitHub projects on a mod's page is the mod: (certain, possible). None is certain when all of them could be something
/// that the mod needs; those that many mods are built on are not even possible.
fn own_project<'a>(repos: impl IntoIterator<Item = &'a str>, title: &str, author: &str) -> (String, Vec<String>) {
    let mut unique: Vec<&str> = Vec::new();
    for repo in repos {
        if !repo.is_empty() && !unique.iter().any(|known| known.eq_ignore_ascii_case(repo)) { unique.push(repo); }
    }
    let mine: Vec<&str> = unique.iter().copied().filter(|repo| is_project_of(repo, title, author)).collect();
    let certain = mine.iter().find(|repo| is_project_of(repo, title, "")).or(mine.first()).copied().unwrap_or("");
    (certain.into(), unique.into_iter().filter(|repo| *repo != certain && !FOUNDATIONS.contains(&repo.to_lowercase().as_str())).map(String::from).collect())
}

/// Put the same mod from different sites together. Two mods on one site are never the same.
fn combine(found: impl IntoIterator<Item = (String, Entry)>) -> Vec<Entry> {
    let mut merged: Vec<(Vec<String>, Entry)> = Vec::new();
    for (site, entry) in found {
        let key = mod_key(&entry.title);
        let at = merged.iter().position(|(known, one)| !one.links.contains_key(&site) && same_mod(known, &key)).unwrap_or_else(|| {
            merged.push((key, Entry { title: entry.title.clone(), exact_title: entry.exact_title, ..Default::default() }));
            merged.len() - 1
        });
        let one = &mut merged[at].1;
        one.links.extend(entry.links);
        if entry.exact_title && !one.exact_title {
            (one.title, one.exact_title) = (entry.title, true);
        }
        if entry.updated > one.updated { one.updated = entry.updated; }
        for (mine, its) in [(&mut one.summary, entry.summary), (&mut one.image, entry.image), (&mut one.author, entry.author)] {
            if mine.is_empty() { *mine = its; }
        }
    }
    let mut all: Vec<Entry> = merged.into_iter().map(|(_, one)| one).collect();
    all.sort_by_cached_key(|one| Reverse((one.updated.clone(), one.title.clone())));
    all
}

// ------------------------------------------------------------ reading the sites
pub fn same_site(url: &Url, host: &str) -> bool {
    url.scheme() == "https" && url.host_str().is_some_and(|its| its == host || its.strip_suffix(host).is_some_and(|rest| rest.ends_with('.')))
}

/// How many requests to each server are under way.
static TURNS: LazyLock<(Mutex<HashMap<String, usize>>, Condvar)> = LazyLock::new(Default::default);

struct Turn(String);

impl Turn {
    fn at(host: &str) -> Self {
        let mut open = TURNS.0.lock();
        while open.get(host).is_some_and(|&count| count >= PER_SERVER) {
            TURNS.1.wait(&mut open);
        }
        *open.entry(host.into()).or_default() += 1;
        Self(host.into())
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(count) = TURNS.0.lock().get_mut(&self.0) { *count -= 1; }
        TURNS.1.notify_all();
    }
}

/// Open an address of a site, and nothing that lies elsewhere.
pub fn open(address: &str, host: &str, patience: u64) -> Result<net::Reply> {
    net::open(address, Ask { agent: USER_AGENT, accept: "*/*", patience: Duration::from_secs(patience), allowed: &|url| same_site(url, host) })
}

fn get(address: &str, host: &str, most: u64) -> Result<Vec<u8>> {
    let _turn = Turn::at(Url::parse(address)?.host_str().unwrap_or(""));
    open(address, host, 12)?.all(most)
}

/// The site turns programs away.
#[derive(Debug)]
struct NotAllowed;

impl std::fmt::Display for NotAllowed {
    fn fmt(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(out, "This site does not allow apps to read it.")
    }
}

impl std::error::Error for NotAllowed {}

/// What a site allows programs to read: the rules of its robots.txt for Nyxara, or those for everyone.
#[derive(Clone, Default)]
pub struct Robots {
    rules: Vec<(String, bool)>,
    maps: Vec<String>,
}

/// Whether a path begins the way a rule says. `*` stands for anything, `$` for the end.
fn fits(path: &str, rule: &str) -> bool {
    let (rule, whole) = rule.strip_suffix('$').map_or((rule, false), |rule| (rule, true));
    let mut parts = rule.split('*');
    let Some(mut rest) = path.strip_prefix(parts.next().unwrap_or("")) else { return false };
    let mut last = true;
    for part in parts {
        last = part.is_empty();
        match if whole { rest.rfind(part) } else { rest.find(part) } {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    !whole || rest.is_empty() || last && rule.contains('*')
}

impl Robots {
    pub fn read(text: &str) -> Self {
        let (mut mine, mut everyone, mut maps) = (None::<Vec<(String, bool)>>, Vec::new(), Vec::new());
        let (mut named, mut in_rules) = (Vec::<String>::new(), false);
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((key, value)) = line.split_once(':') else { continue };
            let (key, value) = (key.trim().to_lowercase(), value.trim());
            match key.as_str() {
                "sitemap" => maps.push(value.into()),
                "user-agent" => {
                    if std::mem::take(&mut in_rules) { named.clear(); }
                    named.push(value.to_lowercase());
                    if value.to_lowercase() == AGENT { mine.get_or_insert_default(); }
                }
                "allow" | "disallow" => {
                    in_rules = true;
                    let rule = (value.to_string(), key == "allow");
                    if value.is_empty() { continue; }
                    if named.iter().any(|name| name == AGENT) { mine.get_or_insert_default().push(rule.clone()); }
                    if named.iter().any(|name| name == "*") { everyone.push(rule); }
                }
                _ => {}
            }
        }
        Self { rules: mine.unwrap_or(everyone), maps }
    }

    /// The longest rule that fits decides.
    pub fn allows(&self, address: &str) -> bool {
        let Ok(url) = Url::parse(address) else { return false };
        let path = url.query().map_or(url.path().to_string(), |query| format!("{}?{query}", url.path()));
        self.rules.iter().filter(|(rule, _)| fits(&path, rule)).max_by_key(|(rule, allow)| (rule.len(), *allow)).is_none_or(|(_, allow)| *allow)
    }
}

fn robots(site: &Site) -> Result<Robots> {
    static KNOWN: LazyLock<Mutex<HashMap<&str, (Instant, Robots)>>> = LazyLock::new(Default::default);
    if let Some((_, known)) = KNOWN.lock().get(site.host).filter(|(read, _)| read.elapsed() < Duration::from_secs(3600)) {
        return Ok(known.clone());
    }
    let text = match get(&format!("https://{}/robots.txt", site.host), site.host, 500_000) {
        Ok(data) => String::from_utf8_lossy(&data).into_owned(),
        Err(error) => match net::refused(&error) {
            Some(401 | 403 | 429) => return Err(NotAllowed.into()),
            Some(400..500) => String::new(),             // no such file means that there are no rules
            _ => return Err(error),
        },
    };
    let found = Robots::read(&text);
    KNOWN.lock().insert(site.host, (Instant::now(), found.clone()));
    Ok(found)
}

fn title_from(slug: &str) -> String {
    slug.split('-').enumerate().map(|(at, word)| match word {
        "a" | "and" | "for" | "in" | "of" | "on" | "the" | "to" | "with" if at > 0 => word.into(),
        "gps" | "vi" | "hud" | "npc" | "fps" => word.to_uppercase(),
        _ => word.chars().next().map(|first| first.to_uppercase().collect::<String>() + &word[first.len_utf8()..]).unwrap_or_default(),
    }).collect::<Vec<String>>().join(" ")
}

pub fn read_site(site: &Site) -> Result<Vec<Entry>> {
    let robots = robots(site)?;
    if !robots.allows(site.home) {
        return Err(NotAllowed.into());
    }
    let named = !robots.maps.is_empty();
    let mut queue: VecDeque<String> = if named { robots.maps.clone().into() } else { USUAL_LISTS.iter().map(|path| format!("https://{}{path}", site.host)).collect() };
    let (mut entries, mut read) = (IndexMap::new(), 0);
    while let Some(address) = queue.pop_front().filter(|_| read < 10) {
        if !Url::parse(&address).is_ok_and(|url| same_site(&url, site.host)) || !robots.allows(&address) {
            continue;
        }
        read += 1;
        let data = match get(&address, site.host, MOST_BYTES) {
            Ok(data) => data,
            Err(error) => match net::refused(&error) {
                Some(401 | 403 | 429) => return Err(NotAllowed.into()),
                Some(404) => continue,                   // the next usual place
                _ => return Err(error),
            },
        };
        let text = String::from_utf8_lossy(&data);
        let Ok(list) = roxmltree::Document::parse(text.trim_start_matches('\u{feff}')) else {
            if named { bail!("The list is not in a supported format."); }
            continue;                                    // a guess that led to an ordinary page
        };
        for node in list.root_element().children().filter(|node| node.is_element()) {
            let part = |name: &str| node.children().find(|one| one.tag_name().name() == name).and_then(|one| one.text()).unwrap_or("").trim().to_string();
            let link = part("loc");
            if node.tag_name().name() == "sitemap" {
                if !pattern!(r"(?i)https?://[^/]+/.*(categor|tag|author|user|page-|image|video)").is_match(&link) { queue.push_back(link); }
            } else if let Some(slug) = site.slug(&link).filter(|_| robots.allows(&link)) {
                let entry = Entry { title: title_from(&slug), links: [(site.name.to_string(), link.clone())].into(), updated: cut(&part("lastmod"), 10).into(), ..Default::default() };
                entries.insert(link, entry);
            }
        }
    }
    Ok(entries.into_values().collect())
}

// ------------------------------------------------------------ one mod page
fn is_number(text: &str) -> bool {
    pattern!(r"(?i)^[\d.,]+\s?[KM]?$").is_match(text)
}

fn is_size(text: &str) -> bool {
    pattern!(r"(?i)^[\d.,]+\s?(B|KB|MB|GB)$").is_match(text)
}

fn is_date(text: &str) -> bool {
    pattern!(r"^[A-Z][a-z]+ \d{1,2}, \d{4}$").is_match(text)
}

fn is_label(line: &str, labels: &[&str]) -> bool {
    labels.contains(&line.trim_end_matches(':').to_lowercase().as_str())
}

/// The value that stands beside a label. Some layouts put it before the label, others after it. It is only used when the page leaves no
/// doubt, because a wrong number is worse than none.
fn fact(lines: &[String], labels: &[&str], fits: fn(&str) -> bool) -> String {
    let mut found: Vec<&String> = lines.iter().enumerate().filter(|(_, line)| is_label(line, labels))
        .flat_map(|(at, _)| [lines.get(at + 1), at.checked_sub(1).and_then(|at| lines.get(at))]).flatten().filter(|value| fits(value)).collect();
    found.sort();
    found.dedup();
    if let [one] = found[..] { one.clone() } else { String::new() }
}

/// The value of a label that stands in one row with others. The first one shows on which side the values are.
fn in_row(lines: &[String], labels: &[&str], wanted: &str, fits: fn(&str) -> bool) -> String {
    let spots: Vec<usize> = lines.iter().enumerate().filter(|(_, line)| is_label(line, labels)).map(|(at, _)| at).collect();
    let ahead = spots.first().is_some_and(|&at| at > 0 && fits(&lines[at - 1]));
    spots.iter().filter(|&&at| is_label(&lines[at], &[wanted])).filter_map(|&at| lines.get(if ahead { at.wrapping_sub(1) } else { at + 1 })).find(|value| fits(value)).cloned().unwrap_or_default()
}

/// "December 7, 2026" as 2026-12-07.
fn iso(text: &str) -> String {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let low = text.trim().to_lowercase();
    if let Some(found) = pattern!(r"^([a-z]{3})[a-z]*\.? (\d{1,2}), (\d{4})$").captures(&low) {
        if let Some(month) = MONTHS.iter().position(|name| *name == &found[1]) {
            return format!("{}-{:02}-{:0>2}", &found[3], month + 1, &found[2]);
        }
    }
    if pattern!(r"^\d{4}-\d\d-\d\d").is_match(text) { text[..10].into() } else { String::new() }
}

/// All objects in what a page says about itself for search engines.
fn records<'a>(data: &'a Value, found: &mut Vec<&'a Value>) {
    match data {
        Value::Array(all) => all.iter().for_each(|one| records(one, found)),
        Value::Object(all) => {
            found.push(data);
            if let Some(graph) = all.get("@graph") { records(graph, found); }
        }
        _ => {}
    }
}

/// What a mod's page says, unchanged.
pub fn read_page(site: &Site, link: &str, source: &str) -> Result<Entry> {
    let (page, base) = (Page::read(source), Url::parse(link)?);
    let (lines, meta) = (page.lines(), |name: &str| page.meta.get(name).map_or("", String::as_str));
    let title = if page.title.is_empty() { plain(pattern!(r"\s+cover art$").replace(meta("og:image:alt"), "").as_ref()) } else { page.title.clone() };
    let mut entry = Entry { title, links: [(site.name.to_string(), link.to_string())].into(), exact_title: true, read_from: site.name.into(), ..Default::default() };
    fn fill(field: &mut String, value: String) {
        if field.is_empty() { *field = value; }
    }
    let mut found = Vec::new();
    page.data.iter().for_each(|data| records(data, &mut found));
    for one in found {
        if !["SoftwareApplication", "VideoGame", "CreativeWork", "Product", "SoftwareSourceCode"].contains(&util::text(one, "@type")) {
            continue;
        }
        let given = |keys: &[&str]| keys.iter().filter_map(|key| one.get(*key)).find(|value| !matches!(value, Value::Null) && value.as_str() != Some(""));
        let words = |keys: &[&str]| given(keys).map_or(String::new(), |value| value.as_str().map_or_else(|| value.to_string(), String::from));
        let author = given(&["author", "creator"]).map(|value| value.as_array().and_then(|all| all.first()).unwrap_or(value));
        fill(&mut entry.author, plain(author.map_or("", |value| value.as_str().unwrap_or_else(|| util::text(value, "name")))));
        fill(&mut entry.version, words(&["softwareVersion", "version"]));
        fill(&mut entry.size, words(&["fileSize"]));
        fill(&mut entry.published, iso(&words(&["datePublished"])));
        fill(&mut entry.updated, iso(&words(&["dateModified"])));
    }
    let described = plain(if meta("og:description").is_empty() { meta("description") } else { meta("og:description") });
    // The author's sentence as it stands on the page. Search engines get it wrapped in words such as "Download …, a free GTA 6 script".
    entry.summary = lines.iter().filter(|line| line.chars().count() > 24 && described.contains(line.as_str())).max_by_key(|line| line.chars().count()).cloned().unwrap_or(described);
    let (own_path, own_name) = (base.path().trim_end_matches('/').to_string(), link.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string());
    let mut projects = Vec::new();
    for one in &page.links {
        let (text, address) = (plain(&one.text), base.join(&one.to).ok());
        let path = address.as_ref().map_or("", |url| url.path());
        if pattern!(r"^/mods/category/[a-z0-9-]+/?$").is_match(path) && !one.inside {
            entry.category = text.clone();               // the last step of the trail above the title
        }
        if one.inside && !text.is_empty() {
            if pattern!(r"^/(u|user|author|profile)/").is_match(path) {
                fill(&mut entry.author, text.clone());
            }
            if path == format!("/api/v1{own_path}/author") {    // a link to the author's GitHub page
                fill(&mut entry.author, pattern!(r"\s*\(?opens .*$").replace(&text, "").into_owned());
            }
            if path.starts_with("/mods/category/") {
                fill(&mut entry.category, text);
            }
        }
        if let Some(url) = address.as_ref().filter(|url| same_site(url, site.host) && url.path().trim_end_matches('/').ends_with("/download") && url.path().contains(&own_name)) {
            fill(&mut entry.download, url.to_string());
        }
        if let Some(github) = pattern!(r"^https://github\.com/([A-Za-z0-9-]+/[A-Za-z0-9._-]+)(?:[/?#]|$)").captures(&one.to).filter(|_| one.inside) {
            projects.push(github[1].strip_suffix(".git").unwrap_or(&github[1]).to_string());
        }
    }
    (entry.repo, entry.linked) = own_project(projects.iter().map(String::as_str), &entry.title, &entry.author);
    if let Some(number) = pattern!(r"[?&]v=([\w.+-]{1,40})").captures(&entry.download) {
        fill(&mut entry.version, number[1].into());
    }
    entry.downloads = in_row(&lines, &["views", "downloads", "endorsed", "endorsements"], "downloads", is_number);
    entry.hosted = fact(&lines, &["hosted on"], |text| pattern!(r"^[\w-]+(\.[\w-]+)+$").is_match(text)).to_lowercase();
    fill(&mut entry.size, fact(&lines, &["file size", "size"], is_size));
    fill(&mut entry.published, iso(&in_row(&lines, &["published", "updated"], "published", is_date)));
    // parts of the page around the mod, not about it, stay out
    let around = pattern!(r"(?i)^(comments?|report\b.*|leaving\b.*|more\b.*|related\b.*|similar\b.*|you may\b.*|share\b.*)$");
    entry.sections = page.sections.iter().filter(|(head, _)| !around.is_match(head)).map(|(head, text)| (head.clone(), html::tidy(text))).filter(|(_, text)| !text.is_empty()).collect();
    let cover = if meta("og:image").is_empty() { meta("twitter:image") } else { meta("og:image") };
    if let Some(cover) = base.join(cover).ok().filter(|url| !cover.is_empty() && same_site(url, site.host)) {
        entry.image = cover.to_string();
        entry.images = vec![cover.to_string()];
        if let Some(folder) = pattern!(r"/covers/([^/]+)/").captures(cover.as_str()) {      // other mods' pictures have another folder
            let decoded = percent_encoding::percent_decode_str(source).decode_utf8_lossy().into_owned();
            let text = html::unescape(&decoded).replace("\\/", "/");
            for picture in pattern!(r"https://[\w.-]+/gallery/([^/\s]+)/[\w.-]+").captures_iter(&text).filter(|picture| picture[1] == folder[1]) {
                let address = picture[0].to_string();
                if !entry.images.contains(&address) && Url::parse(&address).is_ok_and(|url| same_site(&url, site.host)) { entry.images.push(address); }
            }
        }
    }
    Ok(entry)
}

// ------------------------------------------------------------ what is kept
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct List {
    time: f64,
    problem: String,
    entries: Vec<Entry>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Lists {
    sites: IndexMap<String, List>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    format: u64,
    time: f64,
    updated: String,
    entry: Entry,
}

/// Lists and pages are kept on the disk, so switching between pages never asks a site twice.
pub struct Catalog(PathBuf);

impl Catalog {
    pub fn new(folder: PathBuf) -> Self {
        Self(folder)
    }

    /// The list from last time, without asking any site. It is there at once.
    pub fn remembered(&self) -> Vec<Entry> {
        let kept: Lists = read_json(self.0.join("lists.json")).unwrap_or_default();
        self.together(&kept.sites)
    }

    fn together(&self, sites: &IndexMap<String, List>) -> Vec<Entry> {
        combine(sites.iter().filter(|(name, _)| SITES.iter().any(|site| site.name == *name)).flat_map(|(name, list)| list.entries.iter().map(move |entry| (name.clone(), self.known(entry.clone())))))
    }

    /// The list, and what is wrong with sites that did not give theirs.
    pub fn load(&self, refresh: bool) -> Result<(Vec<Entry>, IndexMap<String, String>)> {
        let mut kept: Lists = read_json(self.0.join("lists.json")).unwrap_or_default();
        let (mut sites, mut problems) = (IndexMap::new(), IndexMap::new());
        for site in &SITES {
            let old = kept.sites.swap_remove(site.name);
            if let Some(old) = old.as_ref().filter(|old| !refresh && util::seconds_now() - old.time < LIST_SECONDS) {
                if old.entries.is_empty() { problems.insert(site.name.to_string(), old.problem.clone()); }
                sites.insert(site.name.to_string(), old.clone());
                continue;
            }
            let (entries, problem) = match read_site(site) {
                Ok(found) if found.is_empty() => (found, "has no GTA 6 mod list that apps can read"),
                Ok(found) => (found, ""),
                Err(error) if error.is::<NotAllowed>() => (Vec::new(), "does not allow apps to read its list"),
                Err(_) => (Vec::new(), "could not be reached"),
            };
            if !problem.is_empty() { problems.insert(site.name.to_string(), problem.to_string()); }
            let list = match old.filter(|old| problem == "could not be reached" && !old.entries.is_empty()) {
                Some(old) => old,
                None => List { time: util::seconds_now(), problem: problem.into(), entries },
            };
            sites.insert(site.name.to_string(), list);
        }
        let kept = Lists { sites };
        write_json(self.0.join("lists.json"), &kept)?;
        Ok((self.together(&kept.sites), problems))
    }

    /// The place on the disk for something from an address.
    pub fn file(&self, kind: &str, address: &str) -> PathBuf {
        self.0.join(kind).join(cut(&util::sha256(address), 32))
    }

    fn page(&self, link: &str) -> Option<Kept> {
        read_json(self.file("pages", link))
    }

    /// Use the real name straight away when the mod's page was read before.
    fn known(&self, mut entry: Entry) -> Entry {
        for page in entry.links.values().filter_map(|link| self.page(link)).collect::<Vec<_>>() {
            if !page.entry.title.is_empty() { (entry.title, entry.exact_title) = (page.entry.title, true); }
        }
        entry
    }

    /// What an earlier visit to the mod's page found.
    pub fn saved(&self, entry: &Entry, any_age: bool) -> Option<Entry> {
        SITES.iter().filter_map(|site| self.page(entry.links.get(site.name)?)).find_map(|page| {
            let found = &page.entry;
            // Before format 3 the first GitHub link counted as the mod, even if it was what the mod needs. Such a page is read again.
            let right = page.format == PAGE_FORMAT || page.format == 2 && (found.repo.is_empty() || is_project_of(&found.repo, &found.title, &found.author));
            (any_age || right && page.updated == entry.updated && util::seconds_now() - page.time < PAGE_SECONDS).then(|| filled(entry, page.entry))
        })
    }

    /// Everything the mod's page says. What the list knows when no site allows reading it.
    pub fn details(&self, entry: &Entry) -> Result<Entry> {
        if let Some(known) = self.saved(entry, false) {
            return Ok(known);
        }
        for site in &SITES {
            let Some(link) = entry.links.get(site.name) else { continue };
            if !robots(site)?.allows(link) { continue; }
            let page = read_page(site, link, &String::from_utf8_lossy(&get(link, site.host, MOST_BYTES)?))?;
            write_json(self.file("pages", link), &Kept { format: PAGE_FORMAT, time: util::seconds_now(), updated: entry.updated.clone(), entry: page.clone() })?;
            return Ok(filled(entry, page));
        }
        Ok(entry.clone())
    }

    /// A cover or another picture, kept on the disk.
    pub fn picture(&self, address: &str) -> Result<Vec<u8>> {
        let url = Url::parse(address)?;
        let site = SITES.iter().find(|site| same_site(&url, site.host)).ok_or_else(|| anyhow!("This picture is on another site."))?;
        let path = self.file("images", address);
        if path.is_file() {
            return disk::read(path);
        }
        let data = get(address, site.host, MOST_BYTES)?;
        disk::write_in(path, &data)?;
        Ok(data)
    }
}

/// A page, with what only the list knows.
fn filled(entry: &Entry, mut page: Entry) -> Entry {
    page.links = entry.links.clone();
    for (its, listed) in [(&mut page.updated, &entry.updated), (&mut page.summary, &entry.summary), (&mut page.title, &entry.title), (&mut page.image, &entry.image)] {
        if its.is_empty() { its.clone_from(listed); }
    }
    let all: Vec<String> = std::iter::once(page.repo.clone()).chain(page.linked.clone()).collect();
    (page.repo, page.linked) = own_project(all.iter().map(String::as_str), &page.title, &page.author);
    page
}
