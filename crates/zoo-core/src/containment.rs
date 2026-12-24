//! Containment incidents (#111): fence wear, warnings, repairs, breaches, a loose animal,
//! local closures and a keeper recapture, all on Zoo's own grid and game rules.
//!
//! Default creative and keeper parks never run any of this: a park carries a [`Containment`]
//! only when the scenario it was created from explicitly enables containment incidents (an
//! optional challenge; #117 later adds sandbox rules that set the same switch). Research
//! `unlock_all` rulesets never enable it, and neither does anything in the browser.
//!
//! The rules, with every number authored in content (`species/*/containment`,
//! `balance/containment`):
//!
//! - **Wear.** Each in-game hour, a habitat with animals inside loses fence condition at its
//!   fastest-wearing resident's daily rate. Empty habitats and breached fences do not wear.
//! - **Warning.** At or below the warning percent the fence is *at risk*: an alert names the
//!   habitat and the fix, and the nearest free mechanic on shift walks to its service gate and
//!   repairs it to full. Content guarantees a fence stays at risk for at least a day before it
//!   can breach, so repairing the cause prevents the incident.
//! - **Breach.** At zero the fence is *breached*. Exactly one animal, the habitat's lowest ID,
//!   steps out through the fence segment nearest it that opens onto grass or path; the fence
//!   stays breached (and wears no further) until repaired. A breach with no open ground
//!   outside lets nobody out.
//! - **Loose animal.** The animal leaves its habitat's list and lives in the incident record,
//!   so it exists in exactly one place. It wanders calmly, one tile per animal step, within the
//!   roam radius of the tile outside the breach, never on buildings, water or other habitats.
//!   It never harms anyone. It cannot be viewed until it is home.
//! - **Closure.** Public paths within the closure radius of that tile close to guests (the
//!   entrance never closes); guests standing on them are guided out to the nearest open path
//!   and every route through them is re-planned. Staff paths and staff stay usable. The closure
//!   ends when the animal is home.
//! - **Recovery plan.** The animal returns to a *return habitat*: its own by default, or another
//!   valid one the player chooses. Release is blocked while that habitat's fence is not secure
//!   (repair it), too low for the species, full, incompatible, set aside for quarantine or
//!   unstaffed. The plan always says what blocks it and what to do.
//! - **Recapture.** Once the plan is clear, free keepers on shift in the return habitat's zone
//!   are dispatched together (two for species whose care needs a crew), walk to the animal,
//!   coax it for `coax_minutes` and lead it to the return habitat's gate, where it walks in.
//!   A crew that loses a member, its shift or its route stands down; a led animal then stays
//!   where it was dropped and the closure follows it. Nothing ever deadlocks: every blocked
//!   step is visible and retried each minute.
//! - **Record.** Each incident names its habitat, animal, breach, closure, return habitat,
//!   crew, the actual repair and recapture costs (booked through the ledger like any other
//!   repair or care) and a minute-stamped timeline. There is no reputation score.
use super::{
    ExpenseCategory, FenceSegment, GameState, Habitat, Keeper, Mover, PathAccess, Position,
    TileKind,
    alerts::{AlertAction, AlertCode, Severity, Subject},
    animal,
    care::KeeperActivity,
    content::Species,
};
use serde::{Deserialize, Serialize};

/// Fence condition is kept in hundredths of a percent, so slow daily wear still moves each hour.
pub(crate) const FULL_CONDITION: u32 = 10_000;
const BASIS_PER_PERCENT: u32 = 100;
const HOURS_PER_DAY: u32 = 24;
/// Recovered incidents kept for the record; older ones are dropped first.
const MAX_RECOVERED_RECORDS: usize = 8;
/// Timeline entries kept per incident; the first (the breach) is never dropped.
const MAX_TIMELINE: usize = 24;

/// A park's containment incident state. Present only when the park enables incidents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Containment {
    /// Fences below full condition, by habitat ID; a habitat without an entry is at full.
    fences: Vec<FenceCondition>,
    /// Open incidents, then recovered ones, each in ID order.
    incidents: Vec<Incident>,
    next_incident_id: u32,
}

impl Containment {
    pub(crate) fn enabled() -> Self {
        Self {
            fences: Vec::new(),
            incidents: Vec::new(),
            next_incident_id: 1,
        }
    }

    fn condition(&self, habitat_id: u32) -> u32 {
        self.fences
            .iter()
            .find(|fence| fence.habitat_id == habitat_id)
            .map_or(FULL_CONDITION, |fence| fence.condition)
    }

    fn set_condition(&mut self, habitat_id: u32, condition: u32) {
        match self
            .fences
            .iter()
            .position(|fence| fence.habitat_id == habitat_id)
        {
            Some(index) if condition >= FULL_CONDITION => {
                self.fences.remove(index);
            }
            Some(index) => self.fences[index].condition = condition,
            None if condition >= FULL_CONDITION => {}
            None => {
                let at = self
                    .fences
                    .partition_point(|fence| fence.habitat_id < habitat_id);
                self.fences.insert(
                    at,
                    FenceCondition {
                        habitat_id,
                        condition,
                    },
                );
            }
        }
    }

    fn open_incident_of(&self, habitat_id: u32) -> Option<&Incident> {
        self.incidents
            .iter()
            .find(|incident| incident.open() && incident.habitat_id == habitat_id)
    }

    /// The animals outside every habitat, with their incidents.
    pub(crate) fn loose_animals(&self) -> impl Iterator<Item = (&Incident, &animal::Animal)> {
        self.incidents
            .iter()
            .filter_map(|incident| Some((incident, incident.animal.as_ref()?)))
    }

    /// The animals outside every habitat, to change in place (#110d paused aging).
    pub(crate) fn loose_animals_mut(&mut self) -> impl Iterator<Item = &mut animal::Animal> {
        self.incidents
            .iter_mut()
            .filter_map(|incident| incident.animal.as_mut())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FenceCondition {
    habitat_id: u32,
    /// 0..[`FULL_CONDITION`]; zero is breached.
    condition: u32,
}

/// The explicit containment transitions a habitat or incident goes through (#111).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ContainmentState {
    Secure,
    AtRisk,
    Breached,
    AnimalOutside,
    RecapturePending,
    Recovered,
}

impl ContainmentState {
    fn key(self) -> &'static str {
        match self {
            Self::Secure => "secure",
            Self::AtRisk => "at_risk",
            Self::Breached => "breached",
            Self::AnimalOutside => "animal_outside",
            Self::RecapturePending => "recapture_pending",
            Self::Recovered => "recovered",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Incident {
    pub id: u32,
    /// The habitat the animal broke out of.
    pub habitat_id: u32,
    pub animal_id: u32,
    pub animal_name: String,
    /// The loose animal itself while it is outside; `None` once it is home.
    animal: Option<animal::Animal>,
    /// The species definition and welfare it left with, restored when it walks back in.
    species: Species,
    welfare: u32,
    /// The fence segment it broke through.
    breach: FenceSegment,
    /// The tile the closure and roaming centre on: outside the breach, or where a crew last
    /// set the animal down.
    anchor: Position,
    /// `AnimalOutside`, `RecapturePending` or `Recovered`.
    phase: ContainmentState,
    /// Where the animal goes home to; `None` when that habitat is gone and the player must
    /// choose another.
    return_habitat_id: Option<u32>,
    /// The dispatched keepers, the lead first; empty unless recapture is pending.
    crew: Vec<u32>,
    /// Coaxing still to do once the whole crew is beside the animal.
    coax_remaining_minutes: u32,
    /// Whether the crew has finished coaxing and is leading the animal home.
    leading: bool,
    /// Actual repair and recapture costs booked for this incident.
    repair_cents: i64,
    recapture_cents: i64,
    /// Public path tiles closed when the closure last moved, and routes it re-planned.
    closed_paths: u32,
    rerouted_routes: u64,
    guests_guided_out: u32,
    started_minute: u64,
    resolved_minute: Option<u64>,
    timeline: Vec<TimelineEntry>,
}

impl Incident {
    fn open(&self) -> bool {
        self.phase != ContainmentState::Recovered
    }

    fn note(&mut self, minute: u64, event: &'static str, detail: String) {
        if self.timeline.len() >= MAX_TIMELINE {
            self.timeline.remove(1);
        }
        self.timeline.push(TimelineEntry {
            minute,
            event: event.to_owned(),
            detail,
        });
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TimelineEntry {
    minute: u64,
    event: String,
    detail: String,
}

#[derive(Serialize)]
pub(crate) struct ContainmentView {
    warning_percent: u32,
    roam_radius_tiles: u32,
    closure_radius_tiles: u32,
    fences: Vec<FenceView>,
    incidents: Vec<IncidentView>,
}

#[derive(Serialize)]
struct FenceView {
    habitat_id: u32,
    /// 0..=100, rounded down.
    condition_percent: u32,
    state: &'static str,
    /// The mechanic walking to repair it, if any.
    mechanic_id: Option<u32>,
}

#[derive(Serialize)]
struct IncidentView {
    id: u32,
    habitat_id: u32,
    animal_id: u32,
    animal_name: String,
    species: String,
    state: &'static str,
    /// Where the animal is now; `None` once it is home.
    animal_position: Option<Position>,
    breach: FenceSegment,
    closure_center: Position,
    closure_radius_tiles: u32,
    closed_paths: u32,
    rerouted_routes: u64,
    guests_guided_out: u32,
    return_habitat_id: Option<u32>,
    /// The next step, in words, and everything that blocks it.
    plan: String,
    blockers: Vec<String>,
    crew: Vec<u32>,
    repair_cents: i64,
    recapture_cents: i64,
    started_minute: u64,
    resolved_minute: Option<u64>,
    timeline: Vec<TimelineEntry>,
}

fn chebyshev(a: Position, b: Position) -> u32 {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y))
}

impl GameState {
    fn containment_balance(&self) -> &crate::content::ContainmentBalance {
        &self.catalog.balance.containment
    }

    fn warning_condition(&self) -> u32 {
        self.containment_balance()
            .warning_percent
            .saturating_mul(BASIS_PER_PERCENT)
    }

    /// The fence state of a habitat, or `None` when the park runs no incidents.
    pub(crate) fn fence_state(&self, habitat_id: u32) -> Option<ContainmentState> {
        let condition = self.containment.as_ref()?.condition(habitat_id);
        Some(if condition == 0 {
            ContainmentState::Breached
        } else if condition <= self.warning_condition() {
            ContainmentState::AtRisk
        } else {
            ContainmentState::Secure
        })
    }

    /// Whether a public path tile is closed to guests by an open incident. Staff ignore it.
    pub(crate) fn closed_to_guests(&self, position: Position) -> bool {
        let Some(containment) = self.containment.as_ref() else {
            return false;
        };
        let radius = self.containment_balance().closure_radius_tiles;
        containment.incidents.iter().any(|incident| {
            incident.open()
                && chebyshev(incident.anchor, position) <= radius
                && self.tile(position.x, position.y) == Some(TileKind::Path(PathAccess::Public))
        })
    }

    fn closed_path_count(&self, anchor: Position) -> u32 {
        let radius = self.containment_balance().closure_radius_tiles;
        let mut count = 0;
        for y in anchor.y.saturating_sub(radius)..=anchor.y.saturating_add(radius) {
            for x in anchor.x.saturating_sub(radius)..=anchor.x.saturating_add(radius) {
                if self.tile(x, y) == Some(TileKind::Path(PathAccess::Public)) {
                    count += 1;
                }
            }
        }
        count
    }

    /// Open ground a loose animal may stand on: owned grass or path, no decoration
    /// standing in the way.
    fn roamable(&self, position: Position) -> bool {
        matches!(
            self.tile(position.x, position.y),
            Some(TileKind::Grass | TileKind::Path(_))
        ) && self.owns(position)
            && !self.decoration_obstructs(position)
    }

    /// One minute of containment: wear, breaches, roaming, recapture and closures. Does nothing
    /// in a park without incidents.
    pub(crate) fn advance_containment(&mut self) {
        if self.containment.is_none() {
            return;
        }
        self.reconcile_containment();
        if self.minute_of_day.is_multiple_of(60) {
            self.wear_fences();
        }
        if self
            .minute_of_day
            .is_multiple_of(animal::STEP_INTERVAL_MINUTES)
        {
            self.roam_loose_animals();
        }
        self.advance_coaxing();
        self.follow_leads();
        self.dispatch_recapture_crews();
        self.guide_guests_out();
    }

    /// Drops what the world took away: fences of demolished habitats, return habitats that no
    /// longer exist and crews that lost a member or its shift.
    fn reconcile_containment(&mut self) {
        let habitat_ids: Vec<u32> = self.habitats.iter().map(|h| h.id).collect();
        let minute = self.minute_of_day;
        let mut stand_down = Vec::new();
        let containment = self.containment.as_mut().expect("checked by the caller");
        containment
            .fences
            .retain(|fence| habitat_ids.contains(&fence.habitat_id));
        for incident in containment.incidents.iter_mut().filter(|i| i.open()) {
            if incident
                .return_habitat_id
                .is_some_and(|id| !habitat_ids.contains(&id))
            {
                incident.return_habitat_id = None;
            }
            if incident.phase != ContainmentState::RecapturePending {
                continue;
            }
            // Once the animal is being led, only the lead must stay: the others may reach the
            // gate first and head back.
            let needed = if incident.leading {
                1
            } else {
                incident.crew.len()
            };
            let intact = incident.crew.iter().take(needed).all(|keeper_id| {
                self.keepers.iter().any(|keeper| {
                    keeper.id == *keeper_id
                        && keeper.on_duty(minute)
                        && keeper.activity.incident_id() == Some(incident.id)
                })
            });
            let destination = incident.return_habitat_id.is_some();
            if !intact {
                stand_down.push((incident.id, "a crew member went off shift or left"));
            } else if !destination {
                stand_down.push((incident.id, "the return habitat is gone"));
            }
        }
        for (incident_id, reason) in stand_down {
            self.stand_down_crew(incident_id, reason);
        }
    }

    fn wear_fences(&mut self) {
        let mut breached = Vec::new();
        let worn: Vec<(u32, u32)> = self
            .habitats
            .iter()
            .filter(|habitat| habitat.stocked())
            .map(|habitat| {
                let per_day = habitat
                    .residents
                    .iter()
                    .map(|resident| resident.species.containment.fence_wear_percent_per_day)
                    .max()
                    .unwrap_or(0);
                (
                    habitat.id,
                    per_day.saturating_mul(BASIS_PER_PERCENT) / HOURS_PER_DAY,
                )
            })
            .filter(|(_, wear)| *wear > 0)
            .collect();
        let warning = self.warning_condition();
        let mut warned = Vec::new();
        let containment = self.containment.as_mut().expect("checked by the caller");
        for (habitat_id, wear) in worn {
            let before = containment.condition(habitat_id);
            if before == 0 {
                continue;
            }
            let after = before.saturating_sub(wear);
            containment.set_condition(habitat_id, after);
            if after == 0 {
                breached.push(habitat_id);
            } else if before > warning && after <= warning {
                warned.push(habitat_id);
            }
        }
        for habitat_id in warned {
            self.emit("fence_at_risk", Some(habitat_id));
        }
        for habitat_id in breached {
            self.emit("fence_breached", Some(habitat_id));
            self.breach(habitat_id);
        }
    }

    /// The fence segment nearest `from` that opens onto ground an animal can stand on.
    fn breach_segment(
        &self,
        habitat: &Habitat,
        from: Position,
    ) -> Option<(FenceSegment, Position)> {
        habitat
            .fence_segments()
            .into_iter()
            .enumerate()
            .filter_map(|(order, segment)| {
                let outside = self.gate_access_tile(segment)?;
                self.roamable(outside).then_some((order, segment, outside))
            })
            .min_by_key(|(order, segment, _)| {
                let distance = from.x.abs_diff(segment.x) + from.y.abs_diff(segment.y);
                (distance, *order)
            })
            .map(|(_, segment, outside)| (segment, outside))
    }

    /// A fence just reached zero: its lowest-ID animal walks out, unless another of its
    /// animals is already loose or there is no open ground outside.
    fn breach(&mut self, habitat_id: u32) {
        if self
            .containment
            .as_ref()
            .is_some_and(|containment| containment.open_incident_of(habitat_id).is_some())
        {
            return;
        }
        let Some(index) = self.find_habitat(habitat_id) else {
            return;
        };
        let habitat = &self.habitats[index];
        let Some(at) = habitat
            .animals
            .iter()
            .enumerate()
            .min_by_key(|(_, animal)| animal.id)
            .map(|(at, _)| at)
        else {
            return;
        };
        let Some((segment, outside)) = self.breach_segment(habitat, habitat.animals[at].position)
        else {
            return;
        };
        let Some(resident) = habitat.resident_index(&habitat.animals[at].species) else {
            return;
        };
        let (species, welfare) = (
            habitat.residents[resident].species.clone(),
            habitat.residents[resident].welfare,
        );
        let now = self.absolute_minute();
        let habitat = &mut self.habitats[index];
        let mut loose = habitat.animals.remove(at);
        habitat.prune_residents();
        loose.position = outside;
        loose.activity = animal::Activity::Resting { until_minute: now };
        let (animal_id, name) = (loose.id, loose.name.clone());
        // Its treatment, if any, waits until it is home (#109).
        self.reconcile_treatment_jobs(now);
        let containment = self.containment.as_mut().expect("checked by the caller");
        let id = containment.next_incident_id;
        containment.next_incident_id = id.saturating_add(1);
        let mut incident = Incident {
            id,
            habitat_id,
            animal_id,
            animal_name: name.clone(),
            animal: Some(loose),
            species,
            welfare,
            breach: segment,
            anchor: outside,
            phase: ContainmentState::AnimalOutside,
            return_habitat_id: Some(habitat_id),
            crew: Vec::new(),
            coax_remaining_minutes: 0,
            leading: false,
            repair_cents: 0,
            recapture_cents: 0,
            closed_paths: 0,
            rerouted_routes: 0,
            guests_guided_out: 0,
            started_minute: now,
            resolved_minute: None,
            timeline: Vec::new(),
        };
        incident.note(
            now,
            "breach",
            format!(
                "{name} (#{animal_id}) slipped through the worn fence of habitat #{habitat_id} at ({}, {})",
                outside.x, outside.y
            ),
        );
        let open = containment
            .incidents
            .iter()
            .position(|incident| !incident.open())
            .unwrap_or(containment.incidents.len());
        containment.incidents.insert(open, incident);
        self.emit("animal_escaped", Some(animal_id));
        self.move_closure(id, outside);
    }

    fn incident_mut(&mut self, incident_id: u32) -> Option<&mut Incident> {
        self.containment
            .as_mut()?
            .incidents
            .iter_mut()
            .find(|incident| incident.id == incident_id)
    }

    fn incident(&self, incident_id: u32) -> Option<&Incident> {
        self.containment
            .as_ref()?
            .incidents
            .iter()
            .find(|incident| incident.id == incident_id)
    }

    /// Centres an incident's closure on `anchor` (or lifts it when the incident is over) and
    /// re-plans every route the change touches.
    fn move_closure(&mut self, incident_id: u32, anchor: Position) {
        let closed = self.closed_path_count(anchor);
        if let Some(incident) = self.incident_mut(incident_id) {
            incident.anchor = anchor;
            incident.closed_paths = closed;
        }
        let before = self.work.route_invalidations;
        self.guide_guests_out();
        self.topology_changed();
        let rerouted = self.work.route_invalidations.saturating_sub(before);
        let now = self.absolute_minute();
        if let Some(incident) = self.incident_mut(incident_id)
            && incident.open()
        {
            incident.rerouted_routes = incident.rerouted_routes.saturating_add(rerouted);
            incident.note(
                now,
                "closure",
                format!(
                    "{closed} public path tiles around ({}, {}) closed; {rerouted} routes re-planned",
                    anchor.x, anchor.y
                ),
            );
        }
    }

    /// Guests standing on a closed path walk out to the nearest open public path tile; a
    /// guest viewing there moves on. Guests at a facility finish first.
    fn guide_guests_out(&mut self) {
        let Some(containment) = self.containment.as_ref() else {
            return;
        };
        if !containment.incidents.iter().any(Incident::open) {
            return;
        }
        let mut moved: Vec<(usize, Position, Position)> = Vec::new();
        for (index, guest) in self.guests.iter().enumerate() {
            let here = Position {
                x: guest.x,
                y: guest.y,
            };
            if guest.on_errand() || !self.closed_to_guests(here) {
                continue;
            }
            if let Some(open) = self.nearest_open_public_tile(here) {
                moved.push((index, here, open));
            }
        }
        if moved.is_empty() {
            return;
        }
        for &(index, _, open) in &moved {
            let guest = &mut self.guests[index];
            guest.x = open.x;
            guest.y = open.y;
            guest.route.clear();
            guest.route_index = 0;
            if guest.state == super::GuestState::Viewing {
                guest.viewing_minutes = 0;
            }
        }
        // Credit each guest to the first open incident whose closure it stood in.
        let radius = self.containment_balance().closure_radius_tiles;
        let containment = self.containment.as_mut().expect("checked above");
        for (_, from, _) in moved {
            if let Some(incident) = containment
                .incidents
                .iter_mut()
                .find(|incident| incident.open() && chebyshev(incident.anchor, from) <= radius)
            {
                incident.guests_guided_out = incident.guests_guided_out.saturating_add(1);
            }
        }
        self.refresh_guest_routes();
    }

    /// The closest public path or entrance tile not closed, walking over public paths and
    /// ignoring the closure; `None` when every connected tile is closed.
    fn nearest_open_public_tile(&self, start: Position) -> Option<Position> {
        let mut queue = std::collections::VecDeque::from([start]);
        let mut seen = std::collections::HashSet::from([(start.x, start.y)]);
        while let Some(current) = queue.pop_front() {
            if current != start && !self.closed_to_guests(current) {
                return Some(current);
            }
            for next in self.neighbors(current) {
                let public = matches!(
                    self.tile(next.x, next.y),
                    Some(TileKind::Path(PathAccess::Public) | TileKind::Entrance)
                );
                if public && seen.insert((next.x, next.y)) {
                    queue.push_back(next);
                }
            }
        }
        None
    }

    /// Loose animals waiting for help wander one tile within their roam radius.
    fn roam_loose_animals(&mut self) {
        let radius = self.containment_balance().roam_radius_tiles;
        let containment = self.containment.as_ref().expect("checked by the caller");
        let mut steps = Vec::new();
        for incident in &containment.incidents {
            if incident.phase != ContainmentState::AnimalOutside {
                continue;
            }
            let Some(loose) = incident.animal.as_ref() else {
                continue;
            };
            let mut options = vec![loose.position];
            options.extend(self.neighbors(loose.position).into_iter().filter(|next| {
                chebyshev(incident.anchor, *next) <= radius && self.roamable(*next)
            }));
            let pick = animal::mix(loose.cosmetic_seed, loose.decisions) as usize % options.len();
            steps.push((incident.id, options[pick]));
        }
        for (incident_id, next) in steps {
            if let Some(loose) = self
                .incident_mut(incident_id)
                .and_then(|incident| incident.animal.as_mut())
            {
                loose.position = next;
                loose.decisions = loose.decisions.wrapping_add(1);
            }
        }
    }

    /// Why the incident's animal cannot go home to its return habitat now; empty when it can.
    fn release_blockers(&self, incident: &Incident) -> Vec<String> {
        let Some(habitat_id) = incident.return_habitat_id else {
            return vec![format!(
                "Habitat #{} is gone: choose another return habitat for {}",
                incident.habitat_id, incident.animal_name
            )];
        };
        self.release_blockers_into(incident, habitat_id)
    }

    fn release_blockers_into(&self, incident: &Incident, habitat_id: u32) -> Vec<String> {
        let Some(index) = self.find_habitat(habitat_id) else {
            return vec![format!("Habitat #{habitat_id} does not exist")];
        };
        let habitat = &self.habitats[index];
        let mut blockers = Vec::new();
        match self.fence_state(habitat_id) {
            Some(ContainmentState::Breached) => blockers.push(format!(
                "Habitat #{habitat_id}'s fence is breached: a mechanic must repair it first"
            )),
            Some(ContainmentState::AtRisk) => blockers.push(format!(
                "Habitat #{habitat_id}'s fence is worn: a mechanic must repair it first"
            )),
            _ => {}
        }
        if habitat.quarantine {
            blockers.push(format!("Habitat #{habitat_id} is set aside for quarantine"));
        }
        let (arrival, _) = self.arrival_blockers(index, &incident.species, 1);
        // Adoption wording, said for a homecoming.
        blockers.extend(arrival.into_iter().map(|blocker| {
            match blocker.strip_prefix("Staff this habitat before adopting: ") {
                Some(problem) => format!("Staff habitat #{habitat_id} first: {problem}"),
                None => blocker,
            }
        }));
        blockers
    }

    /// Lets the player send an incident's animal to another habitat (#111). The habitat must
    /// pass the same release rules; a crew already under way keeps its plan.
    pub(crate) fn set_incident_return_habitat(
        &mut self,
        incident_id: u32,
        habitat_id: u32,
    ) -> super::ActionResult {
        let Some(incident) = self.incident(incident_id) else {
            return super::ActionResult::error(format!("Incident #{incident_id} does not exist"));
        };
        if !incident.open() {
            return super::ActionResult::error(format!(
                "Incident #{incident_id} is already resolved"
            ));
        }
        if incident.phase == ContainmentState::RecapturePending {
            return super::ActionResult::error(
                "Keepers are already bringing the animal home; wait for them to finish",
            );
        }
        let blockers = self.release_blockers_into(incident, habitat_id);
        if let Some(first) = blockers.first() {
            return super::ActionResult::error(first.clone());
        }
        let now = self.absolute_minute();
        let name = incident.animal_name.clone();
        let incident = self.incident_mut(incident_id).expect("found above");
        incident.return_habitat_id = Some(habitat_id);
        incident.note(
            now,
            "plan",
            format!("{name} will return to habitat #{habitat_id}"),
        );
        super::ActionResult::ok(format!("{name} will return to habitat #{habitat_id}"))
    }

    /// The tiles a keeper can stand on to reach a loose animal: its own tile when walkable,
    /// else a walkable neighbour.
    pub(crate) fn loose_animal_reach_tiles(&self, incident_id: u32) -> Option<Vec<Position>> {
        let at = self.incident(incident_id)?.animal.as_ref()?.position;
        let mut tiles = vec![at];
        tiles.extend(self.neighbors(at));
        tiles.retain(|tile| self.walkable(Mover::Staff, *tile));
        (!tiles.is_empty()).then_some(tiles)
    }

    /// The outside tile of the incident's return habitat gate.
    pub(crate) fn incident_return_gate(&self, incident_id: u32) -> Option<(Position, Position)> {
        let habitat_id = self.incident(incident_id)?.return_habitat_id?;
        let habitat = &self.habitats[self.find_habitat(habitat_id)?];
        self.service_gate_tiles(habitat)
    }

    fn free_recapture_keeper(&self, keeper: &Keeper, zone_id: Option<u32>) -> bool {
        keeper.role == crate::care::CareRole::Keeper
            && zone_id.is_some()
            && keeper.zone_id == zone_id
            && keeper.on_duty(self.minute_of_day)
            && Self::keeper_free(keeper)
    }

    /// Why no crew can be sent for the incident now, or the crew it would send.
    fn recapture_crew(&self, incident: &Incident) -> Result<Vec<usize>, String> {
        if let Some(first) = self.release_blockers(incident).into_iter().next() {
            return Err(first);
        }
        let habitat_id = incident.return_habitat_id.expect("no blockers");
        let habitat = &self.habitats[self.find_habitat(habitat_id).expect("no blockers")];
        let zone_id = self.habitat_zone(habitat);
        let needed = incident.species.care.required_keepers.max(1) as usize;
        let Some(goals) = self.loose_animal_reach_tiles(incident.id) else {
            let at = incident
                .animal
                .as_ref()
                .map_or(incident.anchor, |a| a.position);
            return Err(format!(
                "No path reaches {} at ({}, {}): build a path beside it",
                incident.animal_name, at.x, at.y
            ));
        };
        let mut crew: Vec<(usize, usize)> = Vec::new();
        for (index, keeper) in self.keepers.iter().enumerate() {
            if !self.free_recapture_keeper(keeper, zone_id) {
                continue;
            }
            let here = Position {
                x: keeper.x,
                y: keeper.y,
            };
            if let Some(route) = self.staff_walk(here, keeper.exit, &goals) {
                crew.push((route.len(), index));
            }
        }
        if crew.len() < needed {
            let zone = zone_id.map_or_else(
                || format!("habitat #{habitat_id} has no work zone"),
                |zone| format!("zone #{zone}"),
            );
            return Err(format!(
                "Recapture needs {needed} free keeper{} on shift in {zone} who can reach {}; {} available",
                if needed == 1 { "" } else { "s" },
                incident.animal_name,
                crew.len()
            ));
        }
        crew.sort_unstable();
        Ok(crew
            .into_iter()
            .take(needed)
            .map(|(_, index)| index)
            .collect())
    }

    fn dispatch_recapture_crews(&mut self) {
        let waiting: Vec<u32> = self
            .containment
            .as_ref()
            .expect("checked by the caller")
            .incidents
            .iter()
            .filter(|incident| incident.phase == ContainmentState::AnimalOutside)
            .map(|incident| incident.id)
            .collect();
        let coax = self.containment_balance().coax_minutes;
        for incident_id in waiting {
            let incident = self.incident(incident_id).expect("listed above");
            let Ok(crew) = self.recapture_crew(incident) else {
                continue;
            };
            let ids: Vec<u32> = crew.iter().map(|&index| self.keepers[index].id).collect();
            for &index in &crew {
                self.keepers[index].activity = KeeperActivity::ToLooseAnimal { incident_id };
            }
            let now = self.absolute_minute();
            let incident = self.incident_mut(incident_id).expect("listed above");
            incident.phase = ContainmentState::RecapturePending;
            incident.coax_remaining_minutes = coax;
            incident.leading = false;
            incident.note(
                now,
                "dispatch",
                format!(
                    "Keeper{} {} sent to bring {} home",
                    if ids.len() == 1 { "" } else { "s" },
                    ids.iter()
                        .map(|id| format!("#{id}"))
                        .collect::<Vec<_>>()
                        .join(" and "),
                    incident.animal_name
                ),
            );
            incident.crew = ids;
            self.emit("recapture_dispatched", Some(incident_id));
        }
    }

    /// Coaxing counts down only while the whole crew is beside the animal; then they lead it.
    fn advance_coaxing(&mut self) {
        let pending: Vec<(u32, Vec<u32>)> = self
            .containment
            .as_ref()
            .expect("checked by the caller")
            .incidents
            .iter()
            .filter(|i| i.phase == ContainmentState::RecapturePending && !i.leading)
            .map(|i| (i.id, i.crew.clone()))
            .collect();
        for (incident_id, crew) in pending {
            let assembled = crew.iter().all(|id| {
                self.keepers.iter().any(|keeper| {
                    keeper.id == *id && keeper.activity == KeeperActivity::Coaxing { incident_id }
                })
            });
            if !assembled {
                continue;
            }
            let now = self.absolute_minute();
            let incident = self.incident_mut(incident_id).expect("listed above");
            incident.coax_remaining_minutes = incident.coax_remaining_minutes.saturating_sub(1);
            if incident.coax_remaining_minutes > 0 {
                continue;
            }
            incident.leading = true;
            let name = incident.animal_name.clone();
            incident.note(
                now,
                "coaxed",
                format!("{name} is calm and follows the keepers home"),
            );
            for keeper in &mut self.keepers {
                if crew.contains(&keeper.id) {
                    keeper.activity = KeeperActivity::Leading { incident_id };
                }
            }
        }
    }

    /// A led animal walks on its lead keeper's tile.
    fn follow_leads(&mut self) {
        let leads: Vec<(u32, Position)> = self
            .containment
            .as_ref()
            .expect("checked by the caller")
            .incidents
            .iter()
            .filter(|incident| incident.leading)
            .filter_map(|incident| {
                let lead = self
                    .keepers
                    .iter()
                    .find(|k| Some(&k.id) == incident.crew.first())?;
                Some((
                    incident.id,
                    Position {
                        x: lead.x,
                        y: lead.y,
                    },
                ))
            })
            .collect();
        for (incident_id, at) in leads {
            if let Some(loose) = self
                .incident_mut(incident_id)
                .and_then(|incident| incident.animal.as_mut())
            {
                loose.position = at;
            }
        }
    }

    /// The crew stands down: its keepers walk back to the depot, a led animal stays where it
    /// is (the closure follows it) and the incident waits for a new crew.
    pub(crate) fn stand_down_crew(&mut self, incident_id: u32, reason: &str) {
        for keeper in &mut self.keepers {
            if keeper.activity.incident_id() == Some(incident_id) {
                keeper.activity = KeeperActivity::ToDepot;
            }
        }
        let now = self.absolute_minute();
        let Some(incident) = self.incident_mut(incident_id) else {
            return;
        };
        if !incident.open() {
            return;
        }
        let dropped = incident.leading;
        let at = incident.animal.as_ref().map(|a| a.position);
        incident.phase = ContainmentState::AnimalOutside;
        incident.crew.clear();
        incident.leading = false;
        incident.coax_remaining_minutes = 0;
        incident.note(now, "stand_down", format!("Recapture paused: {reason}"));
        if dropped && let Some(at) = at {
            self.move_closure(incident_id, at);
        }
    }

    /// The lead keeper reached the return habitat's gate: the animal walks in, or, if the
    /// habitat became unsafe on the way, stays here until the plan is clear again.
    pub(crate) fn lead_arrived(&mut self, keeper_index: usize, incident_id: u32) {
        let keeper_id = self.keepers[keeper_index].id;
        self.keepers[keeper_index].activity = KeeperActivity::ToDepot;
        let Some(incident) = self.incident(incident_id) else {
            return;
        };
        if incident.crew.first() != Some(&keeper_id) || !incident.leading {
            return;
        }
        let blocker = self.release_blockers(incident).into_iter().next();
        let (species, welfare, return_habitat) = (
            incident.species.clone(),
            incident.welfare,
            incident.return_habitat_id,
        );
        if let Some(blocker) = blocker {
            self.stand_down_crew(incident_id, &blocker);
            return;
        }
        let habitat_id = return_habitat.expect("no blockers");
        let index = self.find_habitat(habitat_id).expect("no blockers");
        let Some((inside, _)) = self.service_gate_tiles(&self.habitats[index]) else {
            self.stand_down_crew(incident_id, "the return habitat has no gate");
            return;
        };
        let now = self.absolute_minute();
        let cost = self.containment_balance().recapture_cents;
        let incident = self.incident_mut(incident_id).expect("found above");
        let mut animal = incident
            .animal
            .take()
            .expect("an open incident has its animal");
        animal.position = inside;
        animal.activity = animal::Activity::Resting { until_minute: now };
        let animal_id = animal.id;
        self.welcome_species(index, &species, welfare);
        self.habitats[index].animals.push(animal);
        self.book_service_cost(cost, ExpenseCategory::HabitatCare);
        for keeper in &mut self.keepers {
            if keeper.activity.incident_id() == Some(incident_id) {
                keeper.activity = KeeperActivity::ToDepot;
            }
        }
        let incident = self.incident_mut(incident_id).expect("found above");
        incident.recapture_cents = incident.recapture_cents.saturating_add(cost);
        incident.phase = ContainmentState::Recovered;
        incident.leading = false;
        incident.crew.clear();
        incident.resolved_minute = Some(now);
        let name = incident.animal_name.clone();
        incident.note(
            now,
            "recovered",
            format!("{name} is back inside habitat #{habitat_id}; nearby paths reopen"),
        );
        // Resolved incidents move behind the open ones; only the latest few are kept.
        let containment = self.containment.as_mut().expect("found above");
        let at = containment
            .incidents
            .iter()
            .position(|i| i.id == incident_id)
            .expect("found above");
        let resolved = containment.incidents.remove(at);
        containment.incidents.push(resolved);
        let recovered = containment.incidents.iter().filter(|i| !i.open()).count();
        if recovered > MAX_RECOVERED_RECORDS {
            let oldest = containment
                .incidents
                .iter()
                .position(|i| !i.open())
                .expect("counted above");
            containment.incidents.remove(oldest);
        }
        self.reconcile_treatment_jobs(now);
        self.emit("animal_recovered", Some(animal_id));
        self.topology_changed();
    }

    /// The habitat a mechanic should repair next: the lowest fence at or below the warning
    /// line that no other mechanic is already walking to.
    fn next_fence_repair(&self, mechanic_position: Position) -> Option<u32> {
        let containment = self.containment.as_ref()?;
        let warning = self.warning_condition();
        containment
            .fences
            .iter()
            .filter(|fence| fence.condition <= warning)
            .filter(|fence| {
                !self
                    .mechanics
                    .iter()
                    .any(|m| m.target_fence == Some(fence.habitat_id))
            })
            .filter(|fence| {
                self.fence_repair_tile(fence.habitat_id)
                    .is_some_and(|tile| {
                        self.search_path(Mover::Staff, mechanic_position, &[tile])
                            .is_some()
                            || mechanic_position == tile
                    })
            })
            .min_by_key(|fence| (fence.condition, fence.habitat_id))
            .map(|fence| fence.habitat_id)
    }

    /// Mechanics repair fences from outside the habitat's service gate.
    fn fence_repair_tile(&self, habitat_id: u32) -> Option<Position> {
        let habitat = &self.habitats[self.find_habitat(habitat_id)?];
        let (_, outside) = self.service_gate_tiles(habitat)?;
        self.walkable(Mover::Staff, outside).then_some(outside)
    }

    /// Fence repairs come before stand repairs: free mechanics on shift take the most worn
    /// at-risk fence, walk to its gate and restore it to full.
    pub(crate) fn advance_fence_repairs(&mut self) {
        if self.containment.is_none() {
            return;
        }
        for index in 0..self.mechanics.len() {
            let mechanic = &self.mechanics[index];
            if mechanic.target_fence.is_some()
                || mechanic.target_maintenance_id.is_some()
                || !mechanic.on_duty(self.minute_of_day)
            {
                continue;
            }
            let here = Position {
                x: mechanic.x,
                y: mechanic.y,
            };
            if let Some(habitat_id) = self.next_fence_repair(here) {
                self.mechanics[index].target_fence = Some(habitat_id);
            }
        }
        for index in 0..self.mechanics.len() {
            let Some(habitat_id) = self.mechanics[index].target_fence else {
                continue;
            };
            let Some(target) = self.fence_repair_tile(habitat_id) else {
                self.mechanics[index].target_fence = None;
                continue;
            };
            let here = Position {
                x: self.mechanics[index].x,
                y: self.mechanics[index].y,
            };
            if here != target {
                let Some(route) = self.path_between(Mover::Staff, here, target) else {
                    self.mechanics[index].duty.note_blocked();
                    self.mechanics[index].target_fence = None;
                    continue;
                };
                let next = route.get(1).copied().unwrap_or(target);
                self.mechanics[index].x = next.x;
                self.mechanics[index].y = next.y;
                if next != target {
                    continue;
                }
            }
            self.repair_fence(index, habitat_id);
        }
    }

    fn repair_fence(&mut self, mechanic_index: usize, habitat_id: u32) {
        let cost = self.containment_balance().fence_repair_cents;
        self.book_service_cost(cost, ExpenseCategory::MaintenanceRepair);
        let mechanic = &mut self.mechanics[mechanic_index];
        mechanic.target_fence = None;
        mechanic.repairs_completed = mechanic.repairs_completed.saturating_add(1);
        let now = self.absolute_minute();
        let containment = self.containment.as_mut().expect("checked by the caller");
        containment.set_condition(habitat_id, FULL_CONDITION);
        if let Some(incident) = containment
            .incidents
            .iter_mut()
            .find(|incident| incident.open() && incident.habitat_id == habitat_id)
        {
            incident.repair_cents = incident.repair_cents.saturating_add(cost);
            incident.note(
                now,
                "repaired",
                format!("Habitat #{habitat_id}'s fence is repaired"),
            );
        }
        self.emit("fence_repaired", Some(habitat_id));
    }

    /// Containment consistency (#111): fences of existing habitats within range, each loose
    /// animal outside every habitat with an ID no habitat also holds, crews of real keepers.
    pub(crate) fn containment_violation(&self) -> Option<String> {
        let containment = self.containment.as_ref()?;
        let mut previous = 0;
        for fence in &containment.fences {
            if fence.habitat_id <= previous
                || fence.condition >= FULL_CONDITION
                || self.find_habitat(fence.habitat_id).is_none()
            {
                return Some(format!(
                    "fence condition of habitat {} is duplicated, out of range or orphaned",
                    fence.habitat_id
                ));
            }
            previous = fence.habitat_id;
        }
        let mut previous = 0;
        for incident in &containment.incidents {
            if incident.id == 0 || incident.id >= containment.next_incident_id {
                return Some(format!("incident id {} is not allocated", incident.id));
            }
            if incident.open() && incident.id <= previous {
                return Some(format!("incident {} is out of order", incident.id));
            }
            previous = incident.id;
            if incident.open() != incident.animal.is_some() {
                return Some(format!(
                    "incident {} has its animal in the wrong place",
                    incident.id
                ));
            }
            if let Some(loose) = incident.animal.as_ref() {
                if loose.id != incident.animal_id || self.locate_animal(loose.id).is_some() {
                    return Some(format!(
                        "animal {} is both loose and in a habitat",
                        loose.id
                    ));
                }
                if loose.id == 0 || loose.id >= self.next_animal_id {
                    return Some(format!("loose animal {} is not allocated", loose.id));
                }
                if !self.catalog.species.contains(&incident.species) {
                    return Some(format!(
                        "incident {} species does not match the content",
                        incident.id
                    ));
                }
            }
            if (incident.phase == ContainmentState::RecapturePending) == incident.crew.is_empty() {
                return Some(format!(
                    "incident {} crew does not match its state",
                    incident.id
                ));
            }
        }
        let loose: Vec<u32> = containment.loose_animals().map(|(_, a)| a.id).collect();
        if loose
            .iter()
            .enumerate()
            .any(|(at, id)| loose[..at].contains(id))
        {
            return Some("an animal is loose twice".to_owned());
        }
        None
    }

    pub(crate) fn containment_view(&self) -> Option<ContainmentView> {
        let containment = self.containment.as_ref()?;
        let balance = self.containment_balance();
        let fences = self
            .habitats
            .iter()
            .map(|habitat| {
                let condition = containment.condition(habitat.id);
                FenceView {
                    habitat_id: habitat.id,
                    condition_percent: condition / BASIS_PER_PERCENT,
                    state: self
                        .fence_state(habitat.id)
                        .unwrap_or(ContainmentState::Secure)
                        .key(),
                    mechanic_id: self
                        .mechanics
                        .iter()
                        .find(|m| m.target_fence == Some(habitat.id))
                        .map(|m| m.id),
                }
            })
            .collect();
        let incidents = containment
            .incidents
            .iter()
            .map(|incident| {
                let blockers = if incident.phase == ContainmentState::AnimalOutside {
                    match self.recapture_crew(incident) {
                        Ok(_) => Vec::new(),
                        Err(blocker) => {
                            let mut all = self.release_blockers(incident);
                            if all.is_empty() {
                                all.push(blocker);
                            }
                            all
                        }
                    }
                } else {
                    Vec::new()
                };
                IncidentView {
                    id: incident.id,
                    habitat_id: incident.habitat_id,
                    animal_id: incident.animal_id,
                    animal_name: incident.animal_name.clone(),
                    species: incident.species.key.clone(),
                    state: incident.phase.key(),
                    animal_position: incident.animal.as_ref().map(|a| a.position),
                    breach: incident.breach,
                    closure_center: incident.anchor,
                    closure_radius_tiles: balance.closure_radius_tiles,
                    closed_paths: incident.closed_paths,
                    rerouted_routes: incident.rerouted_routes,
                    guests_guided_out: incident.guests_guided_out,
                    return_habitat_id: incident.return_habitat_id,
                    plan: self.recovery_plan(incident, &blockers),
                    blockers,
                    crew: incident.crew.clone(),
                    repair_cents: incident.repair_cents,
                    recapture_cents: incident.recapture_cents,
                    started_minute: incident.started_minute,
                    resolved_minute: incident.resolved_minute,
                    timeline: incident.timeline.clone(),
                }
            })
            .collect();
        Some(ContainmentView {
            warning_percent: balance.warning_percent,
            roam_radius_tiles: balance.roam_radius_tiles,
            closure_radius_tiles: balance.closure_radius_tiles,
            fences,
            incidents,
        })
    }

    /// The recovery plan in one sentence: which fence to fix and where the animal goes.
    fn recovery_plan(&self, incident: &Incident, blockers: &[String]) -> String {
        let name = &incident.animal_name;
        match incident.phase {
            ContainmentState::Recovered => format!(
                "Recovered: {name} is home in habitat #{}",
                incident.return_habitat_id.unwrap_or(incident.habitat_id)
            ),
            ContainmentState::RecapturePending if incident.leading => format!(
                "Keepers are leading {name} to habitat #{}",
                incident.return_habitat_id.unwrap_or(incident.habitat_id)
            ),
            ContainmentState::RecapturePending => {
                format!("Keepers are on their way to coax {name}")
            }
            _ => match blockers.first() {
                Some(blocker) => format!("Waiting: {blocker}"),
                None => format!(
                    "Keepers will bring {name} back to habitat #{}",
                    incident.return_habitat_id.unwrap_or(incident.habitat_id)
                ),
            },
        }
    }

    /// Worn and breached fences, and loose animals with what their recapture waits for (#111).
    pub(crate) fn detect_containment_alerts(
        &self,
        raise: &mut impl FnMut(AlertCode, Severity, Subject, Position, String, AlertAction),
    ) {
        let Some(containment) = self.containment.as_ref() else {
            return;
        };
        for fence in &containment.fences {
            let Some(habitat) = self
                .find_habitat(fence.habitat_id)
                .map(|i| &self.habitats[i])
            else {
                continue;
            };
            let focus = self
                .service_gate_tiles(habitat)
                .map_or_else(|| Self::habitat_center(habitat), |(_, outside)| outside);
            let percent = fence.condition / BASIS_PER_PERCENT;
            let (repairing, action) = match self
                .mechanics
                .iter()
                .find(|m| m.target_fence == Some(habitat.id))
            {
                Some(mechanic) => (
                    format!("mechanic #{} is on the way", mechanic.id),
                    AlertAction::InspectHabitat,
                ),
                None if self.mechanics.is_empty() => (
                    "hire a mechanic to repair it".to_owned(),
                    AlertAction::HireMechanic,
                ),
                None => (
                    "a mechanic on shift with a path to its service gate will repair it".to_owned(),
                    AlertAction::InspectHabitat,
                ),
            };
            match self.fence_state(habitat.id) {
                Some(ContainmentState::Breached) => raise(
                    AlertCode::FenceBreached,
                    Severity::Critical,
                    Subject::Habitat(habitat.id),
                    focus,
                    format!("Habitat #{}'s fence is breached: {repairing}.", habitat.id),
                    action,
                ),
                Some(ContainmentState::AtRisk) => raise(
                    AlertCode::FenceAtRisk,
                    Severity::Warning,
                    Subject::Habitat(habitat.id),
                    focus,
                    format!(
                        "Habitat #{}'s fence is worn to {percent}% and will breach if left: {repairing}.",
                        habitat.id
                    ),
                    action,
                ),
                _ => {}
            }
        }
        for incident in containment.incidents.iter().filter(|i| i.open()) {
            let at = incident
                .animal
                .as_ref()
                .map_or(incident.anchor, |a| a.position);
            let waiting = if incident.phase == ContainmentState::AnimalOutside {
                self.recapture_crew(incident).err()
            } else {
                None
            };
            let action = match waiting.as_deref() {
                Some(reason) if reason.contains("mechanic") => AlertAction::HireMechanic,
                Some(reason) if reason.starts_with("No path") => AlertAction::BuildPath,
                Some(reason) if reason.contains("keeper") => AlertAction::HireKeeper,
                _ => AlertAction::InspectAnimal,
            };
            let status = waiting.unwrap_or_else(|| self.recovery_plan(incident, &[]));
            raise(
                AlertCode::AnimalLoose,
                Severity::Critical,
                Subject::Animal(incident.animal_id),
                at,
                format!(
                    "{} (#{}) is outside habitat #{}; nearby paths are closed. {status}.",
                    incident.animal_name, incident.animal_id, incident.habitat_id
                ),
                action,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ZooGame, scenario::Scenario};

    const HABITAT: u32 = 1;

    /// A first-zoo map whose scenario explicitly enables containment incidents: a public path
    /// along y 7, a 3×3 habitat (x 6..=8, y 8..=10) ringed by public path, two capybaras, feed
    /// and one zoned keeper. No mechanic yet.
    fn incident_park() -> GameState {
        let mut value: serde_json::Value =
            serde_json::from_str(include_str!("../scenarios/first-zoo.json")).unwrap();
        value["id"] = "containment-drill".into();
        value["tutorial"] = "none".into();
        value["objectives"] = serde_json::json!([]);
        value["challenge"] = true.into();
        value["containment_incidents"] = true.into();
        let mut state = Scenario::parse(&value.to_string())
            .unwrap()
            .create(crate::default_catalog())
            .unwrap();
        assert!(state.build_path_stroke(&[1, 7, 15, 7], 1, "public").ok);
        assert!(state.build_path_stroke(&[5, 7, 5, 11], 1, "public").ok);
        assert!(state.build_path_stroke(&[5, 11, 9, 11], 1, "public").ok);
        assert!(state.build_path_stroke(&[9, 7, 9, 11], 1, "public").ok);
        assert!(state.place_habitat_rect(6, 8, 8, 10).ok);
        assert!(state.buy_animal_feed().ok);
        state.hire_zoned_keeper();
        assert!(state.adopt_group(HABITAT, "capybara", 2).ok);
        state
    }

    fn set_condition(state: &mut GameState, habitat_id: u32, condition: u32) {
        state
            .containment
            .as_mut()
            .unwrap()
            .set_condition(habitat_id, condition);
    }

    fn incidents(state: &GameState) -> &[Incident] {
        &state.containment.as_ref().unwrap().incidents
    }

    /// Advances one minute at a time until `done` holds, at most `limit` minutes.
    fn run_until(state: &mut GameState, limit: u32, done: impl Fn(&GameState) -> bool) -> u32 {
        for minute in 0..limit {
            if done(state) {
                return minute;
            }
            state.tick(1);
            state.update_alerts();
            assert_eq!(state.invariant_violation(), None);
        }
        panic!("condition not reached within {limit} minutes");
    }

    /// Breaches the habitat's fence at the next hour.
    fn breach_now(state: &mut GameState) {
        set_condition(state, HABITAT, 1);
        run_until(state, 61, |s| !incidents(s).is_empty());
    }

    fn animal_ids(state: &GameState) -> Vec<u32> {
        let mut ids: Vec<u32> = state
            .habitats
            .iter()
            .flat_map(|h| h.animals.iter().map(|a| a.id))
            .chain(
                state
                    .containment
                    .iter()
                    .flat_map(|c| c.loose_animals().map(|(_, a)| a.id)),
            )
            .collect();
        ids.sort_unstable();
        ids
    }

    #[test]
    fn default_parks_never_wear_warn_or_breach() {
        for scenario in Scenario::built_ins() {
            let park = scenario.create(crate::default_catalog()).unwrap();
            assert!(
                park.containment.is_none(),
                "{} runs no incidents",
                scenario.id
            );
        }
        let mut state = GameState::default();
        assert!(state.build_path_stroke(&[1, 7, 15, 7], 1, "public").ok);
        assert!(state.place_habitat_rect(6, 8, 8, 10).ok);
        assert!(state.buy_animal_feed().ok);
        state.hire_zoned_keeper();
        assert!(state.adopt_group(HABITAT, "capybara", 2).ok);
        for _ in 0..12 {
            state.tick(240);
        }
        state.update_alerts();
        assert_eq!(state.fence_state(HABITAT), None);
        assert!(state.containment_view().is_none());
        assert_eq!(state.habitats[0].animals.len(), 2);
        assert!(state.alerts.iter().all(|alert| !matches!(
            alert.code,
            AlertCode::FenceAtRisk | AlertCode::FenceBreached | AlertCode::AnimalLoose
        )));
        let saved: serde_json::Value = serde_json::from_str(&crate::save::encode(&state)).unwrap();
        assert_eq!(saved["park"]["containment"], serde_json::Value::Null);
    }

    #[test]
    fn a_neglected_fence_warns_for_over_a_day_before_it_breaches() {
        let mut state = incident_park();
        // Just above the warning line: the next hour puts it at risk.
        let warning = state.warning_condition();
        set_condition(&mut state, HABITAT, warning + 1);
        let warned = run_until(&mut state, 61, |s| {
            s.fence_state(HABITAT) == Some(ContainmentState::AtRisk)
        });
        assert!(
            state
                .alerts
                .iter()
                .any(|alert| alert.code == AlertCode::FenceAtRisk
                    && alert.action == AlertAction::HireMechanic),
            "the warning names the fix"
        );
        let breached = run_until(&mut state, 20 * 24 * 60, |s| !incidents(s).is_empty());
        assert!(
            breached >= 24 * 60,
            "warned {warned}, breached {breached} minutes later"
        );
        assert_eq!(state.fence_state(HABITAT), Some(ContainmentState::Breached));
    }

    #[test]
    fn repairing_the_worn_fence_prevents_the_incident() {
        let mut state = incident_park();
        assert!(state.hire_mechanic().ok);
        let warning = state.warning_condition();
        set_condition(&mut state, HABITAT, warning + 1);
        let before = state.finance_today.maintenance_repair_expense_cents;
        run_until(&mut state, 3 * 60, |s| {
            s.fence_state(HABITAT) == Some(ContainmentState::Secure)
                && s.mechanics[0].repairs_completed == 1
        });
        assert_eq!(
            state.finance_today.maintenance_repair_expense_cents - before,
            state.catalog.balance.containment.fence_repair_cents
        );
        for _ in 0..30 {
            state.tick(240);
        }
        assert!(
            incidents(&state).is_empty(),
            "a maintained fence never breaches"
        );
        assert_eq!(state.habitats[0].animals.len(), 2);
    }

    #[test]
    fn a_breach_closes_nearby_paths_and_keepers_bring_the_animal_home() {
        let mut state = incident_park();
        // Guests are in the park when it happens.
        run_until(&mut state, 600, |s| s.guests.len() >= 3);
        let ids = animal_ids(&state);
        breach_now(&mut state);
        let incident = incidents(&state)[0].clone();
        assert_eq!(incident.phase, ContainmentState::AnimalOutside);
        assert_eq!(incident.animal_id, ids[0], "the lowest-ID animal walks out");
        assert_eq!(animal_ids(&state), ids, "it exists in exactly one place");
        assert!(state.locate_animal(incident.animal_id).is_none());
        assert_eq!(state.habitats[0].animals.len(), 1);
        let anchor = incident.anchor;
        assert!(state.roamable(anchor));
        // Public paths around it are closed to guests, never to staff, never the entrance.
        let closed: Vec<Position> = (0..state.height)
            .flat_map(|y| (0..state.width).map(move |x| Position { x, y }))
            .filter(|p| state.closed_to_guests(*p))
            .collect();
        assert!(!closed.is_empty());
        assert!(
            closed
                .iter()
                .all(|p| { !state.walkable(Mover::Guest, *p) && state.walkable(Mover::Staff, *p) })
        );
        assert!(!state.closed_to_guests(state.entrance));
        assert!(
            state
                .guests
                .iter()
                .all(|g| g.on_errand() || !state.closed_to_guests(Position { x: g.x, y: g.y }))
        );
        // The plan says what blocks it: the breached fence.
        let view = state.containment_view().unwrap();
        assert!(
            view.incidents[0].plan.contains("repair"),
            "{}",
            view.incidents[0].plan
        );
        assert!(
            state
                .alerts
                .iter()
                .any(|a| a.code == AlertCode::AnimalLoose)
        );
        // It stays loose and nearby while the fence is broken.
        for _ in 0..120 {
            state.tick(1);
            let incident = &incidents(&state)[0];
            let at = incident.animal.as_ref().unwrap().position;
            assert!(chebyshev(anchor, at) <= state.containment_balance().roam_radius_tiles);
            assert_eq!(incident.phase, ContainmentState::AnimalOutside);
            for guest in &state.guests {
                assert!(
                    guest.on_errand()
                        || !state.closed_to_guests(Position {
                            x: guest.x,
                            y: guest.y
                        })
                );
            }
        }
        // A mechanic repairs it; the keeper is dispatched, coaxes and leads it home.
        assert!(state.hire_mechanic().ok);
        let cash_before = state.finance_today.habitat_care_expense_cents;
        run_until(&mut state, 24 * 60, |s| {
            incidents(s)[0].phase == ContainmentState::Recovered
        });
        let incident = &incidents(&state)[0];
        assert!(incident.animal.is_none());
        assert_eq!(animal_ids(&state), ids, "home with its identity");
        let home = &state.habitats[0];
        assert_eq!(home.animals.len(), 2);
        assert!(
            home.animals
                .iter()
                .any(|a| a.id == incident.animal_id && a.name == incident.animal_name)
        );
        let balance = &state.catalog.balance.containment;
        assert_eq!(incident.repair_cents, balance.fence_repair_cents);
        assert_eq!(incident.recapture_cents, balance.recapture_cents);
        assert!(
            state.finance_today.habitat_care_expense_cents - cash_before >= balance.recapture_cents
        );
        let events: Vec<&str> = incident.timeline.iter().map(|e| e.event.as_str()).collect();
        for event in [
            "breach",
            "closure",
            "repaired",
            "dispatch",
            "coaxed",
            "recovered",
        ] {
            assert!(events.contains(&event), "{events:?} lacks {event}");
        }
        assert!(
            closed.iter().all(|p| !state.closed_to_guests(*p)),
            "paths reopen"
        );
        assert!(state.keepers[0].activity.incident_id().is_none());
        state.update_alerts();
        assert!(
            state
                .alerts
                .iter()
                .all(|a| a.code != AlertCode::AnimalLoose)
        );
    }

    #[test]
    fn a_recovered_incident_cannot_release_twice() {
        let mut state = incident_park();
        breach_now(&mut state);
        assert!(state.hire_mechanic().ok);
        run_until(&mut state, 24 * 60, |s| {
            incidents(s)[0].phase == ContainmentState::Recovered
        });
        let ids = animal_ids(&state);
        let cash = state.cash_cents;
        // A stale leading keeper arriving again changes nothing.
        state.keepers[0].activity = KeeperActivity::Leading { incident_id: 1 };
        state.lead_arrived(0, 1);
        assert_eq!(animal_ids(&state), ids);
        assert_eq!(state.cash_cents, cash);
        assert!(!state.set_incident_return_habitat(1, HABITAT).ok);
        assert_eq!(state.invariant_violation(), None);
    }

    #[test]
    fn the_player_may_choose_another_safe_return_habitat() {
        let mut state = incident_park();
        breach_now(&mut state);
        assert!(state.place_habitat_rect(11, 8, 13, 10).ok);
        let other = state.habitats[1].id;
        assert!(state.build_path_stroke(&[10, 7, 14, 7], 1, "public").ok);
        // A quarantine habitat is refused, an ordinary one accepted.
        assert!(state.set_habitat_quarantine(other, true).ok);
        assert!(!state.set_incident_return_habitat(1, other).ok);
        assert!(state.set_habitat_quarantine(other, false).ok);
        assert!(!state.set_incident_return_habitat(1, 99).ok);
        let result = state.set_incident_return_habitat(1, other);
        assert!(result.ok, "{}", result.message);
        // No mechanic is needed: the new home's fence is sound.
        run_until(&mut state, 24 * 60, |s| {
            incidents(s)[0].phase == ContainmentState::Recovered
        });
        let animal_id = incidents(&state)[0].animal_id;
        assert!(state.habitats[1].animals.iter().any(|a| a.id == animal_id));
        assert_eq!(state.habitats[0].animals.len(), 1);
        assert_eq!(
            state.fence_state(HABITAT),
            Some(ContainmentState::Breached),
            "the old fence still waits for a mechanic"
        );
    }

    #[test]
    fn a_lost_crew_stands_down_and_a_new_one_finishes() {
        let mut state = incident_park();
        breach_now(&mut state);
        assert!(state.hire_mechanic().ok);
        run_until(&mut state, 12 * 60, |s| {
            incidents(s)[0].phase == ContainmentState::RecapturePending
        });
        let keeper_id = incidents(&state)[0].crew[0];
        assert!(state.dismiss_staff(keeper_id).ok);
        state.tick(1);
        let incident = &incidents(&state)[0];
        assert_eq!(incident.phase, ContainmentState::AnimalOutside);
        assert!(incident.crew.is_empty());
        let view = state.containment_view().unwrap();
        assert!(
            view.incidents[0].blockers[0].contains("keeper"),
            "{:?}",
            view.incidents[0].blockers
        );
        // Without keepers it waits, bounded: no new incidents, jobs or records pile up.
        for _ in 0..12 {
            state.tick(240);
        }
        assert_eq!(incidents(&state).len(), 1);
        assert!(incidents(&state)[0].timeline.len() <= MAX_TIMELINE);
        state.hire_zoned_keeper();
        run_until(&mut state, 24 * 60, |s| {
            incidents(s)[0].phase == ContainmentState::Recovered
        });
    }

    #[test]
    fn dangerous_species_send_two_keepers() {
        let mut state = incident_park();
        assert!(state.place_habitat_rect(11, 8, 14, 11).ok);
        let elephants = state.habitats[1].id;
        assert!(state.build_path_stroke(&[10, 7, 15, 7], 1, "public").ok);
        assert!(state.upgrade_fence(elephants, "steel_mesh").ok);
        state.hire_zoned_keeper();
        assert!(state.adopt_group(elephants, "elephant", 1).ok);
        set_condition(&mut state, elephants, 1);
        run_until(&mut state, 61, |s| !incidents(s).is_empty());
        assert!(state.hire_mechanic().ok);
        run_until(&mut state, 24 * 60, |s| {
            incidents(s)[0].phase == ContainmentState::RecapturePending
        });
        assert_eq!(incidents(&state)[0].crew.len(), 2);
        run_until(&mut state, 24 * 60, |s| {
            incidents(s)[0].phase == ContainmentState::Recovered
        });
    }

    #[test]
    fn reloading_during_an_incident_replays_identically() {
        let mut state = incident_park();
        breach_now(&mut state);
        assert!(state.hire_mechanic().ok);
        run_until(&mut state, 12 * 60, |s| {
            incidents(s)[0].phase == ContainmentState::RecapturePending
        });
        let mut game = ZooGame::with_state(state);
        let document = game.save_json();
        let mut reloaded = ZooGame::new();
        let loaded: serde_json::Value =
            serde_json::from_str(&reloaded.load_save(&document)).unwrap();
        assert_eq!(loaded["ok"], true, "{loaded}");
        for _ in 0..8 {
            game.tick(60);
            reloaded.tick(60);
        }
        assert_eq!(
            game.state.containment, reloaded.state.containment,
            "same incident after reload"
        );
        assert_eq!(incidents(&game.state)[0].phase, ContainmentState::Recovered);
    }

    #[test]
    fn content_rejects_unbounded_containment_numbers() {
        let mut catalog: serde_json::Value =
            serde_json::from_str(crate::content::DEFAULT_DOCUMENT).unwrap();
        catalog["species"][0]["containment"]["fence_wear_percent_per_day"] = 60.into();
        let error = crate::content::Catalog::parse(&catalog.to_string()).unwrap_err();
        assert!(error.contains("fence_wear_percent_per_day"), "{error}");
        let mut catalog: serde_json::Value =
            serde_json::from_str(crate::content::DEFAULT_DOCUMENT).unwrap();
        catalog["balance"]["containment"]["closure_radius_tiles"] = 2.into();
        let error = crate::content::Catalog::parse(&catalog.to_string()).unwrap_err();
        assert!(error.contains("closure_radius_tiles"), "{error}");
    }
}
