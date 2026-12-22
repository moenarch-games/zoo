//! Research in optional challenge scenarios (#114).
//!
//! Owner decisions (#114 Q1=A, Q2=A): research exists **only** in a park started in an
//! optional challenge (`scenario:<id>` ruleset). Ordinary creative/keeper and sandbox parks run
//! `unlock_all`, have no research and never show a research UI. A challenge's research tree
//! layers on top of its authored `unlocks`: each finished project makes more species or
//! facilities available, and zoo-core enforces the result at every build and adoption gate.
//!
//! **Tree.** A versioned, scenario-authored document (`format: "zoo-research"`, `version: 1`)
//! of branches and projects with stable IDs. Each project has a cost, a duration in park hours,
//! prerequisites and the content it unlocks. Validation rejects duplicate IDs, unknown branches
//! or prerequisites, cycles, costs and durations out of range, and unlocks that are unknown,
//! already available, unlocked twice, or that could not be kept (a species whose utility plant
//! is not available once the project and all its prerequisites are done).
//!
//! **Projects.** One project runs at a time.
//! - *Start* pays the project's cost once, from cash, the first time it starts. Starting a
//!   project that is already running is refused and charges nothing.
//! - *Progress* is one minute per simulated park minute while the project runs, plus
//!   [`ACHIEVEMENT_BONUS_MINUTES`] each time the player completes a scenario objective during
//!   it, so good management speeds research up rather than waiting alone.
//! - *Cancel* stops the running project. Its progress and its payment are kept: nothing is
//!   refunded and resuming it later costs nothing, so repeated start/cancel can neither charge
//!   twice nor refund anything.
//! - *Completion* happens in the simulation when progress reaches the duration: the project is
//!   recorded with its completion minute and its unlocks apply from then on. It happens once.
//!
//! **Saves.** A park keeps its own copy of the tree with its progress, the way it keeps its
//! content catalog, so later edits to a scenario or the catalog never change, reset or relock
//! a running park. Loading re-validates the copy against the park's own catalog and rejects
//! inconsistent progress. Parks saved before research existed have none.
use super::{ActionResult, ExpenseCategory, GameState, content::Catalog, scenario};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub(crate) const FORMAT: &str = "zoo-research";
pub(crate) const VERSION: u32 = 1;
const MAX_BRANCHES: usize = 8;
const MAX_PROJECTS: usize = 32;
const MAX_REQUIRES: usize = 4;
const MAX_UNLOCKS: usize = 8;
const MAX_ID_BYTES: usize = 64;
const MAX_TEXT_BYTES: usize = 200;
/// The most one project may cost.
const MAX_COST_CENTS: i64 = 10_000_000;
/// The longest one project may take: a week of park time.
const MAX_HOURS: u32 = 7 * 24;
/// Research a completed scenario objective adds to the running project: three park hours.
pub(crate) const ACHIEVEMENT_BONUS_MINUTES: u32 = 180;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Branch {
    id: String,
    title: String,
}

/// Content a project makes available.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProjectUnlocks {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    species: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    facilities: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Project {
    id: String,
    branch: String,
    title: String,
    /// What finishing the project lets the player do.
    benefit: String,
    cost_cents: i64,
    /// Park hours of research.
    hours: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    requires: Vec<String>,
    unlocks: ProjectUnlocks,
}

impl Project {
    fn duration_minutes(&self) -> u32 {
        self.hours * 60
    }
}

/// A scenario's research tree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ResearchTree {
    format: String,
    version: u32,
    branches: Vec<Branch>,
    projects: Vec<Project>,
}

fn slug(value: &str, field: &str) -> Result<(), String> {
    let valid = !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if valid {
        Ok(())
    } else {
        Err(format!(
            "{field}: expected 1..={MAX_ID_BYTES} lowercase letters, digits or hyphens"
        ))
    }
}

fn text(value: &str, field: &str) -> Result<(), String> {
    if value.trim().is_empty() || value.len() > MAX_TEXT_BYTES {
        return Err(format!(
            "{field}: expected 1..={MAX_TEXT_BYTES} bytes of text"
        ));
    }
    Ok(())
}

impl ResearchTree {
    fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|project| project.id == id)
    }

    /// Checks the tree against the park's catalog and the scenario's own unlocks.
    pub(crate) fn validate(
        &self,
        catalog: &Catalog,
        base: &scenario::Unlocks,
    ) -> Result<(), String> {
        if self.format != FORMAT {
            return Err(format!("research/format: expected {FORMAT}"));
        }
        if self.version != VERSION {
            return Err(format!(
                "research/version: unsupported version {}, expected {VERSION}",
                self.version
            ));
        }
        if self.branches.is_empty() || self.branches.len() > MAX_BRANCHES {
            return Err(format!("research/branches: expected 1..={MAX_BRANCHES}"));
        }
        let mut branch_ids = HashSet::new();
        for (i, branch) in self.branches.iter().enumerate() {
            slug(&branch.id, &format!("research/branches/{i}/id"))?;
            text(&branch.title, &format!("research/branches/{i}/title"))?;
            if !branch_ids.insert(branch.id.as_str()) {
                return Err(format!("research/branches/{i}: duplicate id {}", branch.id));
            }
        }
        if self.projects.is_empty() || self.projects.len() > MAX_PROJECTS {
            return Err(format!("research/projects: expected 1..={MAX_PROJECTS}"));
        }
        let mut project_ids = HashSet::new();
        for (i, project) in self.projects.iter().enumerate() {
            let at = format!("research/projects/{i}");
            slug(&project.id, &format!("{at}/id"))?;
            if !project_ids.insert(project.id.as_str()) {
                return Err(format!("{at}: duplicate id {}", project.id));
            }
            if !branch_ids.contains(project.branch.as_str()) {
                return Err(format!("{at}: unknown branch {}", project.branch));
            }
            text(&project.title, &format!("{at}/title"))?;
            text(&project.benefit, &format!("{at}/benefit"))?;
            if !(1..=MAX_COST_CENTS).contains(&project.cost_cents) {
                return Err(format!(
                    "{at}/cost_cents: expected 1..={MAX_COST_CENTS} cents"
                ));
            }
            if !(1..=MAX_HOURS).contains(&project.hours) {
                return Err(format!("{at}/hours: expected 1..={MAX_HOURS}"));
            }
            if project.requires.len() > MAX_REQUIRES {
                return Err(format!("{at}/requires: at most {MAX_REQUIRES}"));
            }
            let unlock_count = project.unlocks.species.len() + project.unlocks.facilities.len();
            if unlock_count == 0 || unlock_count > MAX_UNLOCKS {
                return Err(format!(
                    "{at}/unlocks: expected 1..={MAX_UNLOCKS} content keys"
                ));
            }
        }
        for (i, project) in self.projects.iter().enumerate() {
            let mut seen = HashSet::new();
            for required in &project.requires {
                if *required == project.id {
                    return Err(format!("research/projects/{i}: requires itself"));
                }
                if self.project(required).is_none() {
                    return Err(format!(
                        "research/projects/{i}: unknown prerequisite {required}"
                    ));
                }
                if !seen.insert(required) {
                    return Err(format!(
                        "research/projects/{i}: duplicate prerequisite {required}"
                    ));
                }
            }
        }
        self.check_acyclic()?;
        // Every unlock is real content the scenario keeps locked, and only one project opens it.
        let mut opened: HashMap<(&str, &str), &str> = HashMap::new();
        for (i, project) in self.projects.iter().enumerate() {
            let keys = project
                .unlocks
                .species
                .iter()
                .map(|key| ("species", key))
                .chain(
                    project
                        .unlocks
                        .facilities
                        .iter()
                        .map(|key| ("facilities", key)),
                );
            for (kind, key) in keys {
                let at = format!("research/projects/{i}/unlocks/{kind}");
                let (known, available) = if kind == "species" {
                    (
                        catalog.species.iter().any(|species| species.key == *key),
                        base.species_unlocked(key),
                    )
                } else {
                    (
                        catalog.facilities.iter().any(|facility| {
                            facility.key == *key
                                && super::ConcessionKind::parse(&facility.service).is_some()
                        }),
                        base.facility_unlocked(key),
                    )
                };
                if !known {
                    return Err(format!("{at}: unknown content key {key}"));
                }
                if available {
                    return Err(format!("{at}: {key} is already available without research"));
                }
                if let Some(other) = opened.insert((kind, key.as_str()), &project.id) {
                    return Err(format!("{at}: {key} is already unlocked by {other}"));
                }
            }
        }
        // Each project, once it and every prerequisite are done, must leave a keepable park:
        // an unlocked species always comes with an unlocked plant for each utility it draws.
        for (i, project) in self.projects.iter().enumerate() {
            let done = self.closure(&project.id);
            let unlocks = self.unlocks_after(base, done.iter().map(String::as_str));
            unlocks.validate(catalog).map_err(|error| {
                format!(
                    "research/projects/{i}: {} cannot be used after its prerequisites: {error}",
                    project.id
                )
            })?;
        }
        Ok(())
    }

    fn check_acyclic(&self) -> Result<(), String> {
        // 0 = unvisited, 1 = on the current path, 2 = finished.
        fn visit<'a>(
            tree: &'a ResearchTree,
            id: &'a str,
            marks: &mut HashMap<&'a str, u8>,
        ) -> Result<(), String> {
            match marks.get(id).copied().unwrap_or(0) {
                1 => {
                    return Err(format!(
                        "research/projects: prerequisite cycle through {id}"
                    ));
                }
                2 => return Ok(()),
                _ => {}
            }
            marks.insert(id, 1);
            let project = tree.project(id).expect("prerequisites checked");
            for required in &project.requires {
                visit(tree, required, marks)?;
            }
            marks.insert(id, 2);
            Ok(())
        }
        let mut marks = HashMap::new();
        for project in &self.projects {
            visit(self, &project.id, &mut marks)?;
        }
        Ok(())
    }

    /// `id` and every project it transitively requires.
    fn closure(&self, id: &str) -> Vec<String> {
        let mut done = Vec::new();
        let mut stack = vec![id.to_owned()];
        while let Some(next) = stack.pop() {
            if done.contains(&next) {
                continue;
            }
            if let Some(project) = self.project(&next) {
                stack.extend(project.requires.iter().cloned());
            }
            done.push(next);
        }
        done
    }

    /// The scenario's unlocks widened by the given finished projects.
    fn unlocks_after<'a>(
        &self,
        base: &scenario::Unlocks,
        done: impl Iterator<Item = &'a str>,
    ) -> scenario::Unlocks {
        let mut species = Vec::new();
        let mut facilities = Vec::new();
        for project in done.filter_map(|id| self.project(id)) {
            species.extend(project.unlocks.species.iter().cloned());
            facilities.extend(project.unlocks.facilities.iter().cloned());
        }
        base.widened(&species, &facilities)
    }

    /// A park's fresh research state: nothing paid, started or finished.
    pub(crate) fn start(&self) -> Research {
        Research {
            tree: self.clone(),
            projects: self
                .projects
                .iter()
                .map(|project| ProjectProgress {
                    id: project.id.clone(),
                    paid: false,
                    progress_minutes: 0,
                    completed_minute: None,
                })
                .collect(),
            active: None,
        }
    }
}

/// One project's saved progress.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProjectProgress {
    id: String,
    /// The cost was paid when the project first started; it is never charged again.
    paid: bool,
    progress_minutes: u32,
    /// The park minute (`elapsed_minutes`) the project finished at.
    completed_minute: Option<u64>,
}

/// A challenge park's research (saved).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Research {
    /// The park's own copy of the scenario's tree.
    tree: ResearchTree,
    /// One entry per project, in tree order.
    projects: Vec<ProjectProgress>,
    /// The running project.
    active: Option<String>,
}

impl Research {
    fn progress(&self, id: &str) -> Option<&ProjectProgress> {
        self.projects.iter().find(|progress| progress.id == id)
    }

    fn completed(&self, id: &str) -> bool {
        self.progress(id)
            .is_some_and(|progress| progress.completed_minute.is_some())
    }

    fn completed_ids(&self) -> impl Iterator<Item = &str> {
        self.projects
            .iter()
            .filter(|progress| progress.completed_minute.is_some())
            .map(|progress| progress.id.as_str())
    }

    /// The finished project that unlocks species `key`, if one did.
    fn unlocks_species(&self, key: &str) -> bool {
        self.completed_ids().any(|id| {
            self.tree
                .project(id)
                .is_some_and(|project| project.unlocks.species.iter().any(|k| k == key))
        })
    }

    fn unlocks_facility(&self, key: &str) -> bool {
        self.completed_ids().any(|id| {
            self.tree
                .project(id)
                .is_some_and(|project| project.unlocks.facilities.iter().any(|k| k == key))
        })
    }

    /// The project that would unlock species or facility `key`.
    fn project_unlocking(&self, species: bool, key: &str) -> Option<&Project> {
        self.tree.projects.iter().find(|project| {
            let keys = if species {
                &project.unlocks.species
            } else {
                &project.unlocks.facilities
            };
            keys.iter().any(|k| k == key)
        })
    }

    fn missing_prerequisites(&self, project: &Project) -> Vec<&Project> {
        project
            .requires
            .iter()
            .filter(|id| !self.completed(id))
            .filter_map(|id| self.tree.project(id))
            .collect()
    }
}

/// The research report and tree as the HUD shows it.
#[derive(Serialize)]
pub(crate) struct ResearchView {
    active: Option<String>,
    branches: Vec<Branch>,
    projects: Vec<ProjectView>,
}

#[derive(Serialize)]
struct UnlockView {
    /// `species` or `facility`.
    kind: &'static str,
    key: String,
    label: String,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum ProjectStatus {
    /// Every prerequisite is done; it can start (or resume).
    Available,
    /// A prerequisite is missing.
    Locked,
    Researching,
    Completed,
}

#[derive(Serialize)]
struct ProjectView {
    id: String,
    branch: String,
    title: String,
    benefit: String,
    cost_cents: i64,
    duration_minutes: u32,
    requires: Vec<String>,
    unlocks: Vec<UnlockView>,
    status: ProjectStatus,
    /// Why it cannot start now, if it cannot.
    reason: Option<String>,
    /// Already paid for: starting or resuming it costs nothing.
    paid: bool,
    progress_minutes: u32,
    completed_minute: Option<u64>,
}

impl GameState {
    /// Species `key` may be adopted: the scenario allows it or finished research unlocked it.
    pub(crate) fn species_unlocked(&self, key: &str) -> bool {
        self.unlocks.species_unlocked(key)
            || self
                .research
                .as_ref()
                .is_some_and(|research| research.unlocks_species(key))
    }

    /// Facility `key` may be built: the scenario allows it or finished research unlocked it.
    pub(crate) fn facility_unlocked(&self, key: &str) -> bool {
        self.unlocks.facility_unlocked(key)
            || self
                .research
                .as_ref()
                .is_some_and(|research| research.unlocks_facility(key))
    }

    /// Why species or facility `label` is locked in this park.
    pub(crate) fn locked_reason(&self, species: bool, key: &str, label: &str) -> String {
        match self
            .research
            .as_ref()
            .and_then(|research| research.project_unlocking(species, key))
        {
            Some(project) => format!("{label} needs research: {}", project.title),
            None => format!("{label} is not available in this scenario"),
        }
    }

    /// Starts or resumes research project `id` (#114). The cost is paid the first time only.
    pub(crate) fn start_research(&mut self, id: &str) -> ActionResult {
        let Some(research) = self.research.as_ref() else {
            return ActionResult::error(
                "This park has no research: everything is already available",
            );
        };
        let Some(project) = research.tree.project(id) else {
            return ActionResult::error(format!("Unknown research project {id}"));
        };
        let title = project.title.clone();
        let progress = research
            .progress(id)
            .expect("one progress entry per project");
        if progress.completed_minute.is_some() {
            return ActionResult::error(format!("{title} is already researched"));
        }
        if research.active.as_deref() == Some(id) {
            return ActionResult::error(format!("{title} is already being researched"));
        }
        if let Some(active) = &research.active {
            let running = research
                .tree
                .project(active)
                .map_or(active.as_str(), |project| project.title.as_str());
            return ActionResult::error(format!(
                "{running} is being researched; cancel it first (its progress is kept)"
            ));
        }
        let missing = research.missing_prerequisites(project);
        if !missing.is_empty() {
            let names: Vec<&str> = missing.iter().map(|p| p.title.as_str()).collect();
            return ActionResult::error(format!("{title} needs {} first", names.join(" and ")));
        }
        let (paid, cost) = (progress.paid, project.cost_cents);
        if !paid && let Err(message) = self.spend(cost, ExpenseCategory::Research) {
            return ActionResult::error(format!("{message}: {title} costs ${}", cost / 100));
        }
        let research = self.research.as_mut().expect("checked above");
        let progress = research
            .projects
            .iter_mut()
            .find(|progress| progress.id == id)
            .expect("checked above");
        progress.paid = true;
        research.active = Some(id.to_owned());
        let index = research.tree.projects.iter().position(|p| p.id == id);
        self.emit(
            "research_started",
            index.and_then(|i| u32::try_from(i).ok()),
        );
        if paid {
            ActionResult::ok(format!("Resumed researching {title}"))
        } else {
            ActionResult::ok(format!("Researching {title} for ${}", cost / 100))
        }
    }

    /// Cancels the running project; its payment and progress are kept for a later resume.
    pub(crate) fn cancel_research(&mut self) -> ActionResult {
        let Some(research) = self.research.as_mut() else {
            return ActionResult::error("This park has no research");
        };
        let Some(active) = research.active.take() else {
            return ActionResult::error("Nothing is being researched");
        };
        let index = research.tree.projects.iter().position(|p| p.id == active);
        let title = research
            .tree
            .project(&active)
            .map_or_else(|| active.clone(), |project| project.title.clone());
        self.emit(
            "research_cancelled",
            index.and_then(|i| u32::try_from(i).ok()),
        );
        ActionResult::ok(format!(
            "Stopped researching {title}; its progress is kept and resuming costs nothing"
        ))
    }

    /// One park minute of research, finishing the running project when it is done.
    pub(crate) fn advance_research(&mut self) {
        let minute = self.elapsed_minutes;
        let Some(research) = self.research.as_mut() else {
            return;
        };
        let Some(active) = research.active.clone() else {
            return;
        };
        let duration = research
            .tree
            .project(&active)
            .map_or(0, Project::duration_minutes);
        let progress = research
            .projects
            .iter_mut()
            .find(|progress| progress.id == active)
            .expect("the running project has progress");
        progress.progress_minutes = (progress.progress_minutes + 1).min(duration);
        if progress.progress_minutes < duration {
            return;
        }
        progress.completed_minute = Some(minute);
        research.active = None;
        let index = research.tree.projects.iter().position(|p| p.id == active);
        self.emit(
            "research_completed",
            index.and_then(|i| u32::try_from(i).ok()),
        );
    }

    /// A completed scenario objective speeds up the running project (never past its end; it
    /// finishes on the next park minute).
    pub(crate) fn reward_research_achievement(&mut self) {
        let Some(research) = self.research.as_mut() else {
            return;
        };
        let Some(active) = research.active.as_deref() else {
            return;
        };
        let duration = research
            .tree
            .project(active)
            .map_or(0, Project::duration_minutes);
        if let Some(progress) = research
            .projects
            .iter_mut()
            .find(|progress| progress.id == active)
        {
            progress.progress_minutes =
                (progress.progress_minutes + ACHIEVEMENT_BONUS_MINUTES).min(duration);
        }
    }

    pub(crate) fn research_view(&self) -> Option<ResearchView> {
        let research = self.research.as_ref()?;
        let species_label = |key: &str| {
            self.catalog
                .species
                .iter()
                .find(|species| species.key == key)
                .map_or_else(|| key.to_owned(), |species| species.label().to_owned())
        };
        let facility_label = |key: &str| {
            self.catalog
                .facilities
                .iter()
                .find(|facility| facility.key == key)
                .map_or_else(|| key.to_owned(), |facility| facility.label.clone())
        };
        let running = research
            .active
            .as_deref()
            .and_then(|id| research.tree.project(id));
        Some(ResearchView {
            active: research.active.clone(),
            branches: research.tree.branches.clone(),
            projects: research
                .tree
                .projects
                .iter()
                .zip(&research.projects)
                .map(|(project, progress)| {
                    let missing = research.missing_prerequisites(project);
                    let (status, reason) = if progress.completed_minute.is_some() {
                        (ProjectStatus::Completed, None)
                    } else if research.active.as_deref() == Some(project.id.as_str()) {
                        (ProjectStatus::Researching, None)
                    } else if !missing.is_empty() {
                        let names: Vec<&str> = missing.iter().map(|p| p.title.as_str()).collect();
                        (
                            ProjectStatus::Locked,
                            Some(format!("Needs {}", names.join(" and "))),
                        )
                    } else if let Some(running) = running {
                        (
                            ProjectStatus::Available,
                            Some(format!("{} is being researched", running.title)),
                        )
                    } else if !progress.paid && self.cash_cents < project.cost_cents {
                        (
                            ProjectStatus::Available,
                            Some(format!("Needs ${} cash", project.cost_cents / 100)),
                        )
                    } else {
                        (ProjectStatus::Available, None)
                    };
                    ProjectView {
                        id: project.id.clone(),
                        branch: project.branch.clone(),
                        title: project.title.clone(),
                        benefit: project.benefit.clone(),
                        cost_cents: project.cost_cents,
                        duration_minutes: project.duration_minutes(),
                        requires: project.requires.clone(),
                        unlocks: project
                            .unlocks
                            .species
                            .iter()
                            .map(|key| UnlockView {
                                kind: "species",
                                key: key.clone(),
                                label: species_label(key),
                            })
                            .chain(project.unlocks.facilities.iter().map(|key| UnlockView {
                                kind: "facility",
                                key: key.clone(),
                                label: facility_label(key),
                            }))
                            .collect(),
                        status,
                        reason,
                        paid: progress.paid,
                        progress_minutes: progress.progress_minutes,
                        completed_minute: progress.completed_minute,
                    }
                })
                .collect(),
        })
    }

    /// Research consistency on load: only a challenge park researches, its tree is valid for
    /// its catalog and unlocks, and progress agrees with the tree and with itself.
    pub(crate) fn research_violation(&self) -> Option<String> {
        let research = self.research.as_ref()?;
        if self.ruleset == scenario::Ruleset::UnlockAll {
            return Some("an unlock_all park has no research".to_owned());
        }
        if let Err(error) = research.tree.validate(&self.catalog, &self.unlocks) {
            return Some(error);
        }
        if research.projects.len() != research.tree.projects.len()
            || research
                .projects
                .iter()
                .zip(&research.tree.projects)
                .any(|(progress, project)| progress.id != project.id)
        {
            return Some("research progress does not match its projects".to_owned());
        }
        for (progress, project) in research.projects.iter().zip(&research.tree.projects) {
            let id = &project.id;
            if progress.progress_minutes > project.duration_minutes() {
                return Some(format!("research {id} progressed past its duration"));
            }
            if progress.progress_minutes > 0 && !progress.paid {
                return Some(format!("research {id} progressed without being paid"));
            }
            if let Some(minute) = progress.completed_minute {
                if !progress.paid || progress.progress_minutes != project.duration_minutes() {
                    return Some(format!("research {id} finished without full progress"));
                }
                if minute > self.elapsed_minutes {
                    return Some(format!("research {id} finished in the future"));
                }
            }
            if (progress.paid || progress.completed_minute.is_some())
                && !research.missing_prerequisites(project).is_empty()
            {
                return Some(format!("research {id} started before its prerequisites"));
            }
        }
        if let Some(active) = &research.active {
            let Some(progress) = research.progress(active) else {
                return Some(format!("unknown running research {active}"));
            };
            if !progress.paid || progress.completed_minute.is_some() {
                return Some(format!("running research {active} is unpaid or finished"));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content;
    use serde_json::{Value, json};

    fn catalog() -> Catalog {
        Catalog::parse(content::DEFAULT_DOCUMENT).expect("built-in catalog")
    }

    fn base() -> scenario::Unlocks {
        serde_json::from_value(json!({
            "species": ["capybara"],
            "facilities": ["food"]
        }))
        .unwrap()
    }

    fn tree_value() -> Value {
        json!({
            "format": "zoo-research",
            "version": 1,
            "branches": [
                { "id": "care", "title": "Animal care" },
                { "id": "ops", "title": "Operations" }
            ],
            "projects": [
                { "id": "zebras", "branch": "care", "title": "Zebras", "benefit": "Adopt zebras",
                  "cost_cents": 1000, "hours": 2, "unlocks": { "species": ["zebra"] } },
                { "id": "giraffes", "branch": "care", "title": "Giraffes", "benefit": "Adopt giraffes",
                  "cost_cents": 2000, "hours": 3, "requires": ["zebras"],
                  "unlocks": { "species": ["giraffe"] } },
                { "id": "water", "branch": "ops", "title": "Water", "benefit": "Pumps",
                  "cost_cents": 500, "hours": 1, "unlocks": { "facilities": ["water_pump"] } },
                { "id": "climate", "branch": "ops", "title": "Climate", "benefit": "Plants",
                  "cost_cents": 500, "hours": 1, "requires": ["water"],
                  "unlocks": { "facilities": ["climate_plant"] } },
                { "id": "penguins", "branch": "care", "title": "Penguins", "benefit": "Penguins",
                  "cost_cents": 500, "hours": 1, "requires": ["climate"],
                  "unlocks": { "species": ["penguin"] } }
            ]
        })
    }

    fn validate(edit: impl FnOnce(&mut Value)) -> Result<(), String> {
        let mut value = tree_value();
        edit(&mut value);
        let tree: ResearchTree = serde_json::from_value(value).map_err(|e| e.to_string())?;
        tree.validate(&catalog(), &base())
    }

    #[test]
    fn a_well_formed_tree_validates() {
        validate(|_| {}).unwrap();
    }

    #[test]
    fn invalid_trees_fail_validation() {
        type Case = (&'static str, fn(&mut Value));
        let cases: [Case; 12] = [
            ("duplicate id", |v| v["projects"][1]["id"] = "zebras".into()),
            ("unknown prerequisite", |v| {
                v["projects"][1]["requires"] = json!(["lions"]);
            }),
            ("prerequisite cycle", |v| {
                v["projects"][0]["requires"] = json!(["giraffes"]);
            }),
            ("requires itself", |v| {
                v["projects"][0]["requires"] = json!(["zebras"]);
            }),
            ("cost_cents", |v| v["projects"][0]["cost_cents"] = 0.into()),
            ("cost_cents", |v| {
                v["projects"][0]["cost_cents"] = (-5).into()
            }),
            ("hours", |v| v["projects"][0]["hours"] = 0.into()),
            ("unknown content key", |v| {
                v["projects"][0]["unlocks"]["species"] = json!(["dragon"]);
            }),
            ("already available", |v| {
                v["projects"][0]["unlocks"]["species"] = json!(["capybara"]);
            }),
            ("already unlocked by", |v| {
                v["projects"][1]["unlocks"]["species"] = json!(["zebra"]);
            }),
            // Penguins without the climate plant can never be kept: unreachable.
            ("cannot be used", |v| {
                v["projects"][4]["requires"] = json!(["water"]);
            }),
            ("unknown branch", |v| {
                v["projects"][0]["branch"] = "shops".into()
            }),
        ];
        for (expected, edit) in cases {
            let error = validate(edit).expect_err(expected);
            assert!(error.contains(expected), "{expected}: {error}");
        }
        let error = validate(|v| v["version"] = 2.into()).unwrap_err();
        assert!(error.contains("version"), "{error}");
        let error = validate(|v| v["branches"][1]["id"] = "care".into()).unwrap_err();
        assert!(error.contains("duplicate id"), "{error}");
        let error = validate(|v| v["projects"][0]["unlocks"] = json!({})).unwrap_err();
        assert!(error.contains("unlocks"), "{error}");
        let error = validate(|v| v["projects"][2]["unlocks"]["facilities"] = json!(["entrance"]))
            .unwrap_err();
        assert!(error.contains("unknown content key"), "{error}");
    }
}
