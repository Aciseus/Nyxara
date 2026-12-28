//! The categories of Browse and their choices. A mod's own words decide where it belongs.

use nyxara_manager::catalog::Entry;
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// Category, and its choices with the words that point to each in a mod's name or summary.
pub const FILTERS: [(&str, &[(&str, &str)]); 9] = [
    ("Vehicles", &[
        ("Cars", r"cars?|sedans?|coupes?|suvs?|supercars?|muscle"), ("Motorcycles", r"motorcycles?|motorbikes?|bikes?|choppers?"),
        ("Trucks and vans", r"trucks?|pickups?|vans?|lorry|lorries|trailers?"), ("Boats", r"boats?|yachts?|jet ?skis?|ships?|airboats?"),
        ("Aircraft", r"aircraft|planes?|jets?|helicopters?|helis?|gliders?"), ("Emergency", r"police|sheriff|ambulances?|fire ?trucks?|fbi|ems"),
        ("Handling", r"handling|driving|physics|brakes?|drift(ing)?|suspension")]),
    ("Tools", &[
        ("Mod loaders", r"loaders?|asi|mods? folder"), ("Mod managers", r"managers?|installers?"),
        ("Archive tools", r"rpf\d?|archives?|openiv|explorers?|unpack(er)?|extract(or)?"), ("Editors", r"editors?|creators?|converters?|blender|sdk"),
        ("Maps and trackers", r"trackers?|interactive map|companion")]),
    ("Player", &[
        ("Clothing", r"cloth(es|ing)|outfits?|shirts?|jackets?|shoes?|hats?|masks?"), ("Characters", r"characters?|peds?|jason|lucia|skins?|models?"),
        ("Hair and tattoos", r"hair(styles?|cuts?)?|beards?|tattoos?|makeup"), ("Animations", r"animations?|emotes?|walk(ing)? styles?"),
        ("Abilities", r"superpowers?|abilit(y|ies)|stamina|health|god ?mode")]),
    ("Scripts", &[
        ("Mod menus", r"menus?|trainers?"), ("Script hooks", r"script ?hooks?|hooks?|natives?|core"),
        ("Missions and jobs", r"missions?|jobs?|heists?|rampages?|bount(y|ies)|challenges?"), ("Gameplay", r"gameplay|realis(m|tic)|immersive|sleep|fuel|gas|economy|shops?|cheats?"),
        ("Police and crime", r"police|wanted|cops?|arrest|robber(y|ies)|theft"), ("Vehicle scripts", r"cars?|vehicles?|engine|driving|garages?|parking"),
        ("Multiplayer", r"multiplayer|co-?op|online|roleplay|rp")]),
    ("Paint Jobs", &[
        ("Car liveries", r"cars?|vehicles?|sedans?|coupes?"), ("Police and emergency", r"police|sheriff|ambulances?|fire|ems"),
        ("Racing", r"rac(e|ing)|drift|rally|nascar"), ("Brands and companies", r"taxi|company|delivery|sponsors?|brands?"),
        ("Aircraft and boats", r"planes?|jets?|helicopters?|boats?|yachts?")]),
    ("Maps", &[
        ("Interiors", r"interiors?|mlo|apartments?|rooms?"), ("Buildings", r"buildings?|houses?|mansions?|towers?|stations?"),
        ("Islands and areas", r"islands?|areas?|regions?|beach(es)?|city"), ("Roads and tracks", r"roads?|highways?|tracks?|race|bridges?"),
        ("Nature", r"trees?|palms?|vegetation|foliage|swamps?|water")]),
    ("Weapons", &[
        ("Pistols", r"pistols?|handguns?|revolvers?|glock"), ("Rifles and SMGs", r"rifles?|smgs?|carbines?|ak-?\d+|m4|snipers?"),
        ("Shotguns and heavy", r"shotguns?|rockets?|launchers?|minigun|grenades?"), ("Melee", r"melee|kni(fe|ves)|bats?|swords?|axes?"),
        ("Attachments", r"attachments?|scopes?|suppressors?|silencers?|magazines?"), ("Damage and recoil", r"damage|recoil|gunfights?|ballistics?|aim(ing)?")]),
    ("Graphics", &[
        ("Lighting and weather", r"light(s|ing)?|weather|rain|sky|night|sun|clouds?|fog"), ("Textures", r"textures?|4k|8k|hd|retexture"),
        ("Shaders and presets", r"shaders?|reshade|presets?|enb|ray ?trac(ing|ed)|rtx"), ("HUD and interface", r"hud|ui|interface|radar|minimap|fonts?|icons?|settings"),
        ("Performance", r"performance|fps|optimi[sz](ed|ation|er)|low[- ]end|upscal(ing|er)|dlss|fsr")]),
    ("Miscellaneous", &[
        ("Audio and radio", r"audio|radio|sounds?|music|songs?|voices?"), ("Save games", r"saves?|savegames?|100%"),
        ("Fixes and tweaks", r"fix(es|ed)?|tweaks?|patch(es)?|limits?|adjusters?"), ("Intro and loading", r"intro|loading|logos?|splash|screens?"),
        ("Languages", r"languages?|translations?|localis?z?ation|subtitles?")]),
];

/// What the sites call their categories.
const SITE_NAMES: [(&str, &str); 18] = [
    ("vehicles", "Vehicles"), ("vehicle", "Vehicles"), ("cars", "Vehicles"), ("tools", "Tools"), ("characters", "Player"), ("character", "Player"), ("player", "Player"),
    ("skins", "Player"), ("scripts", "Scripts"), ("script", "Scripts"), ("paint jobs", "Paint Jobs"), ("liveries", "Paint Jobs"), ("maps", "Maps"), ("map", "Maps"),
    ("weapons", "Weapons"), ("weapon", "Weapons"), ("graphics", "Graphics"), ("visuals", "Graphics"),
];
/// The order for guessing when a mod's page names no category; the most telling words come first.
const GUESS: [&str; 7] = ["Weapons", "Maps", "Graphics", "Scripts", "Tools", "Vehicles", "Player"];

type Patterns = Vec<(&'static str, Vec<(&'static str, Regex)>)>;

static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| {
    let whole = |words: &str| Regex::new(&format!(r"(?i)(?:^|[^a-z0-9])(?:{words})(?:$|[^a-z0-9])")).expect("the words above are valid");
    FILTERS.iter().map(|(name, choices)| (*name, choices.iter().map(|(choice, words)| (*choice, whole(words))).collect())).collect()
});

fn patterns(category: &str) -> &'static [(&'static str, Regex)] {
    PATTERNS.iter().find(|(name, _)| *name == category).map_or(&[], |(_, choices)| choices)
}

/// The categories a mod belongs to. The site's own category counts; paint jobs are also found by name.
pub fn categories(entry: &Entry) -> BTreeSet<&'static str> {
    let said = entry.category.trim().to_lowercase();
    let own = SITE_NAMES.iter().find(|(name, _)| *name == said).map(|(_, own)| *own);
    let own = own.unwrap_or_else(|| {
        let guess = GUESS.iter().find(|name| said.is_empty() && patterns(name).iter().any(|(_, words)| words.is_match(&entry.title)));
        guess.copied().unwrap_or("Miscellaneous")
    });
    let paint = pattern!(r"(?i)\b(liver(y|ies)|paint ?jobs?|paints?|wraps?|decals?|vinyls?)\b").is_match(&format!("{} {}", entry.title, entry.summary));
    BTreeSet::from_iter([own].into_iter().chain(paint.then_some("Paint Jobs")))
}

/// The choices of a category that a mod fits.
pub fn choices(entry: &Entry, category: &str) -> Vec<&'static str> {
    let text = format!("{} {}", entry.title, entry.summary);
    patterns(category).iter().filter(|(_, words)| words.is_match(&text)).map(|(choice, _)| *choice).collect()
}

#[cfg(test)]
mod tests {
    use nyxara_manager::filters::*;

    fn entry(title: &str, category: &str) -> Entry {
        Entry { title: title.into(), category: category.into(), ..Entry::default() }
    }

    #[test]
    fn the_site_s_own_category_counts() {
        assert_eq!(categories(&entry("Rain of cars", "Weapons")).into_iter().collect::<Vec<_>>(), ["Weapons"]);
        assert_eq!(categories(&entry("Police livery", "vehicles")).into_iter().collect::<Vec<_>>(), ["Paint Jobs", "Vehicles"]);
        assert_eq!(categories(&entry("Rifle pack", "Something else")).into_iter().collect::<Vec<_>>(), ["Miscellaneous"]);
    }

    #[test]
    fn without_one_the_words_decide() {
        assert_eq!(categories(&entry("Better M4", "")).into_iter().collect::<Vec<_>>(), ["Weapons"]);
        assert_eq!(categories(&entry("Nothing in particular", "")).into_iter().collect::<Vec<_>>(), ["Miscellaneous"]);
        assert_eq!(choices(&entry("A carpet and a car", ""), "Vehicles"), ["Cars"]);
        assert!(choices(&entry("Carpets", ""), "Vehicles").is_empty());
    }
}
