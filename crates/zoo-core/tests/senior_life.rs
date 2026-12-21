//! #110 (110d): seniors live on in the default cozy game; the park's life rules can pause aging
//! and breeding, and only an explicit opt-in lets a senior pass peacefully, remembered by a
//! memorial. A challenge's life rules cannot be changed in play.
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

fn find_animal(game: &ZooGame, id: u64) -> Option<Value> {
    snapshot(game)["animals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|animal| animal["id"] == id)
        .cloned()
}

fn animal(game: &ZooGame, id: u64) -> Value {
    find_animal(game, id).unwrap_or_else(|| panic!("animal {id} is gone"))
}

fn clock(game: &ZooGame) -> Value {
    json(&game.diagnostics_json())["clock"].clone()
}

fn advance(game: &mut ZooGame, mut minutes: u32) {
    while minutes > 0 {
        let step = minutes.min(240);
        game.tick(step);
        minutes -= step;
    }
}

/// Runs to one minute past the next dawn and returns the dawn's domain events.
fn next_dawn(game: &mut ZooGame) -> Vec<(String, Option<u64>)> {
    let minute = clock(game)["minute_of_day"].as_u64().unwrap() as u32;
    advance(game, 24 * 60 - 1 - minute);
    let dawn = clock(game)["tick"].as_u64().unwrap() + 1;
    game.tick(1);
    json(&game.diagnostics_json())["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["tick"] == dawn)
        .map(|event| {
            (
                event["kind"].as_str().unwrap().to_owned(),
                event["entity_id"].as_u64(),
            )
        })
        .collect()
}

fn of(events: &[(String, Option<u64>)], kind: &str) -> Vec<u64> {
    events
        .iter()
        .filter(|(event, _)| event == kind)
        .filter_map(|(_, id)| *id)
        .collect()
}

/// A furnished, staffed and fed capybara habitat (#1) with five adults: four males (#1–#4)
/// and one female (#5). Capybaras turn senior at 48 days and, with natural passing on, may
/// pass at 68 (8 days to adulthood, 40 as an adult, 20 golden years).
fn family_park() -> ZooGame {
    let mut game = ZooGame::new();
    ok(game.build_path_stroke(vec![1, 7, 15, 7], 1, "public".to_owned()));
    ok(game.place_habitat_rect(3, 8, 7, 12));
    ok(game.hire_keeper());
    ok(game.create_work_zone(0, 0, 19, 13));
    ok(game.assign_keeper_zone(1, 1));
    ok(game.hire_keeper());
    ok(game.assign_keeper_zone(2, 1));
    for _ in 0..4 {
        ok(game.buy_animal_feed());
    }
    ok(game.place_habitat_object(1, "basic_shelter".to_owned(), 7, 12));
    ok(game.place_habitat_object(1, "log_pile".to_owned(), 6, 12));
    ok(game.paint_habitat_terrain(1, vec![3, 11, 3, 12], "shallow_water".to_owned()));
    ok(game.paint_habitat_terrain(1, vec![4, 12, 4, 12], "deep_water".to_owned()));
    ok(game.adopt_group(1, "capybara".to_owned(), 5));
    game
}

const ELDER: u64 = 1;
const ELDER_CHILD: u64 = 2;
const MOTHER: u64 = 5;
const PASSING_AGE: i64 = 68;

/// Rewrites the saved park so `ELDER` is `age` days old and the father of `ELDER_CHILD`.
fn with_elder(game: &ZooGame, age: i64) -> ZooGame {
    let mut save = json(&game.save_json());
    let today = save["park"]["day"].as_i64().unwrap();
    for animal in save["park"]["habitats"][0]["animals"]
        .as_array_mut()
        .unwrap()
    {
        if animal["id"] == ELDER {
            animal["born_day"] = (today - age).into();
        }
        if animal["id"] == ELDER_CHILD {
            animal["father"] = ELDER.into();
        }
    }
    let mut aged = ZooGame::new();
    ok(aged.load_save(&save.to_string()));
    aged
}

#[test]
fn by_default_seniors_live_on_with_their_family() {
    let mut game = with_elder(&family_park(), PASSING_AGE + 5);
    let life = &snapshot(&game)["life"];
    assert_eq!(
        life["rules"],
        serde_json::json!({"aging": true, "breeding": true, "natural_passing": false})
    );
    assert_eq!(life["editable"], true);
    assert_eq!(life["seniors"], 1);
    for _ in 0..3 {
        let dawn = next_dawn(&mut game);
        assert!(of(&dawn, "animal_passed").is_empty());
    }
    let elder = animal(&game, ELDER);
    assert_eq!(elder["life_stage"], "senior");
    assert_eq!(elder["age_days"], PASSING_AGE + 8);
    assert!(elder["family"]["next_stage"].is_null());
    assert_eq!(elder["family"]["breeding"], "Seniors no longer breed");
    assert_eq!(
        animal(&game, ELDER_CHILD)["family"]["father"]["name"],
        elder["name"]
    );
    assert_eq!(snapshot(&game)["life"]["memorials"], serde_json::json!([]));
}

#[test]
fn opt_in_natural_passing_is_peaceful_and_remembered() {
    let mut game = with_elder(&family_park(), PASSING_AGE - 2);
    ok(game.set_life_rule("natural_passing".to_owned(), true));
    let name = animal(&game, ELDER)["name"].clone();
    let dawn = next_dawn(&mut game);
    assert!(of(&dawn, "animal_passed").is_empty(), "golden years remain");
    let dawn = next_dawn(&mut game);
    assert_eq!(of(&dawn, "animal_passed"), [ELDER]);
    assert!(find_animal(&game, ELDER).is_none());
    let view = snapshot(&game);
    let memorial = &view["life"]["memorials"][0];
    assert_eq!(memorial["animal_id"], ELDER);
    assert_eq!(memorial["name"], name);
    assert_eq!(memorial["species"], "capybara");
    assert_eq!(memorial["age_days"], PASSING_AGE);
    assert_eq!(memorial["passed_day"], view["day"]);
    assert_eq!(memorial["habitat_id"], 1);
    let father = &animal(&game, ELDER_CHILD)["family"]["father"];
    assert_eq!(father["name"], name, "relatives still name it");
    assert_eq!(father["remembered"], true);
    assert!(father["life_stage"].is_null());
    assert_eq!(view["animals"].as_array().unwrap().len(), 4);
    // Saved and reloaded, the memorial stays and nothing passes twice.
    let mut again = ZooGame::new();
    ok(again.load_save(&game.save_json()));
    assert_eq!(again.save_json(), game.save_json());
    let dawn = next_dawn(&mut again);
    assert!(of(&dawn, "animal_passed").is_empty());
    assert_eq!(
        snapshot(&again)["life"]["memorials"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn paused_aging_holds_every_age_until_it_resumes() {
    // The elder is one day from turning senior.
    let mut game = with_elder(&family_park(), 47);
    ok(game.set_life_rule("aging".to_owned(), false));
    assert!(animal(&game, ELDER)["family"]["next_stage"].is_null());
    for _ in 0..3 {
        let dawn = next_dawn(&mut game);
        assert!(of(&dawn, "animal_grew").is_empty());
    }
    let elder = animal(&game, ELDER);
    assert_eq!(elder["age_days"], 47);
    assert_eq!(elder["life_stage"], "adult");
    ok(game.set_life_rule("aging".to_owned(), true));
    let resumed = animal(&game, ELDER);
    assert_eq!(resumed["family"]["next_stage"], "senior");
    assert_eq!(
        resumed["family"]["next_stage_day"],
        snapshot(&game)["day"].as_i64().unwrap() + 1
    );
    let dawn = next_dawn(&mut game);
    assert_eq!(of(&dawn, "animal_grew"), [ELDER]);
    assert_eq!(animal(&game, ELDER)["life_stage"], "senior");
    assert_eq!(animal(&game, ELDER)["age_days"], 48);
}

#[test]
fn paused_breeding_stops_conceptions_but_never_a_pregnancy() {
    let mut game = family_park();
    ok(game.set_life_rule("breeding".to_owned(), false));
    assert_eq!(
        animal(&game, MOTHER)["family"]["breeding"],
        "Breeding is paused in this park"
    );
    for _ in 0..2 {
        next_dawn(&mut game);
    }
    assert!(animal(&game, MOTHER)["family"]["pregnancy"].is_null());
    ok(game.set_life_rule("breeding".to_owned(), true));
    let dawn = next_dawn(&mut game);
    assert_eq!(of(&dawn, "animal_conceived"), [MOTHER]);
    ok(game.set_life_rule("breeding".to_owned(), false));
    advance(&mut game, 5 * 24 * 60);
    assert_eq!(
        snapshot(&game)["animals"].as_array().unwrap().len(),
        6,
        "the baby already on the way is born"
    );
}

#[test]
fn a_challenge_keeps_its_life_rules() {
    let mut game = ZooGame::new();
    ok(game.start_scenario("recovery"));
    let result = json(&game.set_life_rule("natural_passing".to_owned(), true));
    assert_eq!(result["ok"], false, "{result}");
    let life = &snapshot(&game)["life"];
    assert_eq!(life["editable"], false);
    assert_eq!(life["rules"]["natural_passing"], false);
    let mut ordinary = ZooGame::new();
    let unknown = json(&ordinary.set_life_rule("immortality".to_owned(), true));
    assert_eq!(unknown["ok"], false);
    ok(ordinary.set_life_rule("aging".to_owned(), true));
}

fn run(reload_at: &[u32], minutes: u32) -> String {
    let mut game = with_elder(&family_park(), PASSING_AGE - 3);
    ok(game.set_life_rule("natural_passing".to_owned(), true));
    ok(game.set_life_rule("aging".to_owned(), false));
    let mut elapsed = 0;
    for &at in reload_at {
        advance(&mut game, at - elapsed);
        elapsed = at;
        if at == 2 * 24 * 60 {
            ok(game.set_life_rule("aging".to_owned(), true));
        }
        let saved = game.save_json();
        game = ZooGame::new();
        ok(game.load_save(&saved));
    }
    advance(&mut game, minutes - elapsed);
    game.save_json()
}

#[test]
fn a_reloaded_park_ages_and_remembers_exactly_like_an_uninterrupted_one() {
    let dawn = 24 * 60;
    let minutes = 8 * dawn;
    let reference = run(&[2 * dawn], minutes);
    let saved = json(&reference);
    assert_eq!(
        saved["park"]["memorials"].as_array().unwrap().len(),
        1,
        "the elder passed in the run"
    );
    let reloads = [dawn - 1, dawn + 1, 2 * dawn, 4 * dawn - 1, 5 * dawn + 3];
    assert_eq!(run(&reloads, minutes), reference);
}
