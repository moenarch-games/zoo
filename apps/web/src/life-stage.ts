// Life-stage presentation (#110). zoo-core decides every animal's stage; this only words it and
// sizes its provisional model.
import type { LifeStage } from "./game-types"

export const STAGE_LABELS: Record<LifeStage, string> = {
  baby: "Baby",
  juvenile: "Juvenile",
  adult: "Adult",
  senior: "Senior",
}

/**
 * Babies and juveniles are drawn as their species' adult model at a smaller scale until
 * age-appropriate art ships (asset-tooling #747, Zoo #112/#119). Provisional presentation only:
 * not launch-quality juvenile art, and zoo-core's stage stays authoritative (#110 Q4=A).
 */
export const PROVISIONAL_STAGE_SCALE: Record<LifeStage, number> = {
  baby: 0.45,
  juvenile: 0.7,
  adult: 1,
  senior: 1,
}

/** Whether the stage is drawn with the provisional scaled-adult fallback. */
export function provisionalStageArt(stage: LifeStage): boolean {
  return stage === "baby" || stage === "juvenile"
}
