// Life-stage presentation (#110, #112). zoo-core decides every animal's stage; this only words it
// and picks the `zoo-animals` character that draws it.
import type { LifeStage, SpeciesKey } from "./game-types"

export const STAGE_LABELS: Record<LifeStage, string> = {
  baby: "Baby",
  juvenile: "Juvenile",
  adult: "Adult",
  senior: "Senior",
}

/**
 * How big each stage is beside its species' adult: the size of its shadow, and of the provisional
 * scaled adult model where the stage has no model of its own yet (#110 Q4=A).
 */
export const STAGE_SIZE: Record<LifeStage, number> = {
  baby: 0.45,
  juvenile: 0.7,
  adult: 1,
  senior: 1,
}

/** The young stages asset-tooling has modelled for their own age, per species. */
const YOUNG_MODELS: Partial<Record<SpeciesKey, readonly LifeStage[]>> = {
  zebra: ["baby", "juvenile"],
}

const youngCharacter = (species: SpeciesKey, stage: LifeStage) => `${species}:${stage}`

/** The characters of `YOUNG_MODELS`, as named in `assets/animals/zoo-animals.pin.json`. */
export const YOUNG_CHARACTERS: readonly string[] = Object.entries(YOUNG_MODELS).flatMap(
  ([species, stages = []]) => stages.map((stage) => youngCharacter(species, stage)),
)

/** Whether the stage is drawn as a scaled adult because it has no model of its own yet. */
export function provisionalStageArt(species: SpeciesKey, stage: LifeStage): boolean {
  return STAGE_SIZE[stage] !== 1 && !YOUNG_MODELS[species]?.includes(stage)
}

/** The character that draws a species' stage, and the scale it is drawn at. */
export function stageArt(
  species: SpeciesKey,
  stage: LifeStage,
): { character: string; scale: number } {
  return YOUNG_MODELS[species]?.includes(stage)
    ? { character: youngCharacter(species, stage), scale: 1 }
    : { character: species, scale: STAGE_SIZE[stage] }
}
