// Even walking between zoo-core's animal steps (#112). zoo-core moves a walking animal one tile at
// a time, at its species' own pace. The park view shows each animal gliding to its newest tile at a
// constant speed that gets it there just as the next step is due, so it walks instead of lunging
// at every tile and stopping. Presentation only; zoo-core's position is the goal and is never
// changed.

/**
 * Longer than the step, so an animal is still walking when its next tile arrives. It then trails
 * zoo-core by a fifth of a tile and moves at exactly its pace.
 */
const STEP_MARGIN = 1.2
/** Real seconds per simulated minute until some have been observed: 1× speed. */
const FIRST_MINUTE_SECONDS = 0.25
/** A bigger jump of the clock is another park, not the simulation running. */
const LONGEST_ADVANCE_MINUTES = 30
/** A slower minute is a device that slept or a tab that was hidden, not the simulation's speed. */
const LONGEST_MINUTE_SECONDS = 5
/** How far one advance moves the estimate: at a low frame rate single gaps vary widely. */
const LEARNING = 0.3
const MINUTES_PER_DAY = 24 * 60

/**
 * How long a simulated minute takes on screen. Observed, not assumed: it depends on the chosen
 * simulation speed and on whether the device keeps up with it.
 */
export type MinuteClock = { minuteOfDay: number | null; sinceAdvance: number; seconds: number }

export function startMinuteClock(): MinuteClock {
  return { minuteOfDay: null, sinceAdvance: 0, seconds: FIRST_MINUTE_SECONDS }
}

/** Counts `dt` seconds of a running park towards the minutes it has advanced. */
export function observeMinutes(clock: MinuteClock, minuteOfDay: number, dt: number) {
  clock.sinceAdvance += dt
  if (minuteOfDay === clock.minuteOfDay) {
    return
  }
  if (clock.minuteOfDay !== null && clock.sinceAdvance > 0) {
    const advanced = (minuteOfDay - clock.minuteOfDay + MINUTES_PER_DAY) % MINUTES_PER_DAY
    const observed = clock.sinceAdvance / advanced
    if (advanced <= LONGEST_ADVANCE_MINUTES && observed <= LONGEST_MINUTE_SECONDS) {
      clock.seconds += (observed - clock.seconds) * LEARNING
    }
  }
  clock.minuteOfDay = minuteOfDay
  clock.sinceAdvance = 0
}

export type WalkGlide = {
  /** Presented position. */
  x: number
  z: number
  goalX: number
  goalZ: number
  /** Presented speed in park units per second. */
  speed: number
}

export function startGlide(x: number, z: number): WalkGlide {
  return { x, z, goalX: x, goalZ: z, speed: 0 }
}

/**
 * Moves the presented position `dt` seconds towards zoo-core's, which it takes `stepSeconds` to
 * walk to; true while it has not arrived.
 */
export function advanceGlide(
  glide: WalkGlide,
  goalX: number,
  goalZ: number,
  stepSeconds: number,
  dt: number,
): boolean {
  if (goalX !== glide.goalX || goalZ !== glide.goalZ) {
    glide.goalX = goalX
    glide.goalZ = goalZ
    glide.speed = Math.hypot(goalX - glide.x, goalZ - glide.z) / (stepSeconds * STEP_MARGIN)
  }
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
