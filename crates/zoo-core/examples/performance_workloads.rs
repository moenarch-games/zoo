//! `make perf`: the operating-park performance workloads (#123).
//!
//! For each named workload (default: all three) this builds the park, proves the authoritative
//! outcome is reproducible (repeated runs and a save/load midway give byte-identical saves)
//! and only then reports phase timings. Milliseconds are advisory and machine specific; the
//! work counters and collection high-water marks are deterministic.
//!
//! Usage: `cargo run --release -p zoo-core --example performance_workloads -- [names...]
//! [--minutes N] [--runs N]`

use std::time::Instant;

use serde_json::{Map, Value, json};
use zoo_core::ZooGame;
use zoo_core::workload::{WORKLOADS, spec};

/// Simulated minutes per `tick` call: the browser's largest single advance.
const STEP: u32 = 240;

struct Options {
    names: Vec<String>,
    minutes: u32,
    runs: usize,
}

fn options() -> Options {
    let mut names = Vec::new();
    let mut minutes = 24 * 60;
    let mut runs = 3;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut number = |flag: &str| -> u64 {
            args.next()
                .and_then(|value| value.parse().ok())
                .unwrap_or_else(|| panic!("{flag} needs a positive number"))
        };
        match arg.as_str() {
            "--minutes" => minutes = number("--minutes") as u32,
            "--runs" => runs = number("--runs").max(1) as usize,
            _ => names.push(arg),
        }
    }
    if names.is_empty() {
        names = WORKLOADS.iter().map(|spec| spec.name.to_owned()).collect();
    }
    Options {
        names,
        minutes: minutes.max(STEP).next_multiple_of(STEP),
        runs,
    }
}

fn build(name: &str) -> (ZooGame, u128) {
    let started = Instant::now();
    let game = ZooGame::workload(name).unwrap_or_else(|error| panic!("{error}"));
    (game, started.elapsed().as_nanos())
}

fn parse(json: &str) -> Value {
    serde_json::from_str(json).expect("zoo-core JSON")
}

/// Advances `minutes`, sampling collection sizes after every step; returns simulation time.
fn simulate(game: &mut ZooGame, minutes: u32, high_water: &mut Map<String, Value>) -> u128 {
    let mut elapsed = 0;
    for _ in 0..minutes / STEP {
        let started = Instant::now();
        game.tick(STEP);
        elapsed += started.elapsed().as_nanos();
        if let Value::Object(sizes) = parse(&game.collections_json()) {
            for (key, size) in sizes {
                let size = size.as_u64().unwrap_or(0);
                let entry = high_water.entry(key).or_insert(json!(0));
                *entry = json!(entry.as_u64().unwrap_or(0).max(size));
            }
        }
    }
    elapsed
}

fn timed<T>(run: impl FnOnce() -> T) -> (T, u128) {
    let started = Instant::now();
    let value = run();
    (value, started.elapsed().as_nanos())
}

fn median(values: &[u128]) -> u128 {
    let mut values = values.to_vec();
    values.sort_unstable();
    values[values.len() / 2]
}

fn measure(name: &str, options: &Options) -> Value {
    let spec = spec(name).unwrap_or_else(|| panic!("unknown workload {name}"));
    let mut build_ns = Vec::new();
    let mut simulate_ns = Vec::new();
    let mut high_water = Map::new();
    let mut outcome: Option<(String, String, String)> = None;
    let mut initial = None;

    for _ in 0..options.runs {
        let (mut game, built) = build(name);
        build_ns.push(built);
        initial.get_or_insert_with(|| parse(&game.collections_json()));
        simulate_ns.push(simulate(&mut game, options.minutes, &mut high_water));
        let result = (game.snapshot_json(), game.save_json(), game.work_json());
        match &outcome {
            Some(expected) => assert!(
                expected == &result,
                "{name}: repeated runs diverged; timings are not comparable"
            ),
            None => outcome = Some(result),
        }
    }
    let (snapshot, save, work) = outcome.expect("at least one run");

    // Saving midway and continuing from the loaded save reaches the same park.
    let (mut first, _) = build(name);
    simulate(&mut first, options.minutes / 2, &mut Map::new());
    let mut resumed = ZooGame::new();
    let loaded = parse(&resumed.load_save(&first.save_json()));
    assert_eq!(
        loaded["ok"],
        json!(true),
        "{name}: save did not load: {loaded}"
    );
    simulate(
        &mut resumed,
        options.minutes - options.minutes / 2,
        &mut Map::new(),
    );
    let resumed_equivalent = resumed.save_json() == save;

    // Presentation and persistence phases on the finished park.
    let (mut game, _) = build(name);
    simulate(&mut game, options.minutes, &mut Map::new());
    let (_, snapshot_ns) = timed(|| game.snapshot_json());
    let (_, save_ns) = timed(|| game.save_json());
    let (_, load_ns) = timed(|| ZooGame::new().load_save(&save));
    let (_, work_ns) = timed(|| game.work_json());

    let final_sizes = parse(&game.collections_json());
    let ms = |ns: u128| ns as f64 / 1e6;
    json!({
        "workload": name,
        "map": { "width": spec.width, "height": spec.height },
        "requested": {
            "habitats": spec.habitats,
            "animals": spec.animals,
            "staff": spec.staff(),
            "guests": spec.guests,
        },
        "simulatedMinutes": options.minutes,
        "runs": options.runs,
        "equivalence": {
            "repeatedRuns": "byte-identical snapshot, save and work counters",
            "saveLoadMidway": resumed_equivalent,
            "snapshotBytes": snapshot.len(),
            "saveBytes": save.len(),
        },
        "work": parse(&work),
        "collections": {
            "initial": initial,
            "highWater": high_water,
            "final": final_sizes,
        },
        "advisoryTimingsMs": {
            "build": ms(median(&build_ns)),
            "simulation": ms(median(&simulate_ns)),
            "simulationPerMinute": ms(median(&simulate_ns)) / f64::from(options.minutes),
            "snapshotSerialization": ms(snapshot_ns),
            "saveSerialization": ms(save_ns),
            "saveLoad": ms(load_ns),
            "workCounters": ms(work_ns),
        },
    })
}

fn main() {
    let options = options();
    let workloads: Vec<Value> = options
        .names
        .iter()
        .map(|name| measure(name, &options))
        .collect();
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "schemaVersion": 1,
            "suite": "zoo/operating-park-workloads",
            "revision": std::env::var("GITHUB_SHA").unwrap_or_else(|_| "local".to_owned()),
            "timing": "advisory-native-release; not a device frame-time claim (#248)",
            "workloads": workloads,
        }))
        .expect("report serialization")
    );
}
