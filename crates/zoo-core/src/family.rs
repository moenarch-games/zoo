//! Family lifecycle (#110): age and life stages, parents and offspring, and gentle breeding.
//!
//! Every animal records the day it was born; its age and life stage (baby → juvenile → adult →
//! senior) follow from that and its species' authored [`LifecycleProfile`], so there is no
//! stored stage to drift. An adopted animal was born just long enough before it arrived to be
//! an adult. Seniors live on (Q2=A): nothing here ever removes an animal; only the opt-in
//! natural passing of `life.rs` (#110d) does. The park's life rules can pause aging and breeding.
//!
//! Breeding is on by default (Q3=A). At dawn, every adult female that can breed conceives with
//! the lowest-ID adult male of her species in her habitat that can: both healthy, their
//! species' welfare there at least [`BREEDING_WELFARE`], the habitat not in quarantine and its
//! birth control off, she neither expecting nor resting after a birth, and room in the habitat
//! for her baby counting every baby already on the way. She carries it her species'
//! `gestation_days` and gives birth at dawn on the due day; if the habitat has no room by
//! then (it shrank or was filled) or is a quarantine, the birth waits for the first dawn with
//! room. So births never overcrowd a habitat. The baby gets the next stable animal ID, a
//! default name and its parents' IDs, which it keeps after they leave. Turning birth control
//! on stops new conceptions; it never ends a pregnancy or separates a family.
//!
//! Everything happens at the day boundary in roster order and depends only on the saved park,
//! so a park saved and reloaded at any minute continues exactly as an uninterrupted one.
//! Durations are explicit game-design parameters, not biological claims. Events:
//! `animal_conceived` (the mother), `animal_born` (the baby), `animal_grew` (a new stage) and
//! `habitat_birth_control_changed`.
use super::{
    ActionResult, GameState, Habitat,
    animal::{Animal, LifeStage, Sex},
    content::LifecycleProfile,
};
use serde::{Deserialize, Serialize};

/// The species welfare in a habitat at or above which its adults breed.
pub(crate) const BREEDING_WELFARE: u32 = 75;

/// The baby a female is carrying.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pregnancy {
    pub father: u32,
    pub conceived_day: u32,
    /// The first dawn the baby can be born; it waits for room after that.
    pub due_day: u32,
}

/// Another animal of the family; `name` and `life_stage` are absent once it left the park. One
/// that passed away keeps its `name` from its memorial (#110d) and is `remembered`.
#[derive(Serialize)]
pub(crate) struct RelativeView {
    id: u32,
    name: Option<String>,
    life_stage: Option<LifeStage>,
    remembered: bool,
}

#[derive(Serialize)]
pub(crate) struct PregnancyView {
    father: RelativeView,
    conceived_day: u32,
    due_day: u32,
    /// 0–100 towards the due day.
    progress: u32,
    /// Due, but the habitat has no room (or is a quarantine): born at the first dawn with room.
    waiting_for_room: bool,
}

#[derive(Serialize)]
pub(crate) struct FamilyView {
    born_day: i64,
    /// The stage it grows into next and the day it does; absent for seniors.
    next_stage: Option<LifeStage>,
    next_stage_day: Option<i64>,
    mother: Option<RelativeView>,
    father: Option<RelativeView>,
    /// Its children still in the park.
    offspring: Vec<RelativeView>,
    pregnancy: Option<PregnancyView>,
    /// Whether it can breed now; `breeding` explains it either way.
    can_breed: bool,
    breeding: String,
}

impl LifeStage {
    /// The stage of an animal `age_days` old.
    pub(crate) fn at(age_days: i64, lifecycle: LifecycleProfile) -> Self {
        let juvenile = i64::from(lifecycle.baby_days);
        let adult = juvenile + i64::from(lifecycle.juvenile_days);
        let senior = adult + i64::from(lifecycle.adult_days);
        if age_days < juvenile {
            Self::Baby
        } else if age_days < adult {
            Self::Juvenile
        } else if age_days < senior {
            Self::Adult
        } else {
            Self::Senior
        }
    }
}

impl Animal {
    /// Days it has lived, not counting days the park paused aging (#110d).
    pub(crate) fn age_days(&self, today: u32) -> i64 {
        i64::from(today) - self.born_day - i64::from(self.paused_age_days)
    }
}

impl Habitat {
    /// The lifecycle of a resident species; a species not living here has the plainest one.
    pub(crate) fn lifecycle_of(&self, species: &str) -> LifecycleProfile {
        self.residents
            .iter()
            .find(|resident| resident.species.key == species)
            .map_or(LifecycleProfile::PLAIN, |resident| {
                resident.species.lifecycle
            })
    }

    pub(crate) fn stage_of(&self, animal: &Animal, today: u32) -> LifeStage {
        LifeStage::at(animal.age_days(today), self.lifecycle_of(&animal.species))
    }

    /// Babies on the way here.
    pub(crate) fn expecting(&self) -> u32 {
        u32::try_from(
            self.animals
                .iter()
                .filter(|animal| animal.pregnancy.is_some())
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    fn species_welfare(&self, species: &str) -> u32 {
        self.residents
            .iter()
            .find(|resident| resident.species.key == species)
            .map_or(0, |resident| resident.welfare)
    }

    /// Why `animal` cannot breed today, or `None` when it can: a female can conceive, a male
    /// can father young.
    pub(crate) fn breeding_blocker(&self, animal: &Animal, today: u32) -> Option<String> {
        match self.stage_of(animal, today) {
            LifeStage::Baby | LifeStage::Juvenile => return Some("Too young to breed".to_owned()),
            LifeStage::Senior => return Some("Seniors no longer breed".to_owned()),
            LifeStage::Adult => {}
        }
        if let Some(pregnancy) = animal.pregnancy {
            return Some(format!("Expecting: due on day {}", pregnancy.due_day));
        }
        let rest_days = self.lifecycle_of(&animal.species).rest_days;
        if let Some(until) = animal
            .last_birth_day
            .map(|day| day.saturating_add(rest_days))
            .filter(|until| today < *until)
        {
            return Some(format!("Resting after a birth until day {until}"));
        }
        if self.quarantine {
            return Some("In quarantine".to_owned());
        }
        if self.birth_control {
            return Some("Birth control is on in this habitat".to_owned());
        }
        if animal.health.is_ill() {
            return Some("Getting well first".to_owned());
        }
        let welfare = self.species_welfare(&animal.species);
        if welfare < BREEDING_WELFARE {
            return Some(format!(
                "Welfare {welfare} is below the {BREEDING_WELFARE} needed to breed"
            ));
        }
        if animal.sex == Sex::Male {
            return None;
        }
        if self.father_for(animal, today).is_none() {
            return Some("No adult male of its species here can father young".to_owned());
        }
        if self.animal_count().saturating_add(self.expecting()) >= self.capacity() {
            return Some("No room for a baby in this habitat".to_owned());
        }
        None
    }

    /// The male that fathers `mother`'s next baby: the lowest-ID one of her species here that
    /// can breed.
    fn father_for(&self, mother: &Animal, today: u32) -> Option<u32> {
        self.animals
            .iter()
            .filter(|animal| {
                animal.species == mother.species
                    && animal.sex == Sex::Male
                    && self.breeding_blocker(animal, today).is_none()
            })
            .map(|animal| animal.id)
            .min()
    }

    /// Whether a due baby can be born here now.
    fn room_for_birth(&self) -> bool {
        !self.quarantine && self.animal_count() < self.capacity()
    }
}

impl GameState {
    /// Births, growing up and conceptions at dawn (#110), habitat by habitat in roster order.
    pub(crate) fn advance_families(&mut self) {
        let today = self.day;
        for index in 0..self.habitats.len() {
            let due: Vec<u32> = self.habitats[index]
                .animals
                .iter()
                .filter(|animal| animal.pregnancy.is_some_and(|p| p.due_day <= today))
                .map(|animal| animal.id)
                .collect();
            for mother in due {
                self.give_birth(index, mother);
            }
            let habitat = &self.habitats[index];
            // With aging paused (#110d) nobody's age moved since yesterday.
            let aging = self.life_rules.aging;
            let grown: Vec<u32> = habitat
                .animals
                .iter()
                .filter(|animal| {
                    aging
                        && habitat.stage_of(animal, today)
                            != habitat.stage_of(animal, today.saturating_sub(1))
                })
                .map(|animal| animal.id)
                .collect();
            for id in grown {
                self.emit("animal_grew", Some(id));
            }
            if !self.life_rules.breeding {
                // The park's life rules pause breeding (#110d); due babies are still born.
                continue;
            }
            let females: Vec<u32> = self.habitats[index]
                .animals
                .iter()
                .filter(|animal| animal.sex == Sex::Female)
                .map(|animal| animal.id)
                .collect();
            for id in females {
                let habitat = &self.habitats[index];
                let at = habitat
                    .animals
                    .iter()
                    .position(|animal| animal.id == id)
                    .expect("listed above");
                let mother = &habitat.animals[at];
                if habitat.breeding_blocker(mother, today).is_some() {
                    continue;
                }
                let father = habitat.father_for(mother, today).expect("she can breed");
                let gestation = habitat.lifecycle_of(&mother.species).gestation_days;
                self.habitats[index].animals[at].pregnancy = Some(Pregnancy {
                    father,
                    conceived_day: today,
                    due_day: today.saturating_add(gestation),
                });
                self.emit("animal_conceived", Some(id));
            }
        }
    }

    /// The mother's due baby is born beside her, unless the habitat has no room for it yet.
    fn give_birth(&mut self, index: usize, mother: u32) {
        let today = self.day;
        let habitat = &mut self.habitats[index];
        if !habitat.room_for_birth() {
            return;
        }
        let animal = habitat
            .animals
            .iter_mut()
            .find(|animal| animal.id == mother)
            .expect("the caller found the mother");
        let Some(pregnancy) = animal.pregnancy.take() else {
            return;
        };
        animal.last_birth_day = Some(today);
        let (species, position) = (animal.species.clone(), animal.position);
        let baby = self.spawn_animal(
            index,
            &species,
            i64::from(today),
            position,
            Some((mother, pregnancy.father)),
        );
        self.emit("animal_born", Some(baby));
    }

    /// Turns a habitat's birth control on or off (#110): on, its animals conceive no more
    /// babies; pregnancies already under way and every family stay as they are.
    pub(crate) fn set_habitat_birth_control(
        &mut self,
        habitat_id: u32,
        enabled: bool,
    ) -> ActionResult {
        let Some(index) = self.find_habitat(habitat_id) else {
            return ActionResult::error("Select a habitat first");
        };
        if self.habitats[index].birth_control == enabled {
            return ActionResult::ok(if enabled {
                format!("Birth control is already on in habitat #{habitat_id}")
            } else {
                format!("Birth control is already off in habitat #{habitat_id}")
            });
        }
        self.habitats[index].birth_control = enabled;
        self.emit("habitat_birth_control_changed", Some(habitat_id));
        ActionResult::ok(if enabled {
            format!("Birth control is on in habitat #{habitat_id}: no new babies will be conceived")
        } else {
            format!("Birth control is off in habitat #{habitat_id}: its animals may raise young")
        })
    }

    /// An animal's family as the inspector shows it.
    pub(crate) fn family_view(&self, habitat: &Habitat, animal: &Animal) -> FamilyView {
        let today = self.day;
        let lifecycle = habitat.lifecycle_of(&animal.species);
        let age = animal.age_days(today);
        let (next_stage, after) = match LifeStage::at(age, lifecycle) {
            LifeStage::Baby => (Some(LifeStage::Juvenile), lifecycle.baby_days),
            LifeStage::Juvenile => (Some(LifeStage::Adult), lifecycle.days_to_adult()),
            LifeStage::Adult => (
                Some(LifeStage::Senior),
                lifecycle
                    .days_to_adult()
                    .saturating_add(lifecycle.adult_days),
            ),
            LifeStage::Senior => (None, 0),
        };
        let blocker = habitat.breeding_blocker(animal, today).or_else(|| {
            (!self.life_rules.breeding).then(|| "Breeding is paused in this park".to_owned())
        });
        // Paused aging (#110d): nobody grows up until it resumes.
        let next_stage = next_stage.filter(|_| self.life_rules.aging);
        let paused = i64::from(animal.paused_age_days);
        FamilyView {
            born_day: animal.born_day,
            next_stage,
            next_stage_day: next_stage.map(|_| animal.born_day + paused + i64::from(after)),
            mother: animal.mother.map(|id| self.relative_view(id)),
            father: animal.father.map(|id| self.relative_view(id)),
            offspring: self
                .offspring_of(animal.id)
                .into_iter()
                .map(|child| self.relative_view(child.id))
                .collect(),
            pregnancy: animal.pregnancy.map(|pregnancy| {
                let span = pregnancy
                    .due_day
                    .saturating_sub(pregnancy.conceived_day)
                    .max(1);
                let done = today.saturating_sub(pregnancy.conceived_day).min(span);
                PregnancyView {
                    father: self.relative_view(pregnancy.father),
                    conceived_day: pregnancy.conceived_day,
                    due_day: pregnancy.due_day,
                    progress: done * 100 / span,
                    waiting_for_room: today >= pregnancy.due_day,
                }
            }),
            can_breed: blocker.is_none(),
            breeding: blocker.unwrap_or_else(|| {
                match animal.sex {
                    Sex::Female => "Can conceive at dawn",
                    Sex::Male => "Can father young",
                }
                .to_owned()
            }),
        }
    }

    fn relative_view(&self, id: u32) -> RelativeView {
        let found = self
            .locate_animal(id)
            .map(|(index, at)| {
                let habitat = &self.habitats[index];
                let animal = &habitat.animals[at];
                (animal.name.clone(), habitat.stage_of(animal, self.day))
            })
            .or_else(|| {
                // A relative on the road or in the holding pen is still in the park (#110c).
                self.transport_of(id).map(|transport| {
                    let animal = &transport.animal;
                    let stage =
                        LifeStage::at(animal.age_days(self.day), transport.species().lifecycle);
                    (animal.name.clone(), stage)
                })
            });
        let memorial = found.is_none().then(|| self.memorial_of(id)).flatten();
        RelativeView {
            id,
            name: found
                .as_ref()
                .map(|(name, _)| name.clone())
                .or_else(|| memorial.map(|memorial| memorial.name.clone())),
            life_stage: found.map(|(_, stage)| stage),
            remembered: memorial.is_some(),
        }
    }

    /// The animals in the park whose mother or father is `id`, in roster order.
    pub(crate) fn offspring_of(&self, id: u32) -> Vec<&Animal> {
        self.habitats
            .iter()
            .flat_map(|habitat| &habitat.animals)
            .filter(|animal| animal.mother == Some(id) || animal.father == Some(id))
            .collect()
    }

    /// Why the family records are inconsistent, if they are: births in the past, parents
    /// allocated and distinct from the animal, pregnancies only of females with a sensible
    /// timer.
    pub(crate) fn family_violation(&self) -> Option<String> {
        let today = i64::from(self.day);
        let allocated = |id: u32| id != 0 && id < self.next_animal_id;
        for animal in self.habitats.iter().flat_map(|habitat| &habitat.animals) {
            if animal.born_day > today {
                return Some(format!("animal {} is born in the future", animal.id));
            }
            for parent in [animal.mother, animal.father].into_iter().flatten() {
                if !allocated(parent) || parent == animal.id {
                    return Some(format!("animal {} has an impossible parent", animal.id));
                }
            }
            if let Some(pregnancy) = animal.pregnancy
                && (animal.sex != Sex::Female
                    || !allocated(pregnancy.father)
                    || pregnancy.father == animal.id
                    || pregnancy.due_day <= pregnancy.conceived_day)
            {
                return Some(format!("animal {} has an impossible pregnancy", animal.id));
            }
        }
        None
    }
}
