// The common staff contract (#105, 105a): one ID namespace, shifts and breaks for every role,
// exact handoffs when a worker stops working, shift-based wages and the roster. The default
// park is 20x14 with the entrance at (0, 7), the depot at (2, 6), a public path along y = 7
// from x = 1 to 4, and opens at 09:00.
use super::*;

fn roster(state: &GameState) -> serde_json::Value {
    serde_json::to_value(state.staff_roster_view()).expect("roster serializes")
}

fn shift_alerts(state: &GameState) -> Vec<&alerts::Alert> {
    state
        .alerts
        .iter()
        .filter(|alert| alert.code == alerts::AlertCode::ShiftCoverageGap)
        .collect()
}

#[test]
fn every_role_draws_one_never_reused_staff_id() {
    let mut state = GameState::default();
    assert!(state.hire_keeper().ok);
    assert!(state.hire_janitor().ok);
    assert!(state.hire_mechanic().ok);
    assert!(state.hire_vet().ok);
    let ids = |state: &GameState| -> Vec<u64> {
        roster(state)["roster"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_u64().unwrap())
            .collect()
    };
    assert_eq!(ids(&state), [1, 2, 3, 4]);
    assert_eq!(state.staff_role_of(4), Some(staff::StaffRole::Vet));

    assert!(state.dismiss_staff(2).ok);
    assert!(!state.dismiss_staff(2).ok, "a dismissed worker is gone");
    assert!(state.hire_janitor().ok);
    assert_eq!(ids(&state), [1, 3, 4, 5], "the dismissed ID is never reused");
    assert!(state.invariant_violation().is_none());
}

#[test]
fn a_janitor_going_off_shift_releases_its_litter_and_never_cleans_it_remotely() {
    let mut state = GameState::default();
    assert!(state.place_path(5, ENTRANCE_Y).ok);
    assert!(state.hire_janitor().ok);
    let id = state.janitors[0].id;
    assert!(state.add_litter(Position {
        x: 5,
        y: ENTRANCE_Y
    }));
    state.advance_janitor_work();
    assert!(state.janitors[0].target.is_some());
    assert_eq!(state.litter[0].assigned_janitor_id, Some(id));

    // 09:00 now: a 00:00–09:00 shift has just ended, so the claim is handed back at once.
    assert!(state.set_staff_shift(id, 0, 9 * 60).ok);
    assert_eq!(state.janitors[0].target, None);
    assert_eq!(state.litter[0].assigned_janitor_id, None);
    let parked = (state.janitors[0].x, state.janitors[0].y);
    for _ in 0..10 {
        state.advance_janitor_work();
    }
    assert_eq!(state.litter.len(), 1, "an off-shift janitor cleans nothing");
    assert_eq!((state.janitors[0].x, state.janitors[0].y), parked);
    assert_eq!(state.janitors[0].tasks_completed, 0);
    assert_eq!(state.janitor_status(&state.janitors[0]), "Off shift until 00:00");
    let uncovered = state.uncovered_roles();
    assert_eq!(uncovered.len(), 1);
    assert_eq!(uncovered[0].0, staff::StaffRole::Janitor);

    assert!(state.set_staff_shift(id, 0, 24 * 60).ok);
    for _ in 0..10 {
        state.advance_janitor_work();
    }
    assert!(state.litter.is_empty());
    assert_eq!(state.janitors[0].tasks_completed, 1);
    assert!(state.invariant_violation().is_none());
}

#[test]
fn a_mechanic_on_a_break_hands_back_its_repair_and_resumes_afterwards() {
    let mut state = GameState::default();
    for x in 5..=7 {
        assert!(state.place_path(x, ENTRANCE_Y).ok);
    }
    assert!(state.place_concession(6, ENTRANCE_Y - 1, "food").ok);
    state.concessions[0].condition = 50;
    assert!(state.ensure_maintenance_task(state.concessions[0].id));
    assert!(state.hire_mechanic().ok);
    let id = state.mechanics[0].id;
    state.advance_mechanic_work();
    assert!(state.mechanics[0].target_maintenance_id.is_some());

    assert!(state.set_staff_break(id, true).ok);
    assert!(
        state.set_staff_break(id, true).ok,
        "repeating the command is idempotent"
    );
    assert_eq!(state.mechanics[0].target_maintenance_id, None);
    assert_eq!(state.maintenance[0].assigned_mechanic_id, None);
    for _ in 0..10 {
        state.advance_mechanic_work();
    }
    assert_eq!(state.maintenance.len(), 1, "a mechanic on a break repairs nothing");
    assert_eq!(state.mechanic_status(&state.mechanics[0]), "On a break");

    assert!(state.set_staff_break(id, false).ok);
    for _ in 0..10 {
        state.advance_mechanic_work();
    }
    assert!(state.maintenance.is_empty());
    assert_eq!(state.mechanics[0].repairs_completed, 1);
}

#[test]
fn a_keeper_leaving_shift_hands_back_travel_but_a_working_keeper_finishes() {
    let mut state = empty_two_habitat_park();
    assert!(state.create_work_zone(0, 0, 19, 13).ok);
    assert!(state.hire_keeper().ok);
    assert!(state.assign_keeper_zone(1, 1).ok);
    let first = push_inspection(&mut state, 1, 3, 0);
    state.tick(1);
    assert_eq!(job(&state, first).keeper_ids, [1]);

    // The shift ends before the keeper reaches the habitat: the job is due again, once.
    assert!(state.set_staff_shift(1, 0, 9 * 60).ok);
    assert_eq!(job(&state, first).state, care::CareJobState::Due);
    assert!(job(&state, first).keeper_ids.is_empty());
    assert_eq!(state.keepers[0].activity.job_id(), None);
    state.tick(20);
    assert_eq!(
        job(&state, first).state,
        care::CareJobState::Due,
        "an off-shift keeper is never dispatched"
    );

    // Back on shift it takes the job, and once working there it finishes after its shift.
    assert!(state.set_staff_shift(1, 0, 24 * 60).ok);
    for _ in 0..120 {
        state.tick(1);
        if matches!(
            state.keepers[0].activity,
            care::KeeperActivity::Working { .. }
        ) {
            break;
        }
    }
    assert!(matches!(
        state.keepers[0].activity,
        care::KeeperActivity::Working { .. }
    ));
    let now = state.minute_of_day;
    assert!(state.set_staff_shift(1, (now + 60) % 1440, (now + 120) % 1440).ok);
    assert_eq!(job(&state, first).state, care::CareJobState::InProgress);
    state.tick(15);
    assert_eq!(job(&state, first).state, care::CareJobState::Completed);
    assert!(state.invariant_violation().is_none());
}

#[test]
fn dismissing_a_keeper_carrying_feed_hands_the_job_and_crate_back() {
    let mut state = GameState::default();
    assert!(state.place_habitat(3, 8, HabitatOrientation::Horizontal).ok);
    let habitat_id = state.habitats[0].id;
    staff_habitat(&mut state, habitat_id);
    assert!(state.adopt(habitat_id, "capybara").ok);
    state.habitats[0].food = 40;
    let shelf = state.feed_crates;
    state.tick(1);
    assert!(state.keepers[0].carrying_feed);
    assert_eq!(state.feed_crates, shelf - 1);
    let job_id = state.keepers[0].activity.job_id().expect("dispatched");

    let keeper_id = state.keepers[0].id;
    assert!(state.dismiss_staff(keeper_id).ok);
    assert!(state.keepers.is_empty());
    assert_eq!(state.feed_crates, shelf, "the crate is back on the shelf");
    assert_eq!(job(&state, job_id).state, care::CareJobState::Due);
    assert!(job(&state, job_id).keeper_ids.is_empty());
    assert_eq!(state.reserved_feed_crates(), 0);
    assert!(state.invariant_violation().is_none());
}

#[test]
fn bulk_zone_assignment_moves_only_keepers_and_changes_nothing_on_a_bad_id() {
    let mut state = GameState::default();
    assert!(state.create_work_zone(0, 0, 9, 13).ok);
    assert!(state.hire_keeper().ok);
    assert!(state.hire_keeper().ok);
    assert!(state.hire_janitor().ok);
    assert!(!state.assign_staff_zone(&[1, 3], 1).ok);
    assert!(state.keepers.iter().all(|keeper| keeper.zone_id.is_none()));
    assert!(!state.assign_staff_zone(&[1, 9], 1).ok);
    assert!(!state.assign_staff_zone(&[1], 7).ok);

    let result = state.assign_staff_zone(&[1, 2], 1);
    assert!(result.ok, "{}", result.message);
    assert_eq!(result.message, "2 keepers assigned to work zone #1");
    assert!(state.keepers.iter().all(|keeper| keeper.zone_id == Some(1)));
    assert!(state.assign_staff_zone(&[1, 2], 1).ok, "idempotent");
}

#[test]
fn wages_follow_shifts_and_match_the_projection() {
    let mut state = GameState::default();
    assert!(state.hire_janitor().ok);
    let id = state.janitors[0].id;
    assert!(state.set_staff_shift(id, 6 * 60, 14 * 60).ok);
    let row = &roster(&state)["roster"][0];
    assert_eq!(row["projected_daily_wage_cents"], 8 * JANITOR_HOURLY_WAGE);
    assert_eq!(
        state.projected_daily_wages_cents(staff::StaffRole::Janitor),
        8 * JANITOR_HOURLY_WAGE
    );
    let mut paid = 0;
    for _ in 0..24 {
        let before = state.finance_today.janitor_wages_expense_cents;
        state.tick(60);
        let after = state.finance_today.janitor_wages_expense_cents;
        paid += if after >= before { after - before } else { after };
    }
    assert_eq!(paid, 8 * JANITOR_HOURLY_WAGE);
    assert!(!state.set_staff_shift(id, 60, 60).ok, "an empty shift is refused");
}

#[test]
fn a_night_only_janitor_leaves_a_visible_backlog_that_a_shift_change_clears() {
    let mut state = GameState::default();
    for x in 5..=9 {
        assert!(state.place_path(x, ENTRANCE_Y).ok);
    }
    assert!(state.hire_janitor().ok);
    let id = state.janitors[0].id;
    assert!(state.set_staff_shift(id, 22 * 60, 6 * 60).ok);
    for x in [5, 7, 9] {
        assert!(state.add_litter(Position { x, y: ENTRANCE_Y }));
    }
    state.tick(60);
    assert_eq!(state.litter.len(), 3, "nobody is on shift to clean");
    let alerts = shift_alerts(&state);
    assert_eq!(alerts.len(), 1);
    assert!(
        alerts[0].message.contains("3 cleanup jobs waiting"),
        "{}",
        alerts[0].message
    );
    assert!(alerts[0].message.contains("22:00"), "{}", alerts[0].message);
    let coverage = &roster(&state)["coverage"];
    let janitors = coverage
        .as_array()
        .unwrap()
        .iter()
        .find(|role| role["role"] == "janitor")
        .unwrap();
    assert_eq!(janitors["open_work"], 3);
    assert_eq!(janitors["gap_hours"].as_array().unwrap().len(), 16);

    assert!(state.set_staff_shift(id, 6 * 60, 22 * 60).ok);
    state.tick(60);
    assert!(state.litter.is_empty(), "the day shift clears the backlog");
    assert!(shift_alerts(&state).is_empty());
    let row = &roster(&state)["roster"][0];
    assert!(row["busy_minutes_today"].as_u64() > Some(0));
    assert!(row["utilization_percent"].as_u64() > Some(0));
}

#[test]
fn todays_counters_restart_at_midnight_and_breaks_carry_over() {
    let mut state = GameState::default();
    assert!(state.hire_mechanic().ok);
    let id = state.mechanics[0].id;
    state.tick(60);
    assert_eq!(state.mechanics[0].duty.duty_minutes, 60);
    assert!(state.set_staff_break(id, true).ok);
    state.tick(15 * 60);
    assert_eq!(state.minute_of_day, 60);
    assert_eq!(state.mechanics[0].duty.duty_minutes, 0);
    assert!(state.mechanics[0].duty.on_break);
}
