//! Transactional construction (#92).
//!
//! Every construction gesture is one all-or-nothing transaction. A Rust-owned plan previews the
//! exact footprint, price, affected objects and rejection reason; committing plans again
//! against the current park, so a stale preview is never permission to spend or build.
//!
//! Committed transactions enter a bounded undo history that reverses construction only, never
//! elapsed simulation, births, sales, wages or other world history:
//!
//! - At most [`HISTORY_LIMIT`] transactions are kept; the oldest falls off.
//! - Undo applies a validated inverse and refunds exactly what the transaction spent; redo
//!   validates again, charges the same price and restores the same stable IDs, so undo→redo
//!   cycles neither mint money nor consume IDs.
//! - Undo is refused once the construction has been used or changed (guests or staff standing
//!   on a path, litter, sales, maintenance, adopted animals, shelters, care work). Demolish it
//!   at the normal price instead.
//! - Demolition is free and refunds nothing; it enters the history only when it destroys
//!   nothing irreversible (litter, animals, departing guests, open maintenance or care work).
//! - History lasts until the in-game day closes. A refund reduces that same day's construction
//!   expense, so the ledger never shows a refund for spending it does not contain.
//! - History is session state: saves do not carry it and a load starts with none. Undo and redo
//!   are recorded commands, so session replay reproduces them exactly.
use super::{
    ActionResult, Concession, ConcessionKind, ExpenseCategory, FenceSegment, GameState, Habitat,
    HabitatOrientation, JanitorTarget, Mover, PathAccess, PlacementEvaluation, Position, TileKind,
    content, content::FenceType, decoration, gate::gate_access_message, normalized_rect, shape,
    stand,
};
use serde::Serialize;
use std::collections::HashSet;

/// Undoable transactions kept per session.
pub(crate) const HISTORY_LIMIT: usize = 16;
/// The largest path stroke or plaza one gesture may build.
pub(crate) const MAX_STROKE_TILES: usize = 256;
/// The widest path brush (#98).
pub(crate) const MAX_PATH_WIDTH: u32 = 3;

#[derive(Clone, Debug, Default)]
pub(crate) struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
}

impl History {
    pub(crate) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    fn record(&mut self, transaction: Transaction) {
        self.redo.clear();
        self.undo.push(transaction);
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
    }
}

#[derive(Clone, Debug)]
struct Transaction {
    label: String,
    cost_cents: i64,
    change: Change,
}

#[derive(Clone, Debug)]
pub(crate) enum Change {
    /// New path on former grass plus path of the other class reclassified to `access`.
    BuildPaths {
        built: Vec<Position>,
        reclassified: Vec<Position>,
        access: PathAccess,
    },
    BuildConcession {
        id: u32,
        x: u32,
        y: u32,
        key: String,
    },
    BuildHabitat {
        id: u32,
        tiles: Vec<Position>,
    },
    ReshapeHabitat {
        id: u32,
        before: Enclosure,
        after: Vec<Position>,
    },
    Refence {
        id: u32,
        before: Box<FenceType>,
        after: Box<FenceType>,
    },
    RemovePath(Position, PathAccess),
    RemoveConcession(Box<Concession>),
    RemoveHabitat(Box<Habitat>),
    /// Decorations, or a blueprint's paths, decorations and habitat objects (#100).
    PlaceItems(decoration::Items),
    /// Deleted decorations (#100).
    RemoveDecorations(decoration::Items),
}

/// A habitat's fence before a reshape, restored exactly by undo.
#[derive(Clone, Debug)]
pub(crate) struct Enclosure {
    tiles: Vec<Position>,
    gate: FenceSegment,
}

/// What committing a construction action would do, computed by the same plan the commit uses.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ConstructionPreview {
    pub(crate) ok: bool,
    /// False when committing would leave the park as it is (an existing path, an empty tile).
    pub(crate) changes: bool,
    pub(crate) message: String,
    action: &'static str,
    pub(crate) cost_cents: i64,
    /// The tiles the action builds on or clears.
    pub(crate) tiles: Vec<Position>,
    /// The tiles that make a rejected action fail.
    blocked_tiles: Vec<Position>,
    pub(crate) affected: Vec<Affected>,
    /// Whether the committed action enters the undo history.
    undoable: bool,
    /// Unowned parcels the footprint needs bought first (#99).
    land_parcels: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Affected {
    kind: &'static str,
    id: Option<u32>,
    effect: String,
}

impl ConstructionPreview {
    pub(crate) fn rejected(
        action: &'static str,
        message: impl Into<String>,
        tiles: Vec<Position>,
        blocked_tiles: Vec<Position>,
    ) -> Self {
        Self {
            ok: false,
            changes: false,
            message: message.into(),
            action,
            cost_cents: 0,
            tiles,
            blocked_tiles,
            affected: Vec::new(),
            undoable: false,
            land_parcels: Vec::new(),
        }
    }

    /// A footprint that reaches onto land the park has not bought (#99).
    /// `cost_cents` is what the action would cost once the land is bought, for planning.
    pub(crate) fn outside_land(
        action: &'static str,
        block: super::land::LandBlock,
        tiles: Vec<Position>,
        cost_cents: i64,
    ) -> Self {
        Self {
            land_parcels: block.parcels,
            cost_cents,
            ..Self::rejected(action, block.message, tiles, block.tiles)
        }
    }

    pub(crate) fn unchanged(action: &'static str, message: impl Into<String>) -> Self {
        Self {
            ok: true,
            ..Self::rejected(action, message, Vec::new(), Vec::new())
        }
    }

    pub(crate) fn planned(
        action: &'static str,
        message: impl Into<String>,
        cost_cents: i64,
        tiles: Vec<Position>,
    ) -> Self {
        Self {
            ok: true,
            changes: true,
            cost_cents,
            undoable: true,
            ..Self::rejected(action, message, tiles, Vec::new())
        }
    }
}

#[derive(Serialize)]
pub(crate) struct HistoryView {
    limit: usize,
    undo_depth: usize,
    redo_depth: usize,
    undo: Option<StepView>,
    redo: Option<StepView>,
}

#[derive(Serialize)]
struct StepView {
    label: String,
    cost_cents: i64,
    /// Whether the step can run against the current park, and why not.
    ok: bool,
    message: String,
}

#[derive(Clone, Copy, Debug)]
enum Target {
    Path(Position, PathAccess),
    Concession(u32),
    Habitat(u32),
}

pub(crate) fn dollars(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    if cents.is_multiple_of(100) {
        format!("{sign}${}", cents / 100)
    } else {
        format!("{sign}${}.{:02}", cents / 100, cents % 100)
    }
}

/// What a path transaction changes, split so undo restores each tile's previous state.
struct PathPlan {
    built: Vec<Position>,
    reclassified: Vec<Position>,
    access: PathAccess,
}

pub(crate) fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

impl PathAccess {
    fn other(self) -> Self {
        match self {
            Self::Public => Self::Staff,
            Self::Staff => Self::Public,
        }
    }
}

/// The tiles a `width`-wide brush covers along a stroke (#98): a `width`×`width` square on
/// every stroke tile, extending right and down for even widths, clipped at the park edge.
/// Ordered by stroke, then row, then column, without repeats.
fn brush_footprint(points: &[u32], width: u32, park: &GameState) -> Result<Vec<Position>, String> {
    if !(1..=MAX_PATH_WIDTH).contains(&width) {
        return Err(format!("Path width must be 1 to {MAX_PATH_WIDTH} tiles"));
    }
    let stroke = stroke_tiles(points)?;
    if width == 1 {
        return Ok(stroke);
    }
    let before = i64::from((width - 1) / 2);
    let after = i64::from(width / 2);
    let mut seen = HashSet::new();
    let mut tiles = Vec::new();
    for centre in stroke {
        if park.tile(centre.x, centre.y).is_none() {
            // The centre line leaving the park still rejects the stroke.
            if seen.insert((centre.x, centre.y)) {
                tiles.push(centre);
            }
            continue;
        }
        for dy in -before..=after {
            for dx in -before..=after {
                let (Ok(x), Ok(y)) = (
                    u32::try_from(i64::from(centre.x) + dx),
                    u32::try_from(i64::from(centre.y) + dy),
                ) else {
                    continue;
                };
                if park.tile(x, y).is_some() && seen.insert((x, y)) {
                    tiles.push(Position { x, y });
                }
            }
        }
    }
    if tiles.len() > MAX_STROKE_TILES {
        return Err(format!(
            "A path stroke may cover at most {MAX_STROKE_TILES} tiles"
        ));
    }
    Ok(tiles)
}

/// The row-major tiles of a plaza rectangle between two corner tiles (#98).
fn plaza_footprint(ax: u32, ay: u32, bx: u32, by: u32) -> Result<Vec<Position>, String> {
    let (x, y, width, height) = normalized_rect(ax, ay, bx, by);
    if u64::from(width) * u64::from(height) > MAX_STROKE_TILES as u64 {
        return Err(format!(
            "A plaza may cover at most {MAX_STROKE_TILES} tiles"
        ));
    }
    Ok((y..y + height)
        .flat_map(|row| (x..x + width).map(move |column| Position { x: column, y: row }))
        .collect())
}

/// The 4-connected tiles a stroke through `points` (flat `x, y` pairs) covers, in order and
/// without repeats. Consecutive points are joined, so a fast drag leaves no gaps.
fn stroke_tiles(points: &[u32]) -> Result<Vec<Position>, String> {
    if points.is_empty() || !points.len().is_multiple_of(2) {
        return Err("A path stroke needs whole x, y tile pairs".to_owned());
    }
    let too_long = || format!("A path stroke may cover at most {MAX_STROKE_TILES} tiles");
    let mut tiles = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |tile: Position, tiles: &mut Vec<Position>| {
        if seen.insert((tile.x, tile.y)) {
            tiles.push(tile);
        }
        tiles.len() <= MAX_STROKE_TILES
    };
    let mut previous: Option<Position> = None;
    for pair in points.as_chunks::<2>().0 {
        let to = Position {
            x: pair[0],
            y: pair[1],
        };
        let Some(from) = previous else {
            push(to, &mut tiles);
            previous = Some(to);
            continue;
        };
        let dx = i64::from(to.x) - i64::from(from.x);
        let dy = i64::from(to.y) - i64::from(from.y);
        let (span_x, span_y) = (dx.abs(), dy.abs());
        if span_x + span_y > MAX_STROKE_TILES as i64 {
            return Err(too_long());
        }
        let (mut x, mut y) = (i64::from(from.x), i64::from(from.y));
        let (mut step_x, mut step_y) = (0, 0);
        while step_x < span_x || step_y < span_y {
            // Step along whichever axis lags the straight line between the points.
            if (1 + 2 * step_x) * span_y < (1 + 2 * step_y) * span_x {
                x += dx.signum();
                step_x += 1;
            } else {
                y += dy.signum();
                step_y += 1;
            }
            let tile = Position {
                x: x as u32,
                y: y as u32,
            };
            if !push(tile, &mut tiles) {
                return Err(too_long());
            }
        }
        previous = Some(to);
    }
    if tiles.len() > MAX_STROKE_TILES {
        return Err(too_long());
    }
    Ok(tiles)
}

impl GameState {
    pub(crate) fn construction_view(&self) -> HistoryView {
        let step = |transaction: Option<&Transaction>,
                    check: &dyn Fn(&Transaction) -> Result<(), String>| {
            transaction.map(|transaction| {
                let checked = check(transaction);
                StepView {
                    label: transaction.label.clone(),
                    cost_cents: transaction.cost_cents,
                    ok: checked.is_ok(),
                    message: checked.err().unwrap_or_default(),
                }
            })
        };
        HistoryView {
            limit: HISTORY_LIMIT,
            undo_depth: self.construction.undo.len(),
            redo_depth: self.construction.redo.len(),
            undo: step(self.construction.undo.last(), &|t| self.check_undo(t)),
            redo: step(self.construction.redo.last(), &|t| self.check_redo(t)),
        }
    }

    pub(crate) fn record_construction(&mut self, label: String, cost_cents: i64, change: Change) {
        self.construction.record(Transaction {
            label,
            cost_cents,
            change,
        });
    }

    /// The catalog price of `count` new path tiles.
    pub(crate) fn path_tiles_cost(&self, count: usize) -> i64 {
        self.catalog
            .balance
            .construction
            .path_tile_cents
            .saturating_mul(i64::try_from(count).unwrap_or(i64::MAX))
    }

    /// Who stands on a path tile and would be stranded by removing it.
    pub(crate) fn path_occupant(&self, tile: Position) -> Option<&'static str> {
        if self.guests.iter().any(|g| g.x == tile.x && g.y == tile.y) {
            return Some("A guest is standing on that path tile");
        }
        if self.janitors.iter().any(|j| j.x == tile.x && j.y == tile.y) {
            return Some("A janitor is standing on that path tile");
        }
        if self
            .mechanics
            .iter()
            .any(|m| m.x == tile.x && m.y == tile.y)
        {
            return Some("A mechanic is standing on that path tile");
        }
        None
    }

    // --- Paths -----------------------------------------------------------------------------

    /// Previews a path stroke `width` tiles wide (#98) exactly as the commit would build it.
    pub(crate) fn evaluate_path_stroke(
        &self,
        points: &[u32],
        width: u32,
        access: &str,
    ) -> ConstructionPreview {
        self.plan_paths("stroke", brush_footprint(points, width, self), access)
            .0
    }

    /// Previews a rectangular plaza between two corner tiles (#98).
    pub(crate) fn evaluate_plaza(
        &self,
        ax: u32,
        ay: u32,
        bx: u32,
        by: u32,
        access: &str,
    ) -> ConstructionPreview {
        self.plan_paths("plaza", plaza_footprint(ax, ay, bx, by), access)
            .0
    }

    pub(crate) fn build_path_stroke(
        &mut self,
        points: &[u32],
        width: u32,
        access: &str,
    ) -> ActionResult {
        let planned = self.plan_paths("stroke", brush_footprint(points, width, self), access);
        self.commit_paths(planned)
    }

    pub(crate) fn build_plaza(
        &mut self,
        ax: u32,
        ay: u32,
        bx: u32,
        by: u32,
        access: &str,
    ) -> ActionResult {
        let planned = self.plan_paths("plaza", plaza_footprint(ax, ay, bx, by), access);
        self.commit_paths(planned)
    }

    /// One path transaction over a whole footprint (a widened stroke or a plaza): grass becomes
    /// new path at the catalog tile price, path of the other access class is reclassified for
    /// free, and anything else rejects the whole footprint. Every new tile is its own route
    /// node, so width adds real traversable tiles and never multiplies a tile's capacity.
    fn plan_paths(
        &self,
        shape: &'static str,
        footprint: Result<Vec<Position>, String>,
        access: &str,
    ) -> (ConstructionPreview, Option<PathPlan>) {
        let reject = |message: String, tiles: Vec<Position>, blocked: Vec<Position>| {
            (
                ConstructionPreview::rejected("path", message, tiles, blocked),
                None,
            )
        };
        let Some(access) = PathAccess::parse(access) else {
            return reject(
                "Path access must be public or staff".to_owned(),
                Vec::new(),
                Vec::new(),
            );
        };
        let footprint = match footprint {
            Ok(footprint) => footprint,
            Err(message) => return reject(message, Vec::new(), Vec::new()),
        };
        if let Some(block) = self.land_block(&footprint) {
            let owned = footprint
                .iter()
                .copied()
                .filter(|tile| !block.tiles.contains(tile))
                .collect();
            let grass = footprint
                .iter()
                .filter(|tile| self.tile(tile.x, tile.y) == Some(TileKind::Grass))
                .count();
            return (
                ConstructionPreview::outside_land(
                    "path",
                    block,
                    owned,
                    self.path_tiles_cost(grass),
                ),
                None,
            );
        }
        let mut built = Vec::new();
        let mut reclassified = Vec::new();
        let mut blocked = Vec::new();
        let mut reason = None;
        for &tile in &footprint {
            let problem = match self.tile(tile.x, tile.y) {
                None => Some(if shape == "plaza" {
                    "The plaza leaves the park"
                } else {
                    "The stroke leaves the park"
                }),
                Some(TileKind::Entrance) => None,
                Some(TileKind::Path(current)) if current == access => None,
                Some(TileKind::Path(_)) => {
                    reclassified.push(tile);
                    (access == PathAccess::Staff
                        && self.guests.iter().any(|g| g.x == tile.x && g.y == tile.y))
                    .then_some("A guest is standing on that path tile")
                }
                Some(TileKind::Grass) if self.decoration_obstructs(tile) => {
                    Some("A decoration blocks the path; delete it first")
                }
                Some(TileKind::Grass) => {
                    built.push(tile);
                    None
                }
                Some(TileKind::Water) => Some("Water blocks the path"),
                Some(TileKind::Habitat(_)) => Some("A habitat blocks the path"),
                Some(TileKind::Concession(_)) => Some("A concession stand blocks the path"),
                Some(TileKind::AnimalCareDepot) => {
                    Some("The central animal-care depot blocks the path")
                }
            };
            if let Some(problem) = problem {
                blocked.push(tile);
                reason.get_or_insert(problem);
            }
        }
        if let Some(reason) = reason {
            return reject(format!("{reason} · nothing is built"), built, blocked);
        }
        if built.is_empty() && reclassified.is_empty() {
            return (
                ConstructionPreview::unchanged("path", "Path already exists"),
                None,
            );
        }
        let cost = self.path_tiles_cost(built.len());
        if self.cash_cents < cost {
            return reject(
                format!("Not enough cash: this {shape} costs {}", dollars(cost)),
                built,
                Vec::new(),
            );
        }
        let mut message = Vec::new();
        if !built.is_empty() {
            message.push(format!(
                "{} new {} path tile{} · {}",
                built.len(),
                access.label(),
                plural(built.len()),
                dollars(cost)
            ));
        }
        if !reclassified.is_empty() {
            message.push(format!(
                "{} tile{} become{} {} (free)",
                reclassified.len(),
                plural(reclassified.len()),
                if reclassified.len() == 1 { "s" } else { "" },
                access.label()
            ));
        }
        let mut tiles = built.clone();
        tiles.extend(&reclassified);
        let mut plan = ConstructionPreview::planned("path", message.join(" · "), cost, tiles);
        if access == PathAccess::Staff {
            plan.affected = self.public_access_lost(&reclassified);
        }
        (
            plan,
            Some(PathPlan {
                built,
                reclassified,
                access,
            }),
        )
    }

    /// Stands that would lose their last public customer tile when `tiles` become staff-only.
    fn public_access_lost(&self, tiles: &[Position]) -> Vec<Affected> {
        self.concessions
            .iter()
            .filter(|stand| !stand.kind.is_utility())
            .filter(|stand| {
                let customers = self.concession_customer_tiles(stand.id);
                !customers.is_empty() && customers.iter().all(|tile| tiles.contains(tile))
            })
            .map(|stand| Affected {
                kind: "concession",
                id: Some(stand.id),
                effect: format!(
                    "{} #{} loses its public customer side",
                    stand.definition.label, stand.id
                ),
            })
            .collect()
    }

    fn commit_paths(
        &mut self,
        (preview, plan): (ConstructionPreview, Option<PathPlan>),
    ) -> ActionResult {
        if !preview.ok {
            return ActionResult::error(preview.message);
        }
        let Some(plan) = plan else {
            return ActionResult::ok(preview.message);
        };
        if let Err(message) = self.spend(preview.cost_cents, ExpenseCategory::Construction) {
            return ActionResult::error(message);
        }
        self.lay_paths(
            &[&plan.built[..], &plan.reclassified[..]].concat(),
            plan.access,
        );
        let count = plan.built.len() + plan.reclassified.len();
        let label = format!("{count} {} path tile{}", plan.access.label(), plural(count));
        self.record_construction(
            label,
            preview.cost_cents,
            Change::BuildPaths {
                built: plan.built,
                reclassified: plan.reclassified,
                access: plan.access,
            },
        );
        ActionResult::ok(format!("Path built · {}", preview.message))
    }

    pub(crate) fn lay_paths(&mut self, tiles: &[Position], access: PathAccess) {
        if tiles.is_empty() {
            return;
        }
        for tile in tiles {
            self.set_tile(tile.x, tile.y, TileKind::Path(access));
        }
        self.topology_changed();
    }

    /// A one-tile public stroke, for focused tests.
    #[cfg(test)]
    pub(crate) fn place_path(&mut self, x: u32, y: u32) -> ActionResult {
        self.build_path_stroke(&[x, y], 1, "public")
    }

    // --- Concessions -----------------------------------------------------------------------

    pub(crate) fn evaluate_concession(
        &self,
        x: u32,
        y: u32,
        kind_name: &str,
    ) -> ConstructionPreview {
        let tiles = vec![Position { x, y }];
        let reject = |message: String| {
            ConstructionPreview::rejected("facility", message, Vec::new(), tiles.clone())
        };
        let Some(definition) = self
            .catalog
            .facilities
            .iter()
            .find(|facility| facility.key == kind_name)
        else {
            return reject("Unknown concession type".to_owned());
        };
        let Some(kind) = ConcessionKind::parse(&definition.service) else {
            return reject("Unknown concession type".to_owned());
        };
        if !self.facility_unlocked(&definition.key) {
            return reject(self.locked_reason(false, &definition.key, &definition.label));
        }
        if let Some(block) = self.land_block(&tiles) {
            return ConstructionPreview::outside_land(
                "facility",
                block,
                Vec::new(),
                definition.build_cost_cents,
            );
        }
        let position = Position { x, y };
        if self
            .concessions
            .iter()
            .any(|stand| (stand.x, stand.y) == (x, y) && stand.definition.key == definition.key)
        {
            return ConstructionPreview::unchanged(
                "facility",
                format!("{} already stands here", definition.label),
            );
        }
        if let Some(problem) = self.facility_site_problem(position, kind, &definition.label, &[]) {
            return reject(problem);
        }
        let cost = definition.build_cost_cents;
        if self.cash_cents < cost {
            return reject(format!(
                "Not enough cash: {} costs {}",
                definition.label,
                dollars(cost)
            ));
        }
        ConstructionPreview::planned(
            "facility",
            format!("{} · {}", definition.label, dollars(cost)),
            cost,
            tiles,
        )
    }

    /// Why a facility cannot stand on `position`. `planned_paths` are the paths the same
    /// transaction lays first, so a blueprint's bench may stand beside its own new path.
    pub(crate) fn facility_site_problem(
        &self,
        position: Position,
        kind: ConcessionKind,
        label: &str,
        planned_paths: &[(Position, PathAccess)],
    ) -> Option<String> {
        match self.tile(position.x, position.y) {
            None => return Some("That tile is outside the park".to_owned()),
            Some(TileKind::Concession(_)) => {
                return Some("Another facility already occupies that tile".to_owned());
            }
            Some(TileKind::Path(_) | TileKind::Entrance) => {
                return Some("Build the stand on grass beside the path".to_owned());
            }
            Some(TileKind::Water) => return Some("Water covers that tile".to_owned()),
            Some(TileKind::Habitat(_)) => return Some("A habitat occupies that tile".to_owned()),
            Some(TileKind::AnimalCareDepot) => {
                return Some("The central animal-care depot occupies that tile".to_owned());
            }
            Some(TileKind::Grass) => {
                if let Some(problem) = self.decoration_blocks(position) {
                    return Some(problem);
                }
            }
        }
        if let Some(habitat_id) = self.service_gate_owner(position) {
            return Some(gate_access_message(habitat_id));
        }
        if self.touches_required_path(position, kind, planned_paths) {
            return None;
        }
        Some(if kind.is_utility() {
            format!("{label} must touch a path mechanics can walk")
        } else {
            "Concession stands must touch a public guest path".to_owned()
        })
    }

    /// Guest facilities need a public path; utility plants only a staff-walkable one (#113).
    fn touches_required_path(
        &self,
        position: Position,
        kind: ConcessionKind,
        planned_paths: &[(Position, PathAccess)],
    ) -> bool {
        let mover = if kind.is_utility() {
            Mover::Staff
        } else {
            Mover::Guest
        };
        self.neighbors(position).into_iter().any(|neighbor| {
            self.walkable(mover, neighbor)
                || planned_paths.iter().any(|(tile, access)| {
                    *tile == neighbor && (kind.is_utility() || *access == PathAccess::Public)
                })
        })
    }

    pub(crate) fn place_concession(&mut self, x: u32, y: u32, kind_name: &str) -> ActionResult {
        let plan = self.evaluate_concession(x, y, kind_name);
        if !plan.ok {
            return ActionResult::error(plan.message);
        }
        if !plan.changes {
            return ActionResult::ok(plan.message);
        }
        if let Err(message) = self.spend(plan.cost_cents, ExpenseCategory::Construction) {
            return ActionResult::error(message);
        }
        let id = self.next_concession_id;
        self.next_concession_id += 1;
        let label = self.insert_concession(id, x, y, kind_name);
        self.record_construction(
            format!("{label} #{id}"),
            plan.cost_cents,
            Change::BuildConcession {
                id,
                x,
                y,
                key: kind_name.to_owned(),
            },
        );
        ActionResult::ok(format!("{label} #{id} built beside the path"))
    }

    /// Places a planned stand under `id`; returns its label.
    pub(crate) fn insert_concession(&mut self, id: u32, x: u32, y: u32, key: &str) -> String {
        let definition = self
            .catalog
            .facilities
            .iter()
            .find(|facility| facility.key == key)
            .cloned()
            .expect("planned concession definition");
        let kind = ConcessionKind::parse(&definition.service).expect("planned concession kind");
        let label = definition.label.clone();
        let stand = definition
            .stand
            .as_ref()
            .map(|service| stand::StandState::new(service, definition.price_cents));
        self.restore_concession(Concession {
            stand,
            id,
            x,
            y,
            kind,
            definition,
            sales_today: 0,
            total_sales: 0,
            total_revenue_cents: 0,
            condition: 100,
            slots: Vec::new(),
            cleanliness: 100,
            fill: 0,
            total_uses: 0,
        });
        label
    }

    fn restore_concession(&mut self, stand: Concession) {
        self.set_tile(stand.x, stand.y, TileKind::Concession(stand.id));
        let at = self
            .concessions
            .partition_point(|other| other.id < stand.id);
        self.concessions.insert(at, stand);
    }

    // --- Habitats --------------------------------------------------------------------------

    pub(crate) fn place_habitat(
        &mut self,
        x: u32,
        y: u32,
        orientation: HabitatOrientation,
    ) -> ActionResult {
        let (width, height) = orientation.dimensions();
        self.place_habitat_rect(
            x,
            y,
            x.saturating_add(width - 1),
            y.saturating_add(height - 1),
        )
    }

    /// The rectangle tool: a convenience over the same enclosure representation.
    pub(crate) fn place_habitat_rect(
        &mut self,
        ax: u32,
        ay: u32,
        bx: u32,
        by: u32,
    ) -> ActionResult {
        let (x, y, width, height) = super::normalized_rect(ax, ay, bx, by);
        let tiles = (width <= 64 && height <= 64).then(|| shape::rect_tiles(x, y, width, height));
        if let Some(existing) = tiles.and_then(|tiles| self.habitat_with_tiles(&tiles)) {
            return ActionResult::ok(format!("Habitat #{existing} already uses this fence"));
        }
        let evaluation = self.evaluate_habitat_rect(ax, ay, bx, by);
        self.commit_new_habitat(&evaluation)
    }

    /// Builds a habitat inside a drawn outline (flat `x, y` corner pairs) as one transaction.
    pub(crate) fn place_habitat_outline(&mut self, points: &[u32]) -> ActionResult {
        let evaluation = self.evaluate_habitat_outline(points);
        if let Some(existing) = self.habitat_with_tiles(&evaluation.occupied_tiles) {
            return ActionResult::ok(format!("Habitat #{existing} already uses this fence"));
        }
        self.commit_new_habitat(&evaluation)
    }

    fn habitat_with_tiles(&self, tiles: &[Position]) -> Option<u32> {
        if tiles.is_empty() {
            return None;
        }
        self.habitats
            .iter()
            .find(|habitat| habitat.tiles == tiles)
            .map(|habitat| habitat.id)
    }

    fn commit_new_habitat(&mut self, evaluation: &PlacementEvaluation) -> ActionResult {
        if !evaluation.ok {
            return ActionResult::error(evaluation.message.clone());
        }
        let Some(gate) = evaluation.service_gate else {
            return ActionResult::error("The fence has no service gate");
        };
        if let Err(message) = self.spend(evaluation.cost_cents, ExpenseCategory::Construction) {
            return ActionResult::error(message);
        }
        let id = self.next_habitat_id;
        self.next_habitat_id += 1;
        self.insert_habitat(id, evaluation.occupied_tiles.clone(), gate);
        self.record_construction(
            format!("habitat #{id}"),
            evaluation.cost_cents,
            Change::BuildHabitat {
                id,
                tiles: evaluation.occupied_tiles.clone(),
            },
        );
        ActionResult::ok(if evaluation.area == evaluation.width * evaluation.height {
            format!(
                "Habitat #{id} fenced · {}×{} · {} tiles",
                evaluation.width, evaluation.height, evaluation.area
            )
        } else {
            format!(
                "Habitat #{id} fenced · {} tiles · {} fence segments",
                evaluation.area, evaluation.perimeter
            )
        })
    }

    fn insert_habitat(&mut self, id: u32, tiles: Vec<Position>, service_gate: FenceSegment) {
        self.restore_habitat(Habitat {
            id,
            tiles,
            fence: self.default_fence().clone(),
            residents: Vec::new(),
            animals: Vec::new(),
            food: 100,
            water: 100,
            cleanliness: 100,
            environment: super::environment::Environment::default(),
            care_schedule: None,
            service_gate,
            quarantine: false,
            birth_control: false,
            utilities: super::utility::HabitatUtilities::default(),
            weather: self.effective_weather(),
        });
    }

    fn restore_habitat(&mut self, habitat: Habitat) {
        for tile in &habitat.tiles {
            self.set_tile(tile.x, tile.y, TileKind::Habitat(habitat.id));
        }
        let at = self.habitats.partition_point(|other| other.id < habitat.id);
        self.habitats.insert(at, habitat);
    }

    /// Moves habitat `habitat_id`'s fence onto a drawn outline as one transaction, keeping its
    /// ID, animals, care state and staff assignments.
    pub(crate) fn reshape_habitat(&mut self, habitat_id: u32, points: &[u32]) -> ActionResult {
        let plan = self.evaluate_habitat_reshape(habitat_id, points);
        if !plan.ok {
            return ActionResult::error(plan.message);
        }
        let Some(habitat) = self.habitats.iter().find(|h| h.id == habitat_id) else {
            return ActionResult::error("Select a habitat first");
        };
        if habitat.tiles == plan.occupied_tiles {
            return ActionResult::ok(plan.message);
        }
        let Some(gate) = plan.service_gate else {
            return ActionResult::error("The fence has no service gate");
        };
        let before = Enclosure {
            tiles: habitat.tiles.clone(),
            gate: habitat.service_gate,
        };
        if let Err(message) = self.spend(plan.cost_cents, ExpenseCategory::Construction) {
            return ActionResult::error(message);
        }
        self.apply_enclosure(habitat_id, plan.occupied_tiles.clone(), gate);
        self.record_construction(
            format!("habitat #{habitat_id} reshape"),
            plan.cost_cents,
            Change::ReshapeHabitat {
                id: habitat_id,
                before,
                after: plan.occupied_tiles.clone(),
            },
        );
        let mut message = format!(
            "Habitat #{habitat_id} reshaped · {} tiles · {} fence segments",
            plan.area, plan.perimeter
        );
        for warning in &plan.warnings {
            message.push_str(" · ");
            message.push_str(warning);
        }
        ActionResult::ok(message)
    }

    fn apply_enclosure(&mut self, habitat_id: u32, tiles: Vec<Position>, gate: FenceSegment) {
        let Some(index) = self.habitats.iter().position(|h| h.id == habitat_id) else {
            return;
        };
        for tile in &self.habitats[index].tiles.clone() {
            self.set_tile(tile.x, tile.y, TileKind::Grass);
        }
        for tile in &tiles {
            self.set_tile(tile.x, tile.y, TileKind::Habitat(habitat_id));
        }
        let habitat = &mut self.habitats[index];
        habitat.tiles = tiles;
        habitat.service_gate = gate;
        habitat.environment.keep_within(&habitat.tiles);
        let area = habitat.roam_area();
        for animal in &mut habitat.animals {
            animal.settle_into(&area);
        }
        self.refresh_guest_routes();
    }

    // --- Fence types -----------------------------------------------------------------------

    /// Why habitat `habitat`'s animals cannot live behind `fence`, if they cannot.
    fn fence_too_low(habitat: &Habitat, fence: &FenceType) -> Option<String> {
        // Every resident species keeps its own minimum (#108).
        let species = habitat
            .residents
            .iter()
            .map(|resident| &resident.species)
            .find(|species| fence.height_cm < species.minimum_fence_height_cm)?;
        Some(format!(
            "{} needs a fence at least {} cm high; {} is {} cm",
            species.label, species.minimum_fence_height_cm, fence.label, fence.height_cm
        ))
    }

    /// The price of rebuilding a whole habitat fence as `fence`: every segment at full price.
    fn fence_rebuild_cost(habitat: &Habitat, fence: &FenceType) -> i64 {
        i64::from(habitat.fence_length()).saturating_mul(fence.segment_cents)
    }

    /// Previews rebuilding habitat `habitat_id`'s whole fence as type `fence_key` (#95).
    pub(crate) fn evaluate_fence_upgrade(
        &self,
        habitat_id: u32,
        fence_key: &str,
    ) -> ConstructionPreview {
        let reject = |message: String| {
            ConstructionPreview::rejected("fence", message, Vec::new(), Vec::new())
        };
        let Some(habitat) = self.habitats.iter().find(|h| h.id == habitat_id) else {
            return reject("Select a habitat first".to_owned());
        };
        let Some(fence) = self.catalog.fences.iter().find(|f| f.key == fence_key) else {
            return reject("Unknown fence type".to_owned());
        };
        if habitat.fence.key == fence.key {
            return ConstructionPreview::unchanged(
                "fence",
                format!("Habitat #{habitat_id} already has a {}", fence.label),
            );
        }
        if let Some(problem) = Self::fence_too_low(habitat, fence) {
            return reject(problem);
        }
        let cost = Self::fence_rebuild_cost(habitat, fence);
        if self.cash_cents < cost {
            return reject(format!("Not enough cash: it costs {}", dollars(cost)));
        }
        let mut plan = ConstructionPreview::planned(
            "fence",
            format!(
                "Rebuild habitat #{habitat_id}'s {} fence segments as {} ({} cm)",
                habitat.fence_length(),
                fence.label,
                fence.height_cm
            ),
            cost,
            habitat.tiles.clone(),
        );
        plan.affected.push(Affected {
            kind: "habitat",
            id: Some(habitat_id),
            effect: format!(
                "{} {} cm → {} {} cm",
                habitat.fence.label, habitat.fence.height_cm, fence.label, fence.height_cm
            ),
        });
        plan
    }

    /// Rebuilds a habitat's whole fence as another type: full price, nothing refunded, one
    /// undoable transaction.
    pub(crate) fn upgrade_fence(&mut self, habitat_id: u32, fence_key: &str) -> ActionResult {
        let plan = self.evaluate_fence_upgrade(habitat_id, fence_key);
        if !plan.ok {
            return ActionResult::error(plan.message);
        }
        if !plan.changes {
            return ActionResult::ok(plan.message);
        }
        let Some(fence) = self
            .catalog
            .fences
            .iter()
            .find(|f| f.key == fence_key)
            .cloned()
        else {
            return ActionResult::error("Unknown fence type");
        };
        if let Err(message) = self.spend(plan.cost_cents, ExpenseCategory::Construction) {
            return ActionResult::error(message);
        }
        let Some(habitat) = self.habitats.iter_mut().find(|h| h.id == habitat_id) else {
            return ActionResult::error("Select a habitat first");
        };
        let before = std::mem::replace(&mut habitat.fence, fence.clone());
        self.record_construction(
            format!("habitat #{habitat_id} fence change"),
            plan.cost_cents,
            Change::Refence {
                id: habitat_id,
                before: Box::new(before),
                after: Box::new(fence.clone()),
            },
        );
        ActionResult::ok(format!(
            "Habitat #{habitat_id} fence rebuilt as {} · {}",
            fence.label,
            dollars(plan.cost_cents)
        ))
    }

    fn set_fence(&mut self, habitat_id: u32, fence: &FenceType) {
        if let Some(habitat) = self.habitats.iter_mut().find(|h| h.id == habitat_id) {
            habitat.fence = fence.clone();
        }
    }

    // --- Demolition ------------------------------------------------------------------------

    pub(crate) fn evaluate_demolition(&self, x: u32, y: u32) -> ConstructionPreview {
        self.plan_demolition(x, y).0
    }

    fn plan_demolition(&self, x: u32, y: u32) -> (ConstructionPreview, Option<Target>) {
        let position = Position { x, y };
        let reject = |message: &str| {
            (
                ConstructionPreview::rejected("demolish", message, Vec::new(), vec![position]),
                None,
            )
        };
        match self.tile(x, y) {
            None => reject("That tile is outside the park"),
            Some(TileKind::Grass) => (
                ConstructionPreview::unchanged("demolish", "Nothing to demolish"),
                None,
            ),
            Some(TileKind::Entrance) => reject("The park entrance cannot be demolished"),
            Some(TileKind::Water) => reject("Water cannot be demolished"),
            Some(TileKind::AnimalCareDepot) => {
                reject("The central animal-care depot cannot be demolished")
            }
            Some(TileKind::Path(access)) => {
                if let Some(occupant) = self.path_occupant(position) {
                    return reject(occupant);
                }
                let litter = self
                    .litter
                    .iter()
                    .filter(|task| task.x == x && task.y == y)
                    .count();
                let mut plan =
                    ConstructionPreview::planned("demolish", "Remove path tile", 0, vec![position]);
                if litter > 0 {
                    plan.affected.push(Affected {
                        kind: "litter",
                        id: None,
                        effect: format!("{litter} litter cleared for good"),
                    });
                    plan.undoable = false;
                }
                (plan, Some(Target::Path(position, access)))
            }
            Some(TileKind::Concession(id)) => {
                let Some(stand) = self.concessions.iter().find(|stand| stand.id == id) else {
                    return reject("The concession tile is inconsistent");
                };
                let mut plan = ConstructionPreview::planned(
                    "demolish",
                    format!("Remove {} #{id}", stand.definition.label),
                    0,
                    vec![position],
                );
                plan.affected.push(Affected {
                    kind: "concession",
                    id: Some(id),
                    effect: "removed".to_owned(),
                });
                if self.maintenance.iter().any(|task| task.concession_id == id) {
                    plan.affected.push(Affected {
                        kind: "maintenance",
                        id: None,
                        effect: "open maintenance cancelled".to_owned(),
                    });
                    plan.undoable = false;
                }
                if self
                    .facility_service
                    .iter()
                    .any(|task| task.concession_id == id)
                {
                    plan.affected.push(Affected {
                        kind: "facility_service",
                        id: None,
                        effect: "open janitor service cancelled".to_owned(),
                    });
                    plan.undoable = false;
                }
                if self.facility_in_use(id) {
                    plan.affected.push(Affected {
                        kind: "guest",
                        id: None,
                        effect: "guests using or heading to it choose again".to_owned(),
                    });
                    plan.undoable = false;
                }
                (plan, Some(Target::Concession(id)))
            }
            Some(TileKind::Habitat(id)) => {
                let Some(habitat) = self.habitats.iter().find(|habitat| habitat.id == id) else {
                    return reject("The habitat tile is inconsistent");
                };
                let mut plan = ConstructionPreview::planned(
                    "demolish",
                    format!("Remove habitat #{id}"),
                    0,
                    habitat.tiles.clone(),
                );
                plan.affected.push(Affected {
                    kind: "habitat",
                    id: Some(id),
                    effect: "fence and enclosure removed".to_owned(),
                });
                if habitat.stocked() {
                    plan.affected.push(Affected {
                        kind: "animals",
                        id: None,
                        effect: format!("{} animals leave the park", habitat.animal_count()),
                    });
                }
                let departing = self
                    .guests
                    .iter()
                    .filter(|guest| guest.target_habitat == id)
                    .count();
                if departing > 0 {
                    plan.affected.push(Affected {
                        kind: "guests",
                        id: None,
                        effect: format!("{departing} guests heading there leave"),
                    });
                }
                let care_work = self.care_jobs.iter().any(|job| job.habitat_id == id);
                if care_work {
                    plan.affected.push(Affected {
                        kind: "care",
                        id: None,
                        effect: "scheduled care work cancelled".to_owned(),
                    });
                }
                plan.undoable = habitat.residents.is_empty()
                    && !habitat.stocked()
                    && departing == 0
                    && !care_work;
                (plan, Some(Target::Habitat(id)))
            }
        }
    }

    pub(crate) fn bulldoze(&mut self, x: u32, y: u32) -> ActionResult {
        let (plan, target) = self.plan_demolition(x, y);
        if !plan.ok {
            return ActionResult::error(plan.message);
        }
        let Some(target) = target else {
            return ActionResult::ok(plan.message);
        };
        let (label, change, message) = match target {
            Target::Path(position, access) => {
                self.remove_path(position);
                (
                    "path tile removal".to_owned(),
                    Change::RemovePath(position, access),
                    "Path removed".to_owned(),
                )
            }
            Target::Concession(id) => {
                let stand = self.remove_concession(id);
                (
                    format!("{} #{id} removal", stand.definition.label),
                    Change::RemoveConcession(Box::new(stand)),
                    format!("Concession stand #{id} removed"),
                )
            }
            Target::Habitat(id) => {
                let habitat = self.remove_habitat(id);
                (
                    format!("habitat #{id} removal"),
                    Change::RemoveHabitat(Box::new(habitat)),
                    format!("Habitat #{id} removed and its keeper released"),
                )
            }
        };
        if plan.undoable {
            self.record_construction(label, 0, change);
        }
        ActionResult::ok(message)
    }

    fn remove_path(&mut self, position: Position) {
        let removed_litter_ids: Vec<u32> = self
            .litter
            .iter()
            .filter(|task| task.x == position.x && task.y == position.y)
            .map(|task| task.id)
            .collect();
        self.litter
            .retain(|task| task.x != position.x || task.y != position.y);
        for janitor in &mut self.janitors {
            if janitor.target.is_some_and(|target| {
                matches!(target, JanitorTarget::Litter(id) if removed_litter_ids.contains(&id))
            }) {
                janitor.target = None;
            }
        }
        self.set_tile(position.x, position.y, TileKind::Grass);
        self.topology_changed();
    }

    pub(crate) fn remove_concession(&mut self, id: u32) -> Concession {
        let index = self
            .concessions
            .iter()
            .position(|stand| stand.id == id)
            .expect("planned concession exists");
        // Guests bound for it choose again and its janitor work is cancelled (#101).
        self.release_facility(id);
        let stand = self.concessions.remove(index);
        self.set_tile(stand.x, stand.y, TileKind::Grass);
        let removed_task_ids: Vec<u32> = self
            .maintenance
            .iter()
            .filter(|task| task.concession_id == id)
            .map(|task| task.id)
            .collect();
        self.maintenance.retain(|task| task.concession_id != id);
        for mechanic in &mut self.mechanics {
            if mechanic
                .target_maintenance_id
                .is_some_and(|task_id| removed_task_ids.contains(&task_id))
            {
                mechanic.target_maintenance_id = None;
            }
        }
        stand
    }

    fn remove_habitat(&mut self, id: u32) -> Habitat {
        self.release_habitat_keepers(id);
        self.forget_habitat_education(id);
        let index = self
            .habitats
            .iter()
            .position(|habitat| habitat.id == id)
            .expect("planned habitat exists");
        self.animals_depart(index);
        let habitat = self.habitats.remove(index);
        for tile in &habitat.tiles {
            self.set_tile(tile.x, tile.y, TileKind::Grass);
        }
        let departing: Vec<u32> = self
            .guests
            .iter()
            .filter(|guest| guest.target_habitat == id)
            .map(|guest| guest.id)
            .collect();
        for guest_id in &departing {
            // A departing guest gives back any toilet or bench slot it held (#101).
            self.release_facility_slot(*guest_id);
            self.emit("guest_left", Some(*guest_id));
        }
        self.forget_guests(&departing);
        self.guests.retain(|guest| guest.target_habitat != id);
        habitat
    }

    // --- Undo / redo -----------------------------------------------------------------------

    fn check_refund(&self, cents: i64) -> Result<(), String> {
        if self.finance_today.construction_expense_cents < cents {
            return Err("today's construction ledger no longer holds that spending".to_owned());
        }
        self.cash_cents
            .checked_add(cents)
            .filter(|cash| (-content::MAX_CENTS..=content::MAX_CENTS).contains(cash))
            .map(|_| ())
            .ok_or_else(|| "the refund exceeds the exact financial range".to_owned())
    }

    fn refund_construction(&mut self, cents: i64) {
        self.finance_today.construction_expense_cents -= cents;
        self.cash_cents += cents;
    }

    /// Whether facility `id` still stands and nobody has used, stocked or worn it, so undoing
    /// its construction loses nothing.
    pub(crate) fn check_facility_unused(&self, id: u32) -> Result<(), String> {
        let used = |reason: String| Err(format!("{reason}; demolish it instead"));
        let Some(stand) = self.concessions.iter().find(|stand| stand.id == id) else {
            return Err(format!("stand #{id} no longer exists"));
        };
        if stand.total_sales > 0 || stand.total_uses > 0 || self.facility_in_use(id) {
            return used(format!("stand #{id} has served guests"));
        }
        if stand
            .stand
            .as_ref()
            .is_some_and(|ops| ops.total.stock_cost_cents > 0 || ops.delivery_due.is_some())
        {
            return used(format!("stand #{id} has taken stock deliveries"));
        }
        if self.maintenance.iter().any(|task| task.concession_id == id) {
            return used(format!("stand #{id} needs maintenance"));
        }
        Ok(())
    }

    fn check_undo(&self, transaction: &Transaction) -> Result<(), String> {
        let used = |reason: String| Err(format!("{reason}; demolish it instead"));
        match &transaction.change {
            Change::BuildPaths {
                built,
                reclassified,
                access,
            } => {
                for tile in reclassified {
                    if self.tile(tile.x, tile.y) != Some(TileKind::Path(*access)) {
                        return Err("the park changed where that path was reclassified".to_owned());
                    }
                    if access.other() == PathAccess::Staff
                        && self.guests.iter().any(|g| g.x == tile.x && g.y == tile.y)
                    {
                        return Err(
                            "a guest is standing on a tile that would become staff-only".to_owned()
                        );
                    }
                }
                for tile in built {
                    if self.tile(tile.x, tile.y) != Some(TileKind::Path(*access)) {
                        return Err("the park changed where that path was built".to_owned());
                    }
                    if let Some(occupant) = self.path_occupant(*tile) {
                        return used(occupant.to_owned());
                    }
                    if self
                        .litter
                        .iter()
                        .any(|task| task.x == tile.x && task.y == tile.y)
                    {
                        return used("guests have littered on that path".to_owned());
                    }
                }
            }
            Change::BuildConcession { id, .. } => self.check_facility_unused(*id)?,
            Change::BuildHabitat { id, .. } => {
                let Some(habitat) = self.habitats.iter().find(|habitat| habitat.id == *id) else {
                    return Err(format!("habitat #{id} no longer exists"));
                };
                if !habitat.residents.is_empty() || habitat.stocked() {
                    return used(format!("habitat #{id} has animals"));
                }
                if !habitat.environment.is_default() {
                    return used(format!("habitat #{id} has terrain, shelters or enrichment"));
                }
                if habitat.care_schedule.is_some()
                    || self.care_jobs.iter().any(|job| job.habitat_id == *id)
                {
                    return used(format!("habitat #{id} has care work"));
                }
                if self.guests.iter().any(|guest| guest.target_habitat == *id) {
                    return used(format!("guests are visiting habitat #{id}"));
                }
            }
            Change::ReshapeHabitat { id, before, after } => {
                let Some(habitat) = self.habitats.iter().find(|habitat| habitat.id == *id) else {
                    return Err(format!("habitat #{id} no longer exists"));
                };
                if habitat.tiles != *after {
                    return Err(format!("habitat #{id} changed since"));
                }
                // The restored fence passes the same checks as any reshape, paid or not.
                let plan = self.plan_enclosure(before.tiles.clone(), Some(*id));
                if !plan.ok {
                    return Err(plan.message.to_lowercase());
                }
                if !self.gate_usable_for(before.gate, *id, &before.tiles) {
                    return Err("its former service gate would open onto a building".to_owned());
                }
            }
            Change::Refence { id, before, after } => {
                let Some(habitat) = self.habitats.iter().find(|habitat| habitat.id == *id) else {
                    return Err(format!("habitat #{id} no longer exists"));
                };
                if habitat.fence != **after {
                    return Err(format!("habitat #{id}'s fence changed since"));
                }
                if let Some(problem) = Self::fence_too_low(habitat, before) {
                    return Err(problem.to_lowercase());
                }
            }
            Change::RemovePath(tile, _) => {
                if self.tile(tile.x, tile.y) != Some(TileKind::Grass) {
                    return Err("something else now stands on that tile".to_owned());
                }
                if let Some(problem) = self.decoration_blocks_path(*tile) {
                    return Err(problem.to_lowercase());
                }
            }
            Change::RemoveConcession(stand) => {
                let position = Position {
                    x: stand.x,
                    y: stand.y,
                };
                if self.tile(stand.x, stand.y) != Some(TileKind::Grass) {
                    return Err("something else now stands on that tile".to_owned());
                }
                if let Some(problem) = self.decoration_blocks(position) {
                    return Err(problem.to_lowercase());
                }
                if let Some(habitat_id) = self.service_gate_owner(position) {
                    return Err(gate_access_message(habitat_id));
                }
                if !self.touches_required_path(position, stand.kind, &[]) {
                    return Err("the stand would no longer touch a guest path".to_owned());
                }
            }
            Change::RemoveHabitat(habitat) => {
                for tile in &habitat.tiles {
                    if self.tile(tile.x, tile.y) != Some(TileKind::Grass) {
                        return Err("something else now stands inside that fence".to_owned());
                    }
                    if let Some(owner) = self.service_gate_owner(*tile) {
                        return Err(gate_access_message(owner));
                    }
                }
                if !self.gate_segment_usable(habitat.service_gate) {
                    return Err("its service gate would open onto a building".to_owned());
                }
                if let Some((problem, _)) = self.habitat_decoration_conflict(habitat) {
                    return Err(problem.to_lowercase());
                }
            }
            Change::PlaceItems(_) | Change::RemoveDecorations(_) => {
                self.check_undo_items(&transaction.change)?;
            }
        }
        self.check_refund(transaction.cost_cents)
    }

    fn apply_undo(&mut self, transaction: &Transaction) {
        match &transaction.change {
            Change::BuildPaths {
                built,
                reclassified,
                access,
            } => {
                for tile in built {
                    self.set_tile(tile.x, tile.y, TileKind::Grass);
                }
                for tile in reclassified {
                    self.set_tile(tile.x, tile.y, TileKind::Path(access.other()));
                }
                self.topology_changed();
            }
            Change::BuildConcession { id, .. } => {
                self.remove_concession(*id);
            }
            Change::BuildHabitat { id, .. } => {
                self.remove_habitat(*id);
            }
            Change::ReshapeHabitat { id, before, .. } => {
                self.apply_enclosure(*id, before.tiles.clone(), before.gate);
            }
            Change::Refence { id, before, .. } => self.set_fence(*id, before),
            Change::RemovePath(tile, access) => self.lay_paths(&[*tile], *access),
            Change::RemoveConcession(stand) => self.restore_concession(stand.as_ref().clone()),
            Change::RemoveHabitat(habitat) => self.restore_habitat(habitat.as_ref().clone()),
            Change::PlaceItems(_) | Change::RemoveDecorations(_) => {
                self.undo_items(&transaction.change);
            }
        }
        self.refund_construction(transaction.cost_cents);
    }

    fn check_redo(&self, transaction: &Transaction) -> Result<(), String> {
        let cost = match &transaction.change {
            Change::BuildPaths {
                built,
                reclassified,
                access,
            } => {
                if built
                    .iter()
                    .any(|tile| self.tile(tile.x, tile.y) != Some(TileKind::Grass))
                    || built.iter().any(|tile| self.decoration_obstructs(*tile))
                {
                    return Err("those tiles are no longer clear grass".to_owned());
                }
                for tile in reclassified {
                    if self.tile(tile.x, tile.y) != Some(TileKind::Path(access.other())) {
                        return Err("the park changed where that path was reclassified".to_owned());
                    }
                    if *access == PathAccess::Staff
                        && self.guests.iter().any(|g| g.x == tile.x && g.y == tile.y)
                    {
                        return Err(
                            "a guest is standing on a tile that would become staff-only".to_owned()
                        );
                    }
                }
                self.path_tiles_cost(built.len())
            }
            Change::BuildConcession { x, y, key, .. } => {
                let plan = self.evaluate_concession(*x, *y, key);
                if !plan.ok || !plan.changes {
                    return Err(plan.message);
                }
                plan.cost_cents
            }
            Change::BuildHabitat { tiles, .. } => {
                let plan = self.plan_enclosure(tiles.clone(), None);
                if !plan.ok {
                    return Err(plan.message);
                }
                plan.cost_cents
            }
            Change::ReshapeHabitat { id, before, after } => {
                let Some(habitat) = self.habitats.iter().find(|h| h.id == *id) else {
                    return Err(format!("habitat #{id} no longer exists"));
                };
                if habitat.tiles != before.tiles {
                    return Err(format!("habitat #{id} changed since"));
                }
                let plan = self.plan_enclosure(after.clone(), Some(*id));
                if !plan.ok {
                    return Err(plan.message);
                }
                plan.cost_cents
            }
            Change::Refence { id, before, after } => {
                let Some(habitat) = self.habitats.iter().find(|h| h.id == *id) else {
                    return Err(format!("habitat #{id} no longer exists"));
                };
                if habitat.fence != **before {
                    return Err(format!("habitat #{id}'s fence changed since"));
                }
                if let Some(problem) = Self::fence_too_low(habitat, after) {
                    return Err(problem.to_lowercase());
                }
                Self::fence_rebuild_cost(habitat, after)
            }
            Change::RemovePath(tile, _) => {
                self.check_redo_demolition(tile.x, tile.y, |target| {
                    matches!(target, Target::Path(..))
                })?;
                0
            }
            Change::RemoveConcession(stand) => {
                let id = stand.id;
                self.check_redo_demolition(
                    stand.x,
                    stand.y,
                    |target| matches!(target, Target::Concession(other) if other == id),
                )?;
                0
            }
            Change::RemoveHabitat(habitat) => {
                let id = habitat.id;
                let first = habitat.tiles[0];
                self.check_redo_demolition(
                    first.x,
                    first.y,
                    |target| matches!(target, Target::Habitat(other) if other == id),
                )?;
                0
            }
            Change::PlaceItems(_) | Change::RemoveDecorations(_) => {
                self.check_redo_items(&transaction.change)?
            }
        };
        if cost != transaction.cost_cents {
            return Err(format!(
                "its price changed from {} to {}",
                dollars(transaction.cost_cents),
                dollars(cost)
            ));
        }
        if self.cash_cents < cost {
            return Err(format!("not enough cash: it costs {}", dollars(cost)));
        }
        Ok(())
    }

    fn check_redo_demolition(
        &self,
        x: u32,
        y: u32,
        expected: impl Fn(Target) -> bool,
    ) -> Result<(), String> {
        let (plan, target) = self.plan_demolition(x, y);
        if !plan.ok {
            return Err(plan.message);
        }
        if !target.is_some_and(expected) {
            return Err("the park changed where that demolition happened".to_owned());
        }
        if !plan.undoable {
            return Err("demolishing it now would destroy more than before".to_owned());
        }
        Ok(())
    }

    fn apply_redo(&mut self, transaction: &Transaction) -> Result<(), &'static str> {
        self.spend(transaction.cost_cents, ExpenseCategory::Construction)?;
        match &transaction.change {
            Change::BuildPaths {
                built,
                reclassified,
                access,
            } => self.lay_paths(&[&built[..], &reclassified[..]].concat(), *access),
            Change::BuildConcession { id, x, y, key } => {
                self.insert_concession(*id, *x, *y, key);
            }
            Change::BuildHabitat { id, tiles } => {
                let plan = self.plan_enclosure(tiles.clone(), None);
                let gate = plan.service_gate.ok_or("the fence has no service gate")?;
                self.insert_habitat(*id, tiles.clone(), gate);
            }
            Change::ReshapeHabitat { id, after, .. } => {
                let plan = self.plan_enclosure(after.clone(), Some(*id));
                let gate = plan.service_gate.ok_or("the fence has no service gate")?;
                self.apply_enclosure(*id, after.clone(), gate);
            }
            Change::Refence { id, after, .. } => self.set_fence(*id, after),
            Change::RemovePath(tile, _) => self.remove_path(*tile),
            Change::RemoveConcession(stand) => {
                self.remove_concession(stand.id);
            }
            Change::RemoveHabitat(habitat) => {
                self.remove_habitat(habitat.id);
            }
            Change::PlaceItems(_) | Change::RemoveDecorations(_) => {
                self.redo_items(&transaction.change);
            }
        }
        Ok(())
    }

    pub(crate) fn undo_construction(&mut self) -> ActionResult {
        let Some(transaction) = self.construction.undo.last().cloned() else {
            return ActionResult::error("Nothing to undo");
        };
        if let Err(reason) = self.check_undo(&transaction) {
            return ActionResult::error(format!("Cannot undo {}: {reason}", transaction.label));
        }
        self.apply_undo(&transaction);
        self.construction.undo.pop();
        let message = if transaction.cost_cents > 0 {
            format!(
                "Undid {} · refunded {}",
                transaction.label,
                dollars(transaction.cost_cents)
            )
        } else {
            format!("Undid {}", transaction.label)
        };
        self.construction.redo.push(transaction);
        ActionResult::ok(message)
    }

    pub(crate) fn redo_construction(&mut self) -> ActionResult {
        let Some(transaction) = self.construction.redo.last().cloned() else {
            return ActionResult::error("Nothing to redo");
        };
        if let Err(reason) = self.check_redo(&transaction) {
            return ActionResult::error(format!("Cannot redo {}: {reason}", transaction.label));
        }
        if let Err(reason) = self.apply_redo(&transaction) {
            return ActionResult::error(format!("Cannot redo {}: {reason}", transaction.label));
        }
        self.construction.redo.pop();
        let message = if transaction.cost_cents > 0 {
            format!(
                "Redid {} · charged {}",
                transaction.label,
                dollars(transaction.cost_cents)
            )
        } else {
            format!("Redid {}", transaction.label)
        };
        self.construction.undo.push(transaction);
        ActionResult::ok(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(tiles: &[Position]) -> Vec<(u32, u32)> {
        tiles.iter().map(|tile| (tile.x, tile.y)).collect()
    }

    #[test]
    fn strokes_join_points_without_gaps_or_repeats() {
        let tiles = stroke_tiles(&[2, 2, 5, 3, 5, 3, 2, 2]).unwrap();
        assert_eq!(
            flat(&tiles),
            vec![(2, 2), (3, 2), (3, 3), (4, 3), (5, 3), (4, 2)]
        );
        for pair in tiles.windows(2).take(4) {
            let distance = pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y);
            assert_eq!(distance, 1, "stroke is 4-connected");
        }
    }

    #[test]
    fn strokes_are_bounded() {
        assert!(stroke_tiles(&[]).is_err());
        assert!(stroke_tiles(&[1]).is_err());
        assert!(stroke_tiles(&[0, 0, u32::MAX, 0]).is_err());
        let zigzag: Vec<u32> = (0..300).flat_map(|i| [i % 20, i / 20]).collect();
        assert!(stroke_tiles(&zigzag).is_err());
    }
}
