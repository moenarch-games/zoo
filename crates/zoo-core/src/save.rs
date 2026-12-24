//! Versioned park saves (#88).
//!
//! A save is one JSON envelope owned by `zoo-core`:
//!
//! ```json
//! { "format": "zoo-save", "schema_version": 1, "content": { ...catalog... }, "park": { ... } }
//! ```
//!
//! `content` is the validated catalog the park runs on (it carries the ruleset id), so a save
//! restores the same rules and species definitions it was made with.
//! `park` is the complete authoritative [`GameState`]: tiles, entities, stable next IDs, tick
//! and time accumulators, stocks, ledgers, care jobs, staff assignments and tutorial progress.
//! The simulation uses no random streams. Camera, windows and device settings are never part of
//! a save; neither are the session recorder, pending domain events or diagnostic work counters.
//! Loading resumes at the saved simulation time and never simulates elapsed wall-clock time.
//!
//! Loading parses, migrates, deserializes and validates the whole document before it replaces
//! the active park; any failure returns a structured error and leaves the current park as it
//! was. Because a load replaces the park rather than merging into it, repeated imports cannot
//! duplicate animals, staff, money, tasks or admissions.
//!
//! # Migration procedure
//!
//! Every change to the saved shape (including the embedded catalog's shape) appends one
//! function to [`MIGRATIONS`] that rewrites the previous schema's raw JSON into the new one,
//! and one immutable fixture `tests/fixtures/save-v<n>.json` that must keep loading. Never
//! write a schema number by hand: [`SCHEMA_VERSION`] is the length of the migration list plus
//! one, and [`migrate`] stamps it once at the end (docs/decisions/merge-safe-format-identities.md).
//! Migrations run in order on the raw JSON value before typed deserialization, so the typed
//! `GameState` only ever reads the current schema. Documents newer than this build are
//! rejected as `unsupported_version`.
use super::{
    GameState, GuestState, JanitorTarget, MAX_GUEST_HABITATS_PER_VISIT, PathAccess, Position,
    TileKind, animal,
    care::{self, CareJobState, JobSupply},
    content::{self, Catalog},
    environment, scenario, shape,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

pub(crate) const FORMAT: &str = "zoo-save";
type Migration = fn(Value) -> Result<Value, SaveError>;
/// Append-only: entry `i` rewrites a schema `i + 1` document into schema `i + 2`.
const MIGRATIONS: &[Migration] = &[
    v1_to_v2,
    v2_to_v3,
    v3_to_v4,
    v4_to_v5,
    v5_to_v6,
    v6_to_v7,
    drop_content_schema_version,
    v8_add_habitat_environments,
    v9_classify_paths,
    v10_add_land,
    v11_add_guest_comfort,
    v12_add_staffed_stands,
    v13_add_visitor_groups,
    v14_physical_keeper_care,
    v15_add_pricing,
    v16_add_residents,
    v17_add_animal_health,
    v18_add_utilities,
    v19_add_finances,
    v20_add_education,
    v21_add_conditions,
    v22_add_decorations,
    v23_unify_staff,
    v24_add_animal_routines,
    v25_add_family_lifecycle,
    v26_add_containment,
    v27_add_animal_market,
    v28_add_transports,
    v29_add_ruleset,
    v30_add_life_rules,
    v31_add_research,
    v32_add_visitor_plaza,
];
/// Derived, never hand-written: two PRs that each add a migration both append after the same
/// last entry of [`MIGRATIONS`], so git refuses to merge them silently.
pub(crate) const SCHEMA_VERSION: u32 = MIGRATIONS.len() as u32 + 1;
/// Far above any reachable park on the fixed grid; rejects oversized documents before parsing.
pub(crate) const MAX_SAVE_BYTES: usize = 4 * 1024 * 1024;
const MINUTES_PER_DAY: u32 = 24 * 60;

/// A structured load failure. `code` is stable for callers; `message` explains it.
#[derive(Debug, Serialize)]
pub(crate) struct SaveError {
    pub code: &'static str,
    pub message: String,
}

impl SaveError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// Serializes the park and its content into a current-schema save document.
pub(crate) fn encode(state: &GameState) -> String {
    let envelope = json!({
        "format": FORMAT,
        "schema_version": SCHEMA_VERSION,
        "content": state.catalog.as_ref(),
        "park": state,
    });
    serde_json::to_string(&envelope).expect("park state serialization is infallible")
}

/// Parses, migrates and validates a save document into a park ready to replace the active one.
pub(crate) fn decode(document: &str) -> Result<GameState, SaveError> {
    if document.len() > MAX_SAVE_BYTES {
        return Err(SaveError::new(
            "too_large",
            format!("save exceeds {MAX_SAVE_BYTES} bytes"),
        ));
    }
    let value: Value = serde_json::from_str(document)
        .map_err(|error| SaveError::new("malformed", format!("save is not valid JSON: {error}")))?;
    if value.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(SaveError::new(
            "unsupported_format",
            format!("not a {FORMAT} document"),
        ));
    }
    let version = value
        .get("schema_version")
        .and_then(Value::as_u64)
        .ok_or_else(|| SaveError::new("invalid_save", "schema_version: missing or not a number"))?;
    if version > u64::from(SCHEMA_VERSION) {
        return Err(SaveError::new(
            "unsupported_version",
            format!("save schema {version} is newer than supported schema {SCHEMA_VERSION}"),
        ));
    }
    if version == 0 {
        return Err(SaveError::new(
            "unsupported_version",
            "save schema 0 does not exist",
        ));
    }
    let mut value = migrate(value, version as u32)?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| SaveError::new("invalid_save", "save is not an object"))?;
    if let Some(key) = object.keys().find(|key| {
        !matches!(
            key.as_str(),
            "format" | "schema_version" | "content" | "park"
        )
    }) {
        return Err(SaveError::new(
            "invalid_save",
            format!("unknown field `{key}`"),
        ));
    }
    let content = object
        .remove("content")
        .ok_or_else(|| SaveError::new("invalid_save", "content: missing"))?;
    let park = object
        .remove("park")
        .ok_or_else(|| SaveError::new("invalid_save", "park: missing"))?;
    let catalog = Catalog::parse(&content.to_string())
        .map_err(|message| SaveError::new("invalid_content", message))?;
    let mut state: GameState = serde_path_to_error::deserialize(park).map_err(|error| {
        SaveError::new(
            "invalid_save",
            format!("park/{}: {}", error.path(), error.inner()),
        )
    })?;
    state.catalog = Arc::new(catalog);
    if let Some(violation) = state.save_violation() {
        return Err(SaveError::new("invalid_park", violation));
    }
    Ok(state)
}

/// Rewrites a document of schema `from` (1..=[`SCHEMA_VERSION`]) into the current schema,
/// running every later migration in order.
fn migrate(mut value: Value, from: u32) -> Result<Value, SaveError> {
    for migration in &MIGRATIONS[from as usize - 1..] {
        value = migration(value)?;
    }
    value["schema_version"] = json!(SCHEMA_VERSION);
    Ok(value)
}

/// Schema 18 (#109) adds animal health, vets and quarantine. Every animal is healthy with no
/// risk built up, every habitat is an ordinary one, every animal-care worker is a keeper with
/// nothing extra in hand, the depot has no medicine, routine jobs have no patient, and the
/// ledgers have spent nothing on veterinary care. The embedded catalog gains the built-in vet
/// wages and medicine price.
fn v17_add_animal_health(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let balance = value
        .pointer_mut("/content/balance")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("content/balance: missing or not an object"))?;
    balance.insert(
        "medicine_batch_cents".to_owned(),
        json!(built_in.balance.medicine_batch_cents),
    );
    balance
        .get_mut("staff")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("content/balance/staff: missing or not an object"))?
        .insert(
            "vet".to_owned(),
            serde_json::to_value(built_in.balance.staff.vet).expect("staff serialization"),
        );
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    park.insert("medicine_kits".to_owned(), json!(0));
    for habitat in park
        .get_mut("habitats")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/habitats: missing or not an array"))?
    {
        let habitat = habitat
            .as_object_mut()
            .ok_or_else(|| invalid("park/habitats: entry is not an object"))?;
        habitat.insert("quarantine".to_owned(), json!(false));
        for animal in habitat
            .get_mut("animals")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| invalid("park/habitats/animals: missing or not an array"))?
        {
            animal
                .as_object_mut()
                .ok_or_else(|| invalid("park/habitats/animals: entry is not an object"))?
                .insert(
                    "health".to_owned(),
                    serde_json::to_value(crate::health::Health::default())
                        .expect("health serialization"),
                );
        }
    }
    for keeper in park
        .get_mut("keepers")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/keepers: missing or not an array"))?
    {
        let keeper = keeper
            .as_object_mut()
            .ok_or_else(|| invalid("park/keepers: entry is not an object"))?;
        keeper.insert("role".to_owned(), json!("keeper"));
        keeper.insert("carrying_medicine".to_owned(), json!(false));
    }
    for job in park
        .get_mut("care_jobs")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/care_jobs: missing or not an array"))?
    {
        job.as_object_mut()
            .ok_or_else(|| invalid("park/care_jobs: entry is not an object"))?
            .insert("animal_id".to_owned(), Value::Null);
    }
    for key in ["finance_today", "finance_previous"] {
        let Some(ledger) = park.get_mut(key) else {
            return Err(invalid(&format!("park/{key}: missing")));
        };
        if ledger.is_null() && key == "finance_previous" {
            continue;
        }
        let ledger = ledger
            .as_object_mut()
            .ok_or_else(|| invalid(&format!("park/{key}: not an object")))?;
        for field in [
            "vet_hiring_expense_cents",
            "vet_wages_expense_cents",
            "medicine_expense_cents",
        ] {
            ledger.insert(field.to_owned(), json!(0));
        }
    }
    Ok(value)
}

/// Schema 26 (#110) gives animals a family lifecycle. Every species definition, in the embedded
/// catalog and in each habitat's owned resident copies, gains the built-in lifecycle of its key
/// (a species the built-in catalog does not know gains the plainest valid one). Every animal
/// trades its stored adult stage for a birth day that makes it a young adult on the park's
/// current day, with no recorded parents or pregnancy, and every habitat starts with birth
/// control off.
fn v25_add_family_lifecycle(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let lifecycle_of = |key: &str| {
        built_in
            .species
            .iter()
            .find(|known| known.key == key)
            .map_or(content::LifecycleProfile::PLAIN, |known| known.lifecycle)
    };
    let profile = |species: &mut Value, at: &str| -> Result<(), SaveError> {
        let species = species
            .as_object_mut()
            .ok_or_else(|| invalid(&format!("{at}: entry is not an object")))?;
        let key = species
            .get("key")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let lifecycle = lifecycle_of(key);
        species.insert(
            "lifecycle".to_owned(),
            serde_json::to_value(lifecycle).expect("lifecycle serialization"),
        );
        Ok(())
    };
    for species in value
        .pointer_mut("/content/species")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("content/species: missing or not an array"))?
    {
        profile(species, "content/species")?;
    }
    let today = value
        .pointer("/park/day")
        .and_then(Value::as_i64)
        .ok_or_else(|| invalid("park/day: missing or not a number"))?;
    for habitat in value
        .pointer_mut("/park/habitats")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/habitats: missing or not an array"))?
    {
        let habitat = habitat
            .as_object_mut()
            .ok_or_else(|| invalid("park/habitats: entry is not an object"))?;
        habitat.insert("birth_control".to_owned(), json!(false));
        for resident in habitat
            .get_mut("residents")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| invalid("park/habitats/residents: missing or not an array"))?
        {
            let species = resident
                .get_mut("species")
                .ok_or_else(|| invalid("park/habitats/residents: species missing"))?;
            profile(species, "park/habitats/residents/species")?;
        }
        for animal in habitat
            .get_mut("animals")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| invalid("park/habitats/animals: missing or not an array"))?
        {
            let animal = animal
                .as_object_mut()
                .ok_or_else(|| invalid("park/habitats/animals: entry is not an object"))?;
            animal.remove("life_stage");
            let species = animal
                .get("species")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let lifecycle = lifecycle_of(species);
            animal.insert(
                "born_day".to_owned(),
                json!(today - i64::from(lifecycle.days_to_adult())),
            );
        }
    }
    Ok(value)
}

/// Schema 25 (#107) gives animals a daily routine. Every species definition, in the embedded
/// catalog and in each habitat's owned resident copies, gains the built-in behaviour profile of
/// its key (a species the built-in catalog does not know gains the plainest valid routine), and
/// every animal starts sated and watered. Walking and resting animals keep their activity.
fn v24_add_animal_routines(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let profile = |species: &mut Value, at: &str| -> Result<(), SaveError> {
        let species = species
            .as_object_mut()
            .ok_or_else(|| invalid(&format!("{at}: entry is not an object")))?;
        let key = species
            .get("key")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let behavior = built_in
            .species
            .iter()
            .find(|known| known.key == key)
            .map_or(content::BehaviorProfile::PLAIN, |known| known.behavior);
        species.insert(
            "behavior".to_owned(),
            serde_json::to_value(behavior).expect("behavior serialization"),
        );
        Ok(())
    };
    for species in value
        .pointer_mut("/content/species")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("content/species: missing or not an array"))?
    {
        profile(species, "content/species")?;
    }
    for habitat in value
        .pointer_mut("/park/habitats")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/habitats: missing or not an array"))?
    {
        let habitat = habitat
            .as_object_mut()
            .ok_or_else(|| invalid("park/habitats: entry is not an object"))?;
        for resident in habitat
            .get_mut("residents")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| invalid("park/habitats/residents: missing or not an array"))?
        {
            let species = resident
                .get_mut("species")
                .ok_or_else(|| invalid("park/habitats/residents: species missing"))?;
            profile(species, "park/habitats/residents/species")?;
        }
        for animal in habitat
            .get_mut("animals")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| invalid("park/habitats/animals: missing or not an array"))?
        {
            let animal = animal
                .as_object_mut()
                .ok_or_else(|| invalid("park/habitats/animals: entry is not an object"))?;
            animal.insert("hunger".to_owned(), json!(0));
            animal.insert("thirst".to_owned(), json!(0));
        }
    }
    Ok(value)
}

/// Schema 31 (#110d) saves the park's life rules and memorials. Older parks aged and bred and
/// never let an animal pass, so they keep exactly that: the default rules and no memorials.
/// Animals' paused aging days are omitted while zero, so no animal record changes.
fn v30_add_life_rules(mut value: Value) -> Result<Value, SaveError> {
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| SaveError::new("invalid_save", "park: missing or not an object"))?;
    park.insert(
        "life_rules".to_owned(),
        serde_json::to_value(super::life::LifeRules::default()).expect("life rules serialization"),
    );
    park.insert("memorials".to_owned(), json!([]));
    Ok(value)
}

/// Schema 33 (#252) adds the visitor plaza decorations. The embedded catalog gains the built-in
/// plaza pieces it does not define; a catalog that offers no decorations keeps offering none.
/// Nothing in the park changes.
fn v32_add_visitor_plaza(mut value: Value) -> Result<Value, SaveError> {
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let Some(decorations) = value
        .get_mut("content")
        .and_then(|content| content.get_mut("decorations"))
        .and_then(Value::as_array_mut)
        .filter(|decorations| !decorations.is_empty())
    else {
        return Ok(value);
    };
    for piece in built_in
        .decorations
        .iter()
        .filter(|piece| piece.theme == "visitor_plaza")
    {
        if !decorations.iter().any(|own| own["key"] == *piece.key) {
            decorations.push(serde_json::to_value(piece).expect("decoration serialization"));
        }
    }
    Ok(value)
}

/// Schema 32 (#114) adds challenge research. A park keeps its own copy of a research tree from
/// the scenario it started in, and no scenario had one before, so every older park, challenge
/// parks included, has no research: nothing it could use is locked and nothing is reset. Every
/// ledger gains an empty research line.
fn v31_add_research(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    park.insert("research".to_owned(), Value::Null);
    park.get_mut("finance_today")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park/finance_today: missing or not an object"))?
        .insert("research_expense_cents".to_owned(), json!(0));
    for day in park
        .get_mut("finance")
        .and_then(|finance| finance.get_mut("history"))
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/finance/history: missing or not an array"))?
    {
        day.get_mut("ledger")
            .and_then(Value::as_object_mut)
            .ok_or_else(|| invalid("park/finance/history: day has no ledger"))?
            .insert("research_expense_cents".to_owned(), json!(0));
    }
    Ok(value)
}

/// Schema 30 (#117) persists each park's ruleset. Every existing park, including one started
/// from a scenario that restricted species or facilities, becomes `unlock_all` with empty
/// unlocks, so a migration only ever widens access and never locks content a park could use
/// (owner decision #114 Q2=A). Markets and containment are scenario-authored rules, not the
/// ruleset, and stay exactly as saved.
fn v29_add_ruleset(mut value: Value) -> Result<Value, SaveError> {
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| SaveError::new("invalid_save", "park: missing or not an object"))?;
    park.insert("ruleset".to_owned(), json!("unlock_all"));
    park.insert(
        "unlocks".to_owned(),
        serde_json::to_value(scenario::Unlocks::default()).expect("unlocks serialization"),
    );
    Ok(value)
}

/// Schema 29 (#110c) makes transfers timed. Older parks moved animals instantly, so none is
/// ever on the road or in the holding pen: every park gains an empty transport list.
fn v28_add_transports(mut value: Value) -> Result<Value, SaveError> {
    value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| SaveError::new("invalid_save", "park: missing or not an object"))?
        .insert("transports".to_owned(), json!([]));
    Ok(value)
}

/// Schema 28 (#110b) splits adoption into the free, welcoming catalog and the optional animal
/// market. Older parks always paid catalog prices, so they keep exactly that rule as an explicit
/// market (catalog prices, unlimited stock, no reservations, no rehoming proceeds) rather than
/// silently becoming free. Every ledger gains zero rehoming income.
fn v27_add_animal_market(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    let add_line = |ledger: &mut Value| -> Result<(), SaveError> {
        ledger
            .as_object_mut()
            .ok_or_else(|| invalid("park ledger: not an object"))?
            .insert("animal_rehoming_income_cents".to_owned(), json!(0));
        Ok(())
    };
    add_line(
        park.get_mut("finance_today")
            .ok_or_else(|| invalid("park/finance_today: missing"))?,
    )?;
    for day in park
        .get_mut("finance")
        .and_then(|finance| finance.get_mut("history"))
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/finance/history: missing or not an array"))?
    {
        add_line(
            day.get_mut("ledger")
                .ok_or_else(|| invalid("park/finance/history: day without a ledger"))?,
        )?;
    }
    park.insert(
        "market".to_owned(),
        serde_json::to_value(crate::acquisition::Market::catalog_prices())
            .expect("market serialization"),
    );
    Ok(value)
}

/// Schema 27 (#111) adds containment incidents, which older parks never enabled. Every species
/// definition, in the embedded catalog and in each habitat's resident copies, gains the built-in
/// containment profile of its key (the gentlest wear for species the built-in catalog does not
/// know); the catalog's balance gains the built-in containment parameters; mechanics gain an
/// empty fence assignment; and the park gains no containment state, so it stays incident-free.
fn v26_add_containment(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let profile = |species: &mut Value, at: &str| -> Result<(), SaveError> {
        let species = species
            .as_object_mut()
            .ok_or_else(|| invalid(&format!("{at}: entry is not an object")))?;
        let key = species
            .get("key")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let containment = built_in
            .species
            .iter()
            .find(|known| known.key == key)
            .map_or(content::ContainmentProfile::GENTLE, |known| {
                known.containment
            });
        species.insert(
            "containment".to_owned(),
            serde_json::to_value(containment).expect("containment serialization"),
        );
        Ok(())
    };
    for species in value
        .pointer_mut("/content/species")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("content/species: missing or not an array"))?
    {
        profile(species, "content/species")?;
    }
    value
        .pointer_mut("/content/balance")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("content/balance: missing or not an object"))?
        .insert(
            "containment".to_owned(),
            serde_json::to_value(&built_in.balance.containment).expect("containment serialization"),
        );
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    for habitat in park
        .get_mut("habitats")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/habitats: missing or not an array"))?
    {
        for resident in habitat
            .get_mut("residents")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| invalid("park/habitats/residents: missing or not an array"))?
        {
            let species = resident
                .get_mut("species")
                .ok_or_else(|| invalid("park/habitats/residents: species missing"))?;
            profile(species, "park/habitats/residents/species")?;
        }
    }
    for mechanic in park
        .get_mut("mechanics")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/mechanics: missing or not an array"))?
    {
        mechanic
            .as_object_mut()
            .ok_or_else(|| invalid("park/mechanics: entry is not an object"))?
            .insert("target_fence".to_owned(), Value::Null);
    }
    park.insert("containment".to_owned(), Value::Null);
    Ok(value)
}

/// Schema 23 (#100) adds decorative scenery. An older park has placed none, so it gains an empty
/// list with IDs starting at 1, and its embedded catalog gains the built-in decorations when it
/// defines none of its own.
fn v22_add_decorations(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let content = value
        .get_mut("content")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("content: missing or not an object"))?;
    if !content.contains_key("decorations") {
        content.insert(
            "decorations".to_owned(),
            serde_json::to_value(&built_in.decorations).expect("decoration serialization"),
        );
    }
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    park.insert("decorations".to_owned(), json!([]));
    park.insert("next_decoration_id".to_owned(), json!(1));
    Ok(value)
}

/// Schema 22 (#118) adds the park calendar's conditions. An older park keeps the fair weather it
/// always had (no weather stream, so no events either) with both rules on; nothing was
/// announced and every day up to tomorrow counts as already considered.
/// Schema 24 (#105) gives every worker one park-wide staff ID. Keepers and vets keep their IDs;
/// janitors, then mechanics, are renumbered after them in list order, and the litter, facility
/// service and maintenance claims follow their worker. The three per-role counters become one
/// `next_staff_id`. Janitors and mechanics gain an all-day shift, and every worker an empty
/// duty record, so wages and scheduling are unchanged.
fn v23_unify_staff(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    let counter = |park: &mut serde_json::Map<String, Value>, key: &str| {
        park.remove(key)
            .and_then(|value| value.as_u64())
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| invalid(&format!("park/{key}: missing or not a number")))
    };
    let next_keeper = counter(park, "next_keeper_id")?;
    counter(park, "next_janitor_id")?;
    counter(park, "next_mechanic_id")?;
    let duty = json!({
        "on_break": false,
        "duty_minutes": 0,
        "busy_minutes": 0,
        "blocked_minutes": 0,
    });
    let shift = json!({ "start_minute": 0, "end_minute": MINUTES_PER_DAY });
    let mut next = next_keeper;
    for keeper in park
        .get_mut("keepers")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/keepers: missing or not an array"))?
    {
        let keeper = keeper
            .as_object_mut()
            .ok_or_else(|| invalid("park/keepers: entry is not an object"))?;
        let id = keeper.get("id").and_then(Value::as_u64).unwrap_or(0);
        next = next.max(u32::try_from(id.saturating_add(1)).unwrap_or(u32::MAX));
        keeper.insert("duty".to_owned(), duty.clone());
    }
    let mut renumber = |park: &mut serde_json::Map<String, Value>,
                        list: &str|
     -> Result<std::collections::HashMap<u64, u32>, SaveError> {
        let mut map = std::collections::HashMap::new();
        for worker in park
            .get_mut(list)
            .and_then(Value::as_array_mut)
            .ok_or_else(|| invalid(&format!("park/{list}: missing or not an array")))?
        {
            let worker = worker
                .as_object_mut()
                .ok_or_else(|| invalid(&format!("park/{list}: entry is not an object")))?;
            let old = worker
                .get("id")
                .and_then(Value::as_u64)
                .ok_or_else(|| invalid(&format!("park/{list}: id missing")))?;
            map.insert(old, next);
            worker.insert("id".to_owned(), json!(next));
            worker.insert("shift".to_owned(), shift.clone());
            worker.insert("duty".to_owned(), duty.clone());
            next = next.saturating_add(1);
        }
        Ok(map)
    };
    let janitors = renumber(park, "janitors")?;
    let mechanics = renumber(park, "mechanics")?;
    let reassign = |park: &mut serde_json::Map<String, Value>,
                    list: &str,
                    field: &str,
                    map: &std::collections::HashMap<u64, u32>| {
        for task in park
            .get_mut(list)
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(old) = task.get(field).and_then(Value::as_u64) {
                task[field] = map.get(&old).map_or(Value::Null, |id| json!(id));
            }
        }
    };
    reassign(park, "litter", "assigned_janitor_id", &janitors);
    reassign(park, "facility_service", "assigned_janitor_id", &janitors);
    reassign(park, "maintenance", "assigned_mechanic_id", &mechanics);
    park.insert("next_staff_id".to_owned(), json!(next));
    Ok(value)
}

fn v21_add_conditions(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    let day = park
        .get("day")
        .and_then(Value::as_u64)
        .and_then(|day| u32::try_from(day).ok())
        .ok_or_else(|| invalid("park/day: missing or not a number"))?;
    let mut conditions = crate::conditions::Conditions::new(None);
    conditions.planned_through_day = day.saturating_add(crate::conditions::EVENT_LEAD_DAYS);
    conditions.next_event_day = day;
    park.insert(
        "conditions".to_owned(),
        serde_json::to_value(conditions).expect("conditions serialization"),
    );
    Ok(value)
}

/// Schema 21 (#116) adds education, donations, conservation milestones and grants. No guest has
/// learned anything yet, no talk is scheduled, nothing was donated or earned, and an older park
/// keeps the grants it had: none. Every ledger (today's and each history day's) gains zero
/// donation and grant income. The embedded catalog gains the built-in education sign and the
/// built-in sourced fact of every species it defines under a built-in key.
fn v20_add_education(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let content = value
        .get_mut("content")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("content: missing or not an object"))?;
    let species: HashSet<String> = content
        .get("species")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("content/species: missing or not an array"))?
        .iter()
        .filter_map(|species| species.get("key").and_then(Value::as_str))
        .map(str::to_owned)
        .collect();
    let facilities = content
        .get_mut("facilities")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("content/facilities: missing or not an array"))?;
    let defined: HashSet<String> = facilities
        .iter()
        .filter_map(|facility| facility.get("service").and_then(Value::as_str))
        .map(str::to_owned)
        .collect();
    if !defined.contains("sign") {
        for sign in built_in
            .facilities
            .iter()
            .filter(|facility| facility.service == "sign")
        {
            facilities.push(serde_json::to_value(sign).expect("facility serialization"));
        }
    }
    let facts: Vec<Value> = built_in
        .facts
        .iter()
        .filter(|fact| species.contains(&fact.species))
        .map(|fact| serde_json::to_value(fact).expect("fact serialization"))
        .collect();
    if !facts.is_empty() {
        content.insert("facts".to_owned(), Value::Array(facts));
    }
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    for guest in park
        .get_mut("guests")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/guests: missing or not an array"))?
    {
        guest
            .as_object_mut()
            .ok_or_else(|| invalid("park/guests: entry is not an object"))?
            .insert("lessons".to_owned(), json!([]));
    }
    let add_lines = |ledger: &mut Value| -> Result<(), SaveError> {
        let ledger = ledger
            .as_object_mut()
            .ok_or_else(|| invalid("park ledger: not an object"))?;
        for field in ["donation_income_cents", "grant_income_cents"] {
            ledger.insert(field.to_owned(), json!(0));
        }
        Ok(())
    };
    add_lines(
        park.get_mut("finance_today")
            .ok_or_else(|| invalid("park/finance_today: missing"))?,
    )?;
    for day in park
        .get_mut("finance")
        .and_then(|finance| finance.get_mut("history"))
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/finance/history: missing or not an array"))?
    {
        add_lines(
            day.get_mut("ledger")
                .ok_or_else(|| invalid("park/finance/history: day without a ledger"))?,
        )?;
    }
    park.insert(
        "education".to_owned(),
        serde_json::to_value(crate::education::Education::default())
            .expect("education serialization"),
    );
    Ok(value)
}

/// Schema 20 (#115) adds loans, the bounded day history and deficit days. Every ledger gains
/// zero interest, proceeds and repayments. The previous day's ledger becomes the history's one
/// day, with its cash reconstructed exactly from the ledgers (no older park could borrow, so
/// each day's cash changed by its profit): today opened at `cash − today's profit` and the
/// previous day opened at that less its own profit. A park from a built-in scenario gains that
/// scenario's credit line with nothing owed; any other park gets none. No day was in deficit.
fn v19_add_finances(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    let profit = |ledger: &serde_json::Map<String, Value>| -> Result<i64, SaveError> {
        let mut profit = 0_i64;
        for (field, cents) in ledger {
            let cents = cents
                .as_i64()
                .ok_or_else(|| invalid("park ledger: entry is not whole cents"))?;
            let signed = if field.ends_with("_income_cents") {
                cents
            } else {
                cents.checked_neg().unwrap_or(i64::MAX)
            };
            profit = profit
                .checked_add(signed)
                .ok_or_else(|| invalid("park ledger: out of range"))?;
        }
        Ok(profit)
    };
    let add_lines = |key: &str, park: &mut serde_json::Map<String, Value>| {
        if let Some(ledger) = park.get_mut(key).and_then(Value::as_object_mut) {
            for field in [
                "loan_interest_expense_cents",
                "loan_proceeds_cents",
                "loan_repayment_cents",
            ] {
                ledger.insert(field.to_owned(), json!(0));
            }
        }
    };
    let cash = park
        .get("cash_cents")
        .and_then(Value::as_i64)
        .ok_or_else(|| invalid("park/cash_cents: missing"))?;
    let day = park
        .get("day")
        .and_then(Value::as_u64)
        .ok_or_else(|| invalid("park/day: missing"))?;
    let today = park
        .get("finance_today")
        .and_then(Value::as_object)
        .ok_or_else(|| invalid("park/finance_today: missing or not an object"))?;
    let opening = cash
        .checked_sub(profit(today)?)
        .ok_or_else(|| invalid("park/finance_today: out of range"))?;
    let mut history = Vec::new();
    match park.remove("finance_previous") {
        None => return Err(invalid("park/finance_previous: missing")),
        Some(Value::Null) => {}
        Some(Value::Object(previous)) => {
            let previous_opening = opening
                .checked_sub(profit(&previous)?)
                .ok_or_else(|| invalid("park/finance_previous: out of range"))?;
            let mut ledger = Value::Object(previous);
            if let Some(ledger) = ledger.as_object_mut() {
                for field in [
                    "loan_interest_expense_cents",
                    "loan_proceeds_cents",
                    "loan_repayment_cents",
                ] {
                    ledger.insert(field.to_owned(), json!(0));
                }
            }
            history.push(json!({
                "day": day.saturating_sub(1),
                "opening_cash_cents": previous_opening,
                "closing_cash_cents": opening,
                "loan_balance_cents": 0,
                "ledger": ledger,
            }));
        }
        Some(_) => return Err(invalid("park/finance_previous: not an object")),
    }
    add_lines("finance_today", park);
    let terms = park
        .get("scenario")
        .and_then(|scenario| scenario.get("id"))
        .and_then(Value::as_str)
        .and_then(scenario::Scenario::built_in)
        .and_then(|scenario| scenario.loan_terms());
    let loan = super::finance::Loan::new(terms, 0);
    park.insert(
        "finance".to_owned(),
        json!({
            "opening_cash_cents": opening,
            "history": history,
            "loan": serde_json::to_value(loan).expect("loan serialization"),
            "deficit_days": 0,
            "deficit_streak_days": 0,
        }),
    );
    Ok(value)
}

/// Schema 19 (#113) adds utility plants, habitat utility supply and their ledger lines. Every
/// habitat has normal priority and nothing allocated yet (the first refresh after loading
/// computes it), the ledgers have spent nothing on utilities, and the embedded catalog gains
/// the built-in water pump and climate plant so older parks can build them. Species saved
/// before utilities existed keep drawing none, so no older park gains a new requirement.
fn v18_add_utilities(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let facilities = value
        .pointer_mut("/content/facilities")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("content/facilities: missing or not an array"))?;
    let defined: HashSet<String> = facilities
        .iter()
        .filter_map(|facility| facility.get("key").and_then(Value::as_str))
        .map(str::to_owned)
        .collect();
    for plant in built_in
        .facilities
        .iter()
        .filter(|facility| facility.utility.is_some() && !defined.contains(&facility.key))
    {
        facilities.push(serde_json::to_value(plant).expect("facility serialization"));
    }
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    for habitat in park
        .get_mut("habitats")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/habitats: missing or not an array"))?
    {
        habitat
            .as_object_mut()
            .ok_or_else(|| invalid("park/habitats: entry is not an object"))?
            .insert(
                "utilities".to_owned(),
                serde_json::to_value(crate::utility::HabitatUtilities::default())
                    .expect("utility serialization"),
            );
    }
    for key in ["finance_today", "finance_previous"] {
        let Some(ledger) = park.get_mut(key) else {
            return Err(invalid(&format!("park/{key}: missing")));
        };
        if ledger.is_null() && key == "finance_previous" {
            continue;
        }
        let ledger = ledger
            .as_object_mut()
            .ok_or_else(|| invalid(&format!("park/{key}: not an object")))?;
        for field in [
            "utility_operation_expense_cents",
            "utility_replacement_expense_cents",
        ] {
            ledger.insert(field.to_owned(), json!(0));
        }
    }
    Ok(value)
}

/// Schema 17 (#108) lets compatible species share a habitat. A habitat's one species and its
/// welfare become its single resident (a habitat without animals has none), so every
/// single-species park keeps exactly its welfare and behaviour. The embedded catalog gains the
/// built-in mixed-exhibit profiles for the species it defines, so older parks can mix too.
fn v16_add_residents(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let content = value
        .get_mut("content")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("content: missing or not an object"))?;
    let defined: HashSet<String> = content
        .get("species")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("content/species: missing or not an array"))?
        .iter()
        .filter_map(|species| species.get("key").and_then(Value::as_str))
        .map(str::to_owned)
        .collect();
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let pairings: Vec<&content::SpeciesPairing> = built_in
        .species_compatibility
        .iter()
        .filter(|pairing| pairing.species.iter().all(|key| defined.contains(key)))
        .collect();
    content.insert(
        "species_compatibility".to_owned(),
        serde_json::to_value(pairings).expect("pairing serialization"),
    );
    for habitat in value
        .pointer_mut("/park/habitats")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/habitats: missing or not an array"))?
    {
        let habitat = habitat
            .as_object_mut()
            .ok_or_else(|| invalid("park/habitats: entry is not an object"))?;
        let species = habitat
            .remove("species")
            .ok_or_else(|| invalid("park/habitats: entry has no species"))?;
        let welfare = habitat
            .remove("welfare")
            .ok_or_else(|| invalid("park/habitats: entry has no welfare"))?;
        let stocked = habitat
            .get("animals")
            .and_then(Value::as_array)
            .is_some_and(|animals| !animals.is_empty());
        let residents = if species.is_null() || !stocked {
            json!([])
        } else {
            json!([{ "species": species, "welfare": welfare }])
        };
        habitat.insert("residents".to_owned(), residents);
    }
    Ok(value)
}

/// Schema 16 (#106) gives the player prices. The park opens at the admission price its embedded
/// catalog charged, with an empty gate record (older parks never counted groups turned away)
/// and no campaign; every stand charges its definition's price, which was the only price; a
/// guest already at a stand's window agreed that price and every other visit has agreed none;
/// stand ledgers count no price complaints yet and finance ledgers no marketing.
fn v15_add_pricing(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let admission = value
        .pointer("/content/balance/admission_price_cents")
        .and_then(Value::as_i64)
        .ok_or_else(|| invalid("content/balance/admission_price_cents: missing"))?;
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    park.insert(
        "pricing".to_owned(),
        serde_json::to_value(super::pricing::Pricing::new(admission))
            .expect("pricing serialization"),
    );
    let mut stand_prices = std::collections::HashMap::new();
    for stand in park
        .get_mut("concessions")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/concessions: missing or not an array"))?
    {
        let price = stand
            .pointer("/definition/price_cents")
            .and_then(Value::as_i64)
            .ok_or_else(|| invalid("park/concessions: entry has no definition price"))?;
        let id = stand.get("id").and_then(Value::as_u64);
        let Some(ops) = stand.get_mut("stand").and_then(Value::as_object_mut) else {
            continue;
        };
        ops.insert("price_cents".to_owned(), json!(price));
        for period in ["today", "total"] {
            ops.get_mut(period)
                .and_then(|ledger| ledger.get_mut("lost"))
                .and_then(Value::as_object_mut)
                .ok_or_else(|| invalid("park/concessions: stand ledger has no lost demand"))?
                .insert("too_expensive".to_owned(), json!(0));
        }
        if let Some(id) = id {
            stand_prices.insert(id, price);
        }
    }
    for guest in park
        .get_mut("guests")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/guests: missing or not an array"))?
    {
        let serving = guest.get("state").and_then(Value::as_str) == Some("using_facility");
        let Some(visit) = guest.get_mut("visit").and_then(Value::as_object_mut) else {
            continue;
        };
        let agreed = visit
            .get("facility_id")
            .and_then(Value::as_u64)
            .and_then(|id| stand_prices.get(&id))
            .filter(|_| serving)
            .copied()
            .unwrap_or(0);
        visit.insert("price_cents".to_owned(), json!(agreed));
    }
    for key in ["finance_today", "finance_previous"] {
        if let Some(ledger) = park.get_mut(key).and_then(Value::as_object_mut) {
            ledger.insert("marketing_expense_cents".to_owned(), json!(0));
        }
    }
    Ok(value)
}

/// Schema 14 (#103) brings visitors in groups. Every guest of an older park arrived alone, so
/// each becomes a group of one (IDs in guest order, admitted alone) with the profile its group
/// ID draws, no favourite species and no plan yet; guests start uncrowded with no exit decided,
/// and the visit record counts those groups as arrived with no exits yet.
/// Schema 15 (#104) makes keeper supplies physical. Schema 14 took a job's feed crate off the
/// shelf (or paid its cleaning) at dispatch, so a job that had reserved supplies holds them
/// already: a feeding job's crate is carried by its worker (who gains `carrying_feed`), and a
/// cleaning job's supplies are prepaid, never charged again. Every other job holds nothing.
fn v14_physical_keeper_care(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    let mut carriers = HashSet::new();
    for job in park
        .get_mut("care_jobs")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/care_jobs: missing or not an array"))?
    {
        let job = job
            .as_object_mut()
            .ok_or_else(|| invalid("park/care_jobs: entry is not an object"))?;
        let reserved = job
            .remove("supplies_reserved")
            .and_then(|reserved| reserved.as_bool())
            .ok_or_else(|| invalid("park/care_jobs: entry has no supplies_reserved"))?;
        let category = job.get("category").and_then(Value::as_str);
        let supply = match (reserved, category) {
            (true, Some("feeding")) => "feed_carried",
            (true, Some("cleaning")) => "cleaning_prepaid",
            _ => "none",
        };
        if supply == "feed_carried"
            && job.get("state").and_then(Value::as_str) == Some("in_progress")
            && let Some(worker) = job
                .get("keeper_ids")
                .and_then(Value::as_array)
                .and_then(|crew| crew.first())
                .and_then(Value::as_u64)
        {
            carriers.insert(worker);
        }
        job.insert("supply".to_owned(), json!(supply));
    }
    for keeper in park
        .get_mut("keepers")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/keepers: missing or not an array"))?
    {
        let keeper = keeper
            .as_object_mut()
            .ok_or_else(|| invalid("park/keepers: entry is not an object"))?;
        let id = keeper.get("id").and_then(Value::as_u64);
        let carrying = id.is_some_and(|id| carriers.contains(&id));
        keeper.insert("carrying_feed".to_owned(), json!(carrying));
    }
    Ok(value)
}

fn v13_add_visitor_groups(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    let mut groups = Vec::new();
    for guest in park
        .get_mut("guests")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/guests: missing or not an array"))?
    {
        let guest = guest
            .as_object_mut()
            .ok_or_else(|| invalid("park/guests: entry is not an object"))?;
        let id = guest
            .get("id")
            .and_then(Value::as_u64)
            .ok_or_else(|| invalid("park/guests: entry has no id"))?;
        let group_id = groups.len() as u32 + 1;
        guest.insert("group_id".to_owned(), json!(group_id));
        guest.insert("crowd_minutes".to_owned(), json!(0));
        guest.insert("exit".to_owned(), Value::Null);
        groups.push(json!({
            "id": group_id,
            "profile": super::visit::group_plan(group_id).0,
            "favorite_species": null,
            "admitted": 1,
            "members": [id],
            "waiting_minutes": 0,
            "plan": "",
        }));
    }
    let arrived = park
        .get("next_guest_id")
        .and_then(Value::as_u64)
        .ok_or_else(|| invalid("park/next_guest_id: missing"))?
        .saturating_sub(1);
    park.insert("next_group_id".to_owned(), json!(groups.len() + 1));
    park.insert("groups".to_owned(), Value::Array(groups));
    park.insert(
        "visits".to_owned(),
        serde_json::to_value(super::visit::VisitRecord {
            groups_arrived: u32::try_from(arrived).unwrap_or(u32::MAX),
            ..Default::default()
        })
        .expect("visit record serialization"),
    );
    Ok(value)
}

/// Schema 13 (#102) staffs the food and drink stands. Every stand definition in the embedded
/// catalog (and every built stand's owned copy) gains the built-in service model of its
/// service, and the catalog's staff costs gain the vendor wage. Built stands open with one
/// vendor, full stock, automatic restocking, no queue and a ledger that starts from their
/// recorded sales and revenue; guests arrive at their spending budget; ledgers gain the vendor
/// wage and stock lines.
fn v12_add_staffed_stands(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let service_of = |service: &str| {
        built_in
            .facilities
            .iter()
            .find(|facility| facility.service == service)
            .and_then(|facility| facility.stand)
    };
    let add_service = |facility: &mut Value| -> Result<Option<content::StandService>, SaveError> {
        let facility = facility
            .as_object_mut()
            .ok_or_else(|| invalid("facility definition is not an object"))?;
        let service = facility
            .get("service")
            .and_then(Value::as_str)
            .and_then(service_of);
        if let Some(service) = service {
            facility.insert(
                "stand".to_owned(),
                serde_json::to_value(service).expect("stand service serialization"),
            );
        }
        Ok(service)
    };
    let content = value
        .get_mut("content")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("content: missing or not an object"))?;
    for facility in content
        .get_mut("facilities")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("content/facilities: missing or not an array"))?
    {
        add_service(facility)?;
    }
    content
        .get_mut("balance")
        .and_then(|balance| balance.get_mut("staff"))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("content/balance/staff: missing or not an object"))?
        .insert(
            "vendor".to_owned(),
            serde_json::to_value(built_in.balance.staff.vendor).expect("vendor serialization"),
        );
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    for stand in park
        .get_mut("concessions")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/concessions: missing or not an array"))?
    {
        let service = add_service(
            stand
                .get_mut("definition")
                .ok_or_else(|| invalid("park/concessions: entry has no definition"))?,
        )?;
        let stand = stand
            .as_object_mut()
            .ok_or_else(|| invalid("park/concessions: entry is not an object"))?;
        let state = match service {
            None => Value::Null,
            Some(service) => {
                let number = |key: &str| stand.get(key).and_then(Value::as_i64).unwrap_or(0);
                let price = stand["definition"]["price_cents"].as_i64().unwrap_or(0);
                let ledger = |served: i64, revenue: i64| {
                    json!({
                        "served": served,
                        "revenue_cents": revenue,
                        "wait_minutes": 0,
                        "stock_cost_cents": 0,
                        "wage_cents": 0,
                        "upkeep_cents": 0,
                        "repair_cents": 0,
                        "lost": {
                            "queue_full": 0,
                            "gave_up": 0,
                            "unaffordable": 0,
                            "closed": 0,
                            "unstaffed": 0,
                            "out_of_stock": 0,
                            "broken_down": 0,
                        },
                    })
                };
                let today = number("sales_today");
                json!({
                    "open": true,
                    "vendors": 1,
                    "stock": service.stock_capacity,
                    "auto_restock": true,
                    "delivery_due": null,
                    "queue": [],
                    "today": ledger(today, today.saturating_mul(price)),
                    "total": ledger(number("total_sales"), number("total_revenue_cents")),
                })
            }
        };
        stand.insert("stand".to_owned(), state);
    }
    for guest in park
        .get_mut("guests")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/guests: missing or not an array"))?
    {
        let guest = guest
            .as_object_mut()
            .ok_or_else(|| invalid("park/guests: entry is not an object"))?;
        let id = guest
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|id| u32::try_from(id).ok())
            .ok_or_else(|| invalid("park/guests: entry has no id"))?;
        guest.insert(
            "cash_cents".to_owned(),
            json!(super::stand::guest_budget(id)),
        );
    }
    for key in ["finance_today", "finance_previous"] {
        if let Some(ledger) = park.get_mut(key).and_then(Value::as_object_mut) {
            ledger.insert("vendor_wages_expense_cents".to_owned(), json!(0));
            ledger.insert("stand_stock_expense_cents".to_owned(), json!(0));
        }
    }
    Ok(value)
}

/// Schema 12 (#101) adds guest-comfort facilities. Facility definitions gain a capacity (0 for
/// stands and landmarks) and the embedded catalog gains the built-in toilets, bench and litter
/// bin so older parks can meet the new need; a scenario's facility allow-list gains them too.
/// Stands start clean, empty and unreserved; guests arrive at the starting bladder level with
/// no errand; janitors' litter targets become tagged targets; no facility service is open.
fn v11_add_guest_comfort(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let facilities = value
        .get_mut("content")
        .and_then(|content| content.get_mut("facilities"))
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("content/facilities: missing or not an array"))?;
    for facility in facilities.iter_mut() {
        facility
            .as_object_mut()
            .ok_or_else(|| invalid("content/facilities: entry is not an object"))?
            .insert("capacity".to_owned(), json!(0));
    }
    let mut added = Vec::new();
    for facility in built_in
        .facilities
        .iter()
        .filter(|facility| matches!(facility.service.as_str(), "toilet" | "bench" | "bin"))
    {
        if !facilities
            .iter()
            .any(|existing| existing["key"] == facility.key.as_str())
        {
            facilities.push(serde_json::to_value(facility).expect("facility serialization"));
            added.push(facility.key.clone());
        }
    }
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    if let Some(allowed) = park
        .get_mut("unlocks")
        .and_then(|unlocks| unlocks.get_mut("facilities"))
        .and_then(Value::as_array_mut)
    {
        allowed.extend(added.into_iter().map(Value::from));
    }
    for stand in park
        .get_mut("concessions")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/concessions: missing or not an array"))?
    {
        let stand = stand
            .as_object_mut()
            .ok_or_else(|| invalid("park/concessions: entry is not an object"))?;
        if let Some(definition) = stand.get_mut("definition").and_then(Value::as_object_mut) {
            definition.insert("capacity".to_owned(), json!(0));
        }
        stand.insert("slots".to_owned(), json!([]));
        stand.insert("cleanliness".to_owned(), json!(100));
        stand.insert("fill".to_owned(), json!(0));
        stand.insert("total_uses".to_owned(), json!(0));
    }
    for guest in park
        .get_mut("guests")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/guests: missing or not an array"))?
    {
        let guest = guest
            .as_object_mut()
            .ok_or_else(|| invalid("park/guests: entry is not an object"))?;
        guest.insert("bladder".to_owned(), json!(super::comfort::ARRIVAL_BLADDER));
        guest.insert("visit".to_owned(), Value::Null);
        guest.insert("unmet_need".to_owned(), Value::Null);
        guest.insert("next_need_check".to_owned(), json!(0));
    }
    for janitor in park
        .get_mut("janitors")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/janitors: missing or not an array"))?
    {
        let janitor = janitor
            .as_object_mut()
            .ok_or_else(|| invalid("park/janitors: entry is not an object"))?;
        let target = match janitor.remove("target_litter_id") {
            Some(Value::Null) | None => Value::Null,
            Some(id) => json!({ "litter": id }),
        };
        janitor.insert("target".to_owned(), target);
    }
    park.insert("facility_service".to_owned(), json!([]));
    park.insert("next_facility_service_id".to_owned(), json!(1));
    Ok(value)
}

/// Schema 11 (#99) adds purchasable land. Earlier parks had no parcels, so the park owns every
/// tile of its map; their ledgers gain an empty land-purchase line.
fn v10_add_land(mut value: Value) -> Result<Value, SaveError> {
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| SaveError::new("invalid_save", "park: missing or not an object"))?;
    park.insert("land".to_owned(), json!([]));
    for key in ["finance_today", "finance_previous"] {
        if let Some(ledger) = park.get_mut(key).and_then(Value::as_object_mut) {
            ledger.insert("land_expense_cents".to_owned(), json!(0));
        }
    }
    Ok(value)
}

/// Schema 10 (#98) gives every path tile an access class. Earlier parks had only one kind of
/// path, which guests and staff both walked, so every `"path"` tile becomes a public path.
fn v9_classify_paths(mut value: Value) -> Result<Value, SaveError> {
    let tiles = value
        .get_mut("park")
        .and_then(|park| park.get_mut("tiles"))
        .and_then(Value::as_array_mut)
        .ok_or_else(|| SaveError::new("invalid_save", "park/tiles: missing or not an array"))?;
    for tile in tiles.iter_mut().filter(|tile| *tile == "path") {
        *tile = json!({ "path": "public" });
    }
    Ok(value)
}

/// Schema 8 drops the embedded catalog's own `schema_version`: Serde's strict typed catalog is
/// the content schema and the session's `content_digest` its identity, so no hand-bumped
/// content number remains.
fn drop_content_schema_version(mut value: Value) -> Result<Value, SaveError> {
    value
        .get_mut("content")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| SaveError::new("invalid_save", "content: missing or not an object"))?
        .remove("schema_version");
    Ok(value)
}

/// Schema 2 (#91) records the park's scenario source, landmarks, unlocks and objectives.
/// Every schema 1 park was the fixed 20x14 empty starter layout with all content unlocked.
fn v1_to_v2(mut value: Value) -> Result<Value, SaveError> {
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| SaveError::new("invalid_save", "park: missing or not an object"))?;
    park.insert("entrance".to_owned(), json!({ "x": 0, "y": 7 }));
    park.insert("depot".to_owned(), json!({ "x": 2, "y": 6 }));
    park.insert(
        "scenario".to_owned(),
        json!({
            "id": "empty-starter",
            "title": "Empty meadow",
            "seed": 0,
            "digest": null,
            "opening_focus": { "x": 4, "y": 7 },
        }),
    );
    park.insert("unlocks".to_owned(), json!({}));
    park.insert("objectives".to_owned(), json!([]));
    Ok(value)
}

/// Schema 3 (#93) replaces the fixed keeper-training steps with the guided opening scenario:
/// the guide's progress is the park's objective progress. Keeper-training parks (the
/// `empty-starter` scenario, now the guided `first-zoo`) receive the opening objectives,
/// unfinished, and keep their guide status; every other park's guide is off.
fn v2_to_v3(mut value: Value) -> Result<Value, SaveError> {
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| SaveError::new("invalid_save", "park: missing or not an object"))?;
    let keeper_training = park
        .get("scenario")
        .and_then(|scenario| scenario.get("id"))
        .and_then(Value::as_str)
        == Some("empty-starter");
    let status = if keeper_training {
        park.get("tutorial")
            .and_then(|tutorial| tutorial.get("status"))
            .and_then(Value::as_str)
            .filter(|status| matches!(*status, "active" | "skipped" | "completed"))
            .ok_or_else(|| SaveError::new("invalid_save", "park/tutorial/status: missing"))?
            .to_owned()
    } else {
        "off".to_owned()
    };
    if keeper_training {
        let opening = scenario::Scenario::built_in(scenario::DEFAULT_SCENARIO_ID)
            .expect("the opening scenario is built in");
        park["scenario"]["id"] = json!(scenario::DEFAULT_SCENARIO_ID);
        park.insert(
            "objectives".to_owned(),
            serde_json::to_value(opening.objective_progress())
                .expect("objective serialization is infallible"),
        );
    }
    park.insert("tutorial".to_owned(), json!({ "status": status }));
    Ok(value)
}

/// Schema 4 (#94) saves the park's alerts. An older park starts without any; loading re-reads
/// the park's conditions at once, so its current problems reappear first seen at load time.
fn v3_to_v4(mut value: Value) -> Result<Value, SaveError> {
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| SaveError::new("invalid_save", "park: missing or not an object"))?;
    park.insert("alerts".to_owned(), json!([]));
    Ok(value)
}

/// Schema 5 (#95) stores each habitat as its enclosed tiles instead of a rectangle, so fences
/// can take any simple orthogonal shape. Every schema 4 habitat becomes the row-major tiles of
/// its rectangle; area, capacity, fence, gate and ownership stay exactly as they were.
fn v4_to_v5(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let habitats = value
        .get_mut("park")
        .and_then(|park| park.get_mut("habitats"))
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/habitats: missing or not an array"))?;
    for habitat in habitats {
        let habitat = habitat
            .as_object_mut()
            .ok_or_else(|| invalid("park/habitats: entry is not an object"))?;
        let mut field = |name: &str| {
            habitat
                .remove(name)
                .and_then(|value| value.as_u64())
                .and_then(|value| u32::try_from(value).ok())
                .ok_or_else(|| invalid(&format!("park/habitats/{name}: missing")))
        };
        let (x, y, width, height) = (field("x")?, field("y")?, field("width")?, field("height")?);
        if width == 0 || height == 0 || width > 1024 || height > 1024 {
            return Err(invalid("park/habitats: footprint out of range"));
        }
        habitat.remove("orientation");
        let tiles = x
            .checked_add(width)
            .zip(y.checked_add(height))
            .map(|_| shape::rect_tiles(x, y, width, height))
            .ok_or_else(|| invalid("park/habitats: footprint out of range"))?;
        habitat.insert(
            "tiles".to_owned(),
            serde_json::to_value(tiles).expect("tile serialization is infallible"),
        );
    }
    Ok(value)
}

/// Schema 6 (#95) moves fences into content (catalog schema 3): the one implicit fence becomes
/// a `wooden_rail` type with exactly the old segment price and upkeep, the built-in `steel_mesh`
/// type joins it, every species gains its built-in minimum fence height (0 for species the
/// built-in catalog does not know), and every habitat is fenced with the wooden rail. Prices,
/// upkeep and every habitat's outcomes stay as they were.
fn v5_to_v6(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let content = value
        .get_mut("content")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("content: missing or not an object"))?;
    let mut take = |section: &str, field: &str| {
        content
            .get_mut("balance")
            .and_then(|balance| balance.get_mut(section))
            .and_then(Value::as_object_mut)
            .and_then(|section| section.remove(field))
            .ok_or_else(|| invalid(&format!("content/balance/{section}/{field}: missing")))
    };
    let segment_cents = take("construction", "fence_segment_cents")?;
    let segment_hourly_cents = take("upkeep", "fence_segment_hourly_cents")?;
    let wooden = json!({
        "key": "wooden_rail",
        "label": "Wooden rail",
        "material": "wood",
        "height_cm": built_in.fences[0].height_cm,
        "segment_cents": segment_cents,
        "segment_hourly_cents": segment_hourly_cents,
    });
    let steel = built_in
        .fences
        .iter()
        .find(|fence| fence.key == "steel_mesh")
        .expect("the built-in catalog has steel mesh");
    let minimum = |key: Option<&str>| {
        built_in
            .species
            .iter()
            .find(|species| Some(species.key.as_str()) == key)
            .map_or(0, |species| species.minimum_fence_height_cm)
    };
    let add_minimum = |species: &mut Value| -> Result<(), SaveError> {
        let height = minimum(species.get("key").and_then(Value::as_str));
        species
            .as_object_mut()
            .ok_or_else(|| invalid("species: entry is not an object"))?
            .insert("minimum_fence_height_cm".to_owned(), json!(height));
        Ok(())
    };
    for species in content
        .get_mut("species")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("content/species: missing or not an array"))?
    {
        add_minimum(species)?;
    }
    content.insert(
        "fences".to_owned(),
        json!([
            wooden,
            serde_json::to_value(steel).expect("fence serialization")
        ]),
    );
    content.insert("schema_version".to_owned(), json!(3));
    let habitats = value
        .get_mut("park")
        .and_then(|park| park.get_mut("habitats"))
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/habitats: missing or not an array"))?;
    for habitat in habitats {
        if let Some(species) = habitat.get_mut("species").filter(|s| s.is_object()) {
            add_minimum(species)?;
        }
        habitat
            .as_object_mut()
            .ok_or_else(|| invalid("park/habitats: entry is not an object"))?
            .insert("fence".to_owned(), wooden.clone());
    }
    Ok(value)
}

/// Schema 7 (#96) replaces each habitat's animal count with individual animal records. Every
/// counted animal becomes an adult with a park-wide ID allocated in habitat then slot order,
/// standing on the tile the old slot formula placed it at the saved minute, keeping its old
/// animation phase as its cosmetic seed, rested and about to choose where to walk. Animals
/// whose arrival predates the records count as arriving on day 1.
fn v6_to_v7(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    let number = |park: &serde_json::Map<String, Value>, name: &str| {
        park.get(name)
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| invalid(&format!("park/{name}: missing")))
    };
    let minute_of_day = number(park, "minute_of_day")?;
    let day = number(park, "day")?;
    let now =
        u64::from(day.saturating_sub(1)) * u64::from(MINUTES_PER_DAY) + u64::from(minute_of_day);
    let mut next_id: u32 = 1;
    let habitats = park
        .get_mut("habitats")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/habitats: missing or not an array"))?;
    for habitat in habitats {
        let habitat = habitat
            .as_object_mut()
            .ok_or_else(|| invalid("park/habitats: entry is not an object"))?;
        let count = habitat
            .remove("animals")
            .and_then(|value| value.as_u64())
            .and_then(|value| u32::try_from(value).ok())
            .filter(|count| *count <= 1024)
            .ok_or_else(|| invalid("park/habitats/animals: missing or out of range"))?;
        let id = number(habitat, "id")?;
        let tiles: Vec<Position> = habitat
            .get("tiles")
            .cloned()
            .and_then(|tiles| serde_json::from_value(tiles).ok())
            .ok_or_else(|| invalid("park/habitats/tiles: missing"))?;
        let species = habitat
            .get("species")
            .and_then(|species| species.get("key"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let mut animals = Vec::new();
        if count > 0 && (species.is_none() || tiles.is_empty()) {
            return Err(invalid(
                "park/habitats: animals without a species or enclosure",
            ));
        }
        if let Some(species) = species {
            for slot in 0..count {
                let seed = (slot.saturating_mul(17).saturating_add(id.saturating_mul(7))) % 100;
                animals.push(animal::Animal {
                    id: next_id,
                    species: species.clone(),
                    name: animal::default_name(animal::seed_for(next_id)),
                    sex: animal::sex_for(animal::seed_for(next_id)),
                    born_day: 0,
                    mother: None,
                    father: None,
                    pregnancy: None,
                    last_birth_day: None,
                    paused_age_days: 0,
                    arrived_day: 1,
                    cosmetic_seed: seed,
                    position: animal::arrival_tile(
                        &animal::roam_tiles(&tiles),
                        id,
                        slot,
                        minute_of_day,
                    ),
                    activity: animal::Activity::Resting { until_minute: now },
                    energy: 100,
                    hunger: 0,
                    thirst: 0,
                    decisions: 0,
                    health: crate::health::Health::default(),
                });
                next_id = next_id.saturating_add(1);
            }
        }
        let mut animals =
            serde_json::to_value(animals).expect("animal serialization is infallible");
        // Schema 7 animals had no health record or needs; schemas 18 (#109) and 25 (#107)
        // add them. They stored an adult life stage where schema 26 (#110) records a birth day.
        for animal in animals.as_array_mut().into_iter().flatten() {
            if let Some(animal) = animal.as_object_mut() {
                animal.remove("health");
                animal.remove("hunger");
                animal.remove("thirst");
                animal.remove("born_day");
                animal.insert("life_stage".to_owned(), json!("adult"));
            }
        }
        habitat.insert("animals".to_owned(), animals);
    }
    park.insert("next_animal_id".to_owned(), json!(next_id));
    Ok(value)
}

/// Schema 9 (#97) gives habitats an environment and its catalog the matching content. The flat shelter price
/// becomes the `basic_shelter` object's price beside the built-in furnishings and terrain
/// prices; every species gains its built-in habitat requirements (species the built-in catalog
/// does not know need only shelter, as before); a habitat that had a shelter gets one basic
/// shelter object on its default tile, with object IDs allocated in habitat order. Terrain
/// starts as level grass everywhere.
fn v8_add_habitat_environments(mut value: Value) -> Result<Value, SaveError> {
    let invalid = |message: &str| SaveError::new("invalid_save", message.to_owned());
    let built_in = Catalog::parse(content::DEFAULT_DOCUMENT).expect("valid built-in catalog");
    let content = value
        .get_mut("content")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("content: missing or not an object"))?;
    let balance = content
        .get_mut("balance")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("content/balance: missing"))?;
    let shelter_cents = balance
        .get_mut("habitat_care")
        .and_then(Value::as_object_mut)
        .and_then(|care| care.remove("shelter_cents"))
        .ok_or_else(|| invalid("content/balance/habitat_care/shelter_cents: missing"))?;
    balance.insert(
        "habitat_environment".to_owned(),
        serde_json::to_value(&built_in.balance.habitat_environment)
            .expect("environment cost serialization"),
    );
    let mut objects =
        serde_json::to_value(&built_in.habitat_objects).expect("habitat object serialization");
    for object in objects
        .as_array_mut()
        .expect("objects serialize as an array")
    {
        if object["key"] == "basic_shelter" {
            object["build_cents"] = shelter_cents.clone();
        }
    }
    content.insert("habitat_objects".to_owned(), objects.clone());
    let requirements = |key: Option<&str>| {
        built_in
            .species
            .iter()
            .find(|species| Some(species.key.as_str()) == key)
            .map_or_else(
                || {
                    json!({
                        "ground_cover": "grass",
                        "ground_cover_percent": 0,
                        "shallow_water_tiles": 0,
                        "deep_water_tiles": 0,
                        "shelter": true,
                        "enrichment": false,
                    })
                },
                |species| {
                    serde_json::to_value(&species.habitat).expect("requirement serialization")
                },
            )
    };
    let add_requirements = |species: &mut Value| -> Result<(), SaveError> {
        let needs = requirements(species.get("key").and_then(Value::as_str));
        species
            .as_object_mut()
            .ok_or_else(|| invalid("species: entry is not an object"))?
            .insert("habitat".to_owned(), needs);
        Ok(())
    };
    for species in content
        .get_mut("species")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("content/species: missing or not an array"))?
    {
        add_requirements(species)?;
    }
    let shelter = objects
        .as_array()
        .and_then(|objects| {
            objects
                .iter()
                .find(|object| object["key"] == "basic_shelter")
        })
        .cloned()
        .expect("the built-in catalog has a basic shelter");
    let park = value
        .get_mut("park")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| invalid("park: missing or not an object"))?;
    let mut next_id: u32 = 1;
    for habitat in park
        .get_mut("habitats")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("park/habitats: missing or not an array"))?
    {
        if let Some(species) = habitat.get_mut("species").filter(|s| s.is_object()) {
            add_requirements(species)?;
        }
        let habitat = habitat
            .as_object_mut()
            .ok_or_else(|| invalid("park/habitats: entry is not an object"))?;
        let sheltered = habitat
            .remove("has_shelter")
            .and_then(|value| value.as_bool())
            .ok_or_else(|| invalid("park/habitats/has_shelter: missing"))?;
        let mut objects = Vec::new();
        if sheltered {
            let tiles: Vec<Position> = habitat
                .get("tiles")
                .cloned()
                .and_then(|tiles| serde_json::from_value(tiles).ok())
                .ok_or_else(|| invalid("park/habitats/tiles: missing"))?;
            let gate: Position = habitat
                .get("service_gate")
                .and_then(|gate| {
                    Some(Position {
                        x: u32::try_from(gate.get("x")?.as_u64()?).ok()?,
                        y: u32::try_from(gate.get("y")?.as_u64()?).ok()?,
                    })
                })
                .ok_or_else(|| invalid("park/habitats/service_gate: missing"))?;
            let position = environment::default_object_tile(
                &tiles,
                &environment::Environment::default(),
                gate,
            )
            .ok_or_else(|| invalid("park/habitats: no tile for the migrated shelter"))?;
            objects.push(json!({ "id": next_id, "definition": shelter, "position": position }));
            next_id = next_id.saturating_add(1);
        }
        habitat.insert(
            "environment".to_owned(),
            json!({ "terrain": [], "objects": objects }),
        );
    }
    park.insert("next_habitat_object_id".to_owned(), json!(next_id));
    Ok(value)
}

impl GameState {
    /// Structural checks a loaded park must pass beyond the per-tick invariants: dimensions,
    /// fixed landmarks, unique ordered IDs, resolvable references and value ranges.
    pub(crate) fn save_violation(&self) -> Option<String> {
        self.save_violation_result().err()
    }

    fn save_violation_result(&self) -> Result<(), String> {
        self.scenario_violation()?;
        if let Some(violation) = self.conditions.violation(self.day, self.minute_of_day) {
            return Err(violation);
        }
        self.land_violation()?;
        if let Some(violation) = self.environment_save_violation() {
            return Err(violation);
        }
        if let Some(violation) = self.decoration_save_violation() {
            return Err(violation);
        }
        if let Some(violation) = self.invariant_violation() {
            return Err(violation);
        }
        if self.day == 0 || self.minute_of_day >= MINUTES_PER_DAY {
            return Err(format!(
                "clock day {} minute {} is out of range",
                self.day, self.minute_of_day
            ));
        }
        ordered(
            "litter",
            self.litter.iter().map(|task| task.id),
            self.next_litter_id,
        )?;
        ordered(
            "maintenance",
            self.maintenance.iter().map(|task| task.id),
            self.next_maintenance_id,
        )?;
        let in_bounds = |name: &str, id: u32, x: u32, y: u32| {
            if x < self.width && y < self.height {
                Ok(())
            } else {
                Err(format!("{name} {id} stands outside the park at {x},{y}"))
            }
        };
        let percent = |name: &str, id: u32, values: &[u32]| {
            if values.iter().all(|value| *value <= 100) {
                Ok(())
            } else {
                Err(format!("{name} {id} has a rating above 100"))
            }
        };

        // Landmarks and tile ownership.
        if self.tile(self.entrance.x, self.entrance.y) != Some(TileKind::Entrance) {
            return Err("the entrance tile is missing".to_owned());
        }
        let depot = self.depot_position();
        if self.tile(depot.x, depot.y) != Some(TileKind::AnimalCareDepot) {
            return Err("the animal-care depot tile is missing".to_owned());
        }
        let habitat_ids: HashSet<u32> = self.habitats.iter().map(|h| h.id).collect();
        let concession_ids: HashSet<u32> = self.concessions.iter().map(|c| c.id).collect();
        for y in 0..self.height {
            for x in 0..self.width {
                match self.tile(x, y) {
                    Some(TileKind::Entrance) if (x, y) != (self.entrance.x, self.entrance.y) => {
                        return Err(format!("a second entrance tile at {x},{y}"));
                    }
                    Some(TileKind::AnimalCareDepot) if (x, y) != (depot.x, depot.y) => {
                        return Err(format!("a second depot tile at {x},{y}"));
                    }
                    Some(TileKind::Habitat(id)) if !habitat_ids.contains(&id) => {
                        return Err(format!("tile {x},{y} belongs to missing habitat {id}"));
                    }
                    Some(TileKind::Concession(id)) if !concession_ids.contains(&id) => {
                        return Err(format!("tile {x},{y} belongs to missing concession {id}"));
                    }
                    _ => {}
                }
            }
        }
        for habitat in &self.habitats {
            let id = habitat.id;
            if habitat
                .tiles
                .iter()
                .any(|tile| tile.x >= self.width || tile.y >= self.height)
            {
                return Err(format!("habitat {id} footprint leaves the park"));
            }
            let ordered = habitat
                .tiles
                .windows(2)
                .all(|pair| (pair[0].y, pair[0].x) < (pair[1].y, pair[1].x));
            if !ordered || shape::clockwise_fence(&habitat.tiles).is_none() {
                return Err(format!("habitat {id} is not one simple enclosure"));
            }
            if !habitat.fence_segments().contains(&habitat.service_gate) {
                return Err(format!("habitat {id} service gate is not on its fence"));
            }
            let owned = habitat
                .tiles
                .iter()
                .all(|tile| self.tile(tile.x, tile.y) == Some(TileKind::Habitat(id)));
            let tiles = self
                .tiles
                .iter()
                .filter(|tile| **tile == TileKind::Habitat(id))
                .count();
            if !owned || tiles != habitat.area() as usize {
                return Err(format!("habitat {id} tiles do not match its footprint"));
            }
            if !self.catalog.fences.contains(&habitat.fence) {
                return Err(format!(
                    "habitat {id} fence {} does not match the content",
                    habitat.fence.key
                ));
            }
            // Residents (species, compatibility, welfare) are checked with the animals (#108).
            percent(
                "habitat",
                id,
                &[habitat.food, habitat.water, habitat.cleanliness],
            )?;
        }
        for stand in &self.concessions {
            in_bounds("concession", stand.id, stand.x, stand.y)?;
            if self.tile(stand.x, stand.y) != Some(TileKind::Concession(stand.id)) {
                return Err(format!("concession {} has no tile", stand.id));
            }
            if !self
                .catalog
                .facilities
                .iter()
                .any(|facility| same_facility(facility, &stand.definition))
            {
                return Err(format!(
                    "concession {} uses facility {} that does not match the content",
                    stand.id, stand.definition.key
                ));
            }
            percent("concession", stand.id, &[stand.condition])?;
        }

        // Staff, tasks and their references.
        let zone_ids: HashSet<u32> = self.work_zones.iter().map(|z| z.id).collect();
        let keeper_ids: HashSet<u32> = self.keepers.iter().map(|k| k.id).collect();
        let job_ids: HashSet<u32> = self.care_jobs.iter().map(|j| j.id).collect();
        for keeper in &self.keepers {
            in_bounds("keeper", keeper.id, keeper.x, keeper.y)?;
            if keeper.zone_id.is_some_and(|zone| !zone_ids.contains(&zone)) {
                return Err(format!("keeper {} works in a missing zone", keeper.id));
            }
            if keeper
                .activity
                .job_id()
                .is_some_and(|job| !job_ids.contains(&job))
            {
                return Err(format!("keeper {} works a missing care job", keeper.id));
            }
            if keeper.schedule.categories.is_empty() {
                return Err(format!("keeper {} accepts no care categories", keeper.id));
            }
        }
        for job in &self.care_jobs {
            if !habitat_ids.contains(&job.habitat_id) {
                return Err(format!("care job {} belongs to a missing habitat", job.id));
            }
            if job.keeper_ids.iter().any(|id| !keeper_ids.contains(id)) {
                return Err(format!("care job {} reserves a missing keeper", job.id));
            }
            if job.state == CareJobState::InProgress
                && job.keeper_ids.len() != job.required_keepers as usize
            {
                return Err(format!("care job {} has an incomplete crew", job.id));
            }
            // Supplies are held only by dispatched jobs, and a carried crate is in its
            // worker's hands (#104).
            let worker = job
                .keeper_ids
                .first()
                .and_then(|id| self.keepers.iter().find(|k| k.id == *id));
            let in_progress = job.state == CareJobState::InProgress;
            match job.supply {
                JobSupply::FeedReserved | JobSupply::MedicineReserved if !in_progress => {
                    return Err(format!(
                        "care job {} holds supplies while not dispatched",
                        job.id
                    ));
                }
                JobSupply::Cleaning | JobSupply::CleaningPrepaid
                    if job.state == CareJobState::Due =>
                {
                    return Err(format!(
                        "care job {} holds supplies while not dispatched",
                        job.id
                    ));
                }
                JobSupply::FeedCarried
                    if in_progress && !worker.is_some_and(|keeper| keeper.carrying_feed) =>
                {
                    return Err(format!("care job {} lost its carried feed crate", job.id));
                }
                JobSupply::MedicineCarried
                    if in_progress && !worker.is_some_and(|keeper| keeper.carrying_medicine) =>
                {
                    return Err(format!("care job {} lost its carried medicine kit", job.id));
                }
                _ => {}
            }
        }
        if self.reserved_feed_crates() > self.feed_crates {
            return Err("more feed crates are reserved than the depot holds".to_owned());
        }
        if self.reserved_medicine_kits() > self.medicine_kits {
            return Err("more medicine kits are reserved than the depot holds".to_owned());
        }
        for keeper in &self.keepers {
            let job = keeper
                .activity
                .job_id()
                .and_then(|id| self.care_jobs.iter().find(|job| job.id == id));
            let works = |supply: JobSupply| {
                job.is_some_and(|job| {
                    job.supply == supply && job.keeper_ids.first() == Some(&keeper.id)
                })
            };
            if matches!(
                keeper.activity,
                care::KeeperActivity::CollectingStock { .. }
            ) && !works(JobSupply::FeedReserved)
                && !works(JobSupply::MedicineReserved)
            {
                return Err(format!(
                    "keeper {} collects stock for no reservation",
                    keeper.id
                ));
            }
            if keeper.carrying_feed
                && keeper.activity != care::KeeperActivity::ToDepot
                && !works(JobSupply::FeedCarried)
            {
                return Err(format!(
                    "keeper {} carries a feed crate for no job",
                    keeper.id
                ));
            }
            if keeper.carrying_medicine
                && keeper.activity != care::KeeperActivity::ToDepot
                && !works(JobSupply::MedicineCarried)
            {
                return Err(format!(
                    "vet {} carries a medicine kit for no treatment",
                    keeper.id
                ));
            }
        }
        let litter_ids: HashSet<u32> = self.litter.iter().map(|t| t.id).collect();
        let janitor_ids: HashSet<u32> = self.janitors.iter().map(|j| j.id).collect();
        for janitor in &self.janitors {
            in_bounds("janitor", janitor.id, janitor.x, janitor.y)?;
            match janitor.target {
                Some(JanitorTarget::Litter(id)) if !litter_ids.contains(&id) => {
                    return Err(format!("janitor {} targets missing litter", janitor.id));
                }
                Some(JanitorTarget::Facility(id))
                    if !self.facility_service.iter().any(|task| task.id == id) =>
                {
                    return Err(format!(
                        "janitor {} targets a missing facility service task",
                        janitor.id
                    ));
                }
                _ => {}
            }
        }
        for task in &self.litter {
            in_bounds("litter", task.id, task.x, task.y)?;
            if task
                .assigned_janitor_id
                .is_some_and(|id| !janitor_ids.contains(&id))
            {
                return Err(format!("litter {} is assigned a missing janitor", task.id));
            }
        }
        let maintenance_ids: HashSet<u32> = self.maintenance.iter().map(|t| t.id).collect();
        let mechanic_ids: HashSet<u32> = self.mechanics.iter().map(|m| m.id).collect();
        for mechanic in &self.mechanics {
            in_bounds("mechanic", mechanic.id, mechanic.x, mechanic.y)?;
            if mechanic
                .target_maintenance_id
                .is_some_and(|id| !maintenance_ids.contains(&id))
            {
                return Err(format!(
                    "mechanic {} targets a missing maintenance task",
                    mechanic.id
                ));
            }
        }
        for task in &self.maintenance {
            if !concession_ids.contains(&task.concession_id) {
                return Err(format!(
                    "maintenance {} belongs to a missing concession",
                    task.id
                ));
            }
            if task
                .assigned_mechanic_id
                .is_some_and(|id| !mechanic_ids.contains(&id))
            {
                return Err(format!(
                    "maintenance {} is assigned a missing mechanic",
                    task.id
                ));
            }
        }

        // Guests.
        for guest in &self.guests {
            let id = guest.id;
            in_bounds("guest", id, guest.x, guest.y)?;
            if !habitat_ids.contains(&guest.target_habitat) {
                return Err(format!("guest {id} heads to a missing habitat"));
            }
            if guest.route_index > guest.route.len() {
                return Err(format!("guest {id} is past the end of its route"));
            }
            if let Some(Position { x, y }) = guest
                .route
                .iter()
                .find(|step| step.x >= self.width || step.y >= self.height)
            {
                return Err(format!("guest {id} routes outside the park at {x},{y}"));
            }
            // Guests never use staff-only paths (#98): not where they stand, not ahead of them.
            let staff_only =
                |x: u32, y: u32| self.tile(x, y) == Some(TileKind::Path(PathAccess::Staff));
            if staff_only(guest.x, guest.y) {
                return Err(format!("guest {id} stands on a staff-only path"));
            }
            if guest.state != GuestState::Viewing
                && guest
                    .route
                    .get(guest.route_index..)
                    .unwrap_or_default()
                    .iter()
                    .any(|step| staff_only(step.x, step.y))
            {
                return Err(format!("guest {id} routes over a staff-only path"));
            }
            if guest.visited_habitats.len() > MAX_GUEST_HABITATS_PER_VISIT {
                return Err(format!("guest {id} visited too many habitats"));
            }
            percent(
                "guest",
                id,
                &[
                    guest.happiness,
                    guest.energy,
                    guest.hunger,
                    guest.thirst,
                    guest.value_perception,
                    guest.bladder,
                ],
            )?;
        }

        // Ledgers.
        let ledgers = std::iter::once(&self.finance_today)
            .chain(self.finance.history.iter().map(|day| &day.ledger));
        for ledger in ledgers {
            let fields = serde_json::to_value(ledger).expect("ledger serialization is infallible");
            let out_of_range = fields.as_object().into_iter().flatten().any(|(_, cents)| {
                cents
                    .as_i64()
                    .is_none_or(|cents| !(0..=content::MAX_CENTS).contains(&cents))
            });
            if out_of_range {
                return Err("a finance ledger entry is outside its range".to_owned());
            }
        }
        Ok(())
    }
}

fn ordered(name: &str, ids: impl Iterator<Item = u32>, next: u32) -> Result<(), String> {
    let mut previous = 0;
    for id in ids {
        if id <= previous || id >= next {
            return Err(format!(
                "{name} id {id} is duplicated, out of order or not yet allocated (next {next})"
            ));
        }
        previous = id;
    }
    Ok(())
}

fn same_facility(left: &content::Facility, right: &content::Facility) -> bool {
    serde_json::to_value(left).ok() == serde_json::to_value(right).ok()
}
