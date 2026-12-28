//! Weather and light: the texts (XML) that say what the sky, the sun and the fog are like at each hour, and what changes them in some
//! places or for a while. What a text is about, its first element says. Some files have several such texts, one after the other.
//!
//! - `timecycle_keyframe_data`: one weather. Each variable has a number for each of the hours, for the whole map (`GLOBAL`) and for towns
//! - `timecycle_modifier_data`: changes with a name, such as for a tunnel or a room. A variable has the number and how much of it counts
//! - `time_data`: the hours that a weather has numbers for
//! - `CContentsOfWeatherXmlFile`: which weathers there are and which follow each other
//! - `CustomClouds`: shapes of clouds

use nyxara_core::error::{Context, Result};
use roxmltree::{Document, Node};
use serde_json::{json, Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sort {
    Weathers,
    Changes,
    Hours,
    Order,
    Clouds,
}

const SORTS: [(&str, Sort); 5] = [
    ("timecycle_keyframe_data", Sort::Weathers), ("timecycle_modifier_data", Sort::Changes), ("time_data", Sort::Hours),
    ("CContentsOfWeatherXmlFile", Sort::Order), ("CustomClouds", Sort::Clouds),
];

impl Sort {
    /// The file that all of this sort go into. Each weather has one of its own.
    pub fn file(self) -> &'static str {
        match self {
            Sort::Weathers => "weathers",
            Sort::Changes => "changes",
            Sort::Hours => "hours",
            Sort::Order => "order",
            Sort::Clouds => "clouds",
        }
    }
}

/// Whether a file has such a text, without reading it as one.
pub fn is_one(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let starts = |at: usize| SORTS.iter().any(|(name, _)| bytes[at + 1..].starts_with(name.as_bytes()));
    bytes.trim_ascii_start().starts_with(b"<") && (0..bytes.len()).filter(|&at| bytes[at] == b'<').any(starts)
}

fn plain(text: &str) -> Value {
    let numbers: Option<Vec<f64>> = text.split_ascii_whitespace().map(|word| word.parse().ok().filter(|number: &f64| number.is_finite())).collect();
    match (text.trim(), numbers.as_deref()) {
        ("", _) => Value::Null,
        ("true", _) => true.into(),
        ("false", _) => false.into(),
        (_, Some([one])) => (*one).into(),
        (_, Some(several)) => json!(several),
        (text, None) => text.into(),
    }
}

fn inner<'a>(node: Node<'a, 'a>) -> impl Iterator<Item = Node<'a, 'a>> {
    node.children().filter(Node::is_element)
}

fn text(node: Node) -> String {
    node.children().filter(Node::is_text).filter_map(|part| part.text()).collect()
}

/// Adds to an object. What comes again under a name makes a list of all of them.
fn add(all: &mut Map<String, Value>, several: bool, name: &str, value: Value) {
    match all.get_mut(name) {
        Some(Value::Array(list)) if several => list.push(value),
        _ => { all.insert(name.into(), if several { json!([value]) } else { value }); }
    }
}

/// Any element. One that is only a value is this value, a point is a list, and so are `<Item>`s.
fn whole(node: Node) -> Value {
    let attributes: Vec<(&str, &str)> = node.attributes().map(|one| (one.name(), one.value())).collect();
    let children: Vec<Node> = inner(node).collect();
    if children.is_empty() {
        let own = text(node);
        let is_point = attributes.len() > 1 && attributes.iter().zip(["x", "y", "z", "w"]).all(|(one, axis)| one.0 == axis) && attributes.len() <= 4;
        match &attributes[..] {
            [] => return plain(&own),
            [("value", value)] => return plain(value),
            all if is_point => return all.iter().map(|one| plain(one.1)).collect(),
            _ => {}
        }
    }
    if attributes.is_empty() && !children.is_empty() && children.iter().all(|child| child.tag_name().name().eq_ignore_ascii_case("item")) {
        return children.into_iter().map(whole).collect();
    }
    let mut all: Map<String, Value> = attributes.iter().map(|one| (one.0.to_string(), plain(one.1))).collect();
    let own = plain(&text(node));
    if !own.is_null() { all.insert("text".into(), own); }
    let count = |name: &str| children.iter().filter(|child| child.tag_name().name() == name).count();
    for child in &children {
        let name = child.tag_name().name();
        add(&mut all, count(name) > 1, name, whole(*child));
    }
    all.into()
}

/// The variables of an element: those of its elements that have nothing but numbers. One that is there again with other numbers has
/// all of them, for it is not known which the game takes.
fn numbers(node: Node, form: impl Fn(Value) -> Value) -> Map<String, Value> {
    let mut found: Vec<(&str, Vec<Value>)> = Vec::new();
    for child in inner(node).filter(|child| inner(*child).next().is_none()) {
        let (name, value) = (child.tag_name().name(), plain(&text(child)));
        if !value.is_number() && !value.is_array() { continue; }
        match found.iter_mut().find(|one| one.0 == name) {
            Some((_, values)) => if !values.contains(&value) { values.push(value) },
            None => found.push((name, vec![value])),
        }
    }
    found.into_iter().map(|(name, values)| {
        let mut values: Vec<Value> = values.into_iter().map(&form).collect();
        (name.to_string(), if values.len() == 1 { values.remove(0) } else { values.into() })
    }).collect()
}

/// A changed variable. Its second number is there for the variables whose change is mixed in.
fn changed(value: Value) -> Value {
    match value.as_array().map(Vec::as_slice) {
        Some([number, second]) => json!({ "value": number, "second": second }),
        _ => value,
    }
}

fn change(node: Node) -> Value {
    let mut all: Map<String, Value> = node.attributes().map(|one| (one.name().to_string(), if one.name() == "name" { one.value().into() } else { plain(one.value()) })).collect();
    all.insert("variables".into(), numbers(node, changed).into());
    let (mut curves, mut others) = (Vec::new(), Map::new());
    for part in inner(node).filter(|part| inner(*part).next().is_some()) {
        match part.tag_name().name() {
            "axis" => {
                let mut curve: Map<String, Value> = part.attributes().map(|one| (one.name().to_string(), plain(one.value()))).collect();
                curve.insert("variables".into(), numbers(part, |value| value).into());
                curves.push(Value::from(curve));
            }
            "submodifiers" => { all.insert("with".into(), inner(part).map(text).map(|name| name.trim().to_string()).filter(|name| !name.is_empty()).collect()); }
            name => { others.insert(name.into(), whole(part)); }
        }
    }
    if !curves.is_empty() { all.insert("curves".into(), curves.into()); }
    if !others.is_empty() { all.insert("weather".into(), others.into()); }
    all.into()
}

fn weather(node: Node) -> Option<Value> {
    let cycle = inner(node).find(|child| child.has_tag_name("cycle"))?;
    let regions: Map<String, Value> = inner(cycle).filter(|region| region.has_tag_name("region"))
        .map(|region| (region.attribute("name").unwrap_or("GLOBAL").to_string(), numbers(region, |value| value).into())).collect();
    let once = inner(node).find(|child| child.has_tag_name("High_Level_Vars")).map(|node| numbers(node, |value| value)).unwrap_or_default();
    Some(json!({ "name": cycle.attribute("name"), "once": once, "regions": regions }))
}

/// What the texts of a file say, each thing with its sort.
pub fn read(bytes: &[u8]) -> Result<Vec<(Sort, Value)>> {
    let mut texts = String::from_utf8_lossy(bytes).replace('\u{feff}', "");
    // each of several texts begins with a line about itself, which can only be at the start of a file
    while let Some(start) = texts.find("<?") {
        let end = texts[start..].find("?>").context("a text (XML) that ends in its first line")?;
        texts.replace_range(start..start + end + 2, "");
    }
    let texts = format!("<all>{texts}</all>");
    let document = Document::parse(&texts).context("reading weather and light")?;
    let mut found = Vec::new();
    for root in inner(document.root_element()) {
        let Some((_, sort)) = SORTS.iter().find(|(name, _)| root.has_tag_name(*name)) else { continue };
        match sort {
            Sort::Weathers => found.extend(weather(root).map(|weather| (*sort, weather))),
            Sort::Changes => found.extend(inner(root).filter(|node| node.has_tag_name("modifier")).map(|node| (*sort, change(node)))),
            Sort::Hours => found.extend(inner(root).filter(|node| node.has_tag_name("sample")).map(|node| (*sort, whole(node)))),
            Sort::Order | Sort::Clouds => found.push((*sort, whole(root))),
        }
    }
    Ok(found)
}

/// Gives a weather the hours that its numbers are for, if it has as many numbers as there are hours.
pub fn at_hours(weather: &mut Value, hours: &[Value]) {
    let longest = |region: &Value| region.as_object().into_iter().flat_map(Map::values).filter_map(|numbers| numbers.as_array().map(Vec::len)).max();
    let most = weather["regions"].as_object().into_iter().flat_map(Map::values).filter_map(longest).max();
    if most == Some(hours.len()) {
        weather["hours"] = hours.iter().map(|hour| if hour["hour"].is_number() { hour["hour"].clone() } else { hour["name"].clone() }).collect();
    }
}

#[cfg(test)]
mod tests {
    use nyxara_formats::world::weather::*;

    const WEATHER: &str = r#"<timecycle_keyframe_data version="1.0"><High_Level_Vars><Fog> 0.5</Fog></High_Level_Vars>
        <cycle name="CLEAR" regions="2"><region name="GLOBAL"><fog_density> 0.1 0.2 0.3</fog_density><sun>1 2 3</sun></region><region name="URBAN" /></cycle></timecycle_keyframe_data>"#;

    #[test]
    fn a_weather_with_its_hours() {
        assert!(is_one(WEATHER.as_bytes()) && is_one(b"\xEF\xBB\xBF<?xml version=\"1.0\"?>\n<time_data />") && !is_one(b"<Item />") && !is_one(b"PSIN<time_data"));
        let mut found = read(WEATHER.as_bytes()).unwrap();
        let (sort, weather) = &mut found[0];
        assert_eq!((*sort, &weather["name"], &weather["once"]["Fog"]), (Sort::Weathers, &json!("CLEAR"), &json!(0.5)));
        assert_eq!((&weather["regions"]["GLOBAL"]["fog_density"], &weather["regions"]["URBAN"]), (&json!([0.1, 0.2, 0.3]), &json!({})));

        // two texts in one file, each with its own first line
        let hours = read(b"<?xml version=\"1.0\"?><time_data><sample name=\"00:00\" hour=\"0\" /><sample name=\"06:00\" hour=\"6\" /></time_data>\n<?xml version=\"1.0\"?><time_data><sample name=\"NOON\" /></time_data>").unwrap();
        let hours: Vec<Value> = hours.into_iter().map(|hour| hour.1).collect();
        at_hours(weather, &hours[..2]);
        assert_eq!(weather["hours"], Value::Null, "three numbers are not for two hours");
        at_hours(weather, &hours);
        assert_eq!(weather["hours"], json!([0.0, 6.0, "NOON"]));
    }

    #[test]
    fn changes_with_curves_and_others() {
        let text = br#"<timecycle_modifier_data><modifier name="12" numMods="2"><fog>0.5 1.0</fog><fog>0.5 1.0</fog><sun>2</sun><sun>3</sun>
            <submodifiers><Item>tunnel</Item><Item /></submodifiers><axis type="hour"><keyframe_t_value>0 1 2</keyframe_t_value></axis><Fog><input_min>0</input_min></Fog></modifier></timecycle_modifier_data>"#;
        let found = read(text).unwrap();
        assert_eq!(found, [(Sort::Changes, json!({
            "name": "12", "numMods": 2.0, "variables": { "fog": { "value": 0.5, "second": 1.0 }, "sun": [2.0, 3.0] }, "with": ["tunnel"],
            "curves": [{ "type": "hour", "variables": { "keyframe_t_value": [0.0, 1.0, 2.0] } }], "weather": { "Fog": { "input_min": 0.0 } },
        }))]);
    }

    #[test]
    fn any_element_as_json() {
        let found = read(br#"<CustomClouds><Wind x="1" y="0.5" /><Name>puffs</Name><On value="true" /><Layers><Item>1</Item><Item>two</Item></Layers><Hat a="1" /><Hat a="2" /><None /></CustomClouds>"#).unwrap();
        assert_eq!(found, [(Sort::Clouds, json!({ "Wind": [1.0, 0.5], "Name": "puffs", "On": true, "Layers": [1.0, "two"], "Hat": [{ "a": 1.0 }, { "a": 2.0 }], "None": null }))]);
        assert!(read(b"<CustomClouds>").is_err() && read(b"<?xml <CustomClouds>").is_err());
        assert_eq!(read(b"<Other />").unwrap(), []);
    }
}
