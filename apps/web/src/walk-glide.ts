// Even walking between zoo-core's animal steps (#112). zoo-core moves a walking animal one tile at
// a time, a few times a second. The park view shows each animal gliding to its newest tile at a
// constant speed that gets it there just as the next step is due, so it walks instead of lunging
// at every tile and stopping. How long a step takes is observed, not assumed: it depends on the
// chosen simulation speed and on the animal's age. Presentation only; zoo-core's position is the
// goal and is never changed.

/** The time a step is given before one has been observed: zoo-core's pace at 1× speed. */
const FIRST_STEP_SECONDS = 0.5
/** A longer gap between tiles is a pause in the walk, not its pace. */
const LONGEST_STEP_SECONDS = 1.5
/** Slightly longer than the step, so an animal is still walking when its next tile arrives. */
const STEP_MARGIN = 1.1
/** How far one observed step moves the estimate: at a low frame rate single gaps vary widely. */
const STEP_LEARNING = 0.3

export type WalkGlide = {
  /** Presented position. */
  x: number
  z: number
  goalX: number
  goalZ: number
  /** Presented speed in park units per second. */
  speed: number
  stepSeconds: number
  sinceGoal: number
  /** Whether zoo-core has kept the animal walking since its last new tile. */
  walking: boolean
}

export function startGlide(x: number, z: number): WalkGlide {
  return {
    x,
    z,
    goalX: x,
    goalZ: z,
    speed: 0,
    stepSeconds: FIRST_STEP_SECONDS,
    sinceGoal: 0,
    walking: false,
  }
}

/** Moves the presented position `dt` seconds towards zoo-core's; true while it has not arrived. */
export function advanceGlide(
  glide: WalkGlide,
  goalX: number,
  goalZ: number,
  walking: boolean,
  dt: number,
): boolean {
  glide.sinceGoal += dt
  if (goalX !== glide.goalX || goalZ !== glide.goalZ) {
    if (glide.walking && glide.sinceGoal > 0 && glide.sinceGoal <= LONGEST_STEP_SECONDS) {
      glide.stepSeconds += (glide.sinceGoal - glide.stepSeconds) * STEP_LEARNING
    }
    glide.goalX = goalX
    glide.goalZ = goalZ
    glide.sinceGoal = 0
    glide.walking = true
    glide.speed = Math.hypot(goalX - glide.x, goalZ - glide.z) / (glide.stepSeconds * STEP_MARGIN)
  }
  glide.walking &&= walking
  const dx = goalX - glide.x
  const dz = goalZ - glide.z
  const remaining = Math.hypot(dx, dz)
  const step = glide.speed * dt
  if (step >= remaining) {
    glide.x = goalX
    glide.z = goalZ
    return false
  }
  glide.x += (dx / remaining) * step
  glide.z += (dz / remaining) * step
  return true
}
