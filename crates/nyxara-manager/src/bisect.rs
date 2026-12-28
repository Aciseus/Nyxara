//! Finds the mod that breaks the game: half of the suspects are on, the user says whether the problem is still there, and so on.

use nyxara_core::error::{anyhow, bail, Result};
use nyxara_manager::manager::{Manager, Mods};
use nyxara_manager::profiles::Entry;
use nyxara_manager::resolver::is_framework;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const KEY: &str = "bisect";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hunt {
    pub profile: String,
    /// The mods as they were.
    pub original: Vec<Entry>,
    pub suspects: Vec<String>,
    /// Those that are on at the moment.
    pub testing: Vec<String>,
}

impl Hunt {
    /// What is on for the next try: half of the suspects, what every mod needs, and what those need.
    fn next(&mut self, mods: &Mods) -> HashSet<String> {
        self.testing = self.suspects[..self.suspects.len().div_ceil(2)].to_vec();
        let helps = |id: &String| mods.get(id).is_some_and(is_framework);
        let mut wanted: HashSet<String> = self.testing.iter().cloned().chain(self.original.iter().filter(|entry| entry.enabled && helps(&entry.id)).map(|entry| entry.id.clone())).collect();
        let mut todo: Vec<String> = wanted.iter().cloned().collect();
        while let Some(one) = todo.pop() {
            for need in mods.get(&one).map(|one| &one.requires[..]).unwrap_or_default() {
                if mods.contains_key(&need.id) && wanted.insert(need.id.clone()) { todo.push(need.id.clone()); }
            }
        }
        wanted
    }

    /// Who is left after a try.
    fn learn(&mut self, works: bool) {
        let testing = std::mem::take(&mut self.testing);
        self.suspects.retain(|id| testing.contains(id) != works);
    }
}

impl Manager {
    pub fn hunt(&self) -> Option<Hunt> {
        self.state.note(KEY)
    }

    fn switch_only(&self, wanted: &HashSet<String>) -> Result<()> {
        self.edit_profile(|profile| profile.mods.iter_mut().for_each(|entry| entry.enabled = wanted.contains(&entry.id)))
    }

    fn try_half(&self, mut hunt: Hunt) -> Result<()> {
        let wanted = hunt.next(&self.mods()?);
        self.state.set_note(KEY, &hunt)?;
        self.switch_only(&wanted)?;
        self.deploy(false).map(|_| ())
    }

    pub fn start_hunt(&self) -> Result<()> {
        let (original, mods) = (self.active_profile()?.mods, self.mods()?);
        let suspects: Vec<String> = original.iter().filter(|entry| entry.enabled && mods.get(&entry.id).is_some_and(|one| !is_framework(one))).map(|entry| entry.id.clone()).collect();
        if suspects.len() < 2 {
            bail!("This needs at least two mods that are switched on.");
        }
        self.try_half(Hunt { profile: self.settings().active_profile.clone(), original, suspects, testing: Vec::new() })
    }

    /// The id of the mod that was found, or nothing when there is another round.
    pub fn answer_hunt(&self, works: bool) -> Result<Option<String>> {
        let mut hunt = self.hunt().ok_or_else(|| anyhow!("Nothing is being looked for."))?;
        hunt.learn(works);
        if hunt.suspects.len() > 1 {
            self.try_half(hunt)?;
            return Ok(None);
        }
        self.stop_hunt()?;
        Ok(Some(hunt.suspects.into_iter().next().unwrap_or_default()))
    }

    /// Put the mods back as they were.
    pub fn stop_hunt(&self) -> Result<()> {
        let Some(hunt) = self.hunt() else { return Ok(()) };
        if hunt.profile != self.settings().active_profile {
            self.switch_profile(&hunt.profile)?;
        }
        self.switch_only(&hunt.original.into_iter().filter(|entry| entry.enabled).map(|entry| entry.id).collect())?;
        self.state.set_note(KEY, &())?;
        self.deploy(false).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use nyxara_manager::bisect::*;
    use nyxara_manager::records::{Dependency, Mod};

    #[test]
    fn the_culprit_is_found_in_a_few_rounds() {
        let names = ["a", "b", "c", "d", "e"];
        let mods: Mods = names.iter().map(|name| (name.to_string(), Mod { id: name.to_string(), ..Mod::default() })).collect();
        for culprit in names {
            let ids: Vec<String> = names.iter().map(|name| name.to_string()).collect();
            let mut hunt = Hunt { original: ids.iter().map(|id| Entry { id: id.clone(), enabled: true }).collect(), suspects: ids, ..Hunt::default() };
            let mut rounds = 0;
            while hunt.suspects.len() > 1 {
                let on = hunt.next(&mods);
                hunt.learn(!on.contains(culprit));
                rounds += 1;
            }
            assert_eq!(hunt.suspects, [culprit]);
            assert!(rounds <= 3);
        }
    }

    #[test]
    fn a_mod_comes_with_what_it_requires() {
        let needs = |id: &str, need: &str| (id.to_string(), Mod { id: id.into(), requires: vec![Dependency { id: need.into(), ..Dependency::default() }], ..Mod::default() });
        let mods = Mods::from_iter([needs("a", "x"), needs("x", "y"), ("y".to_string(), Mod::default()), ("b".to_string(), Mod::default())]);
        let mut hunt = Hunt { suspects: vec!["a".into(), "b".into()], ..Hunt::default() };
        assert_eq!(hunt.next(&mods), ["a", "x", "y"].map(String::from).into());
    }
}
