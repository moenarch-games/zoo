// Park life rules (#110d): zoo-core's aging, breeding and opt-in natural passing switches and the
// memorials of animals that passed. Every rule, count and record comes from Rust; this lays them
// out and sends the player's choice back.
import type { LifeRule, ParkLife } from "./game-types"

const RULES: { rule: LifeRule; label: string; detail: string }[] = [
  {
    rule: "aging",
    label: "Aging",
    detail: "Animals grow up and grow older. Off, every animal keeps its age until it resumes.",
  },
  {
    rule: "breeding",
    label: "Breeding",
    detail:
      "Content pairs with room may raise young. Off, babies already on the way are still born.",
  },
  {
    rule: "natural_passing",
    label: "Natural passing (optional)",
    detail:
      "Off by default: seniors live on. On, a senior passes peacefully after its golden years and is remembered here.",
  },
]

export function LifePanel({
  life,
  speciesLabel,
  onRule,
}: {
  life: ParkLife
  speciesLabel: (key: string) => string
  onRule: (rule: LifeRule, enabled: boolean) => void
}) {
  return (
    <div className="life-panel" data-testid="life-panel">
      <p>
        {life.seniors === 0
          ? "No seniors yet."
          : `${life.seniors} senior${life.seniors === 1 ? "" : "s"} ambling and napping in the park.`}
      </p>
      <fieldset className="condition-rules" disabled={!life.editable}>
        <legend>Life rules</legend>
        {!life.editable && (
          <small data-testid="life-rules-fixed">
            This challenge sets its own life rules; they cannot be changed in play.
          </small>
        )}
        {RULES.map(({ rule, label, detail }) => (
          <label key={rule}>
            <input
              type="checkbox"
              data-testid={`life-rule-${rule}`}
              checked={life.rules[rule]}
              onChange={(event) => onRule(rule, event.target.checked)}
            />
            <span>
              {label}
              <small>{detail}</small>
            </span>
          </label>
        ))}
      </fieldset>
      {life.memorials.length > 0 && (
        <section aria-label="Remembered">
          <h3>Remembered</h3>
          <ul className="life-memorials" data-testid="life-memorials">
            {life.memorials.map((memorial) => (
              <li key={memorial.animal_id}>
                <strong>{memorial.name}</strong> · {speciesLabel(memorial.species)} #
                {memorial.animal_id}
                <small>
                  {" "}
                  Lived {memorial.age_days} days in habitat #{memorial.habitat_id}, until day{" "}
                  {memorial.passed_day}
                </small>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  )
}
