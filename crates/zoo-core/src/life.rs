//! Senior life, the park's life rules and optional natural passing (#110d).
//!
//! In default cozy/keeper play (Q2=A) an animal that reaches its species' senior stage lives on
//! as a senior for good: it keeps its name, ID, family, history and habitat, moves at half
//! pace and rests more (see `animal.rs`), and nothing ever removes it.
//!
//! Three park-level [`LifeRules`] are saved with every park:
//!
//! - `aging` (on): animals grow older each dawn. Off, nobody's age advances; each animal counts
//!   the paused days in `paused_age_days`, so its age and stage stay exactly where they were and
//!   resume from there.
//! - `breeding` (on): conceptions follow the gentle family rules (#110a). Off, no animal in the
//!   park conceives; pregnancies already under way still end in a birth and every family stays
//!   together, like a habitat's birth control.
//! - `natural_passing` (off): an explicit opt-in. On, a senior that has lived its species'
//!   golden years ([`golden_years`]) passes peacefully at dawn, once it is in a habitat, well
//!   and not expecting. It leaves its habitat like a rehomed animal and a [`Memorial`] keeps its
//!   name, species, days and parents; relatives still name it. Never graphic, no alert, no
//!   penalty.
//!
//! The player switches them in ordinary (`unlock_all`) parks. An optional challenge's life
//! rules are part of the challenge and cannot be changed in play, so a challenge is never
//! altered silently. Everything happens at the day boundary in roster order and depends only on
//! the saved park. Events: `life_rule_changed` and `animal_passed` (its ID).
use super::{ActionResult, GameState, animal::LifeStage, content::LifecycleProfile, scenario};
use serde::{Deserialize, Serialize};

/// The park's life rules; the defaults are the cozy keeper game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LifeRules {
    pub aging: bool,
    pub breeding: bool,
    pub natural_passing: bool,
}

impl Default for LifeRules {
    fn default() -> Self {
        Self {
            aging: true,
            breeding: true,
            natural_passing: false,
        }
    }
}

/// A respectful record of an animal that passed away under natural passing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Memorial {
    pub animal_id: u32,
    pub name: String,
    pub species: String,
    pub born_day: i64,
    pub passed_day: u32,
    /// Its age in days when it passed; paused aging is not counted.
    pub age_days: i64,
    pub habitat_id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mother: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub father: Option<u32>,
}

/// Percent of its adult span a senior lives before it may pass, when natural passing is on.
pub(crate) const GOLDEN_YEARS_PERCENT: u32 = 50;

/// Days a senior lives as a senior before natural passing may take it: half its adulthood, at
/// least one day. A game-design parameter, not a biological claim.
pub(crate) fn golden_years(lifecycle: LifecycleProfile) -> u32 {
    (lifecycle.adult_days * GOLDEN_YEARS_PERCENT / 100).max(1)
}

/// The age at which natural passing may take an animal with this lifecycle.
fn passing_age(lifecycle: LifecycleProfile) -> i64 {
    i64::from(lifecycle.days_to_adult())
        + i64::from(lifecycle.adult_days)
        + i64::from(golden_years(lifecycle))
}

#[derive(Serialize)]
pub(crate) struct LifeView {
    rules: LifeRules,
    /// Whether the player may change the rules: not in an optional challenge.
    editable: bool,
    seniors: u32,
    /// The park's memorials, most recent first.
    memorials: Vec<Memorial>,
}

impl GameState {
    /// Dawn, before families (#110d): with aging paused, every animal's age stands still.
    pub(crate) fn pause_aging(&mut self) {
        if self.life_rules.aging {
            return;
        }
        let animals = self
            .habitats
            .iter_mut()
            .flat_map(|habitat| habitat.animals.iter_mut())
            .chain(
                self.transports
                    .iter_mut()
                    .map(|transport| &mut transport.animal),
            )
            .chain(
                self.containment
                    .iter_mut()
                    .flat_map(|containment| containment.loose_animals_mut()),
            );
        for animal in animals {
            animal.paused_age_days = animal.paused_age_days.saturating_add(1);
        }
    }

    /// Dawn, after families (#110d): with natural passing on, seniors whose golden years are
    /// over pass peacefully, habitat by habitat in roster order.
    pub(crate) fn advance_natural_passing(&mut self) {
        if !self.life_rules.natural_passing {
            return;
        }
        let today = self.day;
        for index in 0..self.habitats.len() {
            let habitat = &self.habitats[index];
            let passing: Vec<u32> = habitat
                .animals
                .iter()
                .filter(|animal| {
                    animal.pregnancy.is_none()
                        && !animal.health.is_unwell()
                        && animal.age_days(today)
                            >= passing_age(habitat.lifecycle_of(&animal.species))
                })
                .map(|animal| animal.id)
                .collect();
            for id in passing {
                self.pass_away(index, id);
            }
        }
    }

    fn pass_away(&mut self, index: usize, animal_id: u32) {
        let today = self.day;
        let habitat = &mut self.habitats[index];
        let at = habitat
            .animals
            .iter()
            .position(|animal| animal.id == animal_id)
            .expect("the caller found it");
        let animal = habitat.animals.remove(at);
        habitat.prune_residents();
        self.memorials.push(Memorial {
            animal_id,
            age_days: animal.age_days(today),
            name: animal.name,
            species: animal.species,
            born_day: animal.born_day,
            passed_day: today,
            habitat_id: habitat.id,
            mother: animal.mother,
            father: animal.father,
        });
        self.reconcile_treatment_jobs(self.absolute_minute());
        self.emit("animal_passed", Some(animal_id));
    }

    /// Switches one life rule (#110d) in an ordinary park.
    pub(crate) fn set_life_rule(&mut self, rule: &str, enabled: bool) -> ActionResult {
        if self.ruleset != scenario::Ruleset::UnlockAll {
            return ActionResult::error("This challenge's life rules are part of the challenge");
        }
        let (current, label) = match rule {
            "aging" => (&mut self.life_rules.aging, "Aging"),
            "breeding" => (&mut self.life_rules.breeding, "Breeding"),
            "natural_passing" => (&mut self.life_rules.natural_passing, "Natural passing"),
            _ => return ActionResult::error(format!("Unknown life rule {rule}")),
        };
        let state = if enabled { "on" } else { "off" };
        if *current == enabled {
            return ActionResult::ok(format!("{label} is already {state}"));
        }
        *current = enabled;
        self.emit("life_rule_changed", None);
        ActionResult::ok(format!("{label} switched {state}"))
    }

    /// A passed animal's memorial, if it has one.
    pub(crate) fn memorial_of(&self, animal_id: u32) -> Option<&Memorial> {
        self.memorials
            .iter()
            .find(|memorial| memorial.animal_id == animal_id)
    }

    pub(crate) fn life_view(&self) -> LifeView {
        let seniors = self
            .habitats
            .iter()
            .flat_map(|habitat| {
                habitat
                    .animals
                    .iter()
                    .filter(|animal| habitat.stage_of(animal, self.day) == LifeStage::Senior)
            })
            .count();
        LifeView {
            rules: self.life_rules,
            editable: self.ruleset == scenario::Ruleset::UnlockAll,
            seniors: u32::try_from(seniors).unwrap_or(u32::MAX),
            memorials: self.memorials.iter().rev().cloned().collect(),
        }
    }

    /// Why the memorials are inconsistent, if they are: allocated IDs no animal still uses,
    /// each remembered once, passed in the past after being born.
    pub(crate) fn memorial_violation(&self) -> Option<String> {
        let mut seen = std::collections::HashSet::new();
        for memorial in &self.memorials {
            let id = memorial.animal_id;
            if id == 0 || id >= self.next_animal_id || !seen.insert(id) {
                return Some(format!(
                    "memorial for animal {id} is duplicated or unallocated"
                ));
            }
            if self.locate_animal(id).is_some() || self.transport_of(id).is_some() {
                return Some(format!("animal {id} is remembered but still in the park"));
            }
            if memorial.passed_day > self.day || memorial.born_day > i64::from(memorial.passed_day)
            {
                return Some(format!("memorial for animal {id} has impossible days"));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_years_are_half_of_adulthood_and_never_zero() {
        let plain = LifecycleProfile::PLAIN;
        assert_eq!(golden_years(plain), 20);
        assert_eq!(passing_age(plain), 8 + 40 + 20);
        let brief = LifecycleProfile {
            adult_days: 1,
            ..plain
        };
        assert_eq!(golden_years(brief), 1);
    }
}
