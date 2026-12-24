// Animal family (#110): presents zoo-core's family record for one animal — its age and life
// stage, parents, offspring, pregnancy and whether it can breed — and the habitat's birth
// control. Every stage, day, reason and relation comes from Rust; these components lay them out
// and send the player's choice back.
import type { Animal, AnimalRelative, Habitat } from "./game-types"
import { STAGE_LABELS, provisionalStageArt } from "./life-stage"

function days(count: number): string {
  return `${count} day${count === 1 ? "" : "s"}`
}

function Relative({
  relative,
  onSelect,
}: {
  relative: AnimalRelative
  onSelect: (id: number) => void
}) {
  if (relative.name === null) {
    return <span className="family-relative departed">#{relative.id} (left the park)</span>
  }
  if (relative.remembered) {
    return (
      <span className="family-relative departed" data-relative-id={relative.id}>
        {relative.name} · #{relative.id} (remembered)
      </span>
    )
  }
  return (
    <button
      type="button"
      className="family-relative"
      data-relative-id={relative.id}
      onClick={() => onSelect(relative.id)}
    >
      {relative.name} · #{relative.id}
      {relative.life_stage && relative.life_stage !== "adult"
        ? ` (${STAGE_LABELS[relative.life_stage].toLowerCase()})`
        : ""}
    </button>
  )
}

export function AnimalFamilyPanel({
  animal,
  habitat,
  onSelect,
  onBirthControl,
}: {
  animal: Animal
  habitat: Habitat | null
  /** Opens a relative's inspector. */
  onSelect: (id: number) => void
  onBirthControl: (enabled: boolean) => void
}) {
  const { family } = animal
  const pregnancy = family.pregnancy
  return (
    <section className="animal-family" aria-label="Family" data-stage={animal.life_stage}>
      <h3>
        Family{" "}
        <span className="family-badge" data-testid="animal-life-stage">
          {STAGE_LABELS[animal.life_stage]} · {days(animal.age_days)} old
        </span>
      </h3>
      {provisionalStageArt(animal.species, animal.life_stage) && (
        <p className="family-note" data-testid="provisional-art">
          Provisional look: a smaller adult model stands in until{" "}
          {STAGE_LABELS[animal.life_stage].toLowerCase()} art is ready.
        </p>
      )}
      {animal.life_stage === "senior" && (
        <p className="family-note" data-testid="senior-note">
          A senior: ambles slowly, naps more and stays with its family.
        </p>
      )}
      <dl>
        {family.next_stage && family.next_stage_day !== null && (
          <div>
            <dt>Grows up</dt>
            <dd data-testid="animal-next-stage">
              {STAGE_LABELS[family.next_stage]} on day {family.next_stage_day}
            </dd>
          </div>
        )}
        <div>
          <dt>Mother</dt>
          <dd>
            {family.mother ? (
              <Relative relative={family.mother} onSelect={onSelect} />
            ) : (
              "Arrived grown up"
            )}
          </dd>
        </div>
        <div>
          <dt>Father</dt>
          <dd>
            {family.father ? (
              <Relative relative={family.father} onSelect={onSelect} />
            ) : (
              "Arrived grown up"
            )}
          </dd>
        </div>
        <div>
          <dt>Offspring</dt>
          <dd data-testid="animal-offspring">
            {family.offspring.length === 0
              ? "None yet"
              : family.offspring.map((child) => (
                  <Relative key={child.id} relative={child} onSelect={onSelect} />
                ))}
          </dd>
        </div>
      </dl>
      {pregnancy && (
        <div
          className={`need-row ${pregnancy.waiting_for_room ? "warning" : ""}`}
          data-testid="animal-pregnancy"
        >
          <div>
            <span>
              Expecting · due day {pregnancy.due_day}
              {pregnancy.waiting_for_room ? " · waiting for room in the habitat" : ""}
            </span>
            <strong>{pregnancy.progress}%</strong>
          </div>
          <div className="need-track">
            <span style={{ width: `${pregnancy.progress}%` }} />
          </div>
        </div>
      )}
      <div className="guest-thought" data-testid="animal-breeding">
        {family.breeding}
      </div>
      {habitat && !habitat.quarantine && (
        <label className="family-birth-control">
          <input
            type="checkbox"
            data-testid="birth-control-toggle"
            checked={habitat.birth_control}
            onChange={(event) => onBirthControl(event.target.checked)}
          />
          <span>
            Birth control in habitat #{habitat.id}
            <small>
              {habitat.birth_control
                ? "No new babies; families and pregnancies stay as they are"
                : `Breeding is on${habitat.expecting > 0 ? ` · ${habitat.expecting} expected` : ""}`}
            </small>
          </span>
        </label>
      )}
    </section>
  )
}
