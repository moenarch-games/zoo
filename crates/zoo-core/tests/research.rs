//! #114: research in optional challenge scenarios. Projects cost money once, progress with park
//! time and achievements, survive saves, and unlock content that zoo-core enforces; ordinary
//! parks have no research and keep everything available.
use serde_json::Value;
use zoo_core::{ZooGame, scenario_catalog_json};

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn ok(result: String) -> Value {
    let value = json(&result);
    assert_eq!(value["ok"], true, "{value}");
    value
}

fn refused(result: String) -> String {
    let value = json(&result);
    assert_eq!(value["ok"], false, "{value}");
    value["message"].as_str().unwrap().to_owned()
}

fn challenge() -> ZooGame {
    let mut game = ZooGame::new();
    ok(game.start_scenario("recovery"));
    game
}

fn view(game: &ZooGame) -> Value {
    json(&game.snapshot_json())
}

fn cash(game: &ZooGame) -> i64 {
    view(game)["cash_cents"].as_i64().unwrap()
}

fn project(game: &ZooGame, id: &str) -> Value {
    view(game)["research"]["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|project| project["id"] == id)
        .unwrap()
        .clone()
}

fn offers(game: &ZooGame, list: &str) -> Vec<String> {
    view(game)[list]
        .as_array()
        .unwrap()
        .iter()
        .map(|offer| offer["key"].as_str().unwrap().to_owned())
        .collect()
}

fn elapsed(game: &ZooGame) -> u64 {
    let view = view(game);
    (view["day"].as_u64().unwrap() - 1) * 24 * 60 + view["minute_of_day"].as_u64().unwrap()
}

/// Plays until `id` completes and returns the park minute it completed at.
fn finish(game: &mut ZooGame, id: &str) -> u64 {
    for _ in 0..(7 * 24) {
        if project(game, id)["status"] == "completed" {
            break;
        }
        game.tick(60);
    }
    let project = project(game, id);
    assert_eq!(project["status"], "completed", "{project}");
    project["completed_minute"].as_u64().unwrap()
}

#[test]
fn ordinary_parks_have_no_research_and_everything_available() {
    for scenario in json(&scenario_catalog_json()).as_array().unwrap() {
        if scenario["challenge"] == true {
            continue;
        }
        let mut game = ZooGame::new();
        ok(game.start_scenario(scenario["id"].as_str().unwrap()));
        let snapshot = view(&game);
        assert!(snapshot.get("research").is_none(), "{}", scenario["id"]);
        assert!(offers(&game, "species_catalog").contains(&"elephant".to_owned()));
        let message = refused(game.start_research("savanna-husbandry".to_owned()));
        assert!(message.contains("no research"), "{message}");
        refused(game.cancel_research());
    }
}

#[test]
fn a_challenge_offers_three_branches_with_locked_follow_ups() {
    let game = challenge();
    let research = &view(&game)["research"];
    assert_eq!(research["branches"].as_array().unwrap().len(), 3);
    assert!(research["active"].is_null());
    let status = |id: &str| project(&game, id)["status"].clone();
    for first in [
        "savanna-husbandry",
        "visitor-education",
        "water-engineering",
    ] {
        assert_eq!(status(first), "available", "{first}");
    }
    let locked = project(&game, "tall-browsers");
    assert_eq!(locked["status"], "locked");
    assert_eq!(locked["reason"], "Needs Savanna husbandry");
    assert_eq!(
        project(&game, "polar-exhibit")["unlocks"][0]["label"],
        "Penguin"
    );
}

#[test]
fn locked_content_cannot_be_adopted_or_built_through_direct_calls() {
    let mut game = challenge();
    assert!(!offers(&game, "species_catalog").contains(&"zebra".to_owned()));
    assert!(!offers(&game, "facility_catalog").contains(&"sign".to_owned()));
    let message = refused(game.adopt_group(1, "zebra".to_owned(), 1));
    assert_eq!(message, "Zebra needs research: Savanna husbandry");
    let preview = json(&game.evaluate_adoption(1, "zebra".to_owned(), 1));
    assert_eq!(preview["ok"], false, "{preview}");
    let message = refused(game.reserve_animals("zebra".to_owned(), 1));
    assert!(message.contains("needs research"), "{message}");
    let preview = json(&game.evaluate_concession(11, 7, "sign".to_owned()));
    assert_eq!(preview["ok"], false, "{preview}");
    let message = refused(game.place_concession(11, 7, "sign".to_owned()));
    assert_eq!(message, "Education sign needs research: Visitor education");
    let message = refused(game.place_concession(11, 7, "climate_plant".to_owned()));
    assert!(message.contains("Climate control"), "{message}");
}

#[test]
fn starting_charges_once_and_cancel_keeps_payment_and_progress() {
    let mut game = challenge();
    let before = cash(&game);
    let cost = project(&game, "savanna-husbandry")["cost_cents"]
        .as_i64()
        .unwrap();
    ok(game.start_research("savanna-husbandry".to_owned()));
    assert_eq!(cash(&game), before - cost);
    assert_eq!(
        view(&game)["finance"]["current_day"]["breakdown"]["research_expense_cents"],
        cost
    );
    // The cost is part of the day's expenses, so the day still explains its cash.
    let day = view(&game)["finance"]["current_day"].clone();
    assert_eq!(day["expenses_cents"], cost);
    assert_eq!(day["profit_cents"], -cost);
    assert_eq!(
        day["opening_cash_cents"].as_i64().unwrap() + day["net_cash_flow_cents"].as_i64().unwrap(),
        day["closing_cash_cents"].as_i64().unwrap()
    );
    let message = refused(game.start_research("savanna-husbandry".to_owned()));
    assert!(message.contains("already being researched"), "{message}");
    let message = refused(game.start_research("visitor-education".to_owned()));
    assert!(message.contains("cancel it first"), "{message}");
    let message = refused(game.start_research("tall-browsers".to_owned()));
    assert!(message.contains("cancel it first"), "{message}");
    assert_eq!(cash(&game), before - cost, "refusals charge nothing");

    game.tick(120);
    let spent = before - cash(&game);
    let progress = project(&game, "savanna-husbandry")["progress_minutes"].clone();
    assert!(progress.as_u64().unwrap() >= 120, "{progress}");
    ok(game.cancel_research());
    refused(game.cancel_research());
    let paused = project(&game, "savanna-husbandry");
    assert_eq!(paused["status"], "available");
    assert_eq!(paused["paid"], true);
    assert_eq!(paused["progress_minutes"], progress, "progress is kept");
    assert_eq!(cash(&game), before - spent, "cancelling refunds nothing");

    let message = refused(game.start_research("tall-browsers".to_owned()));
    assert_eq!(message, "Tall browsers needs Savanna husbandry first");
    let at_resume = cash(&game);
    let resumed = ok(game.start_research("savanna-husbandry".to_owned()));
    assert!(resumed["message"].as_str().unwrap().starts_with("Resumed"));
    assert_eq!(cash(&game), at_resume, "resuming costs nothing");
    let breakdown = &view(&game)["finance"]["current_day"]["breakdown"];
    assert_eq!(breakdown["research_expense_cents"], cost, "charged once");

    finish(&mut game, "savanna-husbandry");
    assert!(view(&game)["research"]["active"].is_null());
    let message = refused(game.start_research("savanna-husbandry".to_owned()));
    assert!(message.contains("already researched"), "{message}");
    assert_eq!(project(&game, "tall-browsers")["status"], "available");
}

#[test]
fn two_early_paths_open_different_follow_up_decisions() {
    let mut herd = challenge();
    ok(herd.start_research("savanna-husbandry".to_owned()));
    finish(&mut herd, "savanna-husbandry");
    assert!(offers(&herd, "species_catalog").contains(&"zebra".to_owned()));
    assert!(!offers(&herd, "facility_catalog").contains(&"sign".to_owned()));
    let preview = json(&herd.evaluate_adoption(1, "zebra".to_owned(), 1));
    assert!(
        !preview["message"]
            .as_str()
            .unwrap_or_default()
            .contains("research"),
        "{preview}"
    );

    let mut guests = challenge();
    ok(guests.start_research("visitor-education".to_owned()));
    finish(&mut guests, "visitor-education");
    assert!(offers(&guests, "facility_catalog").contains(&"sign".to_owned()));
    assert!(!offers(&guests, "species_catalog").contains(&"zebra".to_owned()));
    ok(guests.place_concession(11, 7, "sign".to_owned()));
}

#[test]
fn a_completed_objective_speeds_up_running_research() {
    let mut game = challenge();
    ok(game.start_research("savanna-husbandry".to_owned()));
    ok(game.buy_animal_feed());
    let objectives = &view(&game)["scenario"]["objectives"];
    assert_eq!(objectives[0]["done"], true, "{objectives}");
    assert_eq!(project(&game, "savanna-husbandry")["progress_minutes"], 180);
}

#[test]
fn save_and_load_keep_progress_and_the_completion_minute() {
    let mut straight = challenge();
    ok(straight.start_research("water-engineering".to_owned()));
    straight.tick(200);
    let progress = project(&straight, "water-engineering")["progress_minutes"].clone();
    let saved = straight.save_json();
    let completed = finish(&mut straight, "water-engineering");

    let mut resumed = ZooGame::new();
    ok(resumed.load_save(&saved));
    assert_eq!(
        project(&resumed, "water-engineering")["progress_minutes"],
        progress
    );
    assert_eq!(finish(&mut resumed, "water-engineering"), completed);
    assert_eq!(elapsed(&resumed), elapsed(&straight));
    assert_eq!(resumed.save_json(), straight.save_json());
}

#[test]
fn inconsistent_research_in_a_save_is_rejected() {
    let mut game = challenge();
    ok(game.start_research("savanna-husbandry".to_owned()));
    let saved = json(&game.save_json());
    let reject = |edit: &dyn Fn(&mut Value)| {
        let mut value = saved.clone();
        edit(&mut value);
        let result = json(&ZooGame::new().load_save(&value.to_string()));
        assert_eq!(result["code"], "invalid_park", "{result}");
    };
    // Claiming a project finished without researching it.
    reject(&|value| {
        value["park"]["research"]["projects"][3]["completed_minute"] = 0.into();
    });
    // Running a project whose prerequisite is not done.
    reject(&|value| {
        value["park"]["research"]["active"] = "tall-browsers".into();
    });
    // Research in an ordinary park.
    reject(&|value| {
        value["park"]["ruleset"] = "unlock_all".into();
        value["park"]["unlocks"] = serde_json::json!({"species": null, "facilities": null});
    });
    // A tree that no longer validates (a prerequisite cycle).
    reject(&|value| {
        value["park"]["research"]["tree"]["projects"][0]["requires"] =
            serde_json::json!(["elephant-care"]);
    });
}
