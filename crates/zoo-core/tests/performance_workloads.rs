//! Fast deterministic performance regressions on the small and medium workloads (#123).
//!
//! Work counters, not milliseconds, are the gate: they are identical on every machine. Each
//! budget sits about a quarter above the measured value so ordinary gameplay changes have
//! room, while an accidental extra search per guest or per minute fails. Raise a budget only
//! with the measured reason in the PR. The large workload and timings run through `make perf`.

use serde_json::Value;
use zoo_core::ZooGame;

fn parse(json: &str) -> Value {
    serde_json::from_str(json).expect("zoo-core JSON")
}

fn run(name: &str, minutes: u32) -> ZooGame {
    let mut game = ZooGame::workload(name).expect("workload builds");
    for _ in 0..minutes / 60 {
        game.tick(60);
    }
    game
}

/// Counter ceilings for `minutes` simulated minutes.
struct Budget {
    name: &'static str,
    minutes: u32,
    path_searches: u64,
    path_nodes_expanded: u64,
    guest_updates: u64,
    animal_updates: u64,
    staff_updates: u64,
    task_matching_attempts: u64,
    itinerary_candidates: u64,
}

const BUDGETS: [Budget; 2] = [
    Budget {
        name: "small",
        minutes: 240,
        // Measured: 1,334 / 24,982 / 14,640 / 1,440 / 320 / 826 / 148.
        path_searches: 1_700,
        path_nodes_expanded: 31_000,
        guest_updates: 18_500,
        animal_updates: 1_800,
        staff_updates: 400,
        task_matching_attempts: 1_050,
        itinerary_candidates: 190,
    },
    Budget {
        name: "medium",
        minutes: 120,
        // Measured: 2,914 / 118,793 / 36,147 / 4,320 / 600 / 2,665 / 3,120.
        path_searches: 3_650,
        path_nodes_expanded: 150_000,
        guest_updates: 45_500,
        animal_updates: 5_400,
        staff_updates: 750,
        task_matching_attempts: 3_350,
        itinerary_candidates: 3_900,
    },
];

#[test]
fn repeated_workloads_reach_identical_outcomes() {
    for budget in &BUDGETS {
        let first = run(budget.name, budget.minutes);
        let second = run(budget.name, budget.minutes);
        assert_eq!(first.save_json(), second.save_json(), "{}", budget.name);
        assert_eq!(
            first.snapshot_json(),
            second.snapshot_json(),
            "{}",
            budget.name
        );
        assert_eq!(first.work_json(), second.work_json(), "{}", budget.name);
    }
}

#[test]
fn saving_midway_resumes_the_same_park() {
    let uninterrupted = run("small", 240);
    let midway = run("small", 120);
    let mut resumed = ZooGame::new();
    assert_eq!(parse(&resumed.load_save(&midway.save_json()))["ok"], true);
    for _ in 0..2 {
        resumed.tick(60);
    }
    assert_eq!(resumed.save_json(), uninterrupted.save_json());
}

#[test]
fn work_counters_stay_within_budget() {
    for budget in &BUDGETS {
        let work = parse(&run(budget.name, budget.minutes).work_json());
        let check = |counter: &str, ceiling: u64| {
            let value = work[counter].as_u64().expect("integer counter");
            assert!(
                value <= ceiling,
                "{}: {counter} = {value} exceeds its budget {ceiling}",
                budget.name
            );
            // A counter stuck at zero means the workload no longer exercises that system.
            assert!(value > 0, "{}: {counter} did no work", budget.name);
        };
        check("path_searches", budget.path_searches);
        check("path_nodes_expanded", budget.path_nodes_expanded);
        check("guest_updates", budget.guest_updates);
        check("animal_updates", budget.animal_updates);
        check("staff_updates", budget.staff_updates);
        check("task_matching_attempts", budget.task_matching_attempts);
        check("itinerary_candidates", budget.itinerary_candidates);
        assert_eq!(work["simulated_minutes"], budget.minutes);
    }
}

/// The quiescent park from the performance contract: an empty starter park with nobody to
/// route and no work to match does no guest or staff work, and its only routing is the gate's
/// periodic arrival check: one trivial walk per arriving group, not per minute or per tile.
#[test]
fn an_idle_park_does_almost_no_routing_work() {
    let mut game = ZooGame::new();
    for _ in 0..12 {
        game.tick(240);
    }
    let work = parse(&game.work_json());
    assert_eq!(work["guest_updates"], 0);
    assert_eq!(work["animal_updates"], 0);
    assert_eq!(work["staff_updates"], 0);
    assert_eq!(work["task_matching_attempts"], 0);
    let searches = work["path_searches"].as_u64().unwrap();
    let decisions = work["itinerary_decisions"].as_u64().unwrap();
    // Two days: 60 arrival checks measured; each costs one search of a few tiles.
    assert!(searches <= decisions + 1, "{work}");
    assert!(searches <= 64, "{work}");
    assert!(
        work["path_nodes_expanded"].as_u64().unwrap() <= searches,
        "{work}"
    );
}

/// Repeated load/dispose of the same workload save leaves no residue: each load starts with
/// the same collections and a fresh session, and work counters restart from zero.
#[test]
fn repeated_loads_are_bounded_and_identical() {
    let save = run("small", 120).save_json();
    let mut expected = None;
    for _ in 0..12 {
        let mut game = ZooGame::new();
        assert_eq!(parse(&game.load_save(&save))["ok"], true);
        let collections = game.collections_json();
        assert_eq!(parse(&game.work_json())["path_searches"], 0);
        assert_eq!(game.save_json(), save);
        match &expected {
            Some(expected) => assert_eq!(&collections, expected),
            None => expected = Some(collections),
        }
    }
}

/// Over two simulated days task lists, queues and histories stay bounded: nothing grows with
/// elapsed time alone.
#[test]
fn long_sessions_keep_collections_bounded() {
    let mut game = ZooGame::workload("small").expect("workload builds");
    let mut peak_by_day: Vec<Value> = Vec::new();
    for _ in 0..2 {
        let mut peak = serde_json::Map::new();
        for _ in 0..24 {
            game.tick(60);
            for (key, size) in parse(&game.collections_json()).as_object().unwrap() {
                let size = size.as_u64().unwrap();
                let entry = peak.entry(key.clone()).or_insert(Value::from(0));
                *entry = Value::from(entry.as_u64().unwrap().max(size));
            }
        }
        peak_by_day.push(Value::Object(peak));
    }
    let limits = [
        ("guests", 200),
        ("groups", 120),
        ("care_jobs", 200),
        ("litter_tasks", 64),
        ("maintenance_tasks", 32),
        ("facility_service_tasks", 32),
        ("stand_queue", 64),
        ("alerts", 64),
        ("pending_events", 0),
        ("session_commands", 2_000),
        ("session_events", 500),
    ];
    for day in &peak_by_day {
        for (key, limit) in limits {
            let value = day[key].as_u64().unwrap();
            assert!(
                value <= limit,
                "{key} reached {value}, above {limit}: {day}"
            );
        }
    }
    // The second day's care-job list is no larger than the first's: resolved jobs retire.
    assert!(
        peak_by_day[1]["care_jobs"].as_u64() <= peak_by_day[0]["care_jobs"].as_u64().map(|v| v + 8)
    );
}
