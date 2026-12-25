//! #100 (100a): decorative scenery is tile-anchored, `functional: none` content placed through
//! the construction transactions; blueprints capture and place static items atomically.
use serde_json::{Value, json};
use zoo_core::ZooGame;

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn ok(result: String) -> Value {
    let value = json(&result);
    assert_eq!(value["ok"], true, "{value}");
    value
}

fn rejected(result: String) -> Value {
    let value = json(&result);
    assert_eq!(value["ok"], false, "{value}");
    value
}

fn snapshot(game: &ZooGame) -> Value {
    json(&game.snapshot_json())
}

fn cash(game: &ZooGame) -> i64 {
    snapshot(game)["cash_cents"].as_i64().unwrap()
}

fn decorations(game: &ZooGame) -> Vec<Value> {
    snapshot(game)["decorations"].as_array().unwrap().clone()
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

fn place(game: &mut ZooGame, key: &str, x: u32, y: u32) -> String {
    game.place_decoration(key.to_owned(), x, y, 0, 0, 0)
}

/// A public path on row 7 and an empty, staffed 5×5 habitat #1 at x 3..=7, y 8..=12 whose
/// service gate opens north onto the path.
fn park() -> ZooGame {
    let mut game = ZooGame::new();
    ok(game.build_path_stroke(vec![1, 7, 15, 7], 1, "public".to_owned()));
    ok(game.place_habitat_rect(3, 8, 7, 12));
    ok(game.hire_keeper());
    ok(game.create_work_zone(0, 0, 19, 13));
    ok(game.assign_keeper_zone(1, 1));
    ok(game.buy_animal_feed());
    game
}

fn gate(game: &ZooGame) -> (u32, u32) {
    let gate = &habitat(game, 1)["service_gate"];
    (
        gate["x"].as_u64().unwrap() as u32,
        gate["y"].as_u64().unwrap() as u32,
    )
}

/// Benches, bins and signs in the park: `(id, key, x, y)`.
fn furnishings(game: &ZooGame) -> Vec<Value> {
    snapshot(game)["concessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|stand| json!([stand["id"], stand["kind"], stand["x"], stand["y"]]))
        .collect()
}

/// A plaza frontage on both sides of an arch over a short path (x 11, y 4..=7) that leaves the
/// public path on row 7: corners, ticket front, kiosk front, tubs, and the bench and bin guests
/// use. Its blueprint covers 9,4 to 13,6.
fn plaza() -> ZooGame {
    let mut game = park();
    ok(game.build_path_stroke(vec![11, 7, 11, 4], 1, "public".to_owned()));
    for (key, x, y, rotation) in [
        ("plaza_corner", 9, 5, 0),
        ("ticket_front", 10, 5, 0),
        ("entrance_arch", 11, 5, 0),
        ("kiosk_front", 12, 5, 0),
        ("plaza_corner", 13, 5, 6),
        ("topiary_tub", 10, 4, 0),
        ("flower_trough", 9, 6, 0),
    ] {
        ok(game.place_decoration(key.to_owned(), x, y, 0, 0, rotation));
    }
    ok(game.place_concession(12, 4, "bench".to_owned()));
    ok(game.place_concession(12, 6, "bin".to_owned()));
    game
}

#[test]
fn the_visitor_plaza_is_a_second_decorative_theme() {
    let game = ZooGame::new();
    let catalog = &snapshot(&game)["decoration_catalog"];
    let plaza: Vec<&Value> = catalog["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|piece| piece["theme"] == "visitor_plaza")
        .collect();
    let assets: Vec<&str> = plaza.iter().map(|p| p["asset"].as_str().unwrap()).collect();
    assert_eq!(
        assets,
        [
            "arch-entrance",
            "frontage-wall",
            "frontage-corner",
            "frontage-ticket",
            "frontage-kiosk",
            "planter-small",
            "planter-large",
            "sign-post"
        ]
    );
    for piece in &plaza {
        assert_eq!(piece["functional"], "none");
        let cents = piece["build_cents"].as_i64().unwrap();
        assert!((1..=1_000).contains(&cents), "small price: {piece}");
        assert_eq!(
            piece["spans_path"] == true,
            piece["asset"] == "arch-entrance",
            "only the arch stands over a path: {piece}"
        );
    }
    // The furnishings guests use are facilities, and no decoration can be drawn as one.
    assert_eq!(
        catalog["blueprint"]["furnishings"],
        json!(["bench", "bin", "sign"])
    );
    for asset in ["bench-park", "bin-park", "sign-education"] {
        let mut content = json(&game.content_json());
        content["decorations"][0]["asset"] = asset.into();
        assert!(ZooGame::from_content_json(&content.to_string()).is_err());
    }
}

#[test]
fn an_arch_stands_over_a_path_without_closing_it() {
    let mut game = park();
    let row = |game: &ZooGame| {
        snapshot(game)["tiles"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|tile| tile["y"] == 7)
            .cloned()
            .collect::<Vec<_>>()
    };
    let before = row(&game);
    let gate_before = habitat(&game, 1)["service_gate"].clone();
    ok(game.place_decoration("entrance_arch".to_owned(), 10, 7, 0, 0, 2));
    // Over the path tile outside the habitat's service gate, too.
    assert_eq!(
        gate_before["access"]["y"], 7,
        "the gate opens onto the path"
    );
    let access = gate_before["access"]["x"].as_u64().unwrap() as u32;
    ok(place(&mut game, "entrance_arch", access, 7));
    assert_eq!(row(&game), before, "the path is still a public path");
    assert_eq!(habitat(&game, 1)["service_gate"], gate_before);
    // The other pieces still stand beside paths, and only one decoration fits a tile.
    let wall = rejected(place(&mut game, "plaza_wall", 9, 7));
    assert!(wall["message"].as_str().unwrap().contains("beside paths"));
    rejected(place(&mut game, "entrance_arch", 10, 7));
    // Path under an arch is built, removed, undone and redone like any other.
    ok(place(&mut game, "entrance_arch", 12, 6));
    ok(game.build_path_stroke(vec![12, 7, 12, 5], 1, "public".to_owned()));
    ok(game.undo_construction());
    ok(game.redo_construction());
    ok(game.bulldoze(12, 6));
    ok(game.undo_construction());
    // A stand needs the tile to itself.
    ok(place(&mut game, "entrance_arch", 14, 6));
    let stand = rejected(game.place_concession(14, 6, "bench".to_owned()));
    assert!(
        stand["message"]
            .as_str()
            .unwrap()
            .contains("Entrance arch #4"),
        "{stand}"
    );
    let saved = game.save_json();
    let mut loaded = ZooGame::new();
    ok(loaded.load_save(&saved));
    assert_eq!(loaded.save_json(), saved);
}

#[test]
fn a_plaza_blueprint_carries_its_arch_path_and_furnishings_rotated() {
    let mut game = plaza();
    let guests = snapshot(&game)["guests"].clone();
    let capture = json(&game.capture_blueprint(9, 4, 13, 6));
    assert_eq!(capture["ok"], true, "{capture}");
    assert_eq!(
        capture["message"],
        "Captured 5 × 3: 3 path tiles, 7 decorations, 0 habitat objects, 2 furnishings"
    );
    let blueprint = capture["blueprint"].clone();
    assert_eq!(
        blueprint["furnishings"],
        json!([{ "key": "bench", "x": 3, "y": 0 }, { "key": "bin", "x": 3, "y": 2 }]),
        "only what stands where: no fill, uses or condition"
    );
    let document = blueprint.to_string();
    assert_eq!(
        json(&game.inspect_blueprint(document.clone()))["furnishings"],
        2
    );
    // A quarter turn clockwise: 5×3 becomes 3×5, anchored at 16,1.
    let before = cash(&game);
    let cost = 3 * 1_000 + 500 + 900 + 1_000 + 900 + 500 + 300 + 500 + 1_500 + 800;
    let preview = json(&game.evaluate_blueprint(document.clone(), 16, 1, 1));
    assert_eq!(preview["ok"], true, "{preview}");
    assert_eq!(preview["cost_cents"], cost);
    assert_eq!(
        preview["tiles"].as_array().unwrap().len(),
        11,
        "the arch and its path share a tile"
    );
    ok(game.place_blueprint(document.clone(), 16, 1, 1));
    assert_eq!(cash(&game), before - cost, "charged once");
    // Relative (x, y) → (2 - y, x).
    assert_eq!(
        furnishings(&game),
        [
            json!([1, "bench", 12, 4]),
            json!([2, "bin", 12, 6]),
            json!([3, "bench", 18, 4]),
            json!([4, "bin", 16, 4]),
        ],
        "new stable IDs beside the blueprint's own path"
    );
    let arch = decorations(&game)
        .into_iter()
        .rfind(|d| d["key"] == "entrance_arch")
        .unwrap();
    assert_eq!(
        (&arch["x"], &arch["y"], &arch["rotation"]),
        (&json!(17), &json!(3), &json!(2)),
        "the arch turned with its path"
    );
    assert_eq!(snapshot(&game)["guests"], guests, "nobody was cloned");
    // Save, load, undo and redo keep it exact.
    let placed = game.save_json();
    let mut loaded = ZooGame::new();
    ok(loaded.load_save(&placed));
    assert_eq!(loaded.save_json(), placed);
    ok(game.undo_construction());
    assert_eq!(cash(&game), before);
    assert_eq!(furnishings(&game).len(), 2);
    ok(game.redo_construction());
    assert_eq!(furnishings(&game).len(), 4);
    assert_eq!(cash(&game), before - cost);
}

#[test]
fn a_blueprint_places_furnishings_only_where_the_facility_rules_allow() {
    let mut game = plaza();
    let bench = |key: &str, x: u32| {
        json!({
            "format": "zoo-blueprint", "version": 1, "width": 2, "height": 1,
            "furnishings": [{ "key": key, "x": x, "y": 0 }],
        })
        .to_string()
    };
    let saved = game.save_json();
    for (document, x, y, reason) in [
        (bench("bench", 0), 2, 2, "public guest path"),
        (bench("bench", 0), 13, 5, "Plaza wall corner"),
        (bench("bench", 0), 11, 6, "beside the path"),
        (bench("bench", 0), 12, 4, "already occupies"),
        (bench("food", 0), 14, 6, "not Food stand"),
        (bench("fountain", 0), 14, 6, "Missing content"),
        (bench("bench", 2), 14, 6, "outside its"),
    ] {
        let result = rejected(game.place_blueprint(document, x, y, 0));
        assert!(
            result["message"].as_str().unwrap().contains(reason),
            "{reason}: {result}"
        );
    }
    // Only an arch may share a tile, and only with a path.
    let shared = json!({
        "format": "zoo-blueprint", "version": 1, "width": 1, "height": 1,
        "decorations": [{ "key": "entrance_arch", "x": 0, "y": 0 }],
        "furnishings": [{ "key": "bench", "x": 0, "y": 0 }],
    });
    let result = rejected(game.place_blueprint(shared.to_string(), 14, 6, 0));
    assert!(result["message"].as_str().unwrap().contains("overlap"));
    assert_eq!(game.save_json(), saved, "nothing was mutated");
    // Stands are left out of a capture and the message says so.
    ok(game.place_concession(14, 6, "food".to_owned()));
    let capture = json(&game.capture_blueprint(12, 6, 14, 7));
    assert!(
        capture["message"]
            .as_str()
            .unwrap()
            .ends_with("1 furnishing · 1 other building left out"),
        "{capture}"
    );
}

#[test]
fn plaza_decorations_never_comfort_guests_but_a_blueprint_bench_does() {
    let run = |decorated: bool, bench: bool| {
        let mut game = park();
        ok(game.skip_tutorial());
        ok(game.place_habitat_object(1, "basic_shelter".to_owned(), 7, 12));
        ok(game.adopt(1, "zebra".to_owned()));
        if decorated {
            for (key, x) in [
                ("topiary_tub", 5),
                ("kiosk_front", 6),
                ("ticket_front", 7),
                ("signpost", 8),
            ] {
                ok(place(&mut game, key, x, 6));
            }
            ok(place(&mut game, "entrance_arch", 6, 7));
        }
        if bench {
            let document = json!({
                "format": "zoo-blueprint", "version": 1, "width": 1, "height": 1,
                "furnishings": [{ "key": "bench", "x": 0, "y": 0 }],
            });
            ok(game.place_blueprint(document.to_string(), 9, 6, 0));
        }
        // Long enough to stop while guests are about, not in a lull between two groups.
        for _ in 0..60 {
            game.tick(5);
            // Everyone in the park is tired, so a bench on their way gets used.
            let mut save = json(&game.save_json());
            for guest in save["park"]["guests"].as_array_mut().unwrap() {
                guest["energy"] = 45.into();
            }
            ok(game.load_save(&save.to_string()));
        }
        let view = snapshot(&game);
        (
            view["guests"].clone(),
            view["habitats"][0]["welfare_parts"].clone(),
            view["concessions"][0]["comfort"]["total_uses"].as_u64(),
        )
    };
    let plain = run(false, false);
    assert!(!plain.0.as_array().unwrap().is_empty(), "guests visited");
    assert_eq!(run(true, false), plain, "decorations change nothing");
    assert!(run(false, true).2 >= Some(1), "tired guests use the bench");
}

#[test]
fn the_seven_natural_pieces_are_decorative_only() {
    let game = ZooGame::new();
    let catalog = &snapshot(&game)["decoration_catalog"];
    let pieces: Vec<&Value> = catalog["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|piece| piece["theme"] == "natural_savanna")
        .collect();
    let assets: Vec<&str> = pieces
        .iter()
        .map(|p| p["asset"].as_str().unwrap())
        .collect();
    assert_eq!(
        assets,
        [
            "tree-round",
            "tree-pine",
            "tree-acacia",
            "bush-round",
            "grass-tuft",
            "rock-round",
            "rock-boulder"
        ]
    );
    for piece in pieces {
        assert_eq!(piece["functional"], "none");
        let cents = piece["build_cents"].as_i64().unwrap();
        assert!((1..=1_000).contains(&cents), "small price: {piece}");
    }
    // A catalog cannot sneak a function or an unknown asset in.
    let mut content = json(&game.content_json());
    content["decorations"][0]["functional"] = "shelter".into();
    assert!(ZooGame::from_content_json(&content.to_string()).is_err());
    let mut content = json(&game.content_json());
    content["decorations"][0]["asset"] = "castle".into();
    assert!(ZooGame::from_content_json(&content.to_string()).is_err());
}

#[test]
fn preview_matches_commit_and_undo_redo_keep_money_and_ids_exact() {
    let mut game = park();
    let before = cash(&game);
    let preview = json(&game.evaluate_decoration("tree_acacia".to_owned(), 9, 6, 1, -1, 3));
    assert_eq!(preview["ok"], true, "{preview}");
    assert_eq!(preview["cost_cents"], 800);
    assert_eq!(preview["tiles"], json!([{ "x": 9, "y": 6 }]));
    ok(game.place_decoration("tree_acacia".to_owned(), 9, 6, 1, -1, 3));
    assert_eq!(cash(&game), before - 800);
    let placed = decorations(&game);
    assert_eq!(placed.len(), 1);
    assert_eq!(
        (
            &placed[0]["id"],
            &placed[0]["asset"],
            &placed[0]["rotation"]
        ),
        (&json!(1), &json!("tree-acacia"), &json!(3))
    );
    assert_eq!(
        (&placed[0]["offset_x"], &placed[0]["offset_y"]),
        (&json!(1), &json!(-1))
    );
    assert!(placed[0]["habitat_id"].is_null());

    ok(game.undo_construction());
    assert_eq!(cash(&game), before);
    assert!(decorations(&game).is_empty());
    ok(game.redo_construction());
    assert_eq!(cash(&game), before - 800);
    assert_eq!(
        decorations(&game),
        placed,
        "redo restores the same stable ID"
    );
    ok(game.place_decoration("rock_round".to_owned(), 10, 6, 0, 0, 0));
    assert_eq!(decorations(&game)[1]["id"], 2, "IDs are never reused");
}

#[test]
fn decorations_never_cover_paths_buildings_water_gates_or_objects() {
    let mut game = park();
    // Move the gate west so it opens onto grass at 2,10.
    ok(game.set_service_gate(1, 3, 10, "west".to_owned()));
    assert_eq!(gate(&game), (3, 10));
    ok(game.place_habitat_object(1, "log_pile".to_owned(), 4, 11));
    ok(game.paint_habitat_terrain(1, vec![6, 11], "shallow_water".to_owned()));
    ok(game.place_concession(9, 6, "food".to_owned()));
    let saved = game.save_json();
    for (x, y, reason) in [
        (5, 7, "beside paths"),
        (9, 6, "building"),
        (2, 10, "service gate access"),
        (3, 10, "service gate tile"),
        (6, 11, "water"),
        (4, 11, "Log pile"),
        (40, 40, "outside the park"),
    ] {
        let preview = json(&game.evaluate_decoration("bush_round".to_owned(), x, y, 0, 0, 0));
        assert_eq!(preview["ok"], false, "{x},{y}: {preview}");
        assert!(
            preview["message"].as_str().unwrap().contains(reason),
            "{x},{y}: {preview}"
        );
        rejected(game.place_decoration("bush_round".to_owned(), x, y, 0, 0, 0));
    }
    rejected(game.place_decoration("castle".to_owned(), 10, 5, 0, 0, 0));
    rejected(game.place_decoration("bush_round".to_owned(), 10, 5, 2, 0, 0));
    rejected(game.place_decoration("bush_round".to_owned(), 10, 5, 0, 0, 8));
    assert_eq!(game.save_json(), saved, "rejections change nothing");
    // One decoration per tile.
    ok(place(&mut game, "bush_round", 10, 5));
    let second = rejected(game.place_decoration("rock_round".to_owned(), 10, 5, 0, 0, 0));
    assert!(
        second["message"]
            .as_str()
            .unwrap()
            .contains("already stands here")
    );
}

#[test]
fn decorations_in_a_habitat_do_not_change_welfare_and_block_only_their_own_tile() {
    let mut game = park();
    ok(game.place_habitat_object(1, "basic_shelter".to_owned(), 7, 12));
    ok(game.adopt(1, "zebra".to_owned()));
    let before = habitat(&game, 1);
    for (key, x, y) in [
        ("tree_acacia", 4, 10),
        ("rock_boulder", 5, 10),
        ("grass_tuft", 6, 10),
    ] {
        ok(place(&mut game, key, x, y));
    }
    let after = habitat(&game, 1);
    for key in ["welfare_parts", "welfare_target"] {
        assert_eq!(
            before[key], after[key],
            "{key}: decorations are not functional"
        );
    }
    assert_eq!(
        before["environment"]["reachable"], after["environment"]["reachable"],
        "animals walk past decorations"
    );
    assert!(
        decorations(&game)
            .iter()
            .all(|decoration| decoration["habitat_id"] == 1)
    );
    // Functional edits on a decorated tile are refused and name the decoration.
    let object = rejected(game.place_habitat_object(1, "log_pile".to_owned(), 4, 10));
    assert!(
        object["message"]
            .as_str()
            .unwrap()
            .contains("Acacia tree #1"),
        "{object}"
    );
    let water = rejected(game.paint_habitat_terrain(1, vec![5, 10], "deep_water".to_owned()));
    assert!(
        water["message"].as_str().unwrap().contains("Boulder #2"),
        "{water}"
    );
    // Raised ground is fine: the decoration stands on it.
    ok(game.set_habitat_elevation(1, vec![6, 10], 1));
    game.tick(240);
    assert_eq!(decorations(&game).len(), 3);
}

#[test]
fn other_construction_cannot_cover_a_decoration_until_it_is_deleted() {
    let mut game = park();
    ok(place(&mut game, "tree_round", 10, 6));
    let path = rejected(game.build_path_stroke(vec![10, 7, 10, 5], 1, "public".to_owned()));
    assert!(
        path["message"].as_str().unwrap().contains("decoration"),
        "{path}"
    );
    let stand = rejected(game.place_concession(10, 6, "drink".to_owned()));
    assert!(
        stand["message"].as_str().unwrap().contains("Round tree #1"),
        "{stand}"
    );
    ok(game.remove_decorations(vec![1]));
    ok(game.place_concession(10, 6, "drink".to_owned()));
    // Undoing the delete now finds the tile taken.
    ok(game.undo_construction());
    assert_eq!(snapshot(&game)["concessions"].as_array().unwrap().len(), 0);
    ok(game.undo_construction());
    assert_eq!(decorations(&game).len(), 1, "the delete was undone");
}

#[test]
fn multi_select_duplicate_and_delete_are_single_transactions() {
    let mut game = park();
    ok(place(&mut game, "tree_round", 9, 5));
    ok(game.place_decoration("tree_pine".to_owned(), 10, 5, -1, 1, 6));
    let before = cash(&game);
    let preview = json(&game.evaluate_duplicate_decorations(vec![1, 2], 0, -2));
    assert_eq!(preview["ok"], true, "{preview}");
    assert_eq!(preview["cost_cents"], 1_200);
    ok(game.duplicate_decorations(vec![1, 2], 0, -2));
    assert_eq!(cash(&game), before - 1_200);
    let copies: Vec<Value> = decorations(&game)[2..].to_vec();
    assert_eq!(
        copies
            .iter()
            .map(|d| (
                d["id"].clone(),
                d["x"].clone(),
                d["y"].clone(),
                d["rotation"].clone()
            ))
            .collect::<Vec<_>>(),
        [
            (json!(3), json!(9), json!(3), json!(0)),
            (json!(4), json!(10), json!(3), json!(6))
        ]
    );
    // A copy onto the path is refused whole.
    let saved = game.save_json();
    rejected(game.duplicate_decorations(vec![1, 2], 0, 2));
    rejected(game.duplicate_decorations(vec![1, 99], 0, -1));
    assert_eq!(game.save_json(), saved);
    ok(game.remove_decorations(vec![1, 3, 4]));
    assert_eq!(decorations(&game).len(), 1);
    assert_eq!(cash(&game), before - 1_200, "deleting refunds nothing");
    ok(game.undo_construction());
    assert_eq!(decorations(&game).len(), 4);
    ok(game.undo_construction());
    assert_eq!(cash(&game), before);
    assert_eq!(decorations(&game).len(), 2);
}

/// A 3×2 corner of the park: path on row 7 (x 1..=3), a tuft at 1,6, a turned boulder at 3,6.
fn captured(game: &mut ZooGame) -> Value {
    ok(place(game, "grass_tuft", 1, 6));
    ok(game.place_decoration("rock_boulder".to_owned(), 3, 6, 1, 0, 1));
    let capture = json(&game.capture_blueprint(1, 6, 3, 7));
    assert_eq!(capture["ok"], true, "{capture}");
    capture["blueprint"].clone()
}

#[test]
fn blueprints_capture_static_items_and_place_a_rotated_copy_atomically() {
    let mut game = park();
    ok(game.adopt(1, "zebra".to_owned()));
    ok(game.hire_keeper());
    let blueprint = captured(&mut game);
    assert_eq!(blueprint["format"], "zoo-blueprint");
    assert_eq!(blueprint["version"], 1);
    assert_eq!(
        (&blueprint["width"], &blueprint["height"]),
        (&json!(3), &json!(2))
    );
    assert_eq!(blueprint["paths"].as_array().unwrap().len(), 3);
    assert_eq!(blueprint["decorations"].as_array().unwrap().len(), 2);
    // Only static items: nothing about guests, animals, staff, stock, money or tasks.
    let keys: Vec<&String> = blueprint.as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "decorations",
            "format",
            "habitat_objects",
            "height",
            "paths",
            "version",
            "width"
        ]
    );

    let document = blueprint.to_string();
    let animals = snapshot(&game)["animals"].as_array().unwrap().len();
    let keepers = snapshot(&game)["operations"].clone();
    let before = cash(&game);
    // A quarter turn clockwise: 3×2 becomes 2×3, anchored at 12,1.
    let preview = json(&game.evaluate_blueprint(document.clone(), 12, 1, 1));
    assert_eq!(preview["ok"], true, "{preview}");
    assert_eq!(preview["cost_cents"], 3 * 1_000 + 100 + 400);
    ok(game.place_blueprint(document.clone(), 12, 1, 1));
    assert_eq!(
        cash(&game),
        before - 3_500,
        "charged once for the whole blueprint"
    );
    let tiles = snapshot(&game)["tiles"].clone();
    let kind = |x: u64, y: u64| {
        tiles
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["x"] == x && t["y"] == y)
            .unwrap()["kind"]
            .clone()
    };
    // Relative (x, y) → (height - 1 - y, x): the path row becomes the west column.
    for y in 1..=3 {
        assert_eq!(kind(12, y), "path", "12,{y}");
    }
    let copies: Vec<Value> = decorations(&game)[2..].to_vec();
    assert_eq!(
        copies
            .iter()
            .map(|d| (
                d["id"].clone(),
                d["key"].clone(),
                d["x"].clone(),
                d["y"].clone(),
                d["offset_x"].clone(),
                d["offset_y"].clone(),
                d["rotation"].clone()
            ))
            .collect::<Vec<_>>(),
        [
            (
                json!(3),
                json!("grass_tuft"),
                json!(13),
                json!(1),
                json!(0),
                json!(0),
                json!(2)
            ),
            (
                json!(4),
                json!("rock_boulder"),
                json!(13),
                json!(3),
                json!(0),
                json!(1),
                json!(3)
            ),
        ],
        "new stable IDs, turned positions, offsets and rotations"
    );
    assert_eq!(
        snapshot(&game)["animals"].as_array().unwrap().len(),
        animals
    );
    assert_eq!(snapshot(&game)["operations"], keepers);
    // The same blueprint again on the same spot overlaps and changes nothing.
    let saved = game.save_json();
    let overlap = rejected(game.place_blueprint(document.clone(), 12, 1, 1));
    assert!(
        overlap["message"]
            .as_str()
            .unwrap()
            .contains("already stands here"),
        "{overlap}"
    );
    assert_eq!(game.save_json(), saved);
    // Undo removes the whole blueprint and refunds it.
    ok(game.undo_construction());
    assert_eq!(cash(&game), before);
    assert_eq!(decorations(&game).len(), 2);
    assert_eq!(
        json(&game.snapshot_json())["tiles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["x"] == 12 && t["y"] == 2)
            .unwrap()["kind"],
        "grass"
    );
}

#[test]
fn blueprints_carry_habitat_objects_into_habitats_only() {
    let mut game = park();
    ok(game.place_habitat_rect(9, 8, 13, 12));
    ok(game.place_habitat_object(1, "log_pile".to_owned(), 5, 11));
    ok(place(&mut game, "tree_acacia", 6, 11));
    let capture = json(&game.capture_blueprint(5, 11, 6, 11));
    let document = capture["blueprint"].to_string();
    let next_object = 2;
    ok(game.place_blueprint(document.clone(), 11, 11, 0));
    let objects = habitat(&game, 2)["environment"]["objects"].clone();
    assert_eq!(objects[0]["id"], next_object);
    assert_eq!(
        (&objects[0]["x"], &objects[0]["y"]),
        (&json!(11), &json!(11))
    );
    // Outside a habitat the object has nowhere to go.
    let outside = rejected(game.place_blueprint(document, 9, 4, 0));
    assert!(
        outside["message"]
            .as_str()
            .unwrap()
            .contains("inside a habitat"),
        "{outside}"
    );
}

#[test]
fn invalid_blueprints_reject_with_diagnostics_and_change_nothing() {
    let mut game = park();
    let blueprint = captured(&mut game);
    let saved = game.save_json();
    let mut newer = blueprint.clone();
    newer["version"] = 2.into();
    let mut wide = blueprint.clone();
    wide["width"] = 17.into();
    let mut crowded = blueprint.clone();
    crowded["width"] = 16.into();
    crowded["height"] = 16.into();
    crowded["paths"] = (0..16)
        .flat_map(|x| (0..16).map(move |y| json!({ "x": x, "y": y, "access": "public" })))
        .chain([json!({ "x": 0, "y": 0, "access": "public" })])
        .collect();
    let mut missing = blueprint.clone();
    missing["decorations"][0]["key"] = "palm_tree".into();
    let mut tampered = blueprint.clone();
    tampered["guests"] = json!([{ "id": 1 }]);
    let mut outside = blueprint.clone();
    outside["decorations"][0]["x"] = 9.into();
    for (document, reason) in [
        (newer.to_string(), "Unsupported blueprint version 2"),
        (wide.to_string(), "too large"),
        (crowded.to_string(), "too large"),
        ("x".repeat(70 * 1024), "too large"),
        (missing.to_string(), "Missing content"),
        (tampered.to_string(), "unknown field"),
        (outside.to_string(), "outside its"),
        ("{".to_owned(), "not valid JSON"),
        (
            json!({ "format": "zoo-save" }).to_string(),
            "Not a Zoo blueprint",
        ),
    ] {
        let preview = json(&game.evaluate_blueprint(document.clone(), 12, 1, 0));
        assert_eq!(preview["ok"], false, "{reason}: {preview}");
        assert!(
            preview["message"].as_str().unwrap().contains(reason),
            "{reason}: {preview}"
        );
        rejected(game.place_blueprint(document, 12, 1, 0));
    }
    let document = blueprint.to_string();
    rejected(game.place_blueprint(document.clone(), 12, 1, 4));
    rejected(game.place_blueprint(document.clone(), 19, 1, 0));
    // Overlapping the existing path and tuft at the source spot.
    let overlap = rejected(game.place_blueprint(document.clone(), 1, 5, 0));
    assert!(!overlap["message"].as_str().unwrap().is_empty());
    assert_eq!(game.save_json(), saved, "nothing was mutated");

    // Unaffordable: drain the cash first.
    let mut poor = ZooGame::from_content_json(&{
        let mut content = json(&ZooGame::new().content_json());
        content["balance"]["construction"]["path_tile_cents"] = 10_000_000.into();
        content.to_string()
    })
    .unwrap();
    let unaffordable = rejected(poor.place_blueprint(document, 12, 1, 0));
    assert!(
        unaffordable["message"]
            .as_str()
            .unwrap()
            .contains("Not enough cash"),
        "{unaffordable}"
    );
}

#[test]
fn decorations_survive_save_load_and_replay() {
    let mut game = park();
    ok(game.place_decoration("tree_pine".to_owned(), 5, 10, -1, 1, 5));
    ok(place(&mut game, "bush_round", 11, 5));
    ok(game.duplicate_decorations(vec![2], 1, 0));
    ok(game.remove_decorations(vec![3]));
    ok(game.undo_construction());
    let blueprint = json(&game.capture_blueprint(10, 5, 12, 7))["blueprint"].to_string();
    ok(game.place_blueprint(blueprint, 14, 1, 2));
    game.tick(120);
    let saved = game.save_json();
    let mut loaded = ZooGame::new();
    ok(loaded.load_save(&saved));
    assert_eq!(decorations(&loaded), decorations(&game));
    assert_eq!(loaded.save_json(), saved);
    let content = ZooGame::new().content_json();
    let replayed = ZooGame::replay(&content, &game.diagnostics_json()).expect("replays");
    assert_eq!(replayed.snapshot_json(), game.snapshot_json());
    // A save whose decoration sits on a path is refused whole.
    let mut broken = json(&saved);
    broken["park"]["decorations"][0]["x"] = 5.into();
    broken["park"]["decorations"][0]["y"] = 7.into();
    let mut target = ZooGame::new();
    rejected(target.load_save(&broken.to_string()));
}

#[test]
fn imported_blueprints_are_inspected_before_placement() {
    let mut game = park();
    let blueprint = captured(&mut game);
    let summary = json(&game.inspect_blueprint(blueprint.to_string()));
    assert_eq!(summary["ok"], true, "{summary}");
    assert_eq!(
        (&summary["width"], &summary["paths"]),
        (&json!(3), &json!(3))
    );
    let mut newer = blueprint;
    newer["version"] = 7.into();
    let summary = json(&game.inspect_blueprint(newer.to_string()));
    assert_eq!(summary["ok"], false);
    assert!(summary["message"].as_str().unwrap().contains("version 7"));
}
