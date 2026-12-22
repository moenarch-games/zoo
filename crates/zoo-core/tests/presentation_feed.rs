//! The read-only presentation feed (#121): domain events and command outcomes after a
//! cursor, for audio and other cosmetic feedback that must follow authoritative state.
use serde_json::Value;
use zoo_core::ZooGame;

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|error| panic!("invalid JSON ({error}): {text}"))
}

fn feed(game: &ZooGame, after_event: f64, after_command: f64) -> Value {
    parse(&game.presentation_feed(after_event, after_command))
}

fn kinds(entries: &Value) -> Vec<String> {
    entries
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["kind"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn feed_reports_command_outcomes_and_events_after_the_cursors() {
    let mut game = ZooGame::new();
    for result in [
        game.place_habitat(3, 8, 0),
        game.buy_animal_feed(),
        game.hire_keeper(),
        game.create_work_zone(0, 0, 19, 13),
        game.assign_keeper_zone(1, 1),
        game.add_shelter(1),
    ] {
        assert_eq!(parse(&result)["ok"], true, "{result}");
    }
    assert_eq!(parse(&game.adopt(1, "unicorn".to_owned()))["ok"], false);
    let adopted = game.adopt(1, "capybara".to_owned());
    assert_eq!(parse(&adopted)["ok"], true, "{adopted}");
    game.tick(60);

    let all = feed(&game, 0.0, 0.0);
    let commands = all["commands"].as_array().unwrap();
    assert_eq!(
        kinds(&all["commands"]),
        [
            "place_habitat",
            "buy_animal_feed",
            "hire_keeper",
            "create_work_zone",
            "assign_keeper_zone",
            "add_shelter",
            "adopt",
            "adopt"
        ],
        "advances are omitted: {all}"
    );
    assert_eq!(commands[0]["ok"], true);
    assert_eq!(commands[6]["ok"], false);
    assert_eq!(all["commands_total"], 9, "the advance still counts: {all}");
    assert!(
        kinds(&all["events"]).contains(&"animal_arrived".to_owned()),
        "{all}"
    );
    let total = all["events_total"].as_f64().unwrap();
    assert_eq!(all["events"].as_array().unwrap().len() as f64, total);

    // Cursors at the totals report nothing new; invalid cursors read from the start.
    let none = feed(&game, total, 9.0);
    assert!(none["events"].as_array().unwrap().is_empty());
    assert!(none["commands"].as_array().unwrap().is_empty());
    assert_eq!(feed(&game, f64::NAN, -3.0)["commands"], all["commands"]);

    // Only entries at or after the cursor.
    let later = feed(&game, 0.0, 7.0);
    assert_eq!(kinds(&later["commands"]), ["adopt"]);
    assert_eq!(later["commands"][0]["seq"], 7);
}

#[test]
fn feed_is_not_recorded_and_does_not_change_the_park() {
    let mut game = ZooGame::new();
    assert_eq!(parse(&game.place_path(5, 7))["ok"], true);
    let before = (game.save_json(), game.diagnostics_json());
    let _ = game.presentation_feed(0.0, 0.0);
    assert_eq!((game.save_json(), game.diagnostics_json()), before);
}
