//! Reproducible operating-park workloads for performance measurement (#123).
//!
//! Each workload is an ordinary validated scenario built through the live setup rules (paths,
//! habitats, service gates, work zones, staff, animals, stands, worn and broken stands), plus a
//! crowd admitted through the real gate one group at a time. Nothing is injected around the
//! simulation rules, so the same authoritative invariants, saves and snapshots apply. The
//! workloads are measurement fixtures, not supported-capacity claims: the `large` park is an
//! attempted stress target whose real-device limits #248 owns.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::content::Catalog;
use crate::scenario::{MAX_MAP_DIMENSION, Scenario};
use crate::{GameState, content};

/// Gap between vertical service streets: a 5-wide habitat, its east fence and one free column.
const STREET_SPACING: u32 = 8;
/// Habitats are 5×5 tiles with their service gate on the street side.
const HABITAT_SIDE: u32 = 5;
/// One free row between stacked habitats.
const HABITAT_PITCH: u32 = HABITAT_SIDE + 1;
/// Group arrivals attempted per wanted guest before the crowd counts as the park's maximum.
const ARRIVAL_ATTEMPTS_PER_GUEST: u32 = 4;
/// Species stocked in rotation; none needs a utility plant.
const SPECIES: [&str; 3] = ["capybara", "zebra", "flamingo"];

/// The dimensions of one named workload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkloadSpec {
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
    pub habitats: u32,
    pub animals: u32,
    pub keepers: u32,
    pub janitors: u32,
    pub mechanics: u32,
    pub guests: u32,
}

impl WorkloadSpec {
    pub fn staff(&self) -> u32 {
        self.keepers + self.janitors + self.mechanics
    }
}

/// `small` and `medium` are the fast regression workloads in required CI; `large` attempts the
/// proposed 1,000 guests / 200 animals / 50 staff on the largest map the park format allows
/// (64×64 rather than the proposed 128×128) and runs only through `make perf`.
pub const WORKLOADS: [WorkloadSpec; 3] = [
    WorkloadSpec {
        name: "small",
        width: 24,
        height: 20,
        habitats: 4,
        animals: 12,
        keepers: 2,
        janitors: 1,
        mechanics: 1,
        guests: 60,
    },
    WorkloadSpec {
        name: "medium",
        width: 40,
        height: 40,
        habitats: 24,
        animals: 72,
        keepers: 8,
        janitors: 4,
        mechanics: 3,
        guests: 300,
    },
    WorkloadSpec {
        name: "large",
        width: MAX_MAP_DIMENSION,
        height: MAX_MAP_DIMENSION,
        habitats: 67,
        animals: 200,
        keepers: 30,
        janitors: 12,
        mechanics: 8,
        guests: 1_000,
    },
];

pub fn spec(name: &str) -> Option<WorkloadSpec> {
    WORKLOADS.into_iter().find(|spec| spec.name == name)
}

/// The workload's scenario document: the same `zoo-scenario` format as the built-in parks.
pub(crate) fn scenario_document(spec: &WorkloadSpec) -> Value {
    let (width, height) = (spec.width, spec.height);
    let main_y = height / 2;
    let point = |x: u32, y: u32| json!({ "x": x, "y": y });
    let mut setup =
        vec![json!({ "kind": "path", "from": point(1, main_y), "to": point(width - 2, main_y) })];

    // Vertical service streets with habitats on their east side, above and below the main path.
    let streets: Vec<u32> = (0..)
        .map(|i| 4 + i * STREET_SPACING)
        .take_while(|x| x + HABITAT_SIDE < width)
        .collect();
    let mut habitat_origins = Vec::new();
    for &x in &streets {
        setup.push(json!({ "kind": "path", "from": point(x, 1), "to": point(x, height - 2) }));
        let above = (0..)
            .map(|i| 1 + i * HABITAT_PITCH)
            .take_while(|y| y + HABITAT_SIDE < main_y);
        let below = (0..)
            .map(|i| main_y + 2 + i * HABITAT_PITCH)
            .take_while(|y| y + HABITAT_SIDE < height);
        habitat_origins.extend(above.chain(below).map(|y| (x + 1, y)));
    }
    assert!(
        habitat_origins.len() >= spec.habitats as usize,
        "{} workload fits only {} habitats",
        spec.name,
        habitat_origins.len()
    );
    habitat_origins.truncate(spec.habitats as usize);

    for (index, &(x, y)) in habitat_origins.iter().enumerate() {
        let id = index as u32 + 1;
        setup.push(json!({
            "kind": "habitat",
            "from": point(x, y),
            "to": point(x + HABITAT_SIDE - 1, y + HABITAT_SIDE - 1),
        }));
        setup.push(json!({
            "kind": "service_gate", "habitat": id, "x": x, "y": y + HABITAT_SIDE / 2, "side": "west",
        }));
    }
    // Stands line the main path between streets: food, drink, toilet and bin in rotation.
    let facilities = ["food", "drink", "toilet", "bin"];
    let mut stands = 0_u32;
    for &x in &streets {
        for (offset, y) in [
            (2, main_y - 1),
            (2, main_y + 1),
            (4, main_y - 1),
            (4, main_y + 1),
        ] {
            if x + offset >= width - 1 {
                continue;
            }
            let facility = facilities[stands as usize % facilities.len()];
            setup.push(
                json!({ "kind": "concession", "x": x + offset, "y": y, "facility": facility }),
            );
            stands += 1;
        }
    }
    // Failures to repair: every fifth stand starts broken, every seventh worn.
    for id in 1..=stands {
        let condition = if id % 5 == 0 {
            Some(0)
        } else if id % 7 == 0 {
            Some(30)
        } else {
            None
        };
        if let Some(condition) = condition {
            setup.push(
                json!({ "kind": "concession_condition", "concession": id, "condition": condition }),
            );
        }
    }

    // One work zone per street, keepers spread across them.
    let zones = streets.len() as u32;
    for (index, &x) in streets.iter().enumerate() {
        let east = streets.get(index + 1).map_or(width - 1, |next| next - 1);
        setup.push(
            json!({ "kind": "work_zone", "from": point(x, 0), "to": point(east, height - 1) }),
        );
    }
    for keeper in 1..=spec.keepers {
        setup.push(json!({ "kind": "hire_keeper" }));
        setup.push(
            json!({ "kind": "assign_keeper", "keeper": keeper, "zone": (keeper - 1) % zones + 1 }),
        );
    }
    // Animals, once their habitats are staffed, spread evenly; the first habitats take the
    // remainder.
    let per_habitat = spec.animals / spec.habitats;
    let remainder = spec.animals % spec.habitats;
    for index in 0..spec.habitats {
        let count = per_habitat + u32::from(index < remainder);
        setup.push(json!({
            "kind": "adopt",
            "habitat": index + 1,
            "species": SPECIES[index as usize % SPECIES.len()],
            "count": count,
        }));
    }
    setup.extend((0..spec.janitors).map(|_| json!({ "kind": "hire_janitor" })));
    setup.extend((0..spec.mechanics).map(|_| json!({ "kind": "hire_mechanic" })));
    setup.push(json!({ "kind": "feed_crates", "crates": 200 }));

    json!({
        "format": "zoo-scenario",
        "id": format!("workload-{}", spec.name),
        "title": format!("Performance workload: {}", spec.name),
        "summary": "A generated operating park for repeatable performance measurement (#123).",
        "seed": 123,
        "map": { "width": width, "height": height },
        "entrance": point(0, main_y),
        "depot": point(2, main_y - 1),
        "starting_cash_cents": 500_000_000,
        "setup": setup,
        "tutorial": "none",
        "opening_focus": point(width / 2, main_y),
    })
}

/// Builds the named workload's park: the generated scenario plus its crowd admitted through the
/// gate. Deterministic: the same name always yields a byte-identical save.
pub(crate) fn build(name: &str) -> Result<GameState, String> {
    let spec = spec(name).ok_or_else(|| {
        let names: Vec<&str> = WORKLOADS.iter().map(|spec| spec.name).collect();
        format!(
            "unknown workload {name}; expected one of {}",
            names.join(", ")
        )
    })?;
    let document = scenario_document(&spec).to_string();
    let scenario = Scenario::parse(&document)?;
    let catalog = Arc::new(Catalog::parse(content::DEFAULT_DOCUMENT)?);
    let mut state = scenario.create(catalog)?;
    let mut attempts = spec.guests.saturating_mul(ARRIVAL_ATTEMPTS_PER_GUEST);
    while (state.guests.len() as u32) < spec.guests && attempts > 0 {
        state.try_spawn_group();
        attempts -= 1;
    }
    state.pending_events.clear();
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::{AlertCode, Subject};

    fn gate_alerts(state: &GameState) -> Vec<u32> {
        state
            .alerts
            .iter()
            .filter(|alert| alert.code == AlertCode::GateUnreachable)
            .filter_map(|alert| match alert.subject {
                Subject::Habitat(id) => Some(id),
                _ => None,
            })
            .collect()
    }

    fn unreachable_gates(state: &GameState) -> Vec<u32> {
        state
            .habitats
            .iter()
            .filter(|habitat| !state.service_gate_reachable(habitat))
            .map(|habitat| habitat.id)
            .collect()
    }

    #[test]
    fn workloads_build_the_requested_park() {
        for spec in &WORKLOADS[..2] {
            let state = build(spec.name).expect("workload builds");
            assert_eq!(state.habitats.len() as u32, spec.habitats, "{}", spec.name);
            let animals: usize = state.habitats.iter().map(|h| h.animals.len()).sum();
            assert_eq!(animals as u32, spec.animals, "{}", spec.name);
            let staff = state.keepers.len() + state.janitors.len() + state.mechanics.len();
            assert_eq!(staff as u32, spec.staff(), "{}", spec.name);
            assert!(state.guests.len() as u32 >= spec.guests, "{}", spec.name);
            assert!(state.save_violation().is_none(), "{}", spec.name);
        }
        assert!(build("huge").is_err());
    }

    /// The depot-flood gate check (#123's optimization) raises exactly the gates the per-gate
    /// path search finds unreachable, with every gate connected and with half the park cut off.
    #[test]
    fn gate_alerts_match_the_per_gate_search() {
        let mut state = build("medium").expect("workload builds");
        state.update_alerts();
        assert!(gate_alerts(&state).is_empty());
        assert!(unreachable_gates(&state).is_empty());

        // Cut the main path east of the first street: every later street loses the depot.
        let main_y = state.height / 2;
        assert!(state.bulldoze(8, main_y).ok);
        state.update_alerts();
        let mut raised = gate_alerts(&state);
        raised.sort_unstable();
        let unreachable = unreachable_gates(&state);
        assert!(!unreachable.is_empty());
        assert_eq!(raised, unreachable);
    }
}
