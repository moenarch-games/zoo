// The mixed-role staff roster (#105): role filters, shift coverage, per-worker shifts, breaks
// and dismissal, and bulk work-zone assignment for keepers. Every status, counter, coverage gap
// and wage comes from zoo-core's snapshot; this file keeps only the player's selection and
// unfinished drafts, and lays the roster out.
import { useId, useState } from "react"

import type { Point, RoleCoverage, Snapshot, StaffRole, StaffRosterRow } from "./game-types"
import {
  DataTable,
  janitorAssignment,
  keeperAssignment,
  money,
  type JumpTarget,
} from "./ManagementWorkspace"

export type StaffCommands = {
  setShift: (staffId: number, startMinute: number, endMinute: number) => void
  setBreak: (staffId: number, onBreak: boolean) => void
  dismiss: (staffId: number) => void
  assignZone: (staffIds: number[], zoneId: number) => void
}

const ROLE_LABELS: Record<StaffRole, string> = {
  keeper: "Keeper",
  vet: "Vet",
  janitor: "Janitor",
  mechanic: "Mechanic",
}

const ROLE_PLURALS: Record<StaffRole, string> = {
  keeper: "Keepers",
  vet: "Vets",
  janitor: "Janitors",
  mechanic: "Mechanics",
}

const ROLES: StaffRole[] = ["keeper", "vet", "janitor", "mechanic"]

/** Whole hours for shift boundaries, in minutes of the day. */
const SHIFT_STARTS = Array.from({ length: 24 }, (_, hour) => hour * 60)
const SHIFT_ENDS = Array.from({ length: 24 }, (_, hour) => (hour + 1) * 60)

function clock(minutes: number) {
  const hours = Math.floor(minutes / 60)
  return `${String(hours).padStart(2, "0")}:${String(minutes % 60).padStart(2, "0")}`
}

function shiftLabel(row: StaffRosterRow) {
  if (row.shift_start_minute === 0 && row.shift_end_minute === 1440) {
    return "All day"
  }
  return `${clock(row.shift_start_minute)}–${clock(row.shift_end_minute)}`
}

type Row = StaffRosterRow & {
  key: string
  status: string
  assignment: string
  at: Point
  target: JumpTarget
}

/** The roster joined with each worker's live status from the depot views. */
function rosterRows(snapshot: Snapshot): Row[] {
  const depot = snapshot.animal_care_depot
  return snapshot.staff.roster.map((entry) => {
    const keeper = depot.keepers.find((worker) => worker.id === entry.id)
    const janitor = depot.janitors.find((worker) => worker.id === entry.id)
    const mechanic = depot.mechanics.find((worker) => worker.id === entry.id)
    let status = ""
    let assignment = ""
    let at: Point = depot
    let target: JumpTarget = { kind: "depot" }
    if (keeper) {
      status = keeper.status
      assignment = keeperAssignment(keeper)
      at = keeper
      target = { kind: "keeper", id: keeper.id }
    } else if (janitor) {
      status = janitor.status
      assignment = janitorAssignment(janitor.target)
      at = janitor
    } else if (mechanic) {
      status = mechanic.status
      assignment =
        mechanic.target_maintenance_id === null
          ? "Idle"
          : `Repair #${mechanic.target_maintenance_id}`
      at = mechanic
    }
    return { ...entry, key: `${entry.role}:${entry.id}`, status, assignment, at, target }
  })
}

/** One role's day: who is on duty, the 24 hourly cells and the gap warning. */
function CoverageRow({ coverage }: { coverage: RoleCoverage }) {
  return (
    <li
      className={`staff-coverage-row${coverage.warning ? " warning" : ""}`}
      data-role={coverage.role}
      data-open-work={coverage.open_work}
      data-on-duty={coverage.on_duty}
    >
      <div className="staff-coverage-head">
        <b>{ROLE_PLURALS[coverage.role]}</b>
        <span>
          {coverage.on_duty}/{coverage.hired} on duty · {coverage.open_work} open ·{" "}
          {money(coverage.projected_daily_wages_cents)}/day
        </span>
      </div>
      <div className="staff-hours" aria-hidden="true">
        {coverage.hourly_on_shift.map((count, hour) => (
          <span
            key={hour}
            className={count === 0 ? "gap" : ""}
            title={`${clock(hour * 60)} · ${count} on shift`}
          />
        ))}
      </div>
      {coverage.warning && (
        <p className="staff-coverage-warning" role="status">
          {coverage.warning}
        </p>
      )}
    </li>
  )
}

/** Shift, break and dismissal for one selected worker. */
function WorkerEditor({ row, commands }: { row: StaffRosterRow; commands: StaffCommands }) {
  const id = useId()
  const [start, setStart] = useState(row.shift_start_minute)
  const [end, setEnd] = useState(row.shift_end_minute)
  const [confirming, setConfirming] = useState(false)
  const label = `${ROLE_LABELS[row.role]} #${row.id}`
  const changed = start !== row.shift_start_minute || end !== row.shift_end_minute
  return (
    <div className="staff-editor" data-staff-id={row.id} aria-label={`${label} shift`}>
      {row.shift_editable ? (
        <form
          className="staff-shift-form"
          onSubmit={(event) => {
            event.preventDefault()
            commands.setShift(row.id, start, end)
          }}
        >
          <label htmlFor={`${id}-start`}>
            <span>Starts</span>
            <select
              id={`${id}-start`}
              value={start}
              onChange={(event) => setStart(Number(event.target.value))}
            >
              {SHIFT_STARTS.map((minute) => (
                <option key={minute} value={minute}>
                  {clock(minute)}
                </option>
              ))}
            </select>
          </label>
          <label htmlFor={`${id}-end`}>
            <span>Ends</span>
            <select
              id={`${id}-end`}
              value={end}
              onChange={(event) => setEnd(Number(event.target.value))}
            >
              {SHIFT_ENDS.map((minute) => (
                <option key={minute} value={minute}>
                  {clock(minute)}
                </option>
              ))}
            </select>
          </label>
          <button type="submit" className="primary" disabled={!changed}>
            Set shift
          </button>
        </form>
      ) : (
        <p className="staff-note">Vets are on call all day for unwell animals.</p>
      )}
      <div className="staff-actions">
        <button type="button" onClick={() => commands.setBreak(row.id, !row.on_break)}>
          {row.on_break ? "Back on duty" : "Send on break"}
        </button>
        {confirming ? (
          <button
            type="button"
            className="danger"
            onClick={() => {
              setConfirming(false)
              commands.dismiss(row.id)
            }}
          >
            Confirm dismissal of {label}
          </button>
        ) : (
          <button type="button" onClick={() => setConfirming(true)}>
            Dismiss
          </button>
        )}
      </div>
    </div>
  )
}

export function StaffPanel({
  snapshot,
  onJump,
  commands,
}: {
  snapshot: Snapshot
  onJump: (target: JumpTarget, focus: Point) => void
  commands: StaffCommands
}) {
  const id = useId()
  const [filter, setFilter] = useState<StaffRole | "all">("all")
  const [selected, setSelected] = useState<number[]>([])
  const [editing, setEditing] = useState<number | null>(null)
  const [zone, setZone] = useState<number | null>(null)
  const rows = rosterRows(snapshot)
  const shown = filter === "all" ? rows : rows.filter((row) => row.role === filter)
  const keepers = new Set(rows.filter((row) => row.role === "keeper").map((row) => row.id))
  const chosen = selected.filter((staffId) => keepers.has(staffId))
  const zones = snapshot.work_zones
  const zoneId =
    zone !== null && zones.some((entry) => entry.id === zone) ? zone : (zones[0]?.id ?? null)
  const editRow = rows.find((row) => row.id === (editing ?? rows[0]?.id))
  const toggle = (staffId: number) =>
    setSelected((current) =>
      current.includes(staffId)
        ? current.filter((entry) => entry !== staffId)
        : [...current, staffId],
    )
  const coverage = snapshot.staff.coverage.filter((entry) => entry.hired > 0)
  return (
    <section className="staff-roster" aria-label="Staff roster">
      <div className="role-filter" role="group" aria-label="Role filter">
        {(["all", ...ROLES] as const).map((role) => {
          const count =
            role === "all" ? rows.length : rows.filter((row) => row.role === role).length
          return (
            <button
              key={role}
              type="button"
              aria-pressed={filter === role}
              onClick={() => setFilter(role)}
            >
              {role === "all" ? "All" : ROLE_PLURALS[role]} · {count}
            </button>
          )
        })}
      </div>
      {coverage.length > 0 && (
        <>
          <ul className="staff-coverage" aria-label="Shift coverage">
            {coverage.map((entry) => (
              <CoverageRow key={entry.role} coverage={entry} />
            ))}
          </ul>
          <p className="staff-wages">
            Projected wages: {money(snapshot.staff.projected_daily_wages_cents)} per day at the
            current shifts
          </p>
        </>
      )}
      <DataTable
        label="Staff"
        rows={shown}
        rowKey={(row) => row.key}
        onRow={(row) => onJump(row.target, row.at)}
        empty="No staff yet: hire keepers, janitors and mechanics at the depot."
        columns={[
          {
            key: "role",
            label: "Role",
            value: (row) => `${ROLE_LABELS[row.role]} #${row.id}`,
          },
          { key: "assignment", label: "Assigned", value: (row) => row.assignment },
          { key: "status", label: "Doing", value: (row) => row.status },
          {
            key: "shift",
            label: "Shift",
            value: (row) => `${shiftLabel(row)}${row.on_break ? " · break" : ""}`,
          },
          {
            key: "utilization",
            label: "Busy",
            value: (row) => row.utilization_percent,
            render: (row) => `${row.utilization_percent}%`,
            numeric: true,
          },
          {
            key: "blocked",
            label: "Blocked",
            value: (row) => row.blocked_minutes_today,
            render: (row) => `${row.blocked_minutes_today} min`,
            numeric: true,
          },
          { key: "work", label: "Done", value: (row) => row.work_completed, numeric: true },
          {
            key: "wage",
            label: "Wage/day",
            value: (row) => row.projected_daily_wage_cents,
            render: (row) => money(row.projected_daily_wage_cents),
            numeric: true,
          },
          {
            key: "edit",
            label: "Manage",
            value: (row) => (row.id === editRow?.id ? 1 : 0),
            render: (row) => (
              <span className="staff-row-controls">
                <button
                  type="button"
                  aria-pressed={row.id === editRow?.id}
                  aria-label={`Manage ${ROLE_LABELS[row.role]} #${row.id}`}
                  onClick={(event) => {
                    event.stopPropagation()
                    setEditing(row.id)
                  }}
                  onKeyDown={(event) => event.stopPropagation()}
                >
                  Manage
                </button>
                {row.role === "keeper" && (
                  <input
                    type="checkbox"
                    aria-label={`Select keeper #${row.id}`}
                    checked={selected.includes(row.id)}
                    onClick={(event) => event.stopPropagation()}
                    onKeyDown={(event) => event.stopPropagation()}
                    onChange={() => toggle(row.id)}
                  />
                )}
              </span>
            ),
          },
        ]}
      />
      {chosen.length > 0 && (
        <form
          className="staff-bulk"
          aria-label="Assign selected keepers"
          onSubmit={(event) => {
            event.preventDefault()
            if (zoneId !== null) {
              commands.assignZone(chosen, zoneId)
              setSelected([])
            }
          }}
        >
          <label htmlFor={`${id}-zone`}>
            <span>
              {chosen.length} keeper{chosen.length === 1 ? "" : "s"} selected · work zone
            </span>
            <select
              id={`${id}-zone`}
              value={zoneId ?? ""}
              disabled={zoneId === null}
              onChange={(event) => setZone(Number(event.target.value))}
            >
              {zones.map((entry) => (
                <option key={entry.id} value={entry.id}>
                  Zone #{entry.id}
                </option>
              ))}
            </select>
          </label>
          <button type="submit" className="primary" disabled={zoneId === null}>
            Assign to zone
          </button>
          <button type="button" onClick={() => setSelected([])}>
            Clear
          </button>
        </form>
      )}
      {editRow && (
        <>
          <h3>
            {ROLE_LABELS[editRow.role]} #{editRow.id}
          </h3>
          <WorkerEditor
            key={`${editRow.id}:${editRow.shift_start_minute}:${editRow.shift_end_minute}`}
            row={editRow}
            commands={commands}
          />
        </>
      )}
    </section>
  )
}
