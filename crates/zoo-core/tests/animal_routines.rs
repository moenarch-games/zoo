//! #107: animals feed, drink, rest in shelters, use enrichment and keep company on their own,
//! deterministically, with reserved finite places, gentle recoverable hunger and thirst, and
//! no remote benefit from anything they cannot reach.
use serde_json::Value;
use std::collections::BTreeMap;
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

fn habitat(game: &ZooGame, id: u64) -> Value {
    snapshot(game)["habitats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["id"] == id)
        .cloned()
        .unwrap()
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

fn part(habitat: &Value, key: &str) -> Value {
    habitat["welfare_parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|part| part["key"] == key)
        .cloned()
        .unwrap()
}

/// Advances `minutes` (a single tick covers at most 240).
fn advance(game: &mut ZooGame, mut minutes: u32) {
    while minutes > 0 {
        let step = minutes.min(240);
        game.tick(step);
        minutes -= step;
    }
}

fn adopt(game: &mut ZooGame, id: u32, species: &str, count: u32) {
    for _ in 0..count {
        ok(game.adopt(id, species.to_owned()));
    }
}

/// Two identical 5×5 habitats under the starter path (#1 at x 3..=7, #2 at x 9..=13, both
/// y 8..=12), each with a shelter, a log pile and a two-tile wading pool, staffed and fed.
fn furnished_pair() -> ZooGame {
    let mut game = ZooGame::new();
    ok(game.build_path_stroke(vec![1, 7, 15, 7], 1, "public".to_owned()));
    ok(game.place_habitat_rect(3, 8, 7, 12));
    ok(game.place_habitat_rect(9, 8, 13, 12));
    ok(game.hire_keeper());
    ok(game.create_work_zone(0, 0, 19, 13));
    ok(game.assign_keeper_zone(1, 1));
    // Two keepers keep both habitats clean, so nobody falls ill and rests it off (#109).
    ok(game.hire_keeper());
    ok(game.assign_keeper_zone(2, 1));
    ok(game.buy_animal_feed());
    ok(game.buy_animal_feed());
    for (id, x0) in [(1, 3), (2, 9)] {
        ok(game.place_habitat_object(id, "basic_shelter".to_owned(), x0 + 4, 12));
        ok(game.place_habitat_object(id, "log_pile".to_owned(), x0 + 3, 12));
        ok(game.paint_habitat_terrain(id, vec![x0, 11, x0, 12], "shallow_water".to_owned()));
    }
    game
}

/// One bare 5×5 habitat (#1 at x 3..=7, y 8..=12) with no water and no furniture, whose keeper
/// has no feed in the depot: its animals live on the station's starting food and trough alone.
fn bare(species: &str, count: u32) -> ZooGame {
    let mut game = ZooGame::new();
    ok(game.build_path_stroke(vec![1, 7, 15, 7], 1, "public".to_owned()));
    ok(game.place_habitat_rect(3, 8, 7, 12));
    staff(&mut game);
    adopt(&mut game, 1, species, count);
    game
}

fn staff(game: &mut ZooGame) {
    ok(game.hire_keeper());
    ok(game.create_work_zone(0, 0, 19, 13));
    ok(game.assign_keeper_zone(1, 1));
}

/// How many animal-minutes each activity took in habitat `id` over `minutes`.
fn routine(game: &mut ZooGame, id: u64, minutes: u32) -> BTreeMap<String, u32> {
    let mut seen = BTreeMap::new();
    for _ in 0..minutes {
        game.tick(1);
        for animal in animals_of(game, id) {
            *seen
                .entry(animal["activity"].as_str().unwrap().to_owned())
                .or_insert(0) += 1;
        }
    }
    seen
}

#[test]
fn two_species_keep_visibly_different_routines_in_the_same_layout() {
    let mut game = furnished_pair();
    adopt(&mut game, 1, "capybara", 3);
    adopt(&mut game, 2, "flamingo", 3);
    let mut capybaras = BTreeMap::new();
    let mut flamingos = BTreeMap::new();
    for _ in 0..(2 * 24 * 60) {
        game.tick(1);
        for animal in snapshot(&game)["animals"].as_array().unwrap() {
            let seen = if animal["habitat_id"] == 1 {
                &mut capybaras
            } else {
                &mut flamingos
            };
            *seen
                .entry(animal["activity"].as_str().unwrap().to_owned())
                .or_insert(0u32) += 1;
        }
    }
    for routine in [&capybaras, &flamingos] {
        for activity in ["eating", "drinking", "socialising", "walking"] {
            assert!(
                routine.get(activity).copied().unwrap_or(0) > 0,
                "{activity}: {routine:?}"
            );
        }
    }
    // Capybaras use the log pile; flamingos have no use for enrichment.
    assert!(
        capybaras.get("playing").copied().unwrap_or(0) > 0,
        "{capybaras:?}"
    );
    assert_eq!(flamingos.get("playing"), None, "{flamingos:?}");
    // Flamingos keep on the move and together; capybaras spend that time at the log pile.
    let share = |routine: &BTreeMap<String, u32>, key: &str| {
        f64::from(routine.get(key).copied().unwrap_or(0)) / f64::from(routine.values().sum::<u32>())
    };
    assert!(
        share(&flamingos, "socialising") > share(&capybaras, "socialising"),
        "{capybaras:?} vs {flamingos:?}"
    );
    assert!(
        share(&flamingos, "walking") > share(&capybaras, "walking"),
        "{capybaras:?} vs {flamingos:?}"
    );
}

/// Each species walks at its own pace (#112): on one stroll an animal takes a tile exactly once
/// every `minutes_per_tile`.
#[test]
fn each_species_walks_at_its_own_pace() {
    for (species, minutes_per_tile) in [("flamingo", 4), ("zebra", 6), ("capybara", 8)] {
        let mut game = bare(species, 3);
        let mut last_step = BTreeMap::new();
        let mut tiles = 0;
        let mut before = animals_of(&game, 1);
        for minute in 0..(12 * 60) {
            game.tick(1);
            let after = animals_of(&game, 1);
            for (was, now) in before.iter().zip(&after) {
                assert_eq!(now["minutes_per_tile"], minutes_per_tile, "{species}");
                let id = now["id"].as_u64().unwrap();
                if now["activity"] != "walking" || now["target"] != was["target"] {
                    last_step.remove(&id);
                } else if (&was["x"], &was["y"]) != (&now["x"], &now["y"])
                    && let Some(previous) = last_step.insert(id, minute)
                {
                    assert_eq!(minute - previous, minutes_per_tile, "{species}: {now}");
                    tiles += 1;
                }
            }
            before = after;
        }
        assert!(tiles > 0, "{species} never walked two tiles in a row");
    }
}

#[test]
fn animals_only_use_what_they_can_reach() {
    let mut game = ZooGame::new();
    ok(game.build_path_stroke(vec![1, 7, 15, 7], 1, "public".to_owned()));
    ok(game.place_habitat_rect(3, 8, 7, 12));
    // A two-step plateau in the middle: too high to climb, so its log pile is out of reach.
    ok(game.set_habitat_elevation(1, vec![5, 10], 2));
    ok(game.place_habitat_object(1, "log_pile".to_owned(), 5, 10));
    // A shelter on the plateau too: tired animals rest where they stand instead.
    ok(game.set_habitat_elevation(1, vec![6, 10], 2));
    ok(game.place_habitat_object(1, "basic_shelter".to_owned(), 6, 10));
    staff(&mut game);
    ok(game.buy_animal_feed());
    adopt(&mut game, 1, "capybara", 3);
    let seen = routine(&mut game, 1, 24 * 60);
    assert_eq!(seen.get("playing"), None, "{seen:?}");
    assert_eq!(seen.get("sheltering"), None, "{seen:?}");
    for animal in animals_of(&game, 1) {
        assert!(
            !(animal["x"] == 5 && animal["y"] == 10) && !(animal["x"] == 6 && animal["y"] == 10),
            "{animal} reached the plateau"
        );
    }

    // A ramp opens the plateau, and the same animals start to use both.
    ok(game.set_habitat_elevation(1, vec![5, 9, 6, 9], 1));
    let seen = routine(&mut game, 1, 24 * 60);
    assert!(seen.get("playing").copied().unwrap_or(0) > 0, "{seen:?}");
}

#[test]
fn places_are_reserved_up_to_their_capacity() {
    let mut game = bare("capybara", 6);
    for _ in 0..(24 * 60) {
        game.tick(1);
        let animals = animals_of(&game, 1);
        let at_station = animals
            .iter()
            .filter(|a| matches!(a["activity"].as_str(), Some("eating" | "going_to_eat")))
            .count();
        assert!(at_station <= 3, "{at_station} at three feeding places");
        let at_trough = animals
            .iter()
            .filter(|a| matches!(a["activity"].as_str(), Some("drinking" | "going_to_drink")))
            .count();
        assert!(at_trough <= 2, "{at_trough} at two trough places");
    }
}

/// Food and trough water fall only by what the animals eat and drink: one portion (or unit)
/// for every eating (or trough-drinking) step, never twice and never for nothing.
#[test]
fn food_and_trough_water_are_conserved_exactly() {
    let mut game = bare("capybara", 4);
    let mut eaten = 0;
    let mut drunk = 0;
    for _ in 0..(18 * 60) {
        let before = habitat(&game, 1);
        let animals_before = animals_of(&game, 1);
        game.tick(1);
        let after = habitat(&game, 1);
        let animals_after = animals_of(&game, 1);
        let relieved = |key: &str, activity: &str| {
            animals_before
                .iter()
                .zip(&animals_after)
                .filter(|(was, now)| {
                    was["activity"] == activity
                        && now[key].as_u64().unwrap() < was[key].as_u64().unwrap()
                })
                .count() as u64
        };
        let food_used = before["food"].as_u64().unwrap() - after["food"].as_u64().unwrap();
        let water_used = before["water"].as_u64().unwrap() - after["water"].as_u64().unwrap();
        // On a care-interval minute needs rise first, so a sated eater may not show relief.
        if !snapshot(&game)["minute_of_day"]
            .as_u64()
            .unwrap()
            .is_multiple_of(15)
        {
            assert_eq!(food_used, relieved("hunger", "eating"));
            assert_eq!(water_used, relieved("thirst", "drinking"));
        }
        eaten += food_used;
        drunk += water_used;
    }
    assert!(eaten > 0 && drunk > 0, "{eaten} portions, {drunk} units");
}

#[test]
fn going_without_is_gentle_explained_and_recovers() {
    let mut game = bare("capybara", 3);
    // Nobody delivers food or refills the trough: the stocks run out within two days.
    let mut waited = false;
    for _ in 0..(2 * 24 * 60) {
        game.tick(1);
        waited |= animals_of(&game, 1)
            .iter()
            .any(|animal| animal["activity"] == "seeking_food");
    }
    let view = habitat(&game, 1);
    assert_eq!(view["food"], 0);
    assert!(waited, "hungry animals visibly look for food");
    assert_eq!(animals_of(&game, 1).len(), 3, "nobody is removed");
    let food = part(&view, "food");
    assert!(food["score"].as_u64().unwrap() < 100, "{food}");
    assert!(
        food["detail"].as_str().unwrap().contains("hungry")
            && food["detail"].as_str().unwrap().contains("empty"),
        "{food}"
    );
    let hungry = animals_of(&game, 1);
    assert!(
        hungry
            .iter()
            .all(|animal| animal["hunger"].as_u64().unwrap() <= 100)
    );
    let status = view["care_status"].as_str().unwrap();
    assert!(status.contains("feeding station is empty"), "{status}");
    let low = part(&view, "food")["score"].as_u64().unwrap();

    // Feed for the keeper and a trough refill: everyone eats, drinks and recovers. A long
    // shortage may have upset some tummies (#109), so a vet with medicine is on hand too.
    ok(game.buy_animal_feed());
    ok(game.refill_water(1));
    ok(game.hire_vet());
    ok(game.buy_medicine());
    advance(&mut game, 12 * 60);
    let view = habitat(&game, 1);
    assert_eq!(part(&view, "food")["score"], 100, "{}", part(&view, "food"));
    assert!(low < 100);
    for animal in animals_of(&game, 1) {
        assert!(
            animal["hunger"].as_u64().unwrap() < 70,
            "{animal} recovered from hunger"
        );
    }
}

#[test]
fn reaching_water_tiles_needs_no_trough() {
    let mut game = bare("capybara", 2);
    ok(game.paint_habitat_terrain(1, vec![3, 12, 4, 12], "shallow_water".to_owned()));
    let trough = habitat(&game, 1)["water"].as_u64().unwrap();
    let seen = routine(&mut game, 1, 12 * 60);
    assert!(seen.get("drinking").copied().unwrap_or(0) > 0, "{seen:?}");
    assert_eq!(
        habitat(&game, 1)["water"].as_u64().unwrap(),
        trough,
        "they drink from the pool, not the trough"
    );
}

/// Removing what an animal is using, or reshaping its ground, sends it to choose again at once,
/// the same way every time.
#[test]
fn removals_and_edits_mid_activity_are_deterministic() {
    let run = || {
        let mut game = furnished_pair();
        adopt(&mut game, 1, "capybara", 3);
        let mut removed = false;
        for minute in 0..(24 * 60) {
            game.tick(1);
            if !removed
                && animals_of(&game, 1).iter().any(|animal| {
                    matches!(
                        animal["activity"].as_str(),
                        Some("playing" | "going_to_play")
                    )
                })
            {
                let log = habitat(&game, 1)["environment"]["objects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|object| object["key"] == "log_pile")
                    .unwrap()["id"]
                    .as_u64()
                    .unwrap() as u32;
                ok(game.remove_habitat_object(1, log));
                removed = true;
            }
            if minute == 900 {
                ok(game.paint_habitat_terrain(1, vec![3, 11, 3, 12], "grass".to_owned()));
            }
            for animal in animals_of(&game, 1) {
                assert!(animal["activity"] != "playing" || !removed, "{animal}");
            }
        }
        assert!(removed, "an animal used the log pile");
        game.save_json()
    };
    assert_eq!(run(), run());
}

/// A save made at any minute — mid-meal, mid-walk to a reserved place — reloads into a park
/// that runs on exactly like the uninterrupted one: no place is lost or doubled.
#[test]
fn save_and_reload_mid_activity_changes_nothing() {
    let start = || {
        let mut game = furnished_pair();
        adopt(&mut game, 1, "capybara", 3);
        adopt(&mut game, 2, "flamingo", 3);
        game
    };
    let mut uninterrupted = start();
    advance(&mut uninterrupted, 16 * 60);
    let mut checked = 0;
    for reload_at in [181, 437, 613, 788] {
        let mut game = start();
        advance(&mut game, reload_at);
        let mid = snapshot(&game)["animals"]
            .as_array()
            .unwrap()
            .iter()
            .any(|animal| !matches!(animal["activity"].as_str(), Some("walking" | "resting")));
        checked += usize::from(mid);
        let mut reloaded = ZooGame::new();
        ok(reloaded.load_save(&game.save_json()));
        advance(&mut reloaded, 16 * 60 - reload_at);
        assert_eq!(
            reloaded.save_json(),
            uninterrupted.save_json(),
            "reload at {reload_at}"
        );
    }
    assert!(checked > 0, "some reload happened mid-activity");
}

/// How the park is advanced (one minute at a time, or in larger frames) never changes what
/// the animals do: presentation speed has no say in the simulation.
#[test]
fn advancing_in_different_frame_sizes_gives_the_same_animals() {
    let start = || {
        let mut game = furnished_pair();
        adopt(&mut game, 1, "capybara", 3);
        game
    };
    let mut fine = start();
    for _ in 0..(10 * 60) {
        fine.tick(1);
    }
    let mut coarse = start();
    for _ in 0..20 {
        coarse.tick(30);
    }
    assert_eq!(fine.save_json(), coarse.save_json());
}

#[test]
fn routines_emit_stable_activity_events() {
    let mut game = furnished_pair();
    adopt(&mut game, 1, "capybara", 3);
    let mut kinds = std::collections::BTreeSet::new();
    for _ in 0..48 {
        game.tick(60);
        for event in json(&game.diagnostics_json())["events"].as_array().unwrap() {
            kinds.insert(event["kind"].as_str().unwrap().to_owned());
        }
    }
    for kind in [
        "animal_ate",
        "animal_drank",
        "animal_sheltered",
        "animal_used_enrichment",
        "animal_socialised",
    ] {
        assert!(kinds.contains(kind), "{kind}: {kinds:?}");
    }
}

const PROOF_PARK: &str = "tests/fixtures/animal-routines-park.json";

/// Whether any animal of habitat #1 is doing `activity`.
fn anyone(game: &ZooGame, activity: &str) -> bool {
    animals_of(game, 1)
        .iter()
        .any(|animal| animal["activity"] == activity)
}

/// The park the browser proof (apps/web/scripts/animal-routines-proof.mjs) opens: three
/// capybaras in a bare habitat whose keeper has had no feed in the depot, so the feeding
/// station has run empty and hungry animals wait at it. It must stay a current, loadable save;
/// rewrite it with `ZOO_WRITE_ANIMAL_ROUTINES_PARK=1`.
#[test]
fn the_animal_routines_proof_park_is_a_current_save() {
    if std::env::var_os("ZOO_WRITE_ANIMAL_ROUTINES_PARK").is_some() {
        let mut game = bare("capybara", 3);
        // Water stays on hand so the proof is about food alone.
        ok(game.paint_habitat_terrain(1, vec![3, 12, 4, 12], "shallow_water".to_owned()));
        let mut minutes = 0;
        while !(anyone(&game, "seeking_food")
            && part(&habitat(&game, 1), "food")["score"].as_u64() <= Some(85))
        {
            game.tick(1);
            minutes += 1;
            assert!(minutes < 3 * 24 * 60, "the station never ran empty");
        }
        let value = json(&game.save_json());
        std::fs::write(
            PROOF_PARK,
            serde_json::to_string_pretty(&value).unwrap() + "\n",
        )
        .unwrap();
    }
    let fixture = std::fs::read_to_string(PROOF_PARK).unwrap();
    let mut game = ZooGame::new();
    ok(game.load_save(&fixture));
    assert_eq!(json(&game.save_json()), json(&fixture));
    // The proof's journey: hungry animals wait at an empty station; feed for the depot sends
    // the keeper with a crate, they eat it, and the food part of welfare recovers.
    let view = habitat(&game, 1);
    assert_eq!(view["food"], 0);
    assert!(anyone(&game, "seeking_food"));
    assert!(part(&view, "food")["score"].as_u64().unwrap() < 100);
    assert!(
        animals_of(&game, 1)
            .iter()
            .all(|animal| animal["health"]["status"] != "unwell"),
        "nobody is ill yet"
    );
    ok(game.buy_animal_feed());
    let mut minutes = 0;
    while !anyone(&game, "eating") {
        game.tick(1);
        minutes += 1;
        assert!(minutes < 240, "nobody ate after the delivery");
    }
    while part(&habitat(&game, 1), "food")["score"] != 100 {
        game.tick(1);
        minutes += 1;
        assert!(minutes < 480, "the group did not recover");
    }
}
