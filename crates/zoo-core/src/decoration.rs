//! Decorative scenery and blueprints (#100, slice 100a).
//!
//! A decoration is a purely cosmetic scenery piece from the content catalog (role
//! `functional: none`) anchored to one park tile. Its only rule is occupancy: one decoration per
//! tile, on owned grass or on a dry habitat tile, never on a path, building, water, a habitat
//! object, a habitat's service gate tile or the tile outside a service gate. Animals walk past
//! decorations, and nothing (welfare, guests, staff, routing) reads them, so a decoration can
//! neither satisfy nor block a requirement. Other construction that would cover a decorated tile
//! is rejected and names the decoration; nothing is ever removed silently. The one exception is
//! a piece whose content says `spans_path`, the entrance arch (#252): it is open to walk through,
//! so it may also stand over a path or gate access tile, and paths may be laid under it.
//!
//! The cosmetic offset (quarter-tile steps, at most [`MAX_OFFSET_QUARTERS`]) and rotation
//! (45° steps) are presentation data the player chooses: they never feed back into the
//! simulation and the park view draws no random variation of its own.
//!
//! Placing, duplicating and deleting decorations and placing a blueprint are construction
//! transactions: previewed and committed by the same plan, charged through the construction
//! ledger and undoable like any other build (#92).
//!
//! A blueprint is a bounded, versioned JSON document of static items inside a rectangle:
//! paths, decorations, habitat objects and visitor furnishings (benches, bins and education
//! signs, #252), with coordinates relative to its north-west corner. It never holds guests,
//! animals, staff, stock, money, tasks or a facility's use and condition; stands, toilets and
//! utility plants stay out because they need staffing and service of their own. Placing it,
//! optionally rotated in 90° steps, is one validated transaction that mints new stable IDs.
use super::{
    ActionResult, ConcessionKind, ExpenseCategory, GameState, PathAccess, Position, TileKind,
    construction::{Change, ConstructionPreview, dollars, plural},
    content::{DecorationType, Facility},
    environment::{HabitatObject, MAX_OBJECTS},
    gate::gate_access_message,
    normalized_rect,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

/// Decorations one park can hold; bounds the renderer's scenery instances.
pub(crate) const MAX_DECORATIONS: usize = 400;
/// Decorations one duplicate or delete may select.
pub(crate) const MAX_SELECTION: usize = 64;
/// The cosmetic offset along each axis, in quarter tiles, stays within `-1..=1`.
pub(crate) const MAX_OFFSET_QUARTERS: i32 = 1;
/// Rotation is stored in 45° steps, `0..ROTATION_STEPS`.
pub(crate) const ROTATION_STEPS: u32 = 8;

pub(crate) const BLUEPRINT_FORMAT: &str = "zoo-blueprint";
pub(crate) const BLUEPRINT_VERSION: u32 = 1;
/// The widest and tallest blueprint, in tiles.
pub(crate) const MAX_BLUEPRINT_SIDE: u32 = 16;
/// The most items (path tiles, decorations and habitat objects) one blueprint holds.
pub(crate) const MAX_BLUEPRINT_ITEMS: usize = 256;
/// Documents larger than this are rejected before parsing.
pub(crate) const MAX_BLUEPRINT_BYTES: usize = 64 * 1024;

/// A placed decoration. It names its catalog entry by key; the content must keep defining it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Decoration {
    pub id: u32,
    pub key: String,
    pub x: u32,
    pub y: u32,
    /// Cosmetic offset from the tile centre in quarter tiles.
    pub offset_x: i32,
    pub offset_y: i32,
    /// Cosmetic rotation in 45° steps, clockwise seen from above.
    pub rotation: u32,
}

impl Decoration {
    fn position(&self) -> Position {
        Position {
            x: self.x,
            y: self.y,
        }
    }
}

/// A habitat object placed by a blueprint, with the habitat it was placed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlacedObject {
    pub habitat_id: u32,
    pub object: HabitatObject,
}

/// A visitor furnishing placed by a blueprint, by its facility catalog key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlacedFacility {
    pub id: u32,
    pub key: String,
    pub position: Position,
}

/// The static items one decoration or blueprint transaction adds (or a delete removes).
#[derive(Clone, Debug, Default)]
pub(crate) struct Items {
    /// New path tiles on former grass.
    pub paths: Vec<(Position, PathAccess)>,
    pub decorations: Vec<Decoration>,
    pub objects: Vec<PlacedObject>,
    pub facilities: Vec<PlacedFacility>,
}

impl Items {
    /// The tiles the items stand on, each once: an arch may share its tile with a path.
    fn tiles(&self) -> Vec<Position> {
        let mut seen = HashSet::new();
        self.paths
            .iter()
            .map(|(tile, _)| *tile)
            .chain(self.decorations.iter().map(Decoration::position))
            .chain(self.objects.iter().map(|placed| placed.object.position))
            .chain(self.facilities.iter().map(|placed| placed.position))
            .filter(|tile| seen.insert((tile.x, tile.y)))
            .collect()
    }
}

/// The first tile two items would share. Only a decoration that spans paths may share its tile,
/// and only with a path.
fn shared_tile(
    paths: impl Iterator<Item = (u32, u32)>,
    spanning: impl Iterator<Item = (u32, u32)>,
    others: impl Iterator<Item = (u32, u32)>,
) -> Option<(u32, u32)> {
    let mut path_tiles = HashSet::new();
    for tile in paths {
        if !path_tiles.insert(tile) {
            return Some(tile);
        }
    }
    let mut standing = HashSet::new();
    for tile in others {
        if path_tiles.contains(&tile) || !standing.insert(tile) {
            return Some(tile);
        }
    }
    spanning.into_iter().find(|tile| !standing.insert(*tile))
}

/// Whether a blueprint may carry this facility: the plain visitor furnishings only.
fn is_furnishing(definition: &Facility) -> bool {
    matches!(
        ConcessionKind::parse(&definition.service),
        Some(ConcessionKind::Bench | ConcessionKind::Bin | ConcessionKind::Sign)
    )
}

/// "3 path tiles, 1 decoration, 0 habitat objects", with the furnishings when there are any.
fn item_counts(paths: usize, decorations: usize, objects: usize, facilities: usize) -> String {
    let mut text = format!(
        "{paths} path tile{}, {decorations} decoration{}, {objects} habitat object{}",
        plural(paths),
        plural(decorations),
        plural(objects),
    );
    if facilities > 0 {
        text.push_str(&format!(", {facilities} furnishing{}", plural(facilities)));
    }
    text
}

/// Why a set of items cannot be placed, with the tiles responsible.
struct Blocked {
    message: String,
    tiles: Vec<Position>,
}

impl Blocked {
    fn new(message: impl Into<String>, tiles: Vec<Position>) -> Self {
        Self {
            message: message.into(),
            tiles,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct DecorationView {
    id: u32,
    key: String,
    label: String,
    asset: String,
    x: u32,
    y: u32,
    offset_x: i32,
    offset_y: i32,
    rotation: u32,
    /// The habitat it stands in, if any.
    habitat_id: Option<u32>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct BlueprintLimits {
    format: &'static str,
    version: u32,
    max_side: u32,
    max_items: usize,
    max_bytes: usize,
    /// Facility catalog keys a blueprint carries: the furnishings guests use (#252).
    furnishings: Vec<String>,
}

/// What a player can decorate with, and the limits the commands enforce.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct DecorationCatalogView {
    pieces: Vec<DecorationType>,
    max_decorations: usize,
    max_selection: usize,
    max_offset_quarters: i32,
    rotation_steps: u32,
    blueprint: BlueprintLimits,
}

// --- Blueprint documents ---------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BlueprintPath {
    x: u32,
    y: u32,
    access: PathAccess,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BlueprintDecoration {
    key: String,
    x: u32,
    y: u32,
    #[serde(default)]
    offset_x: i32,
    #[serde(default)]
    offset_y: i32,
    #[serde(default)]
    rotation: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BlueprintObject {
    key: String,
    x: u32,
    y: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BlueprintFurnishing {
    key: String,
    x: u32,
    y: u32,
}

/// A versioned blueprint document; coordinates are relative to its north-west corner.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Blueprint {
    format: String,
    version: u32,
    width: u32,
    height: u32,
    #[serde(default)]
    paths: Vec<BlueprintPath>,
    #[serde(default)]
    decorations: Vec<BlueprintDecoration>,
    #[serde(default)]
    habitat_objects: Vec<BlueprintObject>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    furnishings: Vec<BlueprintFurnishing>,
}

impl Blueprint {
    fn item_count(&self) -> usize {
        self.paths.len()
            + self.decorations.len()
            + self.habitat_objects.len()
            + self.furnishings.len()
    }

    fn describe_items(&self) -> String {
        item_counts(
            self.paths.len(),
            self.decorations.len(),
            self.habitat_objects.len(),
            self.furnishings.len(),
        )
    }

    /// The blueprint turned `quarters` × 90° clockwise (seen from above), still anchored at
    /// its north-west corner. Decoration offsets and rotations turn with it.
    fn rotated(mut self, quarters: u32) -> Self {
        for _ in 0..quarters % 4 {
            let height = self.height;
            let turn = |x: u32, y: u32| (height - 1 - y, x);
            for path in &mut self.paths {
                (path.x, path.y) = turn(path.x, path.y);
            }
            for decoration in &mut self.decorations {
                (decoration.x, decoration.y) = turn(decoration.x, decoration.y);
                (decoration.offset_x, decoration.offset_y) =
                    (-decoration.offset_y, decoration.offset_x);
                decoration.rotation = (decoration.rotation + 2) % ROTATION_STEPS;
            }
            for object in &mut self.habitat_objects {
                (object.x, object.y) = turn(object.x, object.y);
            }
            for furnishing in &mut self.furnishings {
                (furnishing.x, furnishing.y) = turn(furnishing.x, furnishing.y);
            }
            (self.width, self.height) = (self.height, self.width);
        }
        self
    }
}

/// The result of capturing a blueprint from the park.
#[derive(Serialize)]
pub(crate) struct CaptureResult {
    ok: bool,
    message: String,
    blueprint: Option<Blueprint>,
    /// Buildings in the rectangle a blueprint does not carry, such as stands and toilets.
    left_out: usize,
}

/// What an imported blueprint document holds, or why this park cannot use it.
#[derive(Serialize)]
pub(crate) struct BlueprintSummary {
    ok: bool,
    message: String,
    width: u32,
    height: u32,
    paths: usize,
    decorations: usize,
    habitat_objects: usize,
    furnishings: usize,
}

fn offsets_valid(offset_x: i32, offset_y: i32, rotation: u32) -> bool {
    offset_x.abs() <= MAX_OFFSET_QUARTERS
        && offset_y.abs() <= MAX_OFFSET_QUARTERS
        && rotation < ROTATION_STEPS
}

fn transform_message() -> String {
    format!(
        "Offsets go from -{MAX_OFFSET_QUARTERS} to {MAX_OFFSET_QUARTERS} quarter tiles and rotation from 0 to {} (45° steps)",
        ROTATION_STEPS - 1
    )
}

impl GameState {
    pub(crate) fn decoration_at(&self, tile: Position) -> Option<&Decoration> {
        self.decorations
            .iter()
            .find(|decoration| decoration.x == tile.x && decoration.y == tile.y)
    }

    fn decoration_definition(&self, key: &str) -> Option<&DecorationType> {
        self.catalog
            .decorations
            .iter()
            .find(|definition| definition.key == key)
    }

    fn facility_definition(&self, key: &str) -> Option<&Facility> {
        self.catalog
            .facilities
            .iter()
            .find(|definition| definition.key == key)
    }

    fn decoration_label(&self, decoration: &Decoration) -> String {
        self.decoration_definition(&decoration.key).map_or_else(
            || decoration.key.clone(),
            |definition| definition.label.clone(),
        )
    }

    /// Why other construction cannot cover `tile`: a decoration stands there.
    pub(crate) fn decoration_blocks(&self, tile: Position) -> Option<String> {
        self.decoration_at(tile).map(|decoration| {
            format!(
                "{} #{} stands there; delete it first",
                self.decoration_label(decoration),
                decoration.id
            )
        })
    }

    fn spans_path(&self, key: &str) -> bool {
        self.decoration_definition(key)
            .is_some_and(|definition| definition.spans_path)
    }

    /// Whether a decoration on `tile` is in the way of a path, a service gate or an animal
    /// walking there. An arch that spans paths is not.
    pub(crate) fn decoration_obstructs(&self, tile: Position) -> bool {
        self.decoration_at(tile)
            .is_some_and(|decoration| !self.spans_path(&decoration.key))
    }

    /// Why a path cannot be laid on `tile`: a decoration stands in the way.
    pub(crate) fn decoration_blocks_path(&self, tile: Position) -> Option<String> {
        self.decoration_blocks(tile)
            .filter(|_| self.decoration_obstructs(tile))
    }

    /// A decoration inside `habitat` (as it would be after an edit) that its layout no longer
    /// allows: on the service gate tile, in water or under a habitat object.
    pub(crate) fn habitat_decoration_conflict(
        &self,
        habitat: &super::Habitat,
    ) -> Option<(String, Vec<Position>)> {
        self.decorations.iter().find_map(|decoration| {
            let tile = decoration.position();
            if !habitat.contains(tile) {
                return None;
            }
            let label = self.decoration_label(decoration);
            let id = decoration.id;
            let problem = if habitat.gate_tile() == tile {
                format!("{label} #{id} stands on the service gate tile; delete it first")
            } else if habitat.environment.cell(tile).0.is_water() {
                format!("{label} #{id} cannot stand in water; delete it first")
            } else if habitat.environment.object_at(tile).is_some() {
                format!("{label} #{id} stands there; delete it first")
            } else {
                return None;
            };
            Some((problem, vec![tile]))
        })
    }

    /// Why decoration `key` cannot stand on `tile` in the current park; existing decorations
    /// with an ID in `ignore` do not count.
    fn decoration_problem(&self, key: &str, tile: Position, ignore: &[u32]) -> Option<String> {
        let Some(kind) = self.tile(tile.x, tile.y) else {
            return Some("That tile is outside the park".to_owned());
        };
        if !self.owns(tile) {
            return Some("Buy this land first".to_owned());
        }
        if let Some(existing) = self
            .decoration_at(tile)
            .filter(|existing| !ignore.contains(&existing.id))
        {
            return Some(format!(
                "{} #{} already stands here",
                self.decoration_label(existing),
                existing.id
            ));
        }
        match kind {
            TileKind::Grass | TileKind::Path(_) if self.spans_path(key) => None,
            TileKind::Grass => self.service_gate_owner(tile).map(gate_access_message),
            TileKind::Habitat(id) => {
                let habitat = self.habitats.iter().find(|habitat| habitat.id == id)?;
                if habitat.gate_tile() == tile {
                    return Some("Keep the service gate tile clear".to_owned());
                }
                if habitat.environment.cell(tile).0.is_water() {
                    return Some("Decorations cannot stand in water".to_owned());
                }
                habitat.environment.object_at(tile).map(|object| {
                    format!(
                        "{} #{} already stands here",
                        object.definition.label, object.id
                    )
                })
            }
            TileKind::Path(_) | TileKind::Entrance => {
                Some("Decorations stand beside paths, not on them".to_owned())
            }
            TileKind::Concession(_) => Some("A building stands on that tile".to_owned()),
            TileKind::AnimalCareDepot => {
                Some("The central animal-care depot stands on that tile".to_owned())
            }
            TileKind::Water => Some("Water covers that tile".to_owned()),
        }
    }

    /// Checks that `items` can all be added to the park as it is now and returns their price.
    fn check_items(&self, items: &Items) -> Result<i64, Blocked> {
        let at = |tile: Position| (tile.x, tile.y);
        let (spanning, standing): (Vec<&Decoration>, Vec<&Decoration>) = items
            .decorations
            .iter()
            .partition(|decoration| self.spans_path(&decoration.key));
        if let Some((x, y)) = shared_tile(
            items.paths.iter().map(|(tile, _)| at(*tile)),
            spanning.iter().map(|d| at(d.position())),
            standing
                .iter()
                .map(|d| at(d.position()))
                .chain(items.objects.iter().map(|o| at(o.object.position)))
                .chain(items.facilities.iter().map(|f| at(f.position))),
        ) {
            return Err(Blocked::new(
                format!("Two items would share tile {x},{y}"),
                vec![Position { x, y }],
            ));
        }
        for &(tile, _) in &items.paths {
            let problem = match self.tile(tile.x, tile.y) {
                None => Some("The path leaves the park".to_owned()),
                Some(TileKind::Grass) if !self.owns(tile) => Some("Buy this land first".to_owned()),
                Some(TileKind::Grass) => self.decoration_blocks_path(tile),
                Some(_) => Some(format!(
                    "Tile {},{} is no longer clear grass",
                    tile.x, tile.y
                )),
            };
            if let Some(problem) = problem {
                return Err(Blocked::new(problem, vec![tile]));
            }
        }
        if self.decorations.len() + items.decorations.len() > MAX_DECORATIONS {
            return Err(Blocked::new(
                format!("A park holds at most {MAX_DECORATIONS} decorations"),
                Vec::new(),
            ));
        }
        let mut cost = self.path_tiles_cost(items.paths.len());
        for decoration in &items.decorations {
            let tile = decoration.position();
            let Some(definition) = self.decoration_definition(&decoration.key) else {
                return Err(Blocked::new(
                    format!(
                        "This park's content has no decoration \"{}\"",
                        decoration.key
                    ),
                    vec![tile],
                ));
            };
            if !offsets_valid(
                decoration.offset_x,
                decoration.offset_y,
                decoration.rotation,
            ) {
                return Err(Blocked::new(transform_message(), vec![tile]));
            }
            if self.decorations.iter().any(|d| d.id == decoration.id) {
                return Err(Blocked::new(
                    format!("Decoration #{} already exists", decoration.id),
                    vec![tile],
                ));
            }
            if let Some(problem) = self.decoration_problem(&decoration.key, tile, &[]) {
                return Err(Blocked::new(problem, vec![tile]));
            }
            cost = cost.saturating_add(definition.build_cents);
        }
        let mut by_habitat: BTreeMap<u32, Vec<&PlacedObject>> = BTreeMap::new();
        for placed in &items.objects {
            by_habitat
                .entry(placed.habitat_id)
                .or_default()
                .push(placed);
        }
        for (habitat_id, placed) in by_habitat {
            let Some(before) = self.habitats.iter().find(|h| h.id == habitat_id) else {
                return Err(Blocked::new(
                    format!("Habitat #{habitat_id} no longer exists"),
                    Vec::new(),
                ));
            };
            let mut after = before.clone();
            for placed in placed {
                let object = &placed.object;
                let tile = object.position;
                if !self.catalog.habitat_objects.contains(&object.definition) {
                    return Err(Blocked::new(
                        format!(
                            "This park's content has no habitat object \"{}\"",
                            object.definition.key
                        ),
                        vec![tile],
                    ));
                }
                if !before.contains(tile) {
                    return Err(Blocked::new(
                        format!(
                            "{} goes inside a habitat; {},{} is not in habitat #{habitat_id}",
                            object.definition.label, tile.x, tile.y
                        ),
                        vec![tile],
                    ));
                }
                if tile == before.gate_tile() {
                    return Err(Blocked::new("Keep the service gate tile clear", vec![tile]));
                }
                if self
                    .habitats
                    .iter()
                    .flat_map(|habitat| &habitat.environment.objects)
                    .any(|existing| existing.id == object.id)
                {
                    return Err(Blocked::new(
                        format!("Habitat object #{} already exists", object.id),
                        vec![tile],
                    ));
                }
                after.environment.objects.push(object.clone());
                cost = cost.saturating_add(object.definition.build_cents);
            }
            if after.environment.objects.len() > MAX_OBJECTS {
                return Err(Blocked::new(
                    format!(
                        "Habitat #{habitat_id} holds at most {MAX_OBJECTS} shelters and enrichment items"
                    ),
                    Vec::new(),
                ));
            }
            if let Some((message, tiles)) = self.environment_violation(&after) {
                return Err(Blocked::new(message, tiles));
            }
        }
        for placed in &items.facilities {
            let tile = placed.position;
            let Some(definition) = self.facility_definition(&placed.key) else {
                return Err(Blocked::new(
                    format!("This park's content has no facility \"{}\"", placed.key),
                    vec![tile],
                ));
            };
            if !self.facility_unlocked(&definition.key) {
                return Err(Blocked::new(
                    self.locked_reason(false, &definition.key, &definition.label),
                    vec![tile],
                ));
            }
            if self.concessions.iter().any(|stand| stand.id == placed.id) {
                return Err(Blocked::new(
                    format!("Facility #{} already exists", placed.id),
                    vec![tile],
                ));
            }
            let problem = match ConcessionKind::parse(&definition.service) {
                Some(kind) => {
                    self.facility_site_problem(tile, kind, &definition.label, &items.paths)
                }
                None => Some(format!("{} cannot be built", definition.label)),
            };
            if let Some(problem) = problem {
                return Err(Blocked::new(
                    format!("{}: {problem}", definition.label),
                    vec![tile],
                ));
            }
            cost = cost.saturating_add(definition.build_cost_cents);
        }
        Ok(cost)
    }

    /// Adds validated items, keeping every ID they carry.
    fn add_items(&mut self, items: &Items) {
        for access in [PathAccess::Public, PathAccess::Staff] {
            let tiles: Vec<Position> = items
                .paths
                .iter()
                .filter(|(_, a)| *a == access)
                .map(|(tile, _)| *tile)
                .collect();
            self.lay_paths(&tiles, access);
        }
        for decoration in &items.decorations {
            self.next_decoration_id = self.next_decoration_id.max(decoration.id + 1);
            self.decorations.push(decoration.clone());
        }
        self.decorations.sort_by_key(|decoration| decoration.id);
        let mut by_habitat: BTreeMap<u32, Vec<&HabitatObject>> = BTreeMap::new();
        for placed in &items.objects {
            self.next_habitat_object_id = self.next_habitat_object_id.max(placed.object.id + 1);
            by_habitat
                .entry(placed.habitat_id)
                .or_default()
                .push(&placed.object);
        }
        for (habitat_id, objects) in by_habitat {
            let Some(index) = self.habitat_index(habitat_id) else {
                continue;
            };
            let mut environment = self.habitats[index].environment.clone();
            environment.objects.extend(objects.into_iter().cloned());
            self.replace_environment(habitat_id, environment);
        }
        for placed in &items.facilities {
            self.next_concession_id = self.next_concession_id.max(placed.id + 1);
            self.insert_concession(placed.id, placed.position.x, placed.position.y, &placed.key);
        }
    }

    /// Whether every item a transaction added is still there as it was and unused.
    fn check_items_present(&self, items: &Items) -> Result<(), String> {
        for &(tile, access) in &items.paths {
            if self.tile(tile.x, tile.y) != Some(TileKind::Path(access)) {
                return Err("the park changed where that path was built".to_owned());
            }
            if let Some(occupant) = self.path_occupant(tile) {
                return Err(format!("{occupant}; demolish it instead"));
            }
            if self
                .litter
                .iter()
                .any(|task| task.x == tile.x && task.y == tile.y)
            {
                return Err("guests have littered on that path; demolish it instead".to_owned());
            }
        }
        for decoration in &items.decorations {
            if !self.decorations.contains(decoration) {
                return Err(format!("decoration #{} changed or is gone", decoration.id));
            }
        }
        for placed in &items.objects {
            let present = self
                .habitats
                .iter()
                .find(|habitat| habitat.id == placed.habitat_id)
                .is_some_and(|habitat| habitat.environment.objects.contains(&placed.object));
            if !present {
                return Err(format!(
                    "{} #{} changed or is gone",
                    placed.object.definition.label, placed.object.id
                ));
            }
        }
        for placed in &items.facilities {
            self.check_facility_unused(placed.id)?;
        }
        Ok(())
    }

    /// Removes items `check_items_present` accepted.
    fn remove_items(&mut self, items: &Items) {
        for placed in &items.facilities {
            self.remove_concession(placed.id);
        }
        let ids: HashSet<u32> = items.decorations.iter().map(|d| d.id).collect();
        self.decorations
            .retain(|decoration| !ids.contains(&decoration.id));
        let mut by_habitat: BTreeMap<u32, HashSet<u32>> = BTreeMap::new();
        for placed in &items.objects {
            by_habitat
                .entry(placed.habitat_id)
                .or_default()
                .insert(placed.object.id);
        }
        for (habitat_id, objects) in by_habitat {
            let Some(index) = self.habitat_index(habitat_id) else {
                continue;
            };
            let mut environment = self.habitats[index].environment.clone();
            environment
                .objects
                .retain(|object| !objects.contains(&object.id));
            self.replace_environment(habitat_id, environment);
        }
        if !items.paths.is_empty() {
            for (tile, _) in &items.paths {
                self.set_tile(tile.x, tile.y, TileKind::Grass);
            }
            self.topology_changed();
        }
    }

    // --- Undo and redo (called by the construction history) ---------------------------------

    pub(crate) fn check_undo_items(&self, change: &Change) -> Result<(), String> {
        match change {
            Change::PlaceItems(items) => self.check_items_present(items),
            Change::RemoveDecorations(items) => self
                .check_items(items)
                .map(|_| ())
                .map_err(|blocked| blocked.message.to_lowercase()),
            _ => Ok(()),
        }
    }

    pub(crate) fn check_redo_items(&self, change: &Change) -> Result<i64, String> {
        match change {
            Change::PlaceItems(items) => self
                .check_items(items)
                .map_err(|blocked| blocked.message.to_lowercase()),
            Change::RemoveDecorations(items) => self.check_items_present(items).map(|()| 0),
            _ => Ok(0),
        }
    }

    pub(crate) fn undo_items(&mut self, change: &Change) {
        match change {
            Change::PlaceItems(items) => self.remove_items(items),
            Change::RemoveDecorations(items) => self.add_items(items),
            _ => {}
        }
    }

    pub(crate) fn redo_items(&mut self, change: &Change) {
        match change {
            Change::PlaceItems(items) => self.add_items(items),
            Change::RemoveDecorations(items) => self.remove_items(items),
            _ => {}
        }
    }

    // --- Planning ---------------------------------------------------------------------------

    /// Plans adding `items`: one preview and, when valid, the items to commit.
    fn plan_items(
        &self,
        action: &'static str,
        items: Items,
        describe: impl FnOnce(i64) -> String,
    ) -> (ConstructionPreview, Option<Items>) {
        let tiles = items.tiles();
        if let Some(block) = self.land_block(&tiles) {
            let owned = tiles
                .iter()
                .copied()
                .filter(|tile| !block.tiles.contains(tile))
                .collect();
            return (
                ConstructionPreview::outside_land(action, block, owned, 0),
                None,
            );
        }
        let cost = match self.check_items(&items) {
            Ok(cost) => cost,
            Err(blocked) => {
                return (
                    ConstructionPreview::rejected(action, blocked.message, tiles, blocked.tiles),
                    None,
                );
            }
        };
        if self.cash_cents < cost {
            return (
                ConstructionPreview::rejected(
                    action,
                    format!("Not enough cash: this costs {}", dollars(cost)),
                    tiles,
                    Vec::new(),
                ),
                None,
            );
        }
        (
            ConstructionPreview::planned(action, describe(cost), cost, tiles),
            Some(items),
        )
    }

    fn commit_items(
        &mut self,
        (preview, items): (ConstructionPreview, Option<Items>),
        label: String,
        done: &str,
    ) -> ActionResult {
        if !preview.ok {
            return ActionResult::error(preview.message);
        }
        let Some(items) = items else {
            return ActionResult::ok(preview.message);
        };
        if let Err(message) = self.spend(preview.cost_cents, ExpenseCategory::Construction) {
            return ActionResult::error(message);
        }
        self.add_items(&items);
        self.record_construction(label, preview.cost_cents, Change::PlaceItems(items));
        self.emit("decorations_changed", None);
        ActionResult::ok(format!("{done} · {}", preview.message))
    }

    fn plan_decoration(
        &self,
        key: &str,
        x: u32,
        y: u32,
        (offset_x, offset_y, rotation): (i32, i32, u32),
    ) -> (ConstructionPreview, Option<Items>) {
        let tile = Position { x, y };
        let Some(definition) = self.decoration_definition(key) else {
            return (
                ConstructionPreview::rejected(
                    "decorate",
                    format!("Unknown decoration {key}"),
                    Vec::new(),
                    vec![tile],
                ),
                None,
            );
        };
        let label = definition.label.clone();
        let items = Items {
            decorations: vec![Decoration {
                id: self.next_decoration_id,
                key: key.to_owned(),
                x,
                y,
                offset_x,
                offset_y,
                rotation,
            }],
            ..Items::default()
        };
        self.plan_items("decorate", items, |cost| {
            format!("Place {label} at {x},{y} · {}", dollars(cost))
        })
    }

    pub(crate) fn evaluate_decoration(
        &self,
        key: &str,
        x: u32,
        y: u32,
        transform: (i32, i32, u32),
    ) -> ConstructionPreview {
        self.plan_decoration(key, x, y, transform).0
    }

    pub(crate) fn place_decoration(
        &mut self,
        key: &str,
        x: u32,
        y: u32,
        transform: (i32, i32, u32),
    ) -> ActionResult {
        let plan = self.plan_decoration(key, x, y, transform);
        let label = self
            .decoration_definition(key)
            .map_or_else(|| key.to_owned(), |d| d.label.clone());
        self.commit_items(plan, label, "Decoration placed")
    }

    /// The selected decorations, in ID order, or why the selection is invalid.
    fn selection(&self, ids: &[u32]) -> Result<Vec<Decoration>, String> {
        if ids.is_empty() {
            return Err("Select decorations first".to_owned());
        }
        if ids.len() > MAX_SELECTION {
            return Err(format!(
                "Select at most {MAX_SELECTION} decorations at once"
            ));
        }
        let mut selected = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some(decoration) = self.decorations.iter().find(|d| d.id == id) else {
                return Err(format!("Decoration #{id} does not exist"));
            };
            if !selected.contains(decoration) {
                selected.push(decoration.clone());
            }
        }
        selected.sort_by_key(|decoration| decoration.id);
        Ok(selected)
    }

    fn plan_duplicate(
        &self,
        ids: &[u32],
        dx: i32,
        dy: i32,
    ) -> (ConstructionPreview, Option<Items>) {
        let selected = match self.selection(ids) {
            Ok(selected) => selected,
            Err(message) => {
                return (
                    ConstructionPreview::rejected("decorate", message, Vec::new(), Vec::new()),
                    None,
                );
            }
        };
        let shift = |value: u32, by: i32| u32::try_from(i64::from(value) + i64::from(by)).ok();
        let mut copies = Vec::with_capacity(selected.len());
        for (next, original) in (self.next_decoration_id..).zip(&selected) {
            let (Some(x), Some(y)) = (shift(original.x, dx), shift(original.y, dy)) else {
                return (
                    ConstructionPreview::rejected(
                        "decorate",
                        "The copy leaves the park",
                        Vec::new(),
                        vec![original.position()],
                    ),
                    None,
                );
            };
            copies.push(Decoration {
                id: next,
                x,
                y,
                ..original.clone()
            });
        }
        let count = copies.len();
        let items = Items {
            decorations: copies,
            ..Items::default()
        };
        self.plan_items("decorate", items, |cost| {
            format!(
                "Duplicate {count} decoration{} · {}",
                plural(count),
                dollars(cost)
            )
        })
    }

    pub(crate) fn evaluate_duplicate_decorations(
        &self,
        ids: &[u32],
        dx: i32,
        dy: i32,
    ) -> ConstructionPreview {
        self.plan_duplicate(ids, dx, dy).0
    }

    pub(crate) fn duplicate_decorations(&mut self, ids: &[u32], dx: i32, dy: i32) -> ActionResult {
        let plan = self.plan_duplicate(ids, dx, dy);
        let count = plan.1.as_ref().map_or(0, |items| items.decorations.len());
        self.commit_items(
            plan,
            format!("{count} duplicated decoration{}", plural(count)),
            "Duplicated",
        )
    }

    /// Deletes decorations. Like demolition it is free, refunds nothing and can be undone.
    pub(crate) fn remove_decorations(&mut self, ids: &[u32]) -> ActionResult {
        let selected = match self.selection(ids) {
            Ok(selected) => selected,
            Err(message) => return ActionResult::error(message),
        };
        let count = selected.len();
        let items = Items {
            decorations: selected,
            ..Items::default()
        };
        self.remove_items(&items);
        self.record_construction(
            format!("{count} deleted decoration{}", plural(count)),
            0,
            Change::RemoveDecorations(items),
        );
        self.emit("decorations_changed", None);
        ActionResult::ok(format!("Deleted {count} decoration{}", plural(count)))
    }

    // --- Blueprints -------------------------------------------------------------------------

    /// Captures the static items inside the rectangle between two corner tiles.
    pub(crate) fn capture_blueprint(&self, ax: u32, ay: u32, bx: u32, by: u32) -> CaptureResult {
        let fail = |message: String| CaptureResult {
            ok: false,
            message,
            blueprint: None,
            left_out: 0,
        };
        let (x0, y0, width, height) = normalized_rect(ax, ay, bx, by);
        if width > MAX_BLUEPRINT_SIDE || height > MAX_BLUEPRINT_SIDE {
            return fail(format!(
                "A blueprint covers at most {MAX_BLUEPRINT_SIDE} × {MAX_BLUEPRINT_SIDE} tiles"
            ));
        }
        if x0.saturating_add(width) > self.width || y0.saturating_add(height) > self.height {
            return fail("The rectangle leaves the park".to_owned());
        }
        let inside =
            |x: u32, y: u32| (x0..x0 + width).contains(&x) && (y0..y0 + height).contains(&y);
        let mut blueprint = Blueprint {
            format: BLUEPRINT_FORMAT.to_owned(),
            version: BLUEPRINT_VERSION,
            width,
            height,
            paths: Vec::new(),
            decorations: Vec::new(),
            habitat_objects: Vec::new(),
            furnishings: Vec::new(),
        };
        for y in y0..y0 + height {
            for x in x0..x0 + width {
                if let Some(TileKind::Path(access)) = self.tile(x, y) {
                    blueprint.paths.push(BlueprintPath {
                        x: x - x0,
                        y: y - y0,
                        access,
                    });
                }
            }
        }
        for decoration in self.decorations.iter().filter(|d| inside(d.x, d.y)) {
            blueprint.decorations.push(BlueprintDecoration {
                key: decoration.key.clone(),
                x: decoration.x - x0,
                y: decoration.y - y0,
                offset_x: decoration.offset_x,
                offset_y: decoration.offset_y,
                rotation: decoration.rotation,
            });
        }
        for habitat in &self.habitats {
            for object in &habitat.environment.objects {
                let Position { x, y } = object.position;
                if inside(x, y) {
                    blueprint.habitat_objects.push(BlueprintObject {
                        key: object.definition.key.clone(),
                        x: x - x0,
                        y: y - y0,
                    });
                }
            }
        }
        blueprint
            .habitat_objects
            .sort_by_key(|object| (object.y, object.x));
        let mut left_out = 0;
        for stand in self.concessions.iter().filter(|s| inside(s.x, s.y)) {
            if is_furnishing(&stand.definition) {
                blueprint.furnishings.push(BlueprintFurnishing {
                    key: stand.definition.key.clone(),
                    x: stand.x - x0,
                    y: stand.y - y0,
                });
            } else {
                left_out += 1;
            }
        }
        blueprint
            .furnishings
            .sort_by_key(|furnishing| (furnishing.y, furnishing.x));
        let count = blueprint.item_count();
        if count == 0 {
            return fail(
                "Nothing to capture: no paths, decorations, habitat objects or furnishings"
                    .to_owned(),
            );
        }
        if count > MAX_BLUEPRINT_ITEMS {
            return fail(format!(
                "A blueprint holds at most {MAX_BLUEPRINT_ITEMS} items; this rectangle has {count}"
            ));
        }
        CaptureResult {
            ok: true,
            message: format!(
                "Captured {width} × {height}: {}{}",
                blueprint.describe_items(),
                if left_out > 0 {
                    format!(" · {left_out} other building{} left out", plural(left_out))
                } else {
                    String::new()
                },
            ),
            blueprint: Some(blueprint),
            left_out,
        }
    }

    /// Parses and validates a blueprint document against this park's content.
    fn parse_blueprint(&self, document: &str) -> Result<Blueprint, String> {
        if document.len() > MAX_BLUEPRINT_BYTES {
            return Err(format!(
                "Blueprint too large: documents hold at most {} KiB",
                MAX_BLUEPRINT_BYTES / 1024
            ));
        }
        let value: Value = serde_json::from_str(document)
            .map_err(|error| format!("Blueprint is not valid JSON: {error}"))?;
        if value.get("format").and_then(Value::as_str) != Some(BLUEPRINT_FORMAT) {
            return Err("Not a Zoo blueprint (format must be \"zoo-blueprint\")".to_owned());
        }
        match value.get("version").and_then(Value::as_u64) {
            Some(version) if version == u64::from(BLUEPRINT_VERSION) => {}
            Some(version) => {
                return Err(format!(
                    "Unsupported blueprint version {version}: this game reads version {BLUEPRINT_VERSION}"
                ));
            }
            None => return Err("Blueprint version is missing".to_owned()),
        }
        let blueprint: Blueprint = serde_path_to_error::deserialize(value)
            .map_err(|error| format!("Blueprint field {}: {}", error.path(), error.inner()))?;
        if !(1..=MAX_BLUEPRINT_SIDE).contains(&blueprint.width)
            || !(1..=MAX_BLUEPRINT_SIDE).contains(&blueprint.height)
        {
            return Err(format!(
                "Blueprint too large: at most {MAX_BLUEPRINT_SIDE} × {MAX_BLUEPRINT_SIDE} tiles"
            ));
        }
        let count = blueprint.item_count();
        if count == 0 {
            return Err("The blueprint is empty".to_owned());
        }
        if count > MAX_BLUEPRINT_ITEMS {
            return Err(format!(
                "Blueprint too large: at most {MAX_BLUEPRINT_ITEMS} items, this one has {count}"
            ));
        }
        let (spanning, standing): (Vec<_>, Vec<_>) = blueprint
            .decorations
            .iter()
            .partition(|decoration| self.spans_path(&decoration.key));
        let paths = || blueprint.paths.iter().map(|p| (p.x, p.y));
        let spanning = || spanning.iter().map(|d| (d.x, d.y));
        let others = || {
            standing
                .iter()
                .map(|d| (d.x, d.y))
                .chain(blueprint.habitat_objects.iter().map(|o| (o.x, o.y)))
                .chain(blueprint.furnishings.iter().map(|f| (f.x, f.y)))
        };
        if let Some((x, y)) = paths()
            .chain(spanning())
            .chain(others())
            .find(|&(x, y)| x >= blueprint.width || y >= blueprint.height)
        {
            return Err(format!(
                "Blueprint item at {x},{y} lies outside its {} × {} area",
                blueprint.width, blueprint.height
            ));
        }
        if let Some((x, y)) = shared_tile(paths(), spanning(), others()) {
            return Err(format!("Blueprint items overlap at {x},{y}"));
        }
        for decoration in &blueprint.decorations {
            if self.decoration_definition(&decoration.key).is_none() {
                return Err(format!(
                    "Missing content: this park has no decoration \"{}\"",
                    decoration.key
                ));
            }
            if !offsets_valid(
                decoration.offset_x,
                decoration.offset_y,
                decoration.rotation,
            ) {
                return Err(transform_message());
            }
        }
        for object in &blueprint.habitat_objects {
            if !self
                .catalog
                .habitat_objects
                .iter()
                .any(|definition| definition.key == object.key)
            {
                return Err(format!(
                    "Missing content: this park has no habitat object \"{}\"",
                    object.key
                ));
            }
        }
        for furnishing in &blueprint.furnishings {
            match self.facility_definition(&furnishing.key) {
                None => {
                    return Err(format!(
                        "Missing content: this park has no furnishing \"{}\"",
                        furnishing.key
                    ));
                }
                Some(definition) if !is_furnishing(definition) => {
                    return Err(format!(
                        "Blueprints carry benches, bins and education signs, not {}",
                        definition.label
                    ));
                }
                Some(_) => {}
            }
        }
        Ok(blueprint)
    }

    fn plan_blueprint(
        &self,
        document: &str,
        x: u32,
        y: u32,
        quarters: u32,
    ) -> (ConstructionPreview, Option<Items>) {
        let reject = |message: String, blocked: Vec<Position>| {
            (
                ConstructionPreview::rejected("blueprint", message, Vec::new(), blocked),
                None,
            )
        };
        if quarters > 3 {
            return reject(
                "Blueprints rotate in 90° steps: 0 to 3 quarter turns".to_owned(),
                Vec::new(),
            );
        }
        let blueprint = match self.parse_blueprint(document) {
            Ok(blueprint) => blueprint.rotated(quarters),
            Err(message) => return reject(message, Vec::new()),
        };
        if x.saturating_add(blueprint.width) > self.width
            || y.saturating_add(blueprint.height) > self.height
        {
            return reject("The blueprint leaves the park".to_owned(), Vec::new());
        }
        let at = |dx: u32, dy: u32| Position {
            x: x + dx,
            y: y + dy,
        };
        let mut items = Items::default();
        let mut unchanged = 0;
        for path in &blueprint.paths {
            let tile = at(path.x, path.y);
            match self.tile(tile.x, tile.y) {
                Some(TileKind::Grass) => items.paths.push((tile, path.access)),
                Some(TileKind::Entrance) => unchanged += 1,
                Some(TileKind::Path(access)) if access == path.access => unchanged += 1,
                Some(TileKind::Path(access)) => {
                    return reject(
                        format!(
                            "A {} path already lies at {},{}",
                            access.label(),
                            tile.x,
                            tile.y
                        ),
                        vec![tile],
                    );
                }
                Some(TileKind::Habitat(id)) => {
                    return reject(format!("Habitat #{id} blocks the path"), vec![tile]);
                }
                Some(TileKind::Concession(_) | TileKind::AnimalCareDepot) => {
                    return reject("A building blocks the path".to_owned(), vec![tile]);
                }
                Some(TileKind::Water) | None => {
                    return reject("Water blocks the path".to_owned(), vec![tile]);
                }
            }
        }
        for (next, decoration) in (self.next_decoration_id..).zip(&blueprint.decorations) {
            let tile = at(decoration.x, decoration.y);
            items.decorations.push(Decoration {
                id: next,
                key: decoration.key.clone(),
                x: tile.x,
                y: tile.y,
                offset_x: decoration.offset_x,
                offset_y: decoration.offset_y,
                rotation: decoration.rotation,
            });
        }
        for (next, object) in (self.next_habitat_object_id..).zip(&blueprint.habitat_objects) {
            let tile = at(object.x, object.y);
            let Some(TileKind::Habitat(habitat_id)) = self.tile(tile.x, tile.y) else {
                return reject(
                    format!(
                        "Habitat objects go inside a habitat; {},{} is not in one",
                        tile.x, tile.y
                    ),
                    vec![tile],
                );
            };
            let Some(definition) = self
                .catalog
                .habitat_objects
                .iter()
                .find(|definition| definition.key == object.key)
            else {
                return reject(
                    format!("Missing content: habitat object \"{}\"", object.key),
                    vec![tile],
                );
            };
            items.objects.push(PlacedObject {
                habitat_id,
                object: HabitatObject {
                    id: next,
                    definition: definition.clone(),
                    position: tile,
                },
            });
        }
        for (next, furnishing) in (self.next_concession_id..).zip(&blueprint.furnishings) {
            items.facilities.push(PlacedFacility {
                id: next,
                key: furnishing.key.clone(),
                position: at(furnishing.x, furnishing.y),
            });
        }
        if items.tiles().is_empty() {
            return (
                ConstructionPreview::unchanged(
                    "blueprint",
                    format!("Everything in the blueprint is already here ({unchanged} path tiles)"),
                ),
                None,
            );
        }
        let counts = item_counts(
            items.paths.len(),
            items.decorations.len(),
            items.objects.len(),
            items.facilities.len(),
        );
        let (width, height) = (blueprint.width, blueprint.height);
        self.plan_items("blueprint", items, |cost| {
            format!("Blueprint {width} × {height}: {counts} · {}", dollars(cost))
        })
    }

    /// Validates a blueprint document against this park's content without placing it.
    pub(crate) fn inspect_blueprint(&self, document: &str) -> BlueprintSummary {
        match self.parse_blueprint(document) {
            Ok(blueprint) => BlueprintSummary {
                ok: true,
                message: format!(
                    "Blueprint {} × {}: {}",
                    blueprint.width,
                    blueprint.height,
                    blueprint.describe_items(),
                ),
                width: blueprint.width,
                height: blueprint.height,
                paths: blueprint.paths.len(),
                decorations: blueprint.decorations.len(),
                habitat_objects: blueprint.habitat_objects.len(),
                furnishings: blueprint.furnishings.len(),
            },
            Err(message) => BlueprintSummary {
                ok: false,
                message,
                width: 0,
                height: 0,
                paths: 0,
                decorations: 0,
                habitat_objects: 0,
                furnishings: 0,
            },
        }
    }

    pub(crate) fn evaluate_blueprint(
        &self,
        document: &str,
        x: u32,
        y: u32,
        quarters: u32,
    ) -> ConstructionPreview {
        self.plan_blueprint(document, x, y, quarters).0
    }

    pub(crate) fn place_blueprint(
        &mut self,
        document: &str,
        x: u32,
        y: u32,
        quarters: u32,
    ) -> ActionResult {
        let plan = self.plan_blueprint(document, x, y, quarters);
        self.commit_items(plan, format!("blueprint at {x},{y}"), "Blueprint placed")
    }

    // --- Views and validation ---------------------------------------------------------------

    pub(crate) fn decoration_views(&self) -> Vec<DecorationView> {
        self.decorations
            .iter()
            .map(|decoration| {
                let definition = self.decoration_definition(&decoration.key);
                DecorationView {
                    id: decoration.id,
                    key: decoration.key.clone(),
                    label: self.decoration_label(decoration),
                    asset: definition.map_or_else(String::new, |d| d.asset.clone()),
                    x: decoration.x,
                    y: decoration.y,
                    offset_x: decoration.offset_x,
                    offset_y: decoration.offset_y,
                    rotation: decoration.rotation,
                    habitat_id: match self.tile(decoration.x, decoration.y) {
                        Some(TileKind::Habitat(id)) => Some(id),
                        _ => None,
                    },
                }
            })
            .collect()
    }

    pub(crate) fn decoration_catalog_view(&self) -> DecorationCatalogView {
        DecorationCatalogView {
            pieces: self.catalog.decorations.clone(),
            max_decorations: MAX_DECORATIONS,
            max_selection: MAX_SELECTION,
            max_offset_quarters: MAX_OFFSET_QUARTERS,
            rotation_steps: ROTATION_STEPS,
            blueprint: BlueprintLimits {
                format: BLUEPRINT_FORMAT,
                version: BLUEPRINT_VERSION,
                max_side: MAX_BLUEPRINT_SIDE,
                max_items: MAX_BLUEPRINT_ITEMS,
                max_bytes: MAX_BLUEPRINT_BYTES,
                furnishings: self
                    .catalog
                    .facilities
                    .iter()
                    .filter(|definition| is_furnishing(definition))
                    .map(|definition| definition.key.clone())
                    .collect(),
            },
        }
    }

    /// Why the saved decorations are inconsistent, if they are.
    pub(crate) fn decoration_save_violation(&self) -> Option<String> {
        if self.decorations.len() > MAX_DECORATIONS {
            return Some(format!("more than {MAX_DECORATIONS} decorations"));
        }
        let mut previous = 0;
        for decoration in &self.decorations {
            let id = decoration.id;
            if id <= previous || id >= self.next_decoration_id {
                return Some(format!(
                    "decoration id {id} is duplicated, out of order or not yet allocated"
                ));
            }
            previous = id;
            if self.decoration_definition(&decoration.key).is_none() {
                return Some(format!(
                    "decoration {id} ({}) does not match the content",
                    decoration.key
                ));
            }
            if !offsets_valid(
                decoration.offset_x,
                decoration.offset_y,
                decoration.rotation,
            ) {
                return Some(format!("decoration {id} has an out-of-range transform"));
            }
            if let Some(problem) =
                self.decoration_problem(&decoration.key, decoration.position(), &[id])
            {
                return Some(format!("decoration {id}: {problem}"));
            }
        }
        None
    }
}
