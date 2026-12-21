//! The common staff contract (#105, slice 105a) through the public game seam: a mixed-role team
//! with stable IDs, shifts that leave a visible backlog and fix it, exact handoffs, save/load
//! and long-session determinism, and the browser proof's park.
use serde_json::Value;
use zoo_core::ZooGame;

const PROOF_PARK: &str = "tests/fixtures/staff-roster-park.json";
/// living-starter hires keeper #1, janitor #2 and mechanic #3 (one park-wide ID namespace).
const KEEPER: u32 = 1;
const JANITOR: u32 = 2;
const MECHANIC: u32 = 3;

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn ok(result: String) -> Value {
    let result = json(&result);
    assert_eq!(result["ok"], true, "{result}");
    result
}

fn rejected(result: String) -> Value {
    let result = json(&result);
    assert_eq!(result["ok"], false, "{result}");
    result
}

fn view(game: &ZooGame) -> Value {
    json(&game.snapshot_json())
}

fn coverage(game: &ZooGame, role: &str) -> Value {
    view(game)["staff"]["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["role"] == role)
        .unwrap()
        .clone()
}

fn litter(game: &ZooGame) -> usize {
    view(game)["litter"].as_array().unwrap().len()
}

/// The lived-in starter park with a second janitor (#4), both janitors on a night shift so
/// the day's litter piles up, and a mixed team of keeper, janitors and mechanic.
fn night_janitors() -> ZooGame {
    let mut game = ZooGame::new();
    ok(game.start_scenario("living-starter"));
    ok(game.hire_janitor());
    for janitor in [JANITOR, 4] {
        ok(game.set_staff_shift(janitor, 22 * 60, 6 * 60));
    }
    game
}

#[test]
fn a_mixed_team_has_one_stable_id_each_and_the_roster_lists_every_role() {
    let mut game = night_janitors();
    ok(game.hire_vet());
    let roster = view(&game)["staff"]["roster"].clone();
    let rows: Vec<(u64, String)> = roster
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["id"].as_u64().unwrap(),
                row["role"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (1, "keeper".to_owned()),
            (2, "janitor".to_owned()),
            (3, "mechanic".to_owned()),
            (4, "janitor".to_owned()),
            (5, "vet".to_owned()),
        ]
    );
    assert_eq!(roster[0]["zone_id"], 1);
    assert_eq!(roster[4]["shift_editable"], false);
    rejected(game.set_staff_shift(5, 6 * 60, 14 * 60));
    rejected(game.assign_staff_zone(vec![KEEPER, JANITOR], 1));
    ok(game.assign_staff_zone(vec![KEEPER], 1));
    rejected(game.set_staff_shift(99, 0, 60));
}

#[test]
fn night_only_janitors_leave_a_backlog_that_a_day_shift_clears() {
    let mut game = night_janitors();
    game.tick(240);
    let piled = litter(&game);
    assert!(piled > 0, "guests litter while no janitor is on shift");
    let janitors = coverage(&game, "janitor");
    assert_eq!(janitors["on_duty"], 0);
    assert!(janitors["open_work"].as_u64() > Some(0));
    assert!(
        janitors["warning"]
            .as_str()
            .is_some_and(|warning| warning.starts_with("No janitor is on duty")),
        "{janitors}"
    );
    let alerts = view(&game)["alerts"].clone();
    assert!(
        alerts
            .as_array()
            .unwrap()
            .iter()
            .any(|alert| alert["code"] == "shift_coverage_gap"
                && alert["action"] == "adjust_shifts"
                && alert["subject"] == serde_json::json!({ "kind": "roster", "id": "janitor" })),
        "{alerts}"
    );

    for janitor in [JANITOR, 4] {
        ok(game.set_staff_shift(janitor, 6 * 60, 22 * 60));
    }
    game.tick(240);
    assert!(
        litter(&game) < piled,
        "{} litter left of {piled}",
        litter(&game)
    );
    let janitors = coverage(&game, "janitor");
    assert_eq!(janitors["on_duty"], 2);
    assert_eq!(
        janitors["warning"], "No janitor on shift 22:00–06:00",
        "the remaining gap is still named"
    );
}

#[test]
fn dismissed_and_resting_staff_release_their_work_and_wages_stop() {
    let mut game = night_janitors();
    ok(game.set_staff_shift(JANITOR, 0, 24 * 60));
    game.tick(120);
    ok(game.dismiss_staff(JANITOR));
    let park = json(&game.save_json())["park"].clone();
    for task in park["litter"].as_array().unwrap() {
        assert_ne!(task["assigned_janitor_id"], JANITOR, "{task}");
    }
    assert!(
        view(&game)["staff"]["roster"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["id"] != JANITOR)
    );
    ok(game.set_staff_break(MECHANIC, true));
    let mechanic = view(&game)["animal_care_depot"]["mechanics"][0].clone();
    assert_eq!(mechanic["status"], "On a break");
    assert_eq!(mechanic["target_maintenance_id"], Value::Null);
    ok(game.hire_janitor());
    assert_eq!(
        view(&game)["animal_care_depot"]["janitors"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["id"],
        5,
        "a dismissed ID is never reused"
    );
}

/// Three days of play with shift changes, a break and a dismissal; `reload_at` saves and loads
/// at those minutes.
fn played(reload_at: &[u32]) -> String {
    let mut game = night_janitors();
    let mut minute = 0;
    let mut advance = |game: &mut ZooGame, minutes: u32| {
        for _ in 0..minutes / 30 {
            game.tick(30);
            minute += 30;
            if reload_at.contains(&minute) {
                let saved = game.save_json();
                let mut loaded = ZooGame::new();
                ok(loaded.load_save(&saved));
                assert_eq!(loaded.save_json(), saved);
                *game = loaded;
            }
        }
    };
    advance(&mut game, 600);
    ok(game.set_staff_shift(JANITOR, 6 * 60, 22 * 60));
    ok(game.set_staff_break(MECHANIC, true));
    advance(&mut game, 1200);
    ok(game.set_staff_shift(KEEPER, 7 * 60, 19 * 60));
    ok(game.set_staff_break(MECHANIC, false));
    ok(game.dismiss_staff(4));
    advance(&mut game, 2520);
    json(&game.save_json())["park"].to_string()
}

#[test]
fn a_long_staffed_session_replays_identically_across_reloads() {
    let uninterrupted = played(&[]);
    assert_eq!(played(&[330, 1500, 3600]), uninterrupted);
}

/// The browser proof's park (`apps/web/scripts/staff-roster-proof.mjs`): the lived-in starter
/// park in mid-morning with both janitors on a night shift, after a busy opening hour left
/// eight pieces of litter along the public path. The proof sees the cleanup work stay open with
/// nobody on duty, moves janitor #2 to a day shift from the roster and sees it fall. It must
/// stay a current, loadable save; rewrite it with `ZOO_WRITE_STAFF_PARK=1`.
#[test]
fn the_staff_roster_proof_park_is_a_current_save() {
    if std::env::var_os("ZOO_WRITE_STAFF_PARK").is_some() {
        let mut game = night_janitors();
        game.tick(90);
        let mut value = json(&game.save_json());
        let park = &mut value["park"];
        let now =
            (park["day"].as_u64().unwrap() - 1) * 1440 + park["minute_of_day"].as_u64().unwrap();
        let mut next = park["next_litter_id"].as_u64().unwrap();
        for x in [3, 5, 7, 9, 11, 13, 15, 17] {
            park["litter"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({
                    "id": next,
                    "x": x,
                    "y": 10,
                    "created_minute": now - 30,
                    "assigned_janitor_id": null,
                }));
            next += 1;
        }
        park["next_litter_id"] = next.into();
        let mut staged = ZooGame::new();
        ok(staged.load_save(&value.to_string()));
        std::fs::write(
            PROOF_PARK,
            serde_json::to_string_pretty(&json(&staged.save_json())).unwrap() + "\n",
        )
        .unwrap();
    }
    let fixture = std::fs::read_to_string(PROOF_PARK).unwrap();
    let mut game = ZooGame::new();
    ok(game.load_save(&fixture));
    assert_eq!(json(&game.save_json()), json(&fixture));
    assert_eq!(coverage(&game, "janitor")["on_duty"], 0);
    let before = litter(&game);
    assert!(before >= 8);
    game.tick(120);
    assert!(litter(&game) >= before, "nobody on duty cleans");
    ok(game.set_staff_shift(JANITOR, 0, 24 * 60));
    game.tick(120);
    assert!(
        litter(&game) * 2 < before,
        "one janitor on a day shift clears most of it"
    );
}
