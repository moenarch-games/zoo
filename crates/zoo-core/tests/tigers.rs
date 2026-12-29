//! #138: tigers are the seventh species. They are available in the default catalog from the
//! start, solitary (a single tiger is a complete group), need steel mesh, space and two keepers
//! together for every in-habitat job (#136), and never share a habitat with another species.
use serde_json::{Value, json};
use zoo_core::ZooGame;

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn ok(result: String) -> Value {
    let value = parse(&result);
    assert_eq!(value["ok"], true, "{value}");
    value
}

fn rejected(result: String) -> Value {
    let value = parse(&result);
    assert_eq!(value["ok"], false, "{value}");
    value
}

fn view(game: &ZooGame) -> Value {
    parse(&game.snapshot_json())
}

fn habitat(game: &ZooGame, id: u64) -> Value {
    view(game)["habitats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|habitat| habitat["id"] == id)
        .unwrap()
        .clone()
}

fn animals(game: &ZooGame) -> usize {
    view(game)["animals"].as_array().unwrap().len()
}

/// A park with a path, habitat #1 (6×5) and habitat #2 (3×3), feed and `keepers` zone keepers.
fn park(keepers: u32) -> ZooGame {
    let mut game = ZooGame::new();
    for x in 2..=12 {
        ok(game.place_path(x, 7));
    }
    ok(game.place_habitat_rect(3, 8, 8, 12));
    ok(game.place_habitat_rect(10, 8, 12, 10));
    ok(game.create_work_zone(0, 0, 19, 13));
    for keeper_id in 1..=keepers {
        ok(game.hire_keeper());
        ok(game.assign_keeper_zone(keeper_id, 1));
    }
    for _ in 0..3 {
        ok(game.buy_animal_feed());
    }
    game
}

#[test]
fn tigers_are_offered_from_the_start_with_their_own_profile() {
    let game = ZooGame::new();
    let offer = view(&game)["species_catalog"]
        .as_array()
        .unwrap()
        .iter()
        .find(|offer| offer["key"] == "tiger")
        .cloned()
        .expect("the default catalog offers tigers");
    assert_eq!(offer["label"], "Tiger");
    // No research, unlock or scenario gate hides tigers in the default park.
    assert_eq!(offer["stock"], Value::Null);
    let content = parse(&game.content_json());
    let tiger = content["species"]
        .as_array()
        .unwrap()
        .iter()
        .find(|species| species["key"] == "tiger")
        .unwrap();
    assert_eq!(tiger["unlock_ref"], "available");
    assert_eq!(tiger["asset_ref"], "tiger");
    assert_eq!(tiger["minimum_social_group"], 1);
    assert_eq!(tiger["care"]["required_keepers"], 2);
    // A large carnivore: more space, a taller fence and higher upkeep than any herbivore
    // that lives in groups, but not a renamed one.
    for herbivore in ["capybara", "flamingo", "zebra", "penguin"] {
        let other = content["species"]
            .as_array()
            .unwrap()
            .iter()
            .find(|species| species["key"] == herbivore)
            .unwrap();
        assert!(tiger["space_per_animal"].as_u64() > other["space_per_animal"].as_u64());
        assert!(
            tiger["minimum_fence_height_cm"].as_u64() > other["minimum_fence_height_cm"].as_u64()
        );
        assert!(tiger["hourly_upkeep_cents"].as_u64() > other["hourly_upkeep_cents"].as_u64());
    }
    assert!(
        content["facts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|fact| fact["species"] == "tiger")
    );
}

#[test]
fn a_tiger_needs_steel_mesh_room_and_its_own_habitat() {
    let mut game = park(2);
    // The default wooden rail is too low.
    let refused = rejected(game.adopt(1, "tiger".to_owned()));
    assert!(
        refused["message"]
            .as_str()
            .unwrap()
            .starts_with("Tiger needs a fence at least 250 cm high"),
        "{refused}"
    );
    assert_eq!(animals(&game), 0);

    ok(game.upgrade_fence(1, "steel_mesh".to_owned()));
    ok(game.adopt(1, "tiger".to_owned()));
    let yard = habitat(&game, 1);
    assert_eq!(yard["species"], json!(["tiger"]));
    assert_eq!(yard["care_required_keepers"], 2);

    // Tigers share with no other species (an unprofiled pair).
    rejected(game.adopt(1, "zebra".to_owned()));
    ok(game.adopt(2, "zebra".to_owned()));
    ok(game.upgrade_fence(2, "steel_mesh".to_owned()));
    rejected(game.adopt(2, "tiger".to_owned()));
    let zebra = view(&game)["animals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|animal| animal["species"] == "zebra")
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    rejected(game.transfer_animal(zebra as u32, 1));

    // The small habitat holds three animals at most; a group of four never fits.
    let mut small = park(2);
    ok(small.upgrade_fence(2, "steel_mesh".to_owned()));
    rejected(small.adopt_group(2, "tiger".to_owned(), 4));
    assert_eq!(animals(&small), 0);
}

#[test]
fn a_single_tiger_is_a_complete_social_group() {
    let mut game = park(2);
    ok(game.upgrade_fence(1, "steel_mesh".to_owned()));
    ok(game.adopt(1, "tiger".to_owned()));
    let yard = habitat(&game, 1);
    let tiger = yard["residents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|resident| resident["species"] == "tiger")
        .unwrap();
    assert_eq!(tiger["animals"], 1);
    // It does not inherit a herbivore's group constraint.
    assert_eq!(tiger["social_score"], 100);
}

#[test]
fn every_tiger_job_needs_two_keepers_together() {
    // One zone keeper: the habitat explains the crew shortage and no job is ever begun alone.
    let mut lone = park(1);
    ok(lone.upgrade_fence(1, "steel_mesh".to_owned()));
    ok(lone.adopt(1, "tiger".to_owned()));
    assert_eq!(
        habitat(&lone, 1)["care_status"],
        "Dangerous animals: every job needs 2 keepers together, but only 1 works in zone #1"
    );
    for _ in 0..6 {
        lone.tick(60);
        for job in habitat(&lone, 1)["care_jobs"].as_array().unwrap() {
            assert!(job["keeper_ids"].as_array().unwrap().is_empty(), "{job}");
            assert_ne!(job["state"], "completed", "{job}");
        }
    }

    // Two zone keepers reserve each job together and complete it.
    let mut crew = park(2);
    ok(crew.upgrade_fence(1, "steel_mesh".to_owned()));
    ok(crew.adopt(1, "tiger".to_owned()));
    let mut completed = false;
    for _ in 0..12 {
        crew.tick(60);
        for job in habitat(&crew, 1)["care_jobs"].as_array().unwrap() {
            assert_eq!(job["required_keepers"], 2, "{job}");
            let keepers = job["keeper_ids"].as_array().unwrap().len();
            assert!(keepers == 0 || keepers == 2, "{job}");
            completed |= job["state"] == "completed";
        }
    }
    assert!(completed, "a two-keeper crew completed tiger care");
}

#[test]
fn a_tiger_park_saves_and_resumes_identically() {
    let mut game = park(2);
    ok(game.upgrade_fence(1, "steel_mesh".to_owned()));
    ok(game.adopt(1, "tiger".to_owned()));
    game.tick(90);
    let saved = game.save_json();
    let mut resumed = ZooGame::new();
    ok(resumed.load_save(&saved));
    assert_eq!(resumed.save_json(), saved, "load then save is lossless");
    for _ in 0..4 {
        game.tick(60);
        resumed.tick(60);
        // Construction undo history is session state (#92); the saved park is the authority.
        assert_eq!(resumed.save_json(), game.save_json());
    }
}

const PROOF_PARK: &str = "tests/fixtures/tiger-park.json";

/// The park the browser proof (apps/web/scripts/tiger-proof.mjs) opens: an empty staffed 6×5
/// steel-mesh yard (habitat #1) with a shelter and two zone keepers, paused at a fixed time. It
/// must stay a current, loadable save; rewrite it with `ZOO_WRITE_TIGER_PARK=1`.
#[test]
fn the_tiger_proof_park_is_a_current_save() {
    if std::env::var_os("ZOO_WRITE_TIGER_PARK").is_some() {
        let mut game = park(2);
        ok(game.upgrade_fence(1, "steel_mesh".to_owned()));
        ok(game.add_shelter(1));
        game.tick(30);
        let value = parse(&game.save_json());
        std::fs::write(
            PROOF_PARK,
            serde_json::to_string_pretty(&value).unwrap() + "\n",
        )
        .unwrap();
    }
    let fixture = std::fs::read_to_string(PROOF_PARK).unwrap();
    let mut game = ZooGame::new();
    ok(game.load_save(&fixture));
    assert_eq!(parse(&game.save_json()), parse(&fixture));
    // The browser adopts one tiger into habitat #1 and watches animal #1.
    let adopted = ok(game.adopt(1, "tiger".to_owned()));
    assert!(
        adopted["message"]
            .as_str()
            .unwrap()
            .starts_with("Tiger adopted into habitat #1"),
        "{adopted}"
    );
    let tiger = &view(&game)["animals"][0];
    assert_eq!(
        (tiger["id"].as_u64(), tiger["species"].as_str()),
        (Some(1), Some("tiger"))
    );
}
