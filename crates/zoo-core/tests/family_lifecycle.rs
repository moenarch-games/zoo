//! #110 (110a): animals are born, grow up through authored life stages and keep their parents;
//! breeding is on by default, gentle and capacity-safe, stopped by a per-habitat birth control,
//! and every birth happens exactly once whether or not the park is saved and reloaded.
use serde_json::Value;
use zoo_core::ZooGame;

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn ok(result: String) -> Value {
    let value = json(&result);
    assert_eq!(value["ok"], true, "{value}");
    value
}

fn snapshot(game: &ZooGame) -> Value {
    json(&game.snapshot_json())
}

fn animals_of(game: &ZooGame, habitat_id: u64) -> Vec<Value> {
    snapshot(game)["animals"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|animal| animal["habitat_id"] == habitat_id)
        .cloned()
        .collect()
}

fn animal(game: &ZooGame, id: u64) -> Value {
    snapshot(game)["animals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|animal| animal["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("animal {id} is gone"))
}

fn habitat(game: &ZooGame, id: u64) -> Value {
    snapshot(game)["habitats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|habitat| habitat["id"] == id)
        .cloned()
        .unwrap()
}

fn clock(game: &ZooGame) -> Value {
    json(&game.diagnostics_json())["clock"].clone()
}

fn day(game: &ZooGame) -> u64 {
    clock(game)["day"].as_u64().unwrap()
}

/// Advances `minutes` (a single tick covers at most 240).
fn advance(game: &mut ZooGame, mut minutes: u32) {
    while minutes > 0 {
        let step = minutes.min(240);
        game.tick(step);
        minutes -= step;
    }
}

/// Runs whole minutes until the next dawn has passed.
/// Runs to one minute past the next dawn and returns the dawn's domain events.
fn next_dawn(game: &mut ZooGame) -> Vec<(String, u64)> {
    let minute = clock(game)["minute_of_day"].as_u64().unwrap() as u32;
    advance(game, 24 * 60 - 1 - minute);
    let dawn = clock(game)["tick"].as_u64().unwrap() + 1;
    game.tick(1);
    json(&game.diagnostics_json())["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["tick"] == dawn)
        .filter_map(|event| {
            Some((
                event["kind"].as_str()?.to_owned(),
                event["entity_id"].as_u64()?,
            ))
        })
        .collect()
}

fn of(events: &[(String, u64)], kind: &str) -> Vec<u64> {
    events
        .iter()
        .filter(|(event, _)| event == kind)
        .map(|(_, id)| *id)
        .collect()
}

/// A furnished, staffed and fed 5×5 capybara habitat (#1 at x 3..=7, y 8..=12, capacity 8)
/// with five adults: four males (#1–#4) and one female (#5).
fn family_park() -> ZooGame {
    let mut game = ZooGame::new();
    ok(game.build_path_stroke(vec![1, 7, 15, 7], 1, "public".to_owned()));
    ok(game.place_habitat_rect(3, 8, 7, 12));
    ok(game.hire_keeper());
    ok(game.create_work_zone(0, 0, 19, 13));
    ok(game.assign_keeper_zone(1, 1));
    ok(game.hire_keeper());
    ok(game.assign_keeper_zone(2, 1));
    ok(game.buy_animal_feed());
    ok(game.buy_animal_feed());
    ok(game.buy_animal_feed());
    ok(game.buy_animal_feed());
    ok(game.place_habitat_object(1, "basic_shelter".to_owned(), 7, 12));
    ok(game.place_habitat_object(1, "log_pile".to_owned(), 6, 12));
    ok(game.paint_habitat_terrain(1, vec![3, 11, 3, 12], "shallow_water".to_owned()));
    ok(game.paint_habitat_terrain(1, vec![4, 12, 4, 12], "deep_water".to_owned()));
    ok(game.adopt_group(1, "capybara".to_owned(), 5));
    let sexes: Vec<Value> = animals_of(&game, 1)
        .iter()
        .map(|animal| animal["sex"].clone())
        .collect();
    assert_eq!(
        sexes,
        ["male", "male", "male", "male", "female"],
        "the herd the tests rely on: one mother, the lowest-ID male fathers"
    );
    game
}

const MOTHER: u64 = 5;
const FATHER: u64 = 1;
const BABY: u64 = 6;

#[test]
fn adopted_animals_are_adults_and_a_content_pair_raises_a_baby() {
    let mut game = family_park();
    let mother = animal(&game, MOTHER);
    assert_eq!(mother["life_stage"], "adult");
    // Capybaras: baby 3 days, juvenile 5, so an adopted adult is 8 days old.
    assert_eq!(mother["age_days"], 8);
    assert_eq!(mother["family"]["next_stage"], "senior");
    assert_eq!(mother["family"]["can_breed"], true, "{mother}");
    assert_eq!(mother["family"]["breeding"], "Can conceive at dawn");
    assert_eq!(
        animal(&game, FATHER)["family"]["breeding"],
        "Can father young"
    );

    // She conceives at the next dawn with the only male, and is due after 4 days.
    let dawn = next_dawn(&mut game);
    let conceived = day(&game);
    assert_eq!(of(&dawn, "animal_conceived"), [MOTHER]);
    let pregnancy = animal(&game, MOTHER)["family"]["pregnancy"].clone();
    assert_eq!(pregnancy["father"]["id"], FATHER);
    assert_eq!(pregnancy["conceived_day"], conceived);
    assert_eq!(pregnancy["due_day"], conceived + 4);
    assert_eq!(pregnancy["progress"], 0);
    assert_eq!(habitat(&game, 1)["expecting"], 1);

    advance(&mut game, 2 * 24 * 60);
    assert_eq!(animal(&game, MOTHER)["family"]["pregnancy"]["progress"], 50);
    let mut dawn = Vec::new();
    while day(&game) < conceived + 4 {
        dawn = next_dawn(&mut game);
    }
    // Born at dawn on the due day: the next stable ID, a default name, both parents.
    assert_eq!(of(&dawn, "animal_born"), [BABY]);
    let baby = animal(&game, BABY);
    assert_eq!(baby["life_stage"], "baby");
    assert_eq!(baby["age_days"], 0);
    assert_eq!(baby["family"]["mother"]["id"], MOTHER);
    assert_eq!(baby["family"]["father"]["id"], FATHER);
    assert_eq!(baby["family"]["breeding"], "Too young to breed");
    assert!(!baby["name"].as_str().unwrap().is_empty());
    let mother = animal(&game, MOTHER);
    assert!(mother["family"]["pregnancy"].is_null());
    assert_eq!(mother["family"]["offspring"][0]["id"], BABY);
    assert_eq!(animal(&game, FATHER)["family"]["offspring"][0]["id"], BABY);
    assert!(
        mother["family"]["breeding"]
            .as_str()
            .unwrap()
            .starts_with("Resting after a birth until day"),
        "{mother}"
    );

    // The baby grows: juvenile after 3 days, adult after 5 more.
    let birth_day = day(&game);
    while day(&game) < birth_day + 3 {
        dawn = next_dawn(&mut game);
    }
    assert_eq!(animal(&game, BABY)["life_stage"], "juvenile");
    assert_eq!(of(&dawn, "animal_grew"), [BABY]);
    while day(&game) < birth_day + 8 {
        next_dawn(&mut game);
    }
    assert_eq!(animal(&game, BABY)["life_stage"], "adult");
}

#[test]
fn birth_control_stops_new_conceptions_but_never_a_pregnancy() {
    let mut game = family_park();
    ok(game.set_habitat_birth_control(1, true));
    assert_eq!(habitat(&game, 1)["birth_control"], true);
    assert_eq!(
        animal(&game, MOTHER)["family"]["breeding"],
        "Birth control is on in this habitat"
    );
    advance(&mut game, 3 * 24 * 60);
    assert!(animal(&game, MOTHER)["family"]["pregnancy"].is_null());

    // Off: she conceives; on again mid-pregnancy: the baby is still born.
    ok(game.set_habitat_birth_control(1, false));
    next_dawn(&mut game);
    assert!(animal(&game, MOTHER)["family"]["pregnancy"].is_object());
    ok(game.set_habitat_birth_control(1, true));
    advance(&mut game, 5 * 24 * 60);
    assert_eq!(animals_of(&game, 1).len(), 6);
    advance(&mut game, 20 * 24 * 60);
    assert_eq!(animals_of(&game, 1).len(), 6, "no further births");
    let commands = json(&game.diagnostics_json())["commands"].clone();
    assert!(
        commands
            .as_array()
            .unwrap()
            .iter()
            .any(|command| command["kind"] == "set_habitat_birth_control"),
        "recorded for replay"
    );
}

#[test]
fn births_never_overcrowd_a_habitat() {
    let mut game = family_park();
    // Three more capybaras fill the habitat to its capacity of 8: nobody can conceive.
    ok(game.adopt_group(1, "capybara".to_owned(), 3));
    assert_eq!(habitat(&game, 1)["capacity"], 8);
    let females: Vec<u64> = animals_of(&game, 1)
        .iter()
        .filter(|animal| animal["sex"] == "female")
        .map(|animal| animal["id"].as_u64().unwrap())
        .collect();
    for id in &females {
        assert_eq!(
            animal(&game, *id)["family"]["breeding"],
            "No room for a baby in this habitat"
        );
    }
    advance(&mut game, 10 * 24 * 60);
    assert_eq!(animals_of(&game, 1).len(), 8);
    assert_eq!(habitat(&game, 1)["expecting"], 0);
}

#[test]
fn a_due_birth_waits_for_room_and_then_happens_once() {
    let mut game = family_park();
    next_dawn(&mut game);
    let due = animal(&game, MOTHER)["family"]["pregnancy"]["due_day"]
        .as_u64()
        .unwrap();
    // Filled to capacity after she conceived: the birth waits.
    ok(game.adopt_group(1, "capybara".to_owned(), 3));
    while day(&game) <= due + 1 {
        next_dawn(&mut game);
    }
    let waiting = animal(&game, MOTHER)["family"]["pregnancy"].clone();
    assert_eq!(waiting["waiting_for_room"], true, "{waiting}");
    assert_eq!(animals_of(&game, 1).len(), 8);
    // Rehoming one animal makes room: the baby is born at the next dawn, once.
    let other = animals_of(&game, 1)
        .iter()
        .map(|animal| animal["id"].as_u64().unwrap())
        .find(|id| *id != MOTHER && *id != FATHER)
        .unwrap();
    ok(game.rehome_animal(other as u32));
    let dawn = next_dawn(&mut game);
    assert_eq!(of(&dawn, "animal_born").len(), 1);
    assert_eq!(animals_of(&game, 1).len(), 8);
    assert!(animal(&game, MOTHER)["family"]["pregnancy"].is_null());
    advance(&mut game, 3 * 24 * 60);
    assert_eq!(animals_of(&game, 1).len(), 8);
}

#[test]
fn a_pair_whose_welfare_is_low_does_not_breed() {
    let mut game = ZooGame::new();
    ok(game.build_path_stroke(vec![1, 7, 15, 7], 1, "public".to_owned()));
    // A bare habitat: capybaras miss water, shelter and enrichment.
    ok(game.place_habitat_rect(3, 8, 7, 12));
    ok(game.hire_keeper());
    ok(game.create_work_zone(0, 0, 19, 13));
    ok(game.assign_keeper_zone(1, 1));
    ok(game.adopt_group(1, "capybara".to_owned(), 5));
    advance(&mut game, 12 * 60);
    let mother = animal(&game, MOTHER);
    assert!(
        mother["welfare"].as_u64().unwrap() < 75,
        "the layout is poor: {mother}"
    );
    assert!(
        mother["family"]["breeding"]
            .as_str()
            .unwrap()
            .starts_with("Welfare"),
        "{mother}"
    );
    advance(&mut game, 5 * 24 * 60);
    assert_eq!(animals_of(&game, 1).len(), 5);
}

/// Runs `days` from a fresh family park, optionally saving and reloading at each listed minute.
fn run(reload_at: &[u32], minutes: u32) -> String {
    let mut game = family_park();
    let mut elapsed = 0;
    for &at in reload_at {
        advance(&mut game, at - elapsed);
        elapsed = at;
        let saved = game.save_json();
        game = ZooGame::new();
        ok(game.load_save(&saved));
    }
    advance(&mut game, minutes - elapsed);
    game.save_json()
}

#[test]
fn a_reloaded_family_continues_exactly_like_an_uninterrupted_one() {
    let minutes = 14 * 24 * 60;
    let uninterrupted = run(&[], minutes);
    let view: Value = json(&uninterrupted);
    let animals: Vec<&Value> = view["park"]["habitats"][0]["animals"]
        .as_array()
        .unwrap()
        .iter()
        .collect();
    assert!(
        animals.iter().any(|animal| animal["mother"] == MOTHER),
        "a baby was born in the run"
    );
    // Reloads just before and after dawn, mid-pregnancy and on the due day.
    let dawn = 24 * 60;
    let reloads = [
        dawn - 1,
        dawn + 1,
        2 * dawn + 600,
        5 * dawn - 1,
        5 * dawn,
        5 * dawn + 1,
        9 * dawn + 77,
    ];
    assert_eq!(run(&reloads, minutes), uninterrupted);
}

const PROOF_PARK: &str = "tests/fixtures/family-lifecycle-park.json";

/// The park the browser proof (apps/web/scripts/family-lifecycle-proof.mjs) opens, at 23:45 on
/// day 8: habitat #1's capybara family (mother #5, father #1) has a three-day-old baby, #8,
/// that turns juvenile at dawn; in habitat #2, female #7 is due at dawn with male #6's baby.
fn proof_park() -> ZooGame {
    let mut game = family_park();
    ok(game.place_habitat_rect(9, 8, 13, 12));
    ok(game.place_habitat_object(2, "basic_shelter".to_owned(), 13, 12));
    ok(game.place_habitat_object(2, "log_pile".to_owned(), 12, 12));
    ok(game.paint_habitat_terrain(2, vec![9, 11, 9, 12], "shallow_water".to_owned()));
    ok(game.paint_habitat_terrain(2, vec![10, 12, 10, 12], "deep_water".to_owned()));
    while day(&game) < 4 {
        next_dawn(&mut game);
    }
    ok(game.adopt_group(2, "capybara".to_owned(), 2));
    let pair: Vec<Value> = animals_of(&game, 2)
        .iter()
        .map(|animal| animal["sex"].clone())
        .collect();
    assert_eq!(pair, ["male", "female"], "#6 and #7");
    while day(&game) < 8 {
        next_dawn(&mut game);
        ok(game.buy_animal_feed());
    }
    advance_to_late_evening(&mut game);
    game
}

/// Runs to 23:45 of the current day, minutes before the next dawn.
fn advance_to_late_evening(game: &mut ZooGame) {
    let minute = clock(game)["minute_of_day"].as_u64().unwrap() as u32;
    advance(game, 23 * 60 + 45 - minute);
}

/// Loads a browser-proof fixture and checks it is a current save. `ZOO_WRITE_FAMILY_PARK=1`
/// rewrites it from `build` first.
fn saved_proof_park(path: &str, build: fn() -> ZooGame) -> ZooGame {
    if std::env::var_os("ZOO_WRITE_FAMILY_PARK").is_some() {
        let value = json(&build().save_json());
        std::fs::write(path, serde_json::to_string_pretty(&value).unwrap() + "\n").unwrap();
    }
    let fixture = std::fs::read_to_string(path).unwrap();
    let mut game = ZooGame::new();
    ok(game.load_save(&fixture));
    assert_eq!(json(&game.save_json()), json(&fixture));
    game
}

#[test]
fn the_family_proof_park_is_a_current_save() {
    let mut game = saved_proof_park(PROOF_PARK, proof_park);
    // The proof's journey: at dawn #7 gives birth and #8 grows into a juvenile.
    let mother = animal(&game, 7);
    assert_eq!(mother["family"]["pregnancy"]["father"]["id"], 6);
    assert_eq!(mother["family"]["pregnancy"]["progress"], 75);
    assert_eq!(animal(&game, 8)["life_stage"], "baby");
    assert_eq!(animal(&game, 8)["family"]["mother"]["id"], MOTHER);
    let dawn = next_dawn(&mut game);
    assert_eq!(of(&dawn, "animal_born"), [9]);
    assert_eq!(of(&dawn, "animal_grew"), [8]);
    let baby = animal(&game, 9);
    assert_eq!(baby["habitat_id"], 2);
    assert_eq!(baby["family"]["mother"]["id"], 7);
    assert_eq!(baby["family"]["father"]["id"], 6);
    assert_eq!(animal(&game, 8)["life_stage"], "juvenile");
    ok(game.set_habitat_birth_control(2, true));
}

const ZEBRA_PARK: &str = "tests/fixtures/zebra-family-park.json";

/// The park the browser proof of the young zebra models (apps/web/scripts/young-zebras-proof.mjs)
/// opens, at 23:45 on day 9: at dawn, #5's baby #8 turns juvenile and #7, who arrived three days
/// after #5, gives birth to #9, so one habitat shows every age.
fn zebra_park() -> ZooGame {
    let mut game = ZooGame::new();
    ok(game.build_path_stroke(vec![1, 7, 15, 7], 1, "public".to_owned()));
    ok(game.place_habitat_rect(3, 8, 12, 12));
    ok(game.create_work_zone(0, 0, 19, 13));
    for keeper in 1..=2 {
        ok(game.hire_keeper());
        ok(game.assign_keeper_zone(keeper, 1));
    }
    for _ in 0..4 {
        ok(game.buy_animal_feed());
    }
    ok(game.place_habitat_object(1, "large_shelter".to_owned(), 12, 12));
    ok(game.place_habitat_object(1, "play_boulder".to_owned(), 10, 12));
    ok(game.paint_habitat_terrain(1, vec![3, 10, 3, 12], "shallow_water".to_owned()));
    ok(game.adopt_group(1, "zebra".to_owned(), 5));
    while day(&game) < 9 {
        next_dawn(&mut game);
        ok(game.buy_animal_feed());
        if day(&game) == 4 {
            ok(game.adopt_group(1, "zebra".to_owned(), 2));
        }
    }
    advance_to_late_evening(&mut game);
    game
}

#[test]
fn the_zebra_proof_park_is_a_current_save() {
    let mut game = saved_proof_park(ZEBRA_PARK, zebra_park);
    assert_eq!(animal(&game, 8)["life_stage"], "baby");
    let dawn = next_dawn(&mut game);
    assert_eq!(of(&dawn, "animal_born"), [9]);
    assert_eq!(of(&dawn, "animal_grew"), [8]);
    assert_eq!(animal(&game, 8)["life_stage"], "juvenile");
    assert_eq!(animal(&game, 9)["life_stage"], "baby");
}
