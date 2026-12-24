//! Individual animals (#96) and their autonomous daily routine (#107).
//!
//! Every animal is a persistent record owned by the habitat it lives in: a park-wide stable ID
//! (never reused, allocated from `GameState::next_animal_id`), its species, a player-editable
//! name, sex and life stage, the day it arrived, a cosmetic seed, its current tile, its current
//! activity and its individual needs. A habitat's animal count is the length of its roster;
//! there is no competing count.
//!
//! Movement and activity are game rules decided here, deterministically, every
//! [`STEP_INTERVAL_MINUTES`] simulated minutes. An animal walks one tile at a time, at its
//! species' own pace ([`steps_per_tile`]), through its habitat's roam area (the ground reachable
//! from the service gate). Whenever it finishes something it decides what to do next, most
//! pressing first:
//!
//! 1. **Thirst and hunger** (0–100, rising at its species' authored rate). A thirsty animal
//!    walks to the nearest free drinking spot: a reachable shallow-water tile, ground beside
//!    reachable deep water, or else the habitat's trough at the feeding station, which holds
//!    finite water. A hungry animal walks to the feeding station and eats finite portions of
//!    the food stock keepers deliver (#104), one per step. Every portion and trough unit an
//!    animal uses is subtracted exactly once; nothing else consumes them. When nothing is
//!    reachable or free it walks to the station and waits there visibly for a bounded time,
//!    then looks again: it never gets stuck and is never harmed beyond lower welfare.
//! 2. **Tiredness.** A tired animal rests in a reachable shelter with a free place, or where
//!    it stands when there is none.
//! 3. **Its routine.** Otherwise its species' authored weights choose between wandering, a short
//!    rest, a reachable enrichment item with a free place, and joining an idle companion of its
//!    own species up to the species' social spacing.
//!
//! Places are reserved by the activities themselves (walking to or using a station place, a
//! water tile, a shelter or enrichment place), so a save made mid-activity keeps every
//! reservation and nothing is consumed twice. Objects off the roam area are never targeted:
//! a placed but unreachable shelter or toy gives no benefit. Choices hash the animal's own seed
//! and decision counter, never a shared stream, so adding, removing or reordering other animals
//! never changes an animal's identity or seed. Rendering interpolates these states and may vary
//! animation cosmetically; it never supplies behaviour truth.
//!
//! Lifecycle changes (arrival, renaming, departure) go through the `GameState` methods in this
//! module and emit `animal_*` domain events, as do the routine's milestones (`animal_ate`,
//! `animal_drank`, `animal_sheltered`, `animal_used_enrichment`, `animal_socialised`,
//! `animal_waiting_for_food`, `animal_waiting_for_water`): the stable seam keeper interaction,
//! bonds, audio and presentation build on.
use super::{
    GameState, Habitat, Position,
    content::{BehaviorProfile, CareCategory, ObjectRole, Surface},
    environment::{self, RoamArea},
    shape,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// How often animals take one movement/activity step.
pub(crate) const STEP_INTERVAL_MINUTES: u32 = 2;
/// A senior takes this many times as long over a tile as its species' adults (#110d).
const SENIOR_PACE: u32 = 2;
/// A senior chooses a rest this many times as often as its species' routine says (#110d).
const SENIOR_REST_FACTOR: u32 = 2;
pub(crate) const MAX_NAME_CHARS: usize = 24;
const MAX_ENERGY: u32 = 100;
/// Below this an arriving animal takes a long rest instead of a short pause.
const TIRED_ENERGY: u32 = 40;
const WALK_ENERGY_COST: u32 = 1;
const REST_ENERGY_GAIN: u32 = 4;
/// Resting under cover restores a little more.
const SHELTER_ENERGY_GAIN: u32 = 6;
const TIRED_REST_MINUTES: u64 = 40;
/// A rested animal's shortest stay in a shelter.
const SHORT_SHELTER_MINUTES: u64 = 12;
/// Hunger and thirst top out here.
pub(crate) const MAX_NEED: u32 = 100;
/// At or above this an animal goes to eat.
pub(crate) const HUNGRY: u32 = 40;
/// At or above this an animal goes to drink.
pub(crate) const THIRSTY: u32 = 40;
/// Hunger one food portion relieves.
const PORTION_RELIEF: u32 = 4;
/// Thirst one drinking step relieves; at the trough it uses one unit of trough water.
const DRINK_RELIEF: u32 = 10;
/// Animals eating at (or walking to) the feeding station at once.
pub(crate) const FEEDING_PLACES: usize = 3;
/// Animals drinking at (or walking to) the trough at once; a water tile holds one.
const TROUGH_PLACES: usize = 2;
/// How long an animal waits at the station for food or water before it looks again.
const WAIT_MINUTES: u64 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Sex {
    Female,
    Male,
}

/// Where an animal is in its life (#110), derived from its age and its species' lifecycle,
/// never stored. Adopted animals arrive as adults; babies are born in the park.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LifeStage {
    Baby,
    Juvenile,
    Adult,
    Senior,
}

/// A bodily need the routine serves first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Need {
    Food,
    Water,
}

/// Where a walking animal is going and what it will do there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Goal {
    /// A place at the feeding station.
    Food,
    /// A water tile, or a place at the trough.
    Water {
        trough: bool,
    },
    Shelter {
        object: u32,
    },
    Enrichment {
        object: u32,
    },
    /// An idle animal of its own species.
    Companion {
        partner: u32,
    },
    /// Nothing is reachable: wait at the feeding station for it.
    Wait {
        need: Need,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Activity {
    /// Strolling to a tile of its choosing.
    Walking {
        target: Position,
    },
    Resting {
        until_minute: u64,
    },
    /// Walking to a resource it has reserved.
    Heading {
        goal: Goal,
        target: Position,
    },
    /// At the feeding station, one portion a step until sated or the stock runs out.
    Eating,
    Drinking {
        trough: bool,
    },
    Sheltering {
        object: u32,
        until_minute: u64,
    },
    Playing {
        object: u32,
        until_minute: u64,
    },
    Socialising {
        partner: u32,
        until_minute: u64,
    },
    /// At the station with nothing to eat or drink, until it looks again.
    Waiting {
        need: Need,
        until_minute: u64,
    },
}

impl Activity {
    /// The stable key the snapshot reports.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Walking { .. } => "walking",
            Self::Resting { .. } => "resting",
            Self::Heading { goal, .. } => match goal {
                Goal::Food => "going_to_eat",
                Goal::Water { .. } => "going_to_drink",
                Goal::Shelter { .. } => "going_to_shelter",
                Goal::Enrichment { .. } => "going_to_play",
                Goal::Companion { .. } => "joining_companion",
                Goal::Wait { need: Need::Food } => "seeking_food",
                Goal::Wait { need: Need::Water } => "seeking_water",
            },
            Self::Eating => "eating",
            Self::Drinking { .. } => "drinking",
            Self::Sheltering { .. } => "sheltering",
            Self::Playing { .. } => "playing",
            Self::Socialising { .. } => "socialising",
            Self::Waiting {
                need: Need::Food, ..
            } => "seeking_food",
            Self::Waiting {
                need: Need::Water, ..
            } => "seeking_water",
        }
    }

    /// Where the animal is walking, if it is.
    pub(crate) fn target(self) -> Option<Position> {
        match self {
            Self::Walking { target } | Self::Heading { target, .. } => Some(target),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Animal {
    pub id: u32,
    /// The species content key; always one of its habitat's resident species (#108).
    pub species: String,
    pub name: String,
    pub sex: Sex,
    /// The day it was born (#110); before the park's first day for an animal that arrived
    /// grown up. Its age and life stage follow from this and its species' lifecycle.
    pub born_day: i64,
    /// Its parents' stable IDs when it was born in the park (#110); kept after they leave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mother: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub father: Option<u32>,
    /// The baby she is carrying (#110).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pregnancy: Option<crate::family::Pregnancy>,
    /// The day she last gave birth (#110): she rests her species' `rest_days` after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_birth_day: Option<u32>,
    /// Dawns that passed while the park paused aging (#110d): they do not count to its age.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub paused_age_days: u32,
    pub arrived_day: u32,
    /// Varies presentation (animation phase, offset within the tile) and seeds decisions.
    pub cosmetic_seed: u32,
    pub position: Position,
    pub activity: Activity,
    /// 0–100; walking spends it, resting restores it.
    pub energy: u32,
    /// 0–100; rises at its species' rate, eating portions relieves it (#107).
    pub hunger: u32,
    /// 0–100; rises at its species' rate, drinking relieves it (#107).
    pub thirst: u32,
    /// How many choices this animal has made; with the seed it decides the next one.
    pub decisions: u32,
    /// Risk, illness, treatment and quarantine (#109).
    pub health: crate::health::Health,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// A stateless 32-bit mix (lowbias32): the same inputs always give the same output.
pub(crate) fn mix(seed: u32, salt: u32) -> u32 {
    let mut value = seed ^ salt.wrapping_mul(0x9E37_79B9);
    value ^= value >> 16;
    value = value.wrapping_mul(0x7FEB_352D);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846C_A68B);
    value ^= value >> 16;
    value
}

const NAMES: [&str; 32] = [
    "Ada", "Basil", "Clover", "Dot", "Ember", "Fennel", "Ginger", "Hazel", "Indigo", "Juniper",
    "Kiwi", "Luna", "Maple", "Nutmeg", "Olive", "Pip", "Quill", "Rosie", "Sage", "Tansy", "Umber",
    "Violet", "Willow", "Xena", "Yarrow", "Ziggy", "Bramble", "Cocoa", "Dune", "Fig", "Moss",
    "Pebble",
];

/// The seed for a newly arrived animal: a mix of its ID, so it never depends on its neighbours.
pub(crate) fn seed_for(id: u32) -> u32 {
    mix(id, 0x5EED)
}

pub(crate) fn default_name(seed: u32) -> String {
    NAMES[(mix(seed, 1) as usize) % NAMES.len()].to_owned()
}

pub(crate) fn sex_for(seed: u32) -> Sex {
    if mix(seed, 2).is_multiple_of(2) {
        Sex::Female
    } else {
        Sex::Male
    }
}

/// A trimmed, non-empty name of at most [`MAX_NAME_CHARS`] printable characters.
pub(crate) fn validate_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Animal names cannot be empty".to_owned());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(format!(
            "Animal names have at most {MAX_NAME_CHARS} characters"
        ));
    }
    if name.chars().any(char::is_control) {
        return Err("Animal names cannot contain control characters".to_owned());
    }
    Ok(name.to_owned())
}

/// How many steps a grown animal of `species` takes to walk one tile (#112): slow enough at 1×
/// speed for its `zoo-animals` legs to keep up, so its feet do not slide. The capybara
/// would need five for that and the penguin about twenty, which would leave them walking most of
/// the day instead of resting and keeping company; they still slide a little.
///
/// A rule, not catalog content: a save keeps the catalog it was made with, and a park made
/// before this pace should walk at it too.
fn steps_per_tile(species: &str) -> u32 {
    match species {
        "flamingo" | "giraffe" => 2,
        "capybara" => 4,
        _ => 3,
    }
}

/// How many simulated minutes an animal takes to walk one tile (#112).
pub(crate) fn minutes_per_tile(species: &str, stage: LifeStage) -> u32 {
    let steps = steps_per_tile(species);
    let steps = if stage == LifeStage::Senior {
        steps * SENIOR_PACE
    } else {
        steps
    };
    steps * STEP_INTERVAL_MINUTES
}

/// The tiles animals pick targets from: those clear of the fence, or all when there are none.
pub(crate) fn roam_tiles(tiles: &[Position]) -> Vec<Position> {
    let inner = shape::inner_tiles(tiles);
    if inner.is_empty() {
        tiles.to_vec()
    } else {
        inner
    }
}

/// Where the `slot`-th animal of habitat `habitat_id` arrives at `minute_of_day`: the roaming
/// tile the count-based model (schema 6 and older) placed that slot at, so arrivals and
/// migrated parks start exactly where animals used to stand.
/// `roam` is the habitat's target tiles (see [`roam_tiles`] and the environment's roam area).
pub(crate) fn arrival_tile(
    roam: &[Position],
    habitat_id: u32,
    slot: u32,
    minute_of_day: u32,
) -> Position {
    let Some(count) = u32::try_from(roam.len()).ok().filter(|count| *count > 0) else {
        return Position { x: 0, y: 0 };
    };
    let index = (minute_of_day / 2)
        .saturating_add(slot.saturating_mul(3))
        .saturating_add(habitat_id.saturating_mul(5))
        % count;
    roam[index as usize]
}

/// How content an animal is with one need: fully below the threshold, then falling linearly
/// to zero at [`MAX_NEED`].
pub(crate) fn need_score(value: u32, threshold: u32) -> u32 {
    if value <= threshold {
        100
    } else {
        MAX_NEED.saturating_sub(value) * 100 / (MAX_NEED - threshold)
    }
}

fn distance(a: Position, b: Position) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

/// A place animals reserve by walking to or using it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Feeding,
    Trough,
    WaterTile(Position),
    Object(u32),
}

fn place_of(activity: Activity, position: Position) -> Option<Place> {
    match activity {
        Activity::Heading { goal, target } => match goal {
            Goal::Food => Some(Place::Feeding),
            Goal::Water { trough: true } => Some(Place::Trough),
            Goal::Water { trough: false } => Some(Place::WaterTile(target)),
            Goal::Shelter { object } | Goal::Enrichment { object } => Some(Place::Object(object)),
            Goal::Companion { .. } | Goal::Wait { .. } => None,
        },
        Activity::Eating => Some(Place::Feeding),
        Activity::Drinking { trough: true } => Some(Place::Trough),
        Activity::Drinking { trough: false } => Some(Place::WaterTile(position)),
        Activity::Sheltering { object, .. } | Activity::Playing { object, .. } => {
            Some(Place::Object(object))
        }
        _ => None,
    }
}

/// One reachable shelter or enrichment item.
#[derive(Clone, Copy)]
struct UsableObject {
    id: u32,
    role: ObjectRole,
    capacity: u32,
    position: Position,
}

/// What one habitat offers its animals this step: everything decisions read.
pub(crate) struct Surroundings {
    area: RoamArea,
    /// The feeding station: where food is eaten, the trough stands and animals wait.
    station: Position,
    /// Reachable tiles an animal can drink from, row-major.
    water_spots: Vec<Position>,
    objects: Vec<UsableObject>,
    behaviors: HashMap<String, BehaviorProfile>,
    /// The seniors living here today (#110d): they walk at half their species' pace and rest more.
    seniors: HashSet<u32>,
}

/// Another animal of the same habitat, as it stands this step.
#[derive(Clone)]
struct Peer {
    id: u32,
    species: String,
    position: Position,
    activity: Activity,
    unwell: bool,
}

impl Peer {
    fn of(animal: &Animal) -> Self {
        Self {
            id: animal.id,
            species: animal.species.clone(),
            position: animal.position,
            activity: animal.activity,
            unwell: animal.health.is_unwell(),
        }
    }

    fn idle(&self) -> bool {
        !self.unwell
            && matches!(
                self.activity,
                Activity::Walking { .. } | Activity::Resting { .. }
            )
    }
}

/// The habitat's finite food portions and trough water.
struct Stocks<'a> {
    food: &'a mut u32,
    water: &'a mut u32,
}

impl Surroundings {
    fn holders(peers: &[Peer], me: u32, place: Place) -> usize {
        peers
            .iter()
            .filter(|peer| peer.id != me && place_of(peer.activity, peer.position) == Some(place))
            .count()
    }

    fn free(&self, peers: &[Peer], me: u32, place: Place) -> bool {
        let capacity = match place {
            Place::Feeding => FEEDING_PLACES,
            Place::Trough => TROUGH_PLACES,
            Place::WaterTile(_) => 1,
            Place::Object(id) => self
                .objects
                .iter()
                .find(|object| object.id == id)
                .map_or(0, |object| object.capacity as usize),
        };
        Self::holders(peers, me, place) < capacity
    }

    fn object(&self, id: u32) -> Option<UsableObject> {
        self.objects.iter().copied().find(|object| object.id == id)
    }

    /// The nearest object of `role` with a free place.
    fn free_object(
        &self,
        peers: &[Peer],
        me: u32,
        from: Position,
        role: ObjectRole,
    ) -> Option<UsableObject> {
        self.objects
            .iter()
            .copied()
            .filter(|object| object.role == role && self.free(peers, me, Place::Object(object.id)))
            .min_by_key(|object| (distance(from, object.position), object.id))
    }

    fn behavior(&self, species: &str) -> BehaviorProfile {
        self.behaviors
            .get(species)
            .copied()
            .unwrap_or(BehaviorProfile::PLAIN)
    }
}

impl Habitat {
    /// The reachable tiles animals drink from (#107): shallow water they wade into, and ground
    /// beside deep water no more than one step up, like the layout assessment counts them.
    pub(crate) fn drinking_spots(&self, area: &RoamArea) -> Vec<Position> {
        area.tiles
            .iter()
            .copied()
            .filter(|tile| {
                let (surface, height) = self.environment.cell(*tile);
                surface == Surface::ShallowWater
                    || (height <= environment::MAX_WALK_STEP
                        && environment::neighbours(*tile).any(|next| {
                            self.contains(next)
                                && self.environment.cell(next).0 == Surface::DeepWater
                        }))
            })
            .collect()
    }

    pub(crate) fn surroundings(&self, today: u32) -> Surroundings {
        let area = self.roam_area();
        let objects = self
            .environment
            .objects
            .iter()
            .filter(|object| area.contains(object.position))
            .map(|object| UsableObject {
                id: object.id,
                role: object.definition.role,
                capacity: object.definition.capacity,
                position: object.position,
            })
            .collect();
        Surroundings {
            station: self.care_spot(CareCategory::Feeding),
            water_spots: self.drinking_spots(&area),
            area,
            objects,
            behaviors: self
                .residents
                .iter()
                .map(|resident| (resident.species.key.clone(), resident.species.behavior))
                .collect(),
            seniors: self
                .animals
                .iter()
                .filter(|animal| self.stage_of(animal, today) == LifeStage::Senior)
                .map(|animal| animal.id)
                .collect(),
        }
    }
}

impl Animal {
    /// Whether it is still crossing to its current tile at `now` (#112): a walking animal takes a
    /// tile, or acts on arriving, only once every [`minutes_per_tile`]. Its own seed sets when, so
    /// a herd does not step in time.
    fn mid_tile(&self, world: &Surroundings, now: u64) -> bool {
        if self.activity.target().is_none() || self.health.is_unwell() {
            return false;
        }
        let stage = if world.seniors.contains(&self.id) {
            LifeStage::Senior
        } else {
            LifeStage::Adult
        };
        let steps = minutes_per_tile(&self.species, stage) / STEP_INTERVAL_MINUTES;
        !(now / u64::from(STEP_INTERVAL_MINUTES) + u64::from(self.cosmetic_seed))
            .is_multiple_of(u64::from(steps))
    }

    /// One movement/activity step at `now`; milestones are pushed onto `events`.
    fn step(
        &mut self,
        world: &Surroundings,
        peers: &[Peer],
        stocks: &mut Stocks<'_>,
        now: u64,
        events: &mut Vec<(&'static str, u32)>,
    ) {
        if self.health.is_unwell() {
            // An unwell animal rests where it is until a vet has treated it (#109), so the
            // vet walks to a patient that stays put. Its places are released.
            self.energy = self.energy.saturating_add(REST_ENERGY_GAIN).min(MAX_ENERGY);
            self.activity = Activity::Resting { until_minute: now };
            return;
        }
        match self.activity {
            Activity::Resting { until_minute } => {
                self.rest(REST_ENERGY_GAIN);
                if now >= until_minute {
                    self.decide(world, peers, stocks, now, events);
                }
            }
            Activity::Walking { target } => {
                if self.position == target || !world.area.contains(target) {
                    if self.energy < TIRED_ENERGY {
                        // Tired from the stroll: a shelter, or a long rest where it stands.
                        self.decide(world, peers, stocks, now, events);
                    } else {
                        // A brief look around before choosing again.
                        let pause = 2 + u64::from(mix(self.cosmetic_seed, self.decisions) % 4) * 2;
                        self.activity = Activity::Resting {
                            until_minute: now.saturating_add(pause),
                        };
                    }
                } else {
                    self.walk_towards(world, target);
                }
            }
            Activity::Heading { goal, target } => {
                self.head(world, peers, stocks, now, events, goal, target);
            }
            Activity::Eating => {
                if self.hunger == 0 || *stocks.food == 0 {
                    events.push(("animal_ate", self.id));
                    if self.hunger >= HUNGRY {
                        // The stock ran out mid-meal: look for food again (or wait for it).
                        self.decide(world, peers, stocks, now, events);
                    } else {
                        self.pause(now);
                    }
                } else {
                    *stocks.food -= 1;
                    self.hunger = self.hunger.saturating_sub(PORTION_RELIEF);
                }
            }
            Activity::Drinking { trough } => {
                let dry = trough && *stocks.water == 0;
                if self.thirst == 0 || dry {
                    events.push(("animal_drank", self.id));
                    if self.thirst >= THIRSTY {
                        self.decide(world, peers, stocks, now, events);
                    } else {
                        self.pause(now);
                    }
                } else {
                    if trough {
                        *stocks.water -= 1;
                    }
                    self.thirst = self.thirst.saturating_sub(DRINK_RELIEF);
                }
            }
            Activity::Sheltering {
                object,
                until_minute,
            } => {
                self.rest(SHELTER_ENERGY_GAIN);
                let gone = world
                    .object(object)
                    .is_none_or(|o| o.position != self.position);
                if gone || now >= until_minute {
                    self.decide(world, peers, stocks, now, events);
                }
            }
            Activity::Playing {
                object,
                until_minute,
            } => {
                self.energy = self.energy.saturating_sub(WALK_ENERGY_COST);
                let gone = world
                    .object(object)
                    .is_none_or(|o| o.position != self.position);
                if gone || now >= until_minute || self.energy < TIRED_ENERGY {
                    self.decide(world, peers, stocks, now, events);
                }
            }
            Activity::Socialising {
                partner,
                until_minute,
            } => {
                self.rest(REST_ENERGY_GAIN / 2);
                let gone = !peers.iter().any(|peer| peer.id == partner && !peer.unwell);
                if gone || now >= until_minute {
                    self.decide(world, peers, stocks, now, events);
                }
            }
            Activity::Waiting { until_minute, .. } => {
                self.rest(REST_ENERGY_GAIN);
                if now >= until_minute {
                    self.decide(world, peers, stocks, now, events);
                }
            }
        }
    }

    fn rest(&mut self, gain: u32) {
        self.energy = self.energy.saturating_add(gain).min(MAX_ENERGY);
    }

    fn short_rest(&self) -> u64 {
        u64::from(4 + mix(self.cosmetic_seed, self.decisions) % 8 * 2)
    }

    fn pause(&mut self, now: u64) {
        self.activity = Activity::Resting {
            until_minute: now.saturating_add(self.short_rest()),
        };
    }

    fn walk_towards(&mut self, world: &Surroundings, target: Position) {
        self.position = world.area.step_towards(self.position, target);
        self.energy = self.energy.saturating_sub(WALK_ENERGY_COST);
    }

    #[allow(clippy::too_many_arguments)]
    fn head(
        &mut self,
        world: &Surroundings,
        peers: &[Peer],
        stocks: &mut Stocks<'_>,
        now: u64,
        events: &mut Vec<(&'static str, u32)>,
        goal: Goal,
        target: Position,
    ) {
        // A companion moves: follow it, and arrive within the species' spacing.
        let (target, arrived) = match goal {
            Goal::Companion { partner } => {
                let Some(peer) = peers.iter().find(|peer| peer.id == partner && peer.idle()) else {
                    self.decide(world, peers, stocks, now, events);
                    return;
                };
                let spacing = world.behavior(&self.species).social_spacing;
                (
                    peer.position,
                    distance(self.position, peer.position) <= spacing,
                )
            }
            _ => (target, self.position == target),
        };
        let valid = world.area.contains(target)
            && match goal {
                Goal::Shelter { object } | Goal::Enrichment { object } => {
                    world.object(object).is_some_and(|o| o.position == target)
                }
                Goal::Water { trough: false } => world.water_spots.contains(&target),
                _ => true,
            };
        if !valid {
            // The enclosure or its furnishings changed under it: choose again.
            self.decide(world, peers, stocks, now, events);
            return;
        }
        if !arrived {
            if let Goal::Companion { partner } = goal {
                self.activity = Activity::Heading {
                    goal: Goal::Companion { partner },
                    target,
                };
            }
            self.walk_towards(world, target);
            return;
        }
        let roll = u64::from(mix(self.cosmetic_seed, self.decisions.wrapping_add(3000)) % 4);
        self.activity = match goal {
            Goal::Food if *stocks.food > 0 => Activity::Eating,
            Goal::Water { trough } if !trough || *stocks.water > 0 => Activity::Drinking { trough },
            Goal::Food | Goal::Water { .. } => {
                self.decide(world, peers, stocks, now, events);
                return;
            }
            Goal::Shelter { object } => {
                events.push(("animal_sheltered", self.id));
                // A tired animal stays for a long rest; a rested one for a short one.
                let minutes = if self.energy < TIRED_ENERGY {
                    TIRED_REST_MINUTES
                } else {
                    SHORT_SHELTER_MINUTES + roll * 4
                };
                Activity::Sheltering {
                    object,
                    until_minute: now.saturating_add(minutes),
                }
            }
            Goal::Enrichment { object } => {
                events.push(("animal_used_enrichment", self.id));
                Activity::Playing {
                    object,
                    until_minute: now.saturating_add(10 + roll * 4),
                }
            }
            Goal::Companion { partner } => {
                events.push(("animal_socialised", self.id));
                Activity::Socialising {
                    partner,
                    until_minute: now.saturating_add(8 + roll * 4),
                }
            }
            Goal::Wait { need } => {
                events.push((
                    match need {
                        Need::Food => "animal_waiting_for_food",
                        Need::Water => "animal_waiting_for_water",
                    },
                    self.id,
                ));
                Activity::Waiting {
                    need,
                    until_minute: now.saturating_add(WAIT_MINUTES),
                }
            }
        };
    }

    /// Goes for `need` if something reachable has a free place: the activity to start, or
    /// `None`.
    fn reach(
        &self,
        need: Need,
        world: &Surroundings,
        peers: &[Peer],
        stocks: &Stocks<'_>,
    ) -> Option<Activity> {
        let goal_at = |goal: Goal, target: Position| Activity::Heading { goal, target };
        match need {
            Need::Food => (*stocks.food > 0 && world.free(peers, self.id, Place::Feeding))
                .then(|| goal_at(Goal::Food, world.station)),
            Need::Water => world
                .water_spots
                .iter()
                .copied()
                .filter(|spot| world.free(peers, self.id, Place::WaterTile(*spot)))
                .min_by_key(|spot| (distance(self.position, *spot), spot.y, spot.x))
                .map(|spot| goal_at(Goal::Water { trough: false }, spot))
                .or_else(|| {
                    (*stocks.water > 0 && world.free(peers, self.id, Place::Trough))
                        .then(|| goal_at(Goal::Water { trough: true }, world.station))
                }),
        }
    }

    /// Chooses what to do next: needs first, then rest when tired, then the species' routine.
    fn decide(
        &mut self,
        world: &Surroundings,
        peers: &[Peer],
        stocks: &mut Stocks<'_>,
        now: u64,
        events: &mut Vec<(&'static str, u32)>,
    ) {
        self.decisions = self.decisions.wrapping_add(1);
        // The more pressing need first; thirst wins a tie.
        let mut needs = [
            (Need::Water, self.thirst, THIRSTY),
            (Need::Food, self.hunger, HUNGRY),
        ];
        needs.sort_by_key(|(_, value, _)| std::cmp::Reverse(*value));
        let pressing: Vec<Need> = needs
            .iter()
            .filter(|(_, value, threshold)| value >= threshold)
            .map(|(need, ..)| *need)
            .collect();
        for need in &pressing {
            if let Some(activity) = self.reach(*need, world, peers, stocks) {
                self.activity = activity;
                // Already standing at the resource: start right away.
                if activity.target() == Some(self.position) {
                    self.step(world, peers, stocks, now, events);
                }
                return;
            }
        }
        if let Some(need) = pressing.first().copied() {
            // Nothing reachable or free: wait at the station, visibly, and look again later.
            self.activity = Activity::Heading {
                goal: Goal::Wait { need },
                target: world.station,
            };
            if self.position == world.station {
                self.step(world, peers, stocks, now, events);
            }
            return;
        }
        if self.energy < TIRED_ENERGY {
            self.activity =
                match world.free_object(peers, self.id, self.position, ObjectRole::Shelter) {
                    Some(shelter) => Activity::Heading {
                        goal: Goal::Shelter { object: shelter.id },
                        target: shelter.position,
                    },
                    None => Activity::Resting {
                        until_minute: now.saturating_add(TIRED_REST_MINUTES),
                    },
                };
            return;
        }
        let behavior = world.behavior(&self.species);
        let toy = world.free_object(peers, self.id, self.position, ObjectRole::Enrichment);
        let companion = peers
            .iter()
            .filter(|peer| peer.id != self.id && peer.species == self.species && peer.idle())
            .min_by_key(|peer| (distance(self.position, peer.position), peer.id));
        let options = [
            (behavior.wander, true),
            (
                if world.seniors.contains(&self.id) {
                    behavior.rest.saturating_mul(SENIOR_REST_FACTOR)
                } else {
                    behavior.rest
                },
                true,
            ),
            (behavior.enrichment, toy.is_some()),
            (behavior.social, companion.is_some()),
        ];
        let total: u32 = options
            .iter()
            .filter(|(_, offered)| *offered)
            .map(|(weight, _)| weight)
            .sum();
        let mut roll = mix(self.cosmetic_seed, self.decisions.wrapping_add(2000)) % total.max(1);
        let mut choice = 0;
        for (index, (weight, offered)) in options.iter().enumerate() {
            if !offered {
                continue;
            }
            if roll < *weight {
                choice = index;
                break;
            }
            roll -= weight;
        }
        // Every other rest is taken under cover when a shelter has a free place.
        let shelter = world
            .free_object(peers, self.id, self.position, ObjectRole::Shelter)
            .filter(|_| {
                mix(self.cosmetic_seed, self.decisions.wrapping_add(4000)).is_multiple_of(2)
            });
        self.activity = match (choice, toy, companion) {
            (2, Some(toy), _) => Activity::Heading {
                goal: Goal::Enrichment { object: toy.id },
                target: toy.position,
            },
            (3, _, Some(peer)) => Activity::Heading {
                goal: Goal::Companion { partner: peer.id },
                target: peer.position,
            },
            (1, ..) => match shelter {
                Some(shelter) => Activity::Heading {
                    goal: Goal::Shelter { object: shelter.id },
                    target: shelter.position,
                },
                None => Activity::Resting {
                    until_minute: now.saturating_add(self.short_rest()),
                },
            },
            _ => {
                let roam = world.area.pool();
                let target = roam
                    .get(
                        (mix(self.cosmetic_seed, self.decisions.wrapping_add(1000)) as usize)
                            % roam.len().max(1),
                    )
                    .copied()
                    .unwrap_or(self.position);
                Activity::Walking { target }
            }
        };
    }

    /// Keeps the animal and its target on ground it can reach after a reshape or terrain edit.
    /// A reserved resource that is no longer reachable is dropped at the next step.
    pub(crate) fn settle_into(&mut self, area: &RoamArea) {
        if !area.contains(self.position) {
            self.position = area.nearest(self.position);
        }
        match self.activity {
            Activity::Walking { target } if !area.contains(target) => {
                self.activity = Activity::Walking {
                    target: area.nearest(target),
                };
            }
            Activity::Heading { target, .. } if !area.contains(target) => {
                self.activity = Activity::Resting { until_minute: 0 };
            }
            _ => {}
        }
    }

    /// The player-facing explanation of what it is doing, from authoritative state.
    pub(crate) fn activity_detail(&self, habitat: &Habitat) -> String {
        let object_label = |id: u32| {
            habitat
                .environment
                .objects
                .iter()
                .find(|object| object.id == id)
                .map_or_else(
                    || "an object".to_owned(),
                    |object| object.definition.label.clone(),
                )
        };
        let partner_name = |id: u32| {
            habitat
                .animals
                .iter()
                .find(|animal| animal.id == id)
                .map_or_else(|| "a companion".to_owned(), |animal| animal.name.clone())
        };
        match self.activity {
            Activity::Walking { target } => format!("Walking to ({}, {})", target.x, target.y),
            Activity::Resting { .. } if self.health.is_unwell() => {
                "Resting while unwell".to_owned()
            }
            Activity::Resting { .. } => "Resting".to_owned(),
            Activity::Heading { goal, .. } => match goal {
                Goal::Food => "Hungry: walking to the feeding station".to_owned(),
                Goal::Water { trough: false } => "Thirsty: walking to the water".to_owned(),
                Goal::Water { trough: true } => "Thirsty: walking to the trough".to_owned(),
                Goal::Shelter { object } => format!("Tired: going to the {}", object_label(object)),
                Goal::Enrichment { object } => format!("Going to the {}", object_label(object)),
                Goal::Companion { partner } => format!("Joining {}", partner_name(partner)),
                Goal::Wait { need: Need::Food } => {
                    "Hungry: looking for food at the feeding station".to_owned()
                }
                Goal::Wait { need: Need::Water } => {
                    "Thirsty: no reachable water, going to the trough".to_owned()
                }
            },
            Activity::Eating => "Eating at the feeding station".to_owned(),
            Activity::Drinking { trough: false } => "Drinking".to_owned(),
            Activity::Drinking { trough: true } => "Drinking at the trough".to_owned(),
            Activity::Sheltering { object, .. } => {
                format!("Resting in the {}", object_label(object))
            }
            Activity::Playing { object, .. } => format!("Playing at the {}", object_label(object)),
            Activity::Socialising { partner, .. } => {
                format!("Spending time with {}", partner_name(partner))
            }
            Activity::Waiting {
                need: Need::Food, ..
            } => "Hungry: waiting for a keeper to deliver food".to_owned(),
            Activity::Waiting {
                need: Need::Water, ..
            } => "Thirsty: no reachable water, waiting at the empty trough".to_owned(),
        }
    }
}

impl Habitat {
    pub(crate) fn animal_count(&self) -> u32 {
        u32::try_from(self.animals.len()).unwrap_or(u32::MAX)
    }

    pub(crate) fn stocked(&self) -> bool {
        !self.animals.is_empty()
    }

    /// Hunger and thirst rise for one care interval of `minutes` (#107).
    pub(crate) fn advance_needs(&mut self, minutes: u32) {
        let behaviors: HashMap<String, BehaviorProfile> = self
            .residents
            .iter()
            .map(|resident| (resident.species.key.clone(), resident.species.behavior))
            .collect();
        for animal in &mut self.animals {
            let behavior = behaviors
                .get(&animal.species)
                .copied()
                .unwrap_or(BehaviorProfile::PLAIN);
            let gain = |per_hour: u32| (per_hour * minutes / 60).max(1);
            animal.hunger = animal
                .hunger
                .saturating_add(gain(behavior.hunger_per_hour))
                .min(MAX_NEED);
            animal.thirst = animal
                .thirst
                .saturating_add(gain(behavior.thirst_per_hour))
                .min(MAX_NEED);
        }
    }
}

impl GameState {
    /// A newly adopted adult of the habitat's species, about to choose where to walk: it was
    /// born just long enough ago to have grown up today (#110).
    pub(crate) fn add_animal(&mut self, habitat_index: usize, species: &str) -> u32 {
        let habitat = &self.habitats[habitat_index];
        let born_day =
            i64::from(self.day) - i64::from(habitat.lifecycle_of(species).days_to_adult());
        let position = arrival_tile(
            habitat.roam_area().pool(),
            habitat.id,
            habitat.animal_count(),
            self.minute_of_day,
        );
        let id = self.spawn_animal(habitat_index, species, born_day, position, None);
        self.emit("animal_arrived", Some(id));
        id
    }

    /// A new animal record with the next stable ID, standing at `position`: an adopted adult,
    /// or a baby with its `parents` (mother, father) (#110). The caller emits its event.
    pub(crate) fn spawn_animal(
        &mut self,
        habitat_index: usize,
        species: &str,
        born_day: i64,
        position: Position,
        parents: Option<(u32, u32)>,
    ) -> u32 {
        let id = self.next_animal_id;
        self.next_animal_id = self.next_animal_id.saturating_add(1);
        let seed = seed_for(id);
        let now = self.absolute_minute();
        let day = self.day;
        let habitat = &mut self.habitats[habitat_index];
        habitat.animals.push(Animal {
            id,
            species: species.to_owned(),
            name: default_name(seed),
            sex: sex_for(seed),
            born_day,
            mother: parents.map(|(mother, _)| mother),
            father: parents.map(|(_, father)| father),
            pregnancy: None,
            last_birth_day: None,
            paused_age_days: 0,
            arrived_day: day,
            cosmetic_seed: seed,
            position,
            activity: Activity::Resting { until_minute: now },
            energy: MAX_ENERGY,
            hunger: 0,
            thirst: 0,
            decisions: 0,
            health: crate::health::Health::default(),
        });
        id
    }

    pub(crate) fn rename_animal(&mut self, animal_id: u32, name: &str) -> super::ActionResult {
        let name = match validate_name(name) {
            Ok(name) => name,
            Err(message) => return super::ActionResult::error(message),
        };
        let Some(animal) = self
            .habitats
            .iter_mut()
            .flat_map(|habitat| habitat.animals.iter_mut())
            .find(|animal| animal.id == animal_id)
        else {
            return super::ActionResult::error(format!("Animal #{animal_id} does not exist"));
        };
        if animal.name == name {
            return super::ActionResult::ok(format!("Animal #{animal_id} is already {name}"));
        }
        animal.name.clone_from(&name);
        self.emit("animal_renamed", Some(animal_id));
        super::ActionResult::ok(format!("Animal #{animal_id} is now called {name}"))
    }

    /// Emits a departure for every animal of a habitat that is about to be removed.
    pub(crate) fn animals_depart(&mut self, habitat_index: usize) {
        let ids: Vec<u32> = self.habitats[habitat_index]
            .animals
            .iter()
            .map(|animal| animal.id)
            .collect();
        for id in ids {
            self.emit("animal_departed", Some(id));
        }
    }

    /// One routine step for every animal, in roster order: each sees the others' current
    /// activities (and so their reservations), including choices made earlier this step.
    pub(crate) fn advance_animals(&mut self) {
        let now = self.absolute_minute();
        let day = self.day;
        let mut events = Vec::new();
        for habitat in &mut self.habitats {
            if habitat.animals.is_empty() {
                continue;
            }
            let world = habitat.surroundings(day);
            let Habitat {
                animals,
                food,
                water,
                ..
            } = habitat;
            let mut peers: Vec<Peer> = animals.iter().map(Peer::of).collect();
            let mut stocks = Stocks { food, water };
            self.work.animal_updates += animals.len() as u64;
            for (index, animal) in animals.iter_mut().enumerate() {
                if animal.mid_tile(&world, now) {
                    continue;
                }
                animal.step(&world, &peers, &mut stocks, now, &mut events);
                peers[index] = Peer::of(animal);
            }
        }
        for (kind, id) in events {
            self.emit(kind, Some(id));
        }
    }

    /// Why the animal records are inconsistent, if they are: IDs unique and allocated, every
    /// animal of its habitat's species and inside its tiles, names valid, needs in range,
    /// and no place reserved beyond its capacity.
    pub(crate) fn animal_violation(&self) -> Option<String> {
        let mut ids = HashSet::new();
        for habitat in &self.habitats {
            if habitat.animal_count() > habitat.capacity() {
                return Some(format!(
                    "habitat {} keeps {} animals above its capacity {}",
                    habitat.id,
                    habitat.animal_count(),
                    habitat.capacity()
                ));
            }
            if habitat.food > 100 || habitat.water > 100 {
                return Some(format!(
                    "habitat {} food or trough water is above 100",
                    habitat.id
                ));
            }
            let feeding = habitat
                .animals
                .iter()
                .filter(|animal| place_of(animal.activity, animal.position) == Some(Place::Feeding))
                .count();
            if feeding > FEEDING_PLACES {
                return Some(format!(
                    "habitat {} reserves {feeding} feeding places of {FEEDING_PLACES}",
                    habitat.id
                ));
            }
            for animal in &habitat.animals {
                if animal.id == 0 || animal.id >= self.next_animal_id || !ids.insert(animal.id) {
                    return Some(format!(
                        "animal id {} is duplicated or not yet allocated (next {})",
                        animal.id, self.next_animal_id
                    ));
                }
                if !habitat.contains(animal.position) {
                    return Some(format!(
                        "animal {} stands outside habitat {}",
                        animal.id, habitat.id
                    ));
                }
                if let Some(target) = animal.activity.target()
                    && !habitat.contains(target)
                {
                    return Some(format!(
                        "animal {} walks towards a tile outside habitat {}",
                        animal.id, habitat.id
                    ));
                }
                if animal.energy > MAX_ENERGY {
                    return Some(format!("animal {} energy is above {MAX_ENERGY}", animal.id));
                }
                if animal.hunger > MAX_NEED || animal.thirst > MAX_NEED {
                    return Some(format!(
                        "animal {} hunger or thirst is above {MAX_NEED}",
                        animal.id
                    ));
                }
                if validate_name(&animal.name).ok().as_deref() != Some(animal.name.as_str()) {
                    return Some(format!("animal {} has an invalid name", animal.id));
                }
            }
        }
        self.family_violation()
            .or_else(|| self.resident_violation())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_follow_the_enclosure_around_a_notch() {
        // An L: the corner tile (2,0) is missing, so (1,0) → (2,1) must go through (1,1).
        let tiles = vec![
            Position { x: 0, y: 0 },
            Position { x: 1, y: 0 },
            Position { x: 0, y: 1 },
            Position { x: 1, y: 1 },
            Position { x: 2, y: 1 },
        ];
        let area = super::super::environment::roam_area(
            &tiles,
            &super::super::environment::Environment::default(),
            Position { x: 0, y: 0 },
        );
        let next = area.step_towards(Position { x: 1, y: 0 }, Position { x: 2, y: 1 });
        assert_eq!(next, Position { x: 1, y: 1 });
    }

    #[test]
    fn names_validate() {
        assert_eq!(validate_name("  Pip ").as_deref(), Ok("Pip"));
        assert!(validate_name("").is_err());
        assert!(validate_name(&"x".repeat(25)).is_err());
        assert!(validate_name("a\nb").is_err());
    }

    #[test]
    fn need_scores_are_full_below_the_threshold_and_fall_to_zero() {
        assert_eq!(need_score(0, HUNGRY), 100);
        assert_eq!(need_score(HUNGRY, HUNGRY), 100);
        assert_eq!(need_score(70, HUNGRY), 50);
        assert_eq!(need_score(MAX_NEED, HUNGRY), 0);
    }
}
