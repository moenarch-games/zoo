// Challenge research (#114): a compact list of the scenario's projects by branch, with their
// available, locked, researching and completed states and reasons. zoo-core owns the tree,
// costs, progress and every unlock; this panel only lays it out and sends start/cancel.
import type { Research, ResearchProject } from "./game-types"
import { money } from "./ManagementWorkspace"

export type ResearchCommands = {
  start: (projectId: string) => void
  cancel: () => void
}

const STATUS_LABELS: Record<ResearchProject["status"], string> = {
  available: "Available",
  locked: "Locked",
  researching: "Researching",
  completed: "Completed",
}

function hours(minutes: number) {
  return `${Math.round((minutes / 60) * 10) / 10} h`
}

function ProjectRow({
  project,
  titles,
  commands,
}: {
  project: ResearchProject
  titles: Map<string, string>
  commands: ResearchCommands
}) {
  const percent = Math.floor((project.progress_minutes / project.duration_minutes) * 100)
  const startable = project.status === "available" && project.reason === null
  return (
    <li className="research-row" data-project={project.id} data-status={project.status}>
      <div className="research-head">
        <strong>{project.title}</strong>
        <span className={`research-status ${project.status}`}>{STATUS_LABELS[project.status]}</span>
      </div>
      <p className="research-benefit">{project.benefit}</p>
      <small>
        Unlocks {project.unlocks.map((unlock) => unlock.label).join(", ")} ·{" "}
        {project.paid ? "Paid" : money(project.cost_cents)} · {hours(project.duration_minutes)}
        {project.requires.length > 0 &&
          ` · After ${project.requires.map((id) => titles.get(id) ?? id).join(", ")}`}
      </small>
      {(project.status === "researching" || (project.paid && project.status !== "completed")) && (
        <progress
          max={project.duration_minutes}
          value={project.progress_minutes}
          aria-label={`${project.title} progress`}
        >
          {percent}%
        </progress>
      )}
      {project.reason && <small className="research-reason">{project.reason}</small>}
      {project.status === "researching" && (
        <button onClick={commands.cancel}>Cancel (keeps progress)</button>
      )}
      {project.status === "available" && (
        <button
          className="primary"
          disabled={!startable}
          onClick={() => commands.start(project.id)}
        >
          {project.paid ? "Resume" : `Research for ${money(project.cost_cents)}`}
        </button>
      )}
    </li>
  )
}

export function ResearchPanel({
  research,
  commands,
}: {
  research: Research
  commands: ResearchCommands
}) {
  const titles = new Map(research.projects.map((project) => [project.id, project.title]))
  const active = research.projects.find((project) => project.id === research.active)
  return (
    <div className="research-panel" data-active={research.active ?? ""}>
      <p className="research-note">
        {active
          ? `Researching ${active.title}: ${hours(active.duration_minutes - active.progress_minutes)} left. Completing challenge goals speeds it up.`
          : "Choose one project at a time. Each is paid once; cancelling keeps its progress."}
      </p>
      {research.branches.map((branch) => (
        <section key={branch.id} aria-label={branch.title}>
          <h3>{branch.title}</h3>
          <ul>
            {research.projects
              .filter((project) => project.branch === branch.id)
              .map((project) => (
                <ProjectRow
                  key={project.id}
                  project={project}
                  titles={titles}
                  commands={commands}
                />
              ))}
          </ul>
        </section>
      ))}
    </div>
  )
}
