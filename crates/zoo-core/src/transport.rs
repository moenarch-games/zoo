//! Timed animal transport (#110, slice 110c).
//!
//! A transfer is no longer instant. When the player moves an animal to another habitat it
//! leaves its habitat at once and travels for a trip of [`BASE_TRIP_MINUTES`] plus
//! [`MINUTES_PER_TILE`] per tile between the two service gates, at most [`MAX_TRIP_MINUTES`].
//! While it travels the animal lives only in its [`Transport`] record, never in a habitat, so
//! it has exactly one owner and one location from departure to arrival, and save/reload keeps
//! the trip (animal, species definition, welfare, origin, destination and timer) as it was.
//!
//! - **Reserved room.** An animal on its way counts against its destination's capacity (and a
//!   returning animal against its origin's), so no adoption, transfer or recapture can take
//!   the place it travels to.
//! - **Arrival.** On arrival the destination is checked again with the ordinary arrival rules
//!   (room, compatibility, fence height, staffing) and must still exist and not be a
//!   quarantine habitat. A valid destination takes the animal in at its gate.
//! - **Invalid destination.** If the destination was demolished, set aside for quarantine,
//!   filled, made incompatible or unstaffed meanwhile, the animal turns round and returns to
//!   its origin over the same trip. If the origin cannot take it back either (or is gone) it
//!   waits in the park's holding pen, off the grid, and tries its origin, then its
//!   destination, every [`HOLDING_RETRY_MINUTES`]. The player may move a held animal to any
//!   habitat or send it to a partner zoo. An animal is never lost.
//! - **Quarantine on arrival.** An unwell animal that arrives where a quarantine habitat can
//!   take it moves straight into quarantine with its destination as its home (#109), and goes
//!   home once it has recovered.
//!
//! Animals in transit or held keep their identity, name, needs, health, family and pregnancy
//! unchanged; nothing ages, spreads or is charged on the road.
use super::{
    ActionResult, GameState, Position,
    alerts::{AlertAction, AlertCode, Severity, Subject},
    animal::{self, Animal},
    content::Species,
};
use serde::{Deserialize, Serialize};

/// Loading, a short drive and unloading: every trip takes at least this long.
pub(crate) const BASE_TRIP_MINUTES: u32 = 30;
/// Extra travel per tile between the two service gates (Manhattan distance).
pub(crate) const MINUTES_PER_TILE: u32 = 2;
/// No trip inside one park takes longer than this.
pub(crate) const MAX_TRIP_MINUTES: u32 = 120;
/// A held animal tries its origin, then its destination, this often.
pub(crate) const HOLDING_RETRY_MINUTES: u32 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TransportPhase {
    /// On the way to its destination.
    EnRoute,
    /// The destination could not take it; on the way back to its origin.
    Returning,
    /// Neither habitat could take it; waiting in the holding pen.
    Holding,
}

/// One animal away from every habitat: on the road or in the holding pen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Transport {
    /// The animal itself, with its identity, needs, health and family.
    pub animal: Animal,
    /// The species definition and welfare it left with, restored when it moves in.
    species: Species,
    welfare: u32,
    origin_habitat_id: u32,
    destination_habitat_id: u32,
    phase: TransportPhase,
    /// When the current leg began and when it ends; a held animal's `arrival_minute` is when
    /// it reached the holding pen.
    departed_minute: u64,
    arrival_minute: u64,
    /// Why it is returning or held.
    reason: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct TransportView {
    animal_id: u32,
    name: String,
    species: String,
    label: String,
    origin_habitat_id: u32,
    destination_habitat_id: u32,
    /// `en_route`, `returning` or `holding`.
    state: TransportPhase,
    /// Minutes until it arrives and how far along the trip it is; absent while held.
    minutes_remaining: Option<u64>,
    progress_percent: Option<u64>,
    reason: Option<String>,
}

impl Transport {
    fn leg_minutes(&self) -> u64 {
        self.arrival_minute.saturating_sub(self.departed_minute)
    }

    /// The habitat this transport holds a place in, if it is on the road.
    fn bound_for(&self) -> Option<u32> {
        match self.phase {
            TransportPhase::EnRoute => Some(self.destination_habitat_id),
            TransportPhase::Returning => Some(self.origin_habitat_id),
            TransportPhase::Holding => None,
        }
    }

    pub(crate) fn held(&self) -> bool {
        self.phase == TransportPhase::Holding
    }

    pub(crate) fn species(&self) -> &Species {
        &self.species
    }
}

impl GameState {
    /// Animals on their way into habitat `habitat_id`: places it has promised.
    pub(crate) fn inbound_animals(&self, habitat_id: u32) -> u32 {
        u32::try_from(
            self.transports
                .iter()
                .filter(|transport| transport.bound_for() == Some(habitat_id))
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    pub(crate) fn transport_of(&self, animal_id: u32) -> Option<&Transport> {
        self.transports
            .iter()
            .find(|transport| transport.animal.id == animal_id)
    }

    /// How long a trip between two habitats takes; a habitat that is gone counts as far.
    pub(crate) fn trip_minutes(&self, from: u32, to: u32) -> u32 {
        let gate = |id: u32| {
            self.find_habitat(id).map(|index| {
                let gate = self.habitats[index].service_gate;
                (gate.x, gate.y)
            })
        };
        let tiles = match (gate(from), gate(to)) {
            (Some((ax, ay)), Some((bx, by))) => ax.abs_diff(bx).saturating_add(ay.abs_diff(by)),
            _ => u32::MAX,
        };
        BASE_TRIP_MINUTES
            .saturating_add(tiles.saturating_mul(MINUTES_PER_TILE))
            .min(MAX_TRIP_MINUTES)
    }

    /// Sends animal `animal_id` from its habitat towards habitat `habitat_id`; the caller has
    /// checked the move. Returns its name and the trip's length in minutes.
    pub(crate) fn dispatch_animal(&mut self, animal_id: u32, habitat_id: u32) -> (String, u32) {
        let now = self.absolute_minute();
        let (from, at) = self
            .locate_animal(animal_id)
            .expect("the caller found the animal");
        let source = &self.habitats[from];
        let origin = source.id;
        let resident = source
            .resident_index(&source.animals[at].species)
            .expect("the caller found the resident species");
        let (species, welfare) = (
            source.residents[resident].species.clone(),
            source.residents[resident].welfare,
        );
        let minutes = self.trip_minutes(origin, habitat_id);
        let mut moving = self.habitats[from].animals.remove(at);
        self.habitats[from].prune_residents();
        moving.activity = animal::Activity::Resting { until_minute: now };
        let name = moving.name.clone();
        self.transports.push(Transport {
            animal: moving,
            species,
            welfare,
            origin_habitat_id: origin,
            destination_habitat_id: habitat_id,
            phase: TransportPhase::EnRoute,
            departed_minute: now,
            arrival_minute: now + u64::from(minutes),
            reason: None,
        });
        // A treatment cannot follow its patient onto the road (#109); it is re-raised there.
        self.reconcile_treatment_jobs(now);
        (name, minutes)
    }

    /// Sends a held animal towards habitat `habitat_id`; the caller has checked the move.
    pub(crate) fn redirect_held_animal(&mut self, animal_id: u32, habitat_id: u32) -> u32 {
        let now = self.absolute_minute();
        let index = self
            .transports
            .iter()
            .position(|transport| transport.animal.id == animal_id && transport.held())
            .expect("the caller found the held animal");
        let origin = self.transports[index].origin_habitat_id;
        let minutes = self.trip_minutes(origin, habitat_id);
        let transport = &mut self.transports[index];
        transport.destination_habitat_id = habitat_id;
        transport.phase = TransportPhase::EnRoute;
        transport.departed_minute = now;
        transport.arrival_minute = now + u64::from(minutes);
        transport.reason = None;
        minutes
    }

    /// Takes a held animal out of the park's records, for a rehoming.
    pub(crate) fn release_held_animal(&mut self, animal_id: u32) -> Option<Animal> {
        let index = self
            .transports
            .iter()
            .position(|transport| transport.animal.id == animal_id && transport.held())?;
        Some(self.transports.remove(index).animal)
    }

    /// Why habitat `habitat_id` cannot take an animal of `species` now, if it cannot.
    fn landing_blocker(&self, habitat_id: u32, species: &Species) -> Option<String> {
        let Some(index) = self.find_habitat(habitat_id) else {
            return Some(format!("habitat #{habitat_id} is gone"));
        };
        if self.habitats[index].quarantine {
            return Some(format!("habitat #{habitat_id} is set aside for quarantine"));
        }
        self.arrival_blockers(index, species, 1)
            .0
            .into_iter()
            .next()
            .map(|reason| reason.trim_end_matches('.').to_owned())
    }

    /// Moves a transported animal into habitat `habitat_id` at its gate.
    fn land(&mut self, transport: Transport, habitat_id: u32) {
        let now = self.absolute_minute();
        let minute_of_day = self.minute_of_day;
        let index = self
            .find_habitat(habitat_id)
            .expect("the landing was checked");
        let Transport {
            mut animal,
            species,
            welfare,
            ..
        } = transport;
        self.welcome_species(index, &species, welfare);
        let habitat = &mut self.habitats[index];
        animal.position = animal::arrival_tile(
            habitat.roam_area().pool(),
            habitat.id,
            habitat.animal_count(),
            minute_of_day,
        );
        animal.activity = animal::Activity::Resting { until_minute: now };
        let animal_id = animal.id;
        let ill = animal.health.is_ill();
        habitat.animals.push(animal);
        self.reconcile_treatment_jobs(now);
        self.emit("animal_arrived", Some(animal_id));
        // An unwell arrival goes straight on into quarantine when one can take it (#109).
        if ill && self.evaluate_quarantine(animal_id).ok {
            self.quarantine_animal(animal_id);
        }
    }

    /// Arrivals, returns and held animals' retries, in dispatch order (#110c).
    pub(crate) fn advance_transports(&mut self) {
        if self.transports.is_empty() {
            return;
        }
        let now = self.absolute_minute();
        let retry = self.minute_of_day.is_multiple_of(HOLDING_RETRY_MINUTES);
        let mut index = 0;
        while index < self.transports.len() {
            let due = match self.transports[index].phase {
                TransportPhase::EnRoute | TransportPhase::Returning => {
                    self.transports[index].arrival_minute <= now
                }
                TransportPhase::Holding => retry,
            };
            if !due {
                index += 1;
                continue;
            }
            // Out of the list first, so its own reserved place is free for the check.
            let mut transport = self.transports.remove(index);
            let animal_id = transport.animal.id;
            let (origin, destination) = (
                transport.origin_habitat_id,
                transport.destination_habitat_id,
            );
            match transport.phase {
                TransportPhase::EnRoute => {
                    let Some(blocker) = self.landing_blocker(destination, &transport.species)
                    else {
                        self.land(transport, destination);
                        continue;
                    };
                    transport.reason = Some(format!(
                        "Habitat #{destination} could not take it on arrival: {blocker}"
                    ));
                    if self.find_habitat(origin).is_some() {
                        let leg = transport.leg_minutes().max(u64::from(BASE_TRIP_MINUTES));
                        transport.phase = TransportPhase::Returning;
                        transport.departed_minute = now;
                        transport.arrival_minute = now + leg;
                        self.emit("animal_returning", Some(animal_id));
                    } else {
                        transport.phase = TransportPhase::Holding;
                        transport.arrival_minute = now;
                        self.emit("animal_held", Some(animal_id));
                    }
                }
                TransportPhase::Returning => {
                    let Some(blocker) = self.landing_blocker(origin, &transport.species) else {
                        self.land(transport, origin);
                        continue;
                    };
                    let earlier = transport.reason.take().unwrap_or_default();
                    transport.reason = Some(format!(
                        "{earlier}; its home habitat #{origin} could not take it back: {blocker}"
                    ));
                    transport.phase = TransportPhase::Holding;
                    transport.departed_minute = now;
                    transport.arrival_minute = now;
                    self.emit("animal_held", Some(animal_id));
                }
                TransportPhase::Holding => {
                    if let Some(home) = [origin, destination]
                        .into_iter()
                        .find(|&id| self.landing_blocker(id, &transport.species).is_none())
                    {
                        self.land(transport, home);
                        continue;
                    }
                }
            }
            self.transports.insert(index, transport);
            index += 1;
        }
    }

    /// The transport list as the browser shows it, in dispatch order.
    pub(crate) fn transports_view(&self) -> Vec<TransportView> {
        let now = self.absolute_minute();
        self.transports
            .iter()
            .map(|transport| {
                let on_road = !transport.held();
                let leg = transport.leg_minutes().max(1);
                let remaining = transport.arrival_minute.saturating_sub(now);
                TransportView {
                    animal_id: transport.animal.id,
                    name: transport.animal.name.clone(),
                    species: transport.species.key.clone(),
                    label: transport.species.label.clone(),
                    origin_habitat_id: transport.origin_habitat_id,
                    destination_habitat_id: transport.destination_habitat_id,
                    state: transport.phase,
                    minutes_remaining: on_road.then_some(remaining),
                    progress_percent: on_road
                        .then(|| (leg.saturating_sub(remaining)).saturating_mul(100) / leg),
                    reason: transport.reason.clone(),
                }
            })
            .collect()
    }

    /// A held animal needs the player: room at home or at its destination, or a new home.
    pub(crate) fn detect_transport_alerts(
        &self,
        raise: &mut impl FnMut(AlertCode, Severity, Subject, Position, String, AlertAction),
    ) {
        for transport in self.transports.iter().filter(|transport| transport.held()) {
            let habitat = [
                transport.origin_habitat_id,
                transport.destination_habitat_id,
            ]
            .into_iter()
            .find_map(|id| self.find_habitat(id))
            .or_else(|| (!self.habitats.is_empty()).then_some(0));
            let (subject, focus, action) = habitat.map_or(
                (
                    Subject::Depot,
                    Position { x: 0, y: 0 },
                    AlertAction::AdoptAnimals,
                ),
                |index| {
                    let habitat = &self.habitats[index];
                    (
                        Subject::Habitat(habitat.id),
                        Position {
                            x: habitat.service_gate.x,
                            y: habitat.service_gate.y,
                        },
                        AlertAction::InspectHabitat,
                    )
                },
            );
            raise(
                AlertCode::AnimalHeld,
                Severity::Warning,
                subject,
                focus,
                format!(
                    "{} (#{}) waits in the holding pen: {}. Make room in habitat #{}, move it to another habitat or send it to a partner zoo.",
                    transport.animal.name,
                    transport.animal.id,
                    transport
                        .reason
                        .as_deref()
                        .unwrap_or("no habitat could take it"),
                    transport.origin_habitat_id
                ),
                action,
            );
        }
    }

    /// Why the transports are inconsistent, if they are: every travelling animal is allocated,
    /// in no habitat, not loose and listed once, of a species in the content, and every leg ends
    /// no earlier than it began.
    pub(crate) fn transport_violation(&self) -> Option<String> {
        for (at, transport) in self.transports.iter().enumerate() {
            let id = transport.animal.id;
            if id == 0 || id >= self.next_animal_id {
                return Some(format!("travelling animal {id} is not allocated"));
            }
            if self.locate_animal(id).is_some()
                || self.transports[..at]
                    .iter()
                    .any(|other| other.animal.id == id)
                || self
                    .containment
                    .as_ref()
                    .is_some_and(|c| c.loose_animals().any(|(_, loose)| loose.id == id))
            {
                return Some(format!("animal {id} is travelling and somewhere else"));
            }
            if transport.animal.species != transport.species.key
                || !self.catalog.species.contains(&transport.species)
            {
                return Some(format!(
                    "travelling animal {id} has a species that does not match the content"
                ));
            }
            if transport.welfare > 100 {
                return Some(format!("travelling animal {id} welfare is above 100"));
            }
            if transport.arrival_minute < transport.departed_minute
                || transport.origin_habitat_id == 0
                || transport.destination_habitat_id == 0
            {
                return Some(format!("travelling animal {id} has an impossible trip"));
            }
        }
        None
    }
}

/// The transfer result's message: where the animal goes and when it arrives.
pub(crate) fn departure_message(
    name: &str,
    animal_id: u32,
    from: &str,
    habitat_id: u32,
    minutes: u32,
) -> ActionResult {
    ActionResult::ok(format!(
        "{name} (#{animal_id}) left {from} for habitat #{habitat_id}; it arrives in {minutes} minutes"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::Scenario;

    /// A first-zoo park with two staffed habitats beside the entrance path and three capybaras
    /// in the first.
    fn park() -> GameState {
        let mut value: serde_json::Value =
            serde_json::from_str(include_str!("../scenarios/first-zoo.json")).unwrap();
        value["id"] = "transport-drill".into();
        value["tutorial"] = "none".into();
        value["objectives"] = serde_json::json!([]);
        let mut state = Scenario::parse(&value.to_string())
            .unwrap()
            .create(crate::default_catalog())
            .unwrap();
        for x in 2..=12 {
            // Some of the row is the scenario's own entrance path already.
            let _ = state.place_path(x, 7);
        }
        for rect in [(3, 8, 10, 12), (12, 8, 15, 12)] {
            let built = state.place_habitat_rect(rect.0, rect.1, rect.2, rect.3);
            assert!(built.ok, "{}", built.message);
        }
        assert!(state.buy_animal_feed().ok);
        state.hire_zoned_keeper();
        let adopted = state.adopt_group(1, "capybara", 3);
        assert!(adopted.ok, "{}", adopted.message);
        check(&state);
        state
    }

    fn check(state: &GameState) {
        assert_eq!(state.invariant_violation(), None);
    }

    fn first_animal(state: &GameState) -> u32 {
        state.habitats[0].animals[0].id
    }

    fn where_is(state: &GameState, id: u32) -> Option<u32> {
        state
            .locate_animal(id)
            .map(|(index, _)| state.habitats[index].id)
    }

    /// Ticks one minute at a time until `done`, checking the invariants each minute.
    fn run_until(state: &mut GameState, limit: u32, done: impl Fn(&GameState) -> bool) {
        for _ in 0..limit {
            if done(state) {
                return;
            }
            state.tick(1);
            check(state);
        }
        assert!(done(state), "condition not reached within {limit} minutes");
    }

    #[test]
    fn a_transfer_travels_with_one_owner_and_arrives_on_time() {
        let mut state = park();
        let id = first_animal(&state);
        let name = state.habitats[0].animals[0].name.clone();
        let minutes = state.trip_minutes(1, 2);
        assert!((BASE_TRIP_MINUTES..=MAX_TRIP_MINUTES).contains(&minutes));
        let moved = state.transfer_animal(id, 2);
        assert!(moved.ok, "{}", moved.message);
        assert!(moved.message.contains(&format!("{minutes} minutes")));
        // On the road: in no habitat, listed once, with its place at the destination held.
        assert_eq!(where_is(&state, id), None);
        assert_eq!(state.transports.len(), 1);
        assert_eq!(state.inbound_animals(2), 1);
        check(&state);
        assert!(
            !state.transfer_animal(id, 1).ok,
            "no second move on the road"
        );
        assert!(!state.rehome_animal(id).ok, "no rehoming on the road");
        // A reload mid-trip continues exactly like the uninterrupted park.
        state.tick(minutes / 2);
        let mut reloaded = crate::save::decode(&crate::save::encode(&state)).unwrap();
        reloaded.tick(minutes - minutes / 2);
        state.tick(minutes - minutes / 2 - 1);
        assert_eq!(where_is(&state, id), None, "not before its time");
        state.tick(1);
        assert_eq!(where_is(&state, id), Some(2));
        assert_eq!(crate::save::encode(&reloaded), crate::save::encode(&state));
        let mut state = crate::save::decode(&crate::save::encode(&state)).unwrap();
        // Back to the arrival minute's start for the step-by-step check below.
        assert!(state.transfer_animal(id, 1).ok);
        let minutes = state.trip_minutes(2, 1);
        state.tick(minutes - 1);
        assert_eq!(where_is(&state, id), None, "not before its time");
        state.tick(1);
        check(&state);
        assert_eq!(where_is(&state, id), Some(1));
        assert!(state.transports.is_empty());
        let (index, at) = state.locate_animal(id).unwrap();
        assert_eq!(state.habitats[index].animals[at].name, name);
    }

    #[test]
    fn an_unwell_arrival_goes_straight_into_quarantine_with_its_destination_as_home() {
        let mut state = park();
        for x in 3..=7 {
            let _ = state.place_path(x, 6);
        }
        let built = state.place_habitat_rect(3, 2, 7, 5);
        assert!(built.ok, "{}", built.message);
        assert!(state.set_habitat_quarantine(3, true).ok);
        let id = first_animal(&state);
        state.habitats[0].animals[0].health.illness = Some(crate::health::Illness {
            condition: crate::health::Condition::Sniffles,
            onset_minute: state.absolute_minute(),
            stage: crate::health::Stage::Unwell,
        });
        assert!(state.transfer_animal(id, 2).ok);
        run_until(&mut state, MAX_TRIP_MINUTES + 1, |s| {
            s.transports.is_empty()
        });
        assert_eq!(where_is(&state, id), Some(3));
        let (index, at) = state.locate_animal(id).unwrap();
        assert_eq!(
            state.habitats[index].animals[at].health.quarantine_home,
            Some(2)
        );
    }

    #[test]
    fn the_destinations_reserved_place_cannot_be_taken_meanwhile() {
        let mut state = park();
        let capacity = state.habitats[1].capacity();
        assert!(state.transfer_animal(first_animal(&state), 2).ok);
        // Every place but the reserved one can be adopted; the reserved one cannot.
        let refused = state.evaluate_adoption(2, "capybara", capacity);
        assert!(!refused.ok, "{}", refused.message);
        assert!(state.evaluate_adoption(2, "capybara", capacity - 1).ok);
    }

    #[test]
    fn a_demolished_destination_sends_the_animal_home_and_never_loses_it() {
        let mut state = park();
        let id = first_animal(&state);
        assert!(state.set_park_open(false).ok);
        assert!(state.transfer_animal(id, 2).ok);
        let gate = state.habitats[1].tiles[0];
        assert!(state.bulldoze(gate.x, gate.y).ok);
        assert!(state.find_habitat(2).is_none());
        run_until(&mut state, 600, |s| s.transports.is_empty());
        assert_eq!(where_is(&state, id), Some(1));
    }

    #[test]
    fn with_neither_habitat_able_to_take_it_the_animal_waits_held_and_can_be_moved_on() {
        let mut state = park();
        let id = first_animal(&state);
        assert!(state.transfer_animal(id, 2).ok);
        // Both habitats become quarantines meanwhile: habitat #1 still has two capybaras, so
        // move them out of the way first by sending them to a partner zoo.
        for other in state.habitats[0]
            .animals
            .iter()
            .map(|a| a.id)
            .collect::<Vec<_>>()
        {
            assert!(state.rehome_animal(other).ok);
        }
        assert!(state.set_habitat_quarantine(1, true).ok);
        assert!(state.set_habitat_quarantine(2, true).ok);
        run_until(&mut state, 600, |s| {
            s.transport_of(id).is_some_and(Transport::held)
        });
        assert!(
            state
                .alerts
                .iter()
                .any(|alert| alert.code == AlertCode::AnimalHeld)
        );
        // A save and reload keeps the held animal exactly.
        let saved = crate::save::encode(&state);
        let reloaded = crate::save::decode(&saved).unwrap();
        assert_eq!(crate::save::encode(&reloaded), saved);
        // Released from quarantine, its home takes it back at the next retry.
        assert!(state.set_habitat_quarantine(1, false).ok);
        run_until(&mut state, HOLDING_RETRY_MINUTES + 1, |s| {
            s.transports.is_empty()
        });
        assert_eq!(where_is(&state, id), Some(1));
    }

    #[test]
    fn a_held_animal_can_be_moved_elsewhere_or_rehomed() {
        let mut state = park();
        let id = first_animal(&state);
        assert!(state.transfer_animal(id, 2).ok);
        let others: Vec<u32> = state.habitats[0].animals.iter().map(|a| a.id).collect();
        for other in others {
            assert!(state.rehome_animal(other).ok);
        }
        assert!(state.set_habitat_quarantine(1, true).ok);
        assert!(state.set_habitat_quarantine(2, true).ok);
        run_until(&mut state, 600, |s| {
            s.transport_of(id).is_some_and(Transport::held)
        });
        assert!(state.set_habitat_quarantine(2, false).ok);
        let preview = state.evaluate_transfer(id, 2);
        assert!(preview.ok, "{}", preview.message);
        assert!(state.transfer_animal(id, 2).ok);
        assert_eq!(state.inbound_animals(2), 1);
        run_until(&mut state, MAX_TRIP_MINUTES + 1, |s| {
            s.transports.is_empty()
        });
        assert_eq!(where_is(&state, id), Some(2));

        // Held again, then rehomed: it leaves the park for good.
        assert!(state.set_habitat_quarantine(1, false).ok);
        assert!(state.transfer_animal(id, 1).ok);
        assert!(state.set_habitat_quarantine(1, true).ok);
        assert!(state.set_habitat_quarantine(2, true).ok);
        run_until(&mut state, 600, |s| {
            s.transport_of(id).is_some_and(Transport::held)
        });
        assert!(state.rehome_animal(id).ok);
        assert!(state.transports.is_empty());
        assert_eq!(where_is(&state, id), None);
        check(&state);
    }
}
