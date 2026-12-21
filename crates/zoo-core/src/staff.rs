//! The common staff contract (#105, slice 105a): one park-wide `StaffId` namespace, a role,
//! a daily shift and a duty record for every individual worker, the handoffs that keep jobs and
//! reservations exact when a worker stops working, and the mixed-role roster.
//!
//! **Identity.** Keepers, vets, janitors and mechanics draw their IDs from one counter
//! (`next_staff_id`), so a `StaffId` names exactly one worker whatever its role, and it is
//! never reused after dismissal. Each role still keeps its own list and job state; the roster
//! reads them through this module.
//!
//! **Shifts and duty.** Every worker has a daily shift (keepers keep theirs inside their
//! [`care::KeeperSchedule`]; vets stay on call all day) and may be put on a break. A worker is
//! *on duty* while on shift and not on a break. Only on-duty workers are given new work.
//! Wages are paid for every hourly charge that falls inside the worker's shift; a break is
//! paid. Fatigue, rest needs and staff rooms are not part of the ordinary game (#249).
//!
//! **Handoffs.** When a worker goes off duty (shift end, break), is dismissed or is moved to
//! another zone, the job it holds is released exactly once through the existing release
//! paths: a keeper crew's job is interrupted by [`GameState::interrupt_care_job`] (its stock
//! reservation lapses and a carried crate walks back to the depot), a janitor's litter or
//! facility claim and a mechanic's repair claim are dropped. Work already under way at the
//! care spot finishes: a keeper crew that has started working completes the job. A worker that
//! goes off duty stays where it is; it never completes a job it is not standing at.
//!
//! **Vendors (#251 integration point).** Stand vendors are still a per-stand count paid from
//! the stand's ledger (#102). They are not in the roster and own no `StaffId` yet. #251 adds a
//! `Vendor` [`StaffRole`] whose workers draw IDs from [`GameState::allocate_staff_id`] and use
//! the same [`StaffShift`] and [`StaffDuty`]; until then no second identity authority exists.
use super::{ActionResult, GameState, Janitor, Keeper, Mechanic, care, care::CareRole};
use crate::content::CareCategory;
use serde::{Deserialize, Serialize};

const MINUTES_PER_DAY: u32 = 24 * 60;
/// Staff move once every this many minutes; blocked time accrues per movement step.
pub(crate) const MOVEMENT_STEP_MINUTES: u32 = 3;

/// What a worker is hired as. Vendors join with #251.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StaffRole {
    Keeper,
    Vet,
    Janitor,
    Mechanic,
}

impl StaffRole {
    pub(crate) const ALL: [Self; 4] = [Self::Keeper, Self::Vet, Self::Janitor, Self::Mechanic];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Keeper => "Keeper",
            Self::Vet => "Vet",
            Self::Janitor => "Janitor",
            Self::Mechanic => "Mechanic",
        }
    }

    fn work_noun(self) -> &'static str {
        match self {
            Self::Keeper => "care job",
            Self::Vet => "treatment",
            Self::Janitor => "cleanup job",
            Self::Mechanic => "repair",
        }
    }
}

/// A daily working window. `end_minute` is exclusive; at or before the start it wraps past
/// midnight, and `0..1440` is all day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StaffShift {
    pub start_minute: u32,
    pub end_minute: u32,
}

impl Default for StaffShift {
    fn default() -> Self {
        Self {
            start_minute: 0,
            end_minute: MINUTES_PER_DAY,
        }
    }
}

impl StaffShift {
    /// A valid shift starts within the day, ends after its start (or wraps past midnight) and
    /// is never empty.
    pub(crate) fn new(start_minute: u32, end_minute: u32) -> Result<Self, &'static str> {
        if start_minute >= MINUTES_PER_DAY
            || end_minute == 0
            || end_minute > MINUTES_PER_DAY
            || start_minute == end_minute % MINUTES_PER_DAY && end_minute != MINUTES_PER_DAY
        {
            return Err(
                "A shift starts within the day and ends after it starts (or wraps past midnight)",
            );
        }
        Ok(Self {
            start_minute,
            end_minute,
        })
    }

    pub(crate) fn contains(self, minute_of_day: u32) -> bool {
        let (start, end) = (self.start_minute, self.end_minute);
        if start < end {
            (start..end).contains(&minute_of_day)
        } else {
            minute_of_day >= start || minute_of_day < end
        }
    }

    /// Hourly charges per day that fall inside the shift, given the minute of the hour at
    /// which the park charges wages.
    pub(crate) fn paid_hours(self, charge_phase: u32) -> u32 {
        (0..24)
            .filter(|hour| self.contains(hour * 60 + charge_phase))
            .count() as u32
    }
}

/// What every worker records about its working day, whatever its role. Counters cover the
/// current park day and restart at midnight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StaffDuty {
    /// Sent on a break by the player: paid, but given no work until back on duty.
    pub on_break: bool,
    /// Minutes on duty today.
    pub duty_minutes: u32,
    /// Minutes on duty today holding a job.
    pub busy_minutes: u32,
    /// Minutes today a job could not progress because the park gave no route.
    pub blocked_minutes: u32,
}

impl StaffDuty {
    fn utilization_percent(self) -> u32 {
        if self.duty_minutes == 0 {
            0
        } else {
            (u64::from(self.busy_minutes) * 100 / u64::from(self.duty_minutes)).min(100) as u32
        }
    }

    pub(crate) fn note_blocked(&mut self) {
        self.blocked_minutes = self.blocked_minutes.saturating_add(MOVEMENT_STEP_MINUTES);
    }
}

/// One worker in the mixed-role roster.
#[derive(Serialize)]
pub(crate) struct StaffView {
    id: u32,
    role: StaffRole,
    /// The keeper's work zone; always `None` for the other roles.
    zone_id: Option<u32>,
    shift_start_minute: u32,
    shift_end_minute: u32,
    /// Whether the player may change this worker's shift (vets are on call all day).
    shift_editable: bool,
    on_shift: bool,
    on_break: bool,
    on_duty: bool,
    /// Whether the worker holds a job now.
    busy: bool,
    /// Lifetime completed jobs.
    work_completed: u32,
    duty_minutes_today: u32,
    busy_minutes_today: u32,
    blocked_minutes_today: u32,
    /// Busy share of today's on-duty minutes, 0..=100.
    utilization_percent: u32,
    hourly_wage_cents: i64,
    projected_daily_wage_cents: i64,
}

/// How well one role's shifts cover the day.
#[derive(Serialize)]
pub(crate) struct RoleCoverageView {
    role: StaffRole,
    hired: u32,
    on_duty: u32,
    /// Workers on shift at the start of each hour 0..24, breaks aside.
    hourly_on_shift: Vec<u32>,
    /// Hours of the day nobody of this role is on shift, once the role is hired.
    gap_hours: Vec<u32>,
    /// Open work of this role nobody is doing yet.
    open_work: u32,
    projected_daily_wages_cents: i64,
    /// The coverage problem to show, if any.
    warning: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct StaffRosterView {
    roster: Vec<StaffView>,
    coverage: Vec<RoleCoverageView>,
    projected_daily_wages_cents: i64,
}

fn clock(minute_of_day: u32) -> String {
    format!("{:02}:{:02}", minute_of_day / 60 % 24, minute_of_day % 60)
}

/// The status of a worker that takes no work now: on a break, or off shift until its start.
pub(crate) fn off_duty_status(
    shift: StaffShift,
    duty: StaffDuty,
    minute_of_day: u32,
) -> Option<String> {
    if duty.on_break {
        Some("On a break".to_owned())
    } else if !shift.contains(minute_of_day) {
        Some(format!("Off shift until {}", clock(shift.start_minute)))
    } else {
        None
    }
}

/// Contiguous runs of the hours in `hours` (sorted), joined across midnight.
fn hour_ranges(hours: &[u32]) -> Vec<(u32, u32)> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for &hour in hours {
        match runs.last_mut() {
            Some((_, end)) if *end == hour => *end = hour + 1,
            _ => runs.push((hour, hour + 1)),
        }
    }
    if runs.len() > 1 && runs[0].0 == 0 && runs.last().is_some_and(|run| run.1 == 24) {
        let (_, end) = runs.remove(0);
        if let Some(last) = runs.last_mut() {
            last.1 = end;
        }
    }
    runs
}

impl Keeper {
    pub(crate) fn staff_role(&self) -> StaffRole {
        match self.role {
            CareRole::Keeper => StaffRole::Keeper,
            CareRole::Vet => StaffRole::Vet,
        }
    }

    pub(crate) fn shift(&self) -> StaffShift {
        StaffShift {
            start_minute: self.schedule.shift_start_minute,
            end_minute: self.schedule.shift_end_minute,
        }
    }

    pub(crate) fn on_duty(&self, minute_of_day: u32) -> bool {
        !self.duty.on_break && self.shift().contains(minute_of_day)
    }
}

impl Janitor {
    pub(crate) fn on_duty(&self, minute_of_day: u32) -> bool {
        !self.duty.on_break && self.shift.contains(minute_of_day)
    }
}

impl Mechanic {
    pub(crate) fn on_duty(&self, minute_of_day: u32) -> bool {
        !self.duty.on_break && self.shift.contains(minute_of_day)
    }
}

/// A uniform read of one worker for the roster and coverage.
struct Worker {
    id: u32,
    role: StaffRole,
    zone_id: Option<u32>,
    shift: StaffShift,
    duty: StaffDuty,
    busy: bool,
    work_completed: u32,
}

impl GameState {
    /// The next park-wide staff ID; IDs are never reused.
    pub(crate) fn allocate_staff_id(&mut self) -> u32 {
        let id = self.next_staff_id;
        self.next_staff_id = self.next_staff_id.saturating_add(1);
        id
    }

    fn workers(&self) -> Vec<Worker> {
        let keepers = self.keepers.iter().map(|keeper| Worker {
            id: keeper.id,
            role: keeper.staff_role(),
            zone_id: keeper.zone_id,
            shift: keeper.shift(),
            duty: keeper.duty,
            busy: keeper.activity.job_id().is_some(),
            work_completed: keeper.deliveries_completed,
        });
        let janitors = self.janitors.iter().map(|janitor| Worker {
            id: janitor.id,
            role: StaffRole::Janitor,
            zone_id: None,
            shift: janitor.shift,
            duty: janitor.duty,
            busy: janitor.target.is_some(),
            work_completed: janitor.tasks_completed,
        });
        let mechanics = self.mechanics.iter().map(|mechanic| Worker {
            id: mechanic.id,
            role: StaffRole::Mechanic,
            zone_id: None,
            shift: mechanic.shift,
            duty: mechanic.duty,
            busy: mechanic.target_maintenance_id.is_some() || mechanic.target_fence.is_some(),
            work_completed: mechanic.repairs_completed,
        });
        let mut workers: Vec<Worker> = keepers.chain(janitors).chain(mechanics).collect();
        workers.sort_by_key(|worker| worker.id);
        workers
    }

    pub(crate) fn staff_role_of(&self, staff_id: u32) -> Option<StaffRole> {
        if let Some(keeper) = self.keepers.iter().find(|k| k.id == staff_id) {
            return Some(keeper.staff_role());
        }
        if self.janitors.iter().any(|j| j.id == staff_id) {
            return Some(StaffRole::Janitor);
        }
        self.mechanics
            .iter()
            .any(|m| m.id == staff_id)
            .then_some(StaffRole::Mechanic)
    }

    pub(crate) fn hourly_wage_cents(&self, role: StaffRole) -> i64 {
        let staff = &self.catalog.balance.staff;
        match role {
            StaffRole::Keeper => staff.keeper.hourly_wage_cents,
            StaffRole::Vet => staff.vet.hourly_wage_cents,
            StaffRole::Janitor => staff.janitor.hourly_wage_cents,
            StaffRole::Mechanic => staff.mechanic.hourly_wage_cents,
        }
    }

    /// The minute of the hour at which the next hourly charge falls.
    fn wage_charge_phase(&self) -> u32 {
        (self.minute_of_day + MINUTES_PER_DAY - self.upkeep_accumulator % 60) % 60
    }

    /// A day of a role's wages at the current shifts.
    pub(crate) fn projected_daily_wages_cents(&self, role: StaffRole) -> i64 {
        let phase = self.wage_charge_phase();
        let hourly = self.hourly_wage_cents(role);
        self.workers()
            .iter()
            .filter(|worker| worker.role == role)
            .fold(0_i64, |total, worker| {
                total.saturating_add(
                    hourly.saturating_mul(i64::from(worker.shift.paid_hours(phase))),
                )
            })
    }

    /// Workers of a role paid at this hourly charge: those whose shift holds the minute.
    pub(crate) fn paid_workers(&self, role: StaffRole) -> usize {
        let minute = self.minute_of_day;
        match role {
            StaffRole::Keeper | StaffRole::Vet => self
                .keepers
                .iter()
                .filter(|k| k.staff_role() == role && k.shift().contains(minute))
                .count(),
            StaffRole::Janitor => self
                .janitors
                .iter()
                .filter(|j| j.shift.contains(minute))
                .count(),
            StaffRole::Mechanic => self
                .mechanics
                .iter()
                .filter(|m| m.shift.contains(minute))
                .count(),
        }
    }

    /// Releases the job of every worker that is off duty, exactly once. A keeper crew whose
    /// members have not started working hands its job back; a crew already working finishes.
    pub(crate) fn hand_off_off_duty_staff(&mut self) {
        let minute = self.minute_of_day;
        let now = self.absolute_minute();
        for janitor_index in 0..self.janitors.len() {
            let janitor = &self.janitors[janitor_index];
            if janitor.target.is_some() && !janitor.on_duty(minute) {
                self.drop_janitor_target(janitor_index);
            }
        }
        for mechanic_index in 0..self.mechanics.len() {
            let mechanic = &self.mechanics[mechanic_index];
            if mechanic.target_maintenance_id.is_some() && !mechanic.on_duty(minute) {
                self.drop_mechanic_target(mechanic_index);
            }
            if !self.mechanics[mechanic_index].on_duty(minute) {
                self.mechanics[mechanic_index].target_fence = None;
            }
        }
        let stale: Vec<u32> = self
            .care_jobs
            .iter()
            .filter(|job| job.state == care::CareJobState::InProgress)
            .filter(|job| {
                let crew = || {
                    self.keepers
                        .iter()
                        .filter(|keeper| job.keeper_ids.contains(&keeper.id))
                };
                let working = crew()
                    .any(|keeper| matches!(keeper.activity, care::KeeperActivity::Working { .. }));
                !working && crew().any(|keeper| !keeper.on_duty(minute))
            })
            .map(|job| job.id)
            .collect();
        for job_id in stale {
            self.interrupt_care_job(job_id, now);
        }
    }

    /// Counts today's duty, busy time once per simulated minute.
    pub(crate) fn record_staff_duty(&mut self) {
        let minute = self.minute_of_day;
        let count = |duty: &mut StaffDuty, on_duty: bool, busy: bool| {
            if on_duty {
                duty.duty_minutes = duty.duty_minutes.saturating_add(1);
                if busy {
                    duty.busy_minutes = duty.busy_minutes.saturating_add(1);
                }
            }
        };
        for keeper in &mut self.keepers {
            let busy =
                keeper.activity.job_id().is_some() || keeper.activity.incident_id().is_some();
            let on_duty = keeper.on_duty(minute);
            count(&mut keeper.duty, on_duty, busy);
        }
        for janitor in &mut self.janitors {
            let (on_duty, busy) = (janitor.on_duty(minute), janitor.target.is_some());
            count(&mut janitor.duty, on_duty, busy);
        }
        for mechanic in &mut self.mechanics {
            let on_duty = mechanic.on_duty(minute);
            let busy = mechanic.target_maintenance_id.is_some() || mechanic.target_fence.is_some();
            count(&mut mechanic.duty, on_duty, busy);
        }
    }

    /// Today's counters restart at midnight; break state carries over.
    pub(crate) fn start_staff_day(&mut self) {
        let reset = |duty: &mut StaffDuty| {
            *duty = StaffDuty {
                on_break: duty.on_break,
                ..StaffDuty::default()
            };
        };
        self.keepers.iter_mut().for_each(|k| reset(&mut k.duty));
        self.janitors.iter_mut().for_each(|j| reset(&mut j.duty));
        self.mechanics.iter_mut().for_each(|m| reset(&mut m.duty));
    }

    /// Sets any keeper's, janitor's or mechanic's daily shift. A keeper keeps its accepted
    /// care categories; vets stay on call all day. A worker whose new shift leaves it off duty
    /// hands its job back at once.
    pub(crate) fn set_staff_shift(
        &mut self,
        staff_id: u32,
        start_minute: u32,
        end_minute: u32,
    ) -> ActionResult {
        let Some(role) = self.staff_role_of(staff_id) else {
            return ActionResult::error(format!("Staff #{staff_id} does not exist"));
        };
        if role == StaffRole::Vet {
            return ActionResult::error(format!(
                "Vet #{staff_id} is on call all day for unwell animals"
            ));
        }
        let shift = match StaffShift::new(start_minute, end_minute) {
            Ok(shift) => shift,
            Err(message) => return ActionResult::error(message),
        };
        let current = match role {
            StaffRole::Keeper | StaffRole::Vet => self
                .keepers
                .iter_mut()
                .find(|k| k.id == staff_id)
                .map(|keeper| {
                    let before = keeper.shift();
                    keeper.schedule.shift_start_minute = shift.start_minute;
                    keeper.schedule.shift_end_minute = shift.end_minute;
                    before
                }),
            StaffRole::Janitor => self
                .janitors
                .iter_mut()
                .find(|j| j.id == staff_id)
                .map(|janitor| std::mem::replace(&mut janitor.shift, shift)),
            StaffRole::Mechanic => self
                .mechanics
                .iter_mut()
                .find(|m| m.id == staff_id)
                .map(|mechanic| std::mem::replace(&mut mechanic.shift, shift)),
        };
        let label = role.label();
        if current == Some(shift) {
            return ActionResult::ok(format!("{label} #{staff_id} already works this shift"));
        }
        self.hand_off_off_duty_staff();
        ActionResult::ok(format!(
            "{label} #{staff_id} now works {}–{}",
            clock(shift.start_minute),
            clock(shift.end_minute)
        ))
    }

    /// Sends a worker on a break, or back on duty. On a break the worker is paid but given no
    /// work, and hands back any job it has not started working.
    pub(crate) fn set_staff_break(&mut self, staff_id: u32, on_break: bool) -> ActionResult {
        let Some(role) = self.staff_role_of(staff_id) else {
            return ActionResult::error(format!("Staff #{staff_id} does not exist"));
        };
        let duty = match role {
            StaffRole::Keeper | StaffRole::Vet => self
                .keepers
                .iter_mut()
                .find(|k| k.id == staff_id)
                .map(|k| &mut k.duty),
            StaffRole::Janitor => self
                .janitors
                .iter_mut()
                .find(|j| j.id == staff_id)
                .map(|j| &mut j.duty),
            StaffRole::Mechanic => self
                .mechanics
                .iter_mut()
                .find(|m| m.id == staff_id)
                .map(|m| &mut m.duty),
        };
        let Some(duty) = duty else {
            return ActionResult::error(format!("Staff #{staff_id} does not exist"));
        };
        let label = role.label();
        if duty.on_break == on_break {
            return ActionResult::ok(if on_break {
                format!("{label} #{staff_id} is already on a break")
            } else {
                format!("{label} #{staff_id} is already on duty")
            });
        }
        duty.on_break = on_break;
        self.hand_off_off_duty_staff();
        ActionResult::ok(if on_break {
            format!("{label} #{staff_id} is on a break")
        } else {
            format!("{label} #{staff_id} is back on duty")
        })
    }

    /// Dismisses a worker for good. Its job is handed back first, a crate or kit it carries is
    /// handed in at the depot shelf, and its ID is never reused. No refund is paid.
    pub(crate) fn dismiss_staff(&mut self, staff_id: u32) -> ActionResult {
        let Some(role) = self.staff_role_of(staff_id) else {
            return ActionResult::error(format!("Staff #{staff_id} does not exist"));
        };
        let now = self.absolute_minute();
        match role {
            StaffRole::Keeper | StaffRole::Vet => {
                let index = self
                    .keepers
                    .iter()
                    .position(|k| k.id == staff_id)
                    .expect("role found");
                if let Some(job_id) = self.keepers[index].activity.job_id() {
                    self.interrupt_care_job(job_id, now);
                }
                let keeper = self.keepers.remove(index);
                if keeper.carrying_feed {
                    self.feed_crates = self.feed_crates.saturating_add(1);
                }
                if keeper.carrying_medicine {
                    self.medicine_kits = self.medicine_kits.saturating_add(1);
                }
            }
            StaffRole::Janitor => {
                let index = self
                    .janitors
                    .iter()
                    .position(|j| j.id == staff_id)
                    .expect("role found");
                self.drop_janitor_target(index);
                self.janitors.remove(index);
            }
            StaffRole::Mechanic => {
                let index = self
                    .mechanics
                    .iter()
                    .position(|m| m.id == staff_id)
                    .expect("role found");
                self.drop_mechanic_target(index);
                self.mechanics.remove(index);
            }
        }
        self.emit("staff_dismissed", Some(staff_id));
        ActionResult::ok(format!("{} #{staff_id} dismissed", role.label()))
    }

    /// Moves several keepers into one work zone at once. Every ID must be a keeper; nothing
    /// changes otherwise. Each keeper's job outside the zone is handed back.
    pub(crate) fn assign_staff_zone(&mut self, staff_ids: &[u32], zone_id: u32) -> ActionResult {
        if staff_ids.is_empty() {
            return ActionResult::error("Select at least one keeper");
        }
        if !self.work_zones.iter().any(|zone| zone.id == zone_id) {
            return ActionResult::error("Select a work zone first");
        }
        for &id in staff_ids {
            match self.staff_role_of(id) {
                Some(StaffRole::Keeper) => {}
                Some(role) => {
                    return ActionResult::error(format!(
                        "{} #{id} works without a zone; only keepers take a work zone",
                        role.label()
                    ));
                }
                None => return ActionResult::error(format!("Staff #{id} does not exist")),
            }
        }
        let mut moved = 0;
        for &id in staff_ids {
            if let Some(keeper) = self.keepers.iter_mut().find(|k| k.id == id)
                && keeper.zone_id != Some(zone_id)
            {
                keeper.zone_id = Some(zone_id);
                moved += 1;
            }
        }
        if moved == 0 {
            return ActionResult::ok(format!(
                "Every selected keeper already works in zone #{zone_id}"
            ));
        }
        ActionResult::ok(format!(
            "{moved} keeper{} assigned to work zone #{zone_id}",
            if moved == 1 { "" } else { "s" }
        ))
    }

    /// Open work of a role that nobody holds yet.
    fn open_work(&self, role: StaffRole) -> u32 {
        let due = |treatment: bool| {
            self.care_jobs
                .iter()
                .filter(|job| {
                    job.state == care::CareJobState::Due
                        && (job.category == CareCategory::Treatment) == treatment
                })
                .count()
        };
        (match role {
            StaffRole::Keeper => due(false),
            StaffRole::Vet => due(true),
            StaffRole::Janitor => {
                self.litter
                    .iter()
                    .filter(|t| t.assigned_janitor_id.is_none())
                    .count()
                    + self
                        .facility_service
                        .iter()
                        .filter(|t| t.assigned_janitor_id.is_none())
                        .count()
            }
            StaffRole::Mechanic => self
                .maintenance
                .iter()
                .filter(|t| t.assigned_mechanic_id.is_none())
                .count(),
        }) as u32
    }

    /// A role with open work that nobody can take because every hired worker is off duty:
    /// the shortage the roster and the shift-coverage alert name.
    pub(crate) fn uncovered_roles(&self) -> Vec<(StaffRole, String)> {
        let minute = self.minute_of_day;
        let workers = self.workers();
        StaffRole::ALL
            .into_iter()
            .filter_map(|role| {
                let of_role: Vec<&Worker> = workers.iter().filter(|w| w.role == role).collect();
                if of_role.is_empty()
                    || of_role
                        .iter()
                        .any(|w| !w.duty.on_break && w.shift.contains(minute))
                {
                    return None;
                }
                let open = self.open_work(role);
                if open == 0 {
                    return None;
                }
                let noun = role.work_noun();
                let plural = if open == 1 { "" } else { "s" };
                let back = Self::next_back_on_shift(&of_role, minute).map_or_else(
                    || "every one is on a break".to_owned(),
                    |start| format!("the next shift starts at {}", clock(start)),
                );
                Some((
                    role,
                    format!(
                        "No {} is on duty: {open} {noun}{plural} waiting and {back}. Adjust shifts \
                         in the staff roster.",
                        role.label().to_lowercase()
                    ),
                ))
            })
            .collect()
    }

    /// The soonest shift start after `minute` among workers not on a break.
    fn next_back_on_shift(workers: &[&Worker], minute: u32) -> Option<u32> {
        workers
            .iter()
            .filter(|w| !w.duty.on_break)
            .map(|w| w.shift.start_minute)
            .min_by_key(|start| (start + MINUTES_PER_DAY - minute) % MINUTES_PER_DAY)
    }

    pub(crate) fn staff_roster_view(&self) -> StaffRosterView {
        let minute = self.minute_of_day;
        let phase = self.wage_charge_phase();
        let workers = self.workers();
        let roster: Vec<StaffView> = workers
            .iter()
            .map(|worker| {
                let hourly = self.hourly_wage_cents(worker.role);
                let on_shift = worker.shift.contains(minute);
                StaffView {
                    id: worker.id,
                    role: worker.role,
                    zone_id: worker.zone_id,
                    shift_start_minute: worker.shift.start_minute,
                    shift_end_minute: worker.shift.end_minute,
                    shift_editable: worker.role != StaffRole::Vet,
                    on_shift,
                    on_break: worker.duty.on_break,
                    on_duty: on_shift && !worker.duty.on_break,
                    busy: worker.busy,
                    work_completed: worker.work_completed,
                    duty_minutes_today: worker.duty.duty_minutes,
                    busy_minutes_today: worker.duty.busy_minutes,
                    blocked_minutes_today: worker.duty.blocked_minutes,
                    utilization_percent: worker.duty.utilization_percent(),
                    hourly_wage_cents: hourly,
                    projected_daily_wage_cents: hourly
                        .saturating_mul(i64::from(worker.shift.paid_hours(phase))),
                }
            })
            .collect();
        let uncovered = self.uncovered_roles();
        let coverage: Vec<RoleCoverageView> = StaffRole::ALL
            .into_iter()
            .map(|role| {
                let of_role: Vec<&Worker> = workers.iter().filter(|w| w.role == role).collect();
                let hourly_on_shift: Vec<u32> = (0..24)
                    .map(|hour| {
                        of_role
                            .iter()
                            .filter(|w| w.shift.contains(hour * 60))
                            .count() as u32
                    })
                    .collect();
                let gap_hours: Vec<u32> = if of_role.is_empty() {
                    Vec::new()
                } else {
                    (0..24)
                        .filter(|&h| hourly_on_shift[h as usize] == 0)
                        .collect()
                };
                let projected = roster
                    .iter()
                    .filter(|view| view.role == role)
                    .fold(0_i64, |total, view| {
                        total.saturating_add(view.projected_daily_wage_cents)
                    });
                let warning = uncovered
                    .iter()
                    .find(|(uncovered, _)| *uncovered == role)
                    .map(|(_, message)| message.clone())
                    .or_else(|| {
                        (!gap_hours.is_empty()).then(|| {
                            let ranges: Vec<String> = hour_ranges(&gap_hours)
                                .into_iter()
                                .map(|(start, end)| {
                                    format!("{}–{}", clock(start * 60), clock(end * 60))
                                })
                                .collect();
                            format!(
                                "No {} on shift {}",
                                role.label().to_lowercase(),
                                ranges.join(", ")
                            )
                        })
                    });
                RoleCoverageView {
                    role,
                    hired: of_role.len() as u32,
                    on_duty: of_role
                        .iter()
                        .filter(|w| !w.duty.on_break && w.shift.contains(minute))
                        .count() as u32,
                    hourly_on_shift,
                    gap_hours,
                    open_work: self.open_work(role),
                    projected_daily_wages_cents: projected,
                    warning,
                }
            })
            .collect();
        let total = coverage.iter().fold(0_i64, |total, role| {
            total.saturating_add(role.projected_daily_wages_cents)
        });
        StaffRosterView {
            roster,
            coverage,
            projected_daily_wages_cents: total,
        }
    }

    /// Whether the saved staff identities are unique across roles and below the counter.
    pub(crate) fn staff_violation(&self) -> Option<String> {
        let mut seen = std::collections::HashSet::new();
        for worker in self.workers() {
            if worker.id == 0 || worker.id >= self.next_staff_id || !seen.insert(worker.id) {
                return Some(format!(
                    "staff id {} is duplicated or not yet allocated (next {})",
                    worker.id, self.next_staff_id
                ));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifts_validate_wrap_and_count_paid_hours() {
        assert!(StaffShift::new(1440, 60).is_err());
        assert!(StaffShift::new(60, 0).is_err());
        assert!(StaffShift::new(60, 60).is_err());
        let night = StaffShift::new(22 * 60, 6 * 60).unwrap();
        assert!(night.contains(23 * 60) && night.contains(0) && !night.contains(6 * 60));
        assert_eq!(night.paid_hours(0), 8);
        assert_eq!(StaffShift::default().paid_hours(17), 24);
        assert_eq!(StaffShift::new(6 * 60, 14 * 60).unwrap().paid_hours(30), 8);
    }

    #[test]
    fn hour_ranges_join_across_midnight() {
        assert_eq!(hour_ranges(&[0, 1, 2, 22, 23]), [(22, 3)]);
        assert_eq!(hour_ranges(&[3, 4, 9]), [(3, 5), (9, 10)]);
    }
}
