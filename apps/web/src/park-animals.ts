import type {
  IkLayer,
  ImportedCharacterInstance,
} from "@moritzbrantner/three-d-renderer/imported-character"
import { Matrix4, type Object3D } from "three"

import type { AnimalCharacter, AnimalClip, AnimalKit } from "./animal-kit"
import { ANIMAL_SCALE, type AnimalCue, type AnimalPose, type Vec3 } from "./park-scene"

// Presents zoo-core's animals as `zoo-animals` character instances (#112). One instance per
// animal ID lives as long as the animal is in the snapshot. Each frame places it where the scene
// composition put the animal, turns it towards its travel and plays the clips that fit zoo-core's
// state through the shared Rust pose runtime, which also turns its head to what it looks at. Everything here is cosmetic and per mount: clip
// timing, LOD and reduced motion never reach zoo-core.

/** Cross-fade between clips; hides standing up and lying down (asset-tooling docs/zoo-animals.md). */
const CROSS_FADE_SECONDS = 0.4
/** The slowest a gait plays, while an animal sets off or halts. */
const SLOWEST_WALK_RATE = 0.75
/**
 * The most strides an animal takes in a second. The park runs many times faster than life, so a
 * short-legged animal cannot keep up on foot without its legs blurring; one without a faster gait
 * then still slides a little.
 */
const STRIDES_PER_SECOND = 3.6
/** From how many strides a second an animal changes to its next faster gait. */
const HURRIED_STRIDES = 3.5
/** How long a head takes to turn to somebody and back. */
const LOOK_SECONDS = 0.6
/** How far neck and head turn from where the clip has them, in radians. */
const LOOK_FARTHEST = 0.9
const BLINK_SECONDS = 0.13
/** Closed eyes, as a share of their height. */
const CLOSED = 0.12
const TURN_PER_SECOND = 8
/** Below this projected height an animal is far away and re-poses at FAR_POSE_HZ only. */
export const FAR_PIXEL_HEIGHT = 14
const FAR_POSE_HZ = 6

/** The model's authored forward axis is +x; park yaw 0 faces +z. */
const MODEL_FORWARD_YAW = -Math.PI / 2

type Presented = {
  instance: ImportedCharacterInstance
  /** The `zoo-animals` character it is an instance of. */
  character: string
  /** Below 1 when a smaller adult stands in for a young animal (#110). */
  scale: number
  cue: AnimalCue
  clip: AnimalClip
  /** How long the clip has played, for the ones that follow each other in play. */
  played: number
  /** Which of the things it does while it plays comes now. */
  turn: number
  yaw: number
  x: number
  z: number
  /** Presented ground speed in park units per second. */
  speed: number
  /** Accumulated, not yet applied pose time (far LOD). */
  pending: number
  lod: "near" | "far" | "hidden" | "still"
  /** What its head is turned to, and how much of the way. */
  look: { at: [number, number, number]; weight: number; set: boolean }
  neck: readonly (readonly [string, number])[]
  eyes: Object3D[]
  /** Seconds until it blinks. */
  blink: number
}

type MovableRoot = {
  matrix: { fromArray(values: readonly number[]): unknown }
  matrixWorldNeedsUpdate: boolean
}

/** How one animal's projected size decides its pose detail this frame. */
export type AnimalVisibility = (pose: AnimalPose) => { visible: boolean; pixelHeight: number }

export type ParkAnimalsState = {
  instances: number
  /** Animal ID → the clip that presents what zoo-core has it do. */
  clips: Record<number, AnimalClip>
  /** Animal ID → what that is. */
  cues: Record<number, AnimalCue>
  /** Animal ID → the character that draws it: a young zebra has its own (life-stage.ts). */
  characters: Record<number, string>
  /** Animal ID → scale of that character: below 1 when a smaller adult stands in (#110). */
  scales: Record<number, number>
  /** Animal ID → presented ground speed in park units per second. */
  speeds: Record<number, number>
  lod: { near: number; far: number; hidden: number; still: number }
  created: number
  disposed: number
}

function modelMatrix(pose: AnimalPose, yaw: number) {
  const angle = yaw + MODEL_FORWARD_YAW
  const scale = ANIMAL_SCALE * pose.scale
  const c = Math.cos(angle) * scale
  const s = Math.sin(angle) * scale
  // Column-major: uniform scale, rotation about +y, then the park position.
  return [c, 0, -s, 0, 0, scale, 0, 0, s, 0, c, 0, pose.x, pose.lift, pose.z, 1]
}

/** The slowest gait that keeps up without hurrying; the one under way may hurry a little more. */
function gaitFor(character: AnimalCharacter, speed: number, scale: number, now: AnimalClip) {
  const strides = ({ pace, seconds }: { pace: number; seconds: number }) =>
    speed / (pace * ANIMAL_SCALE * scale * seconds)
  return (
    character.gaits.find(
      (gait) => strides(gait) <= HURRIED_STRIDES * (gait.clip === now ? 1.1 : 1),
    ) ?? character.gaits.at(-1)!
  )
}

/** How fast a gait plays for the feet to keep up with the presented ground speed. */
function gaitRate(
  { pace, seconds }: { pace: number; seconds: number },
  speed: number,
  scale: number,
) {
  const matching = speed / (pace * ANIMAL_SCALE * scale)
  return Math.min(STRIDES_PER_SECOND * seconds, Math.max(SLOWEST_WALK_RATE, matching))
}

/** What an animal does while zoo-core has it play: round and round, nosing its toy in between. */
const PLAY: readonly AnimalClip[] = ["turn_left", "feed", "turn_right", "idle"]

/** Degrees a `turn_left` or `turn_right` clip has turned at `share` of its length. */
function turnedBy(clip: AnimalClip, share: number) {
  if (clip !== "turn_left" && clip !== "turn_right") {
    return 0
  }
  const eased = share * share * (3 - 2 * share)
  return (clip === "turn_left" ? 1 : -1) * (Math.PI / 2) * eased
}

const EYELIDS = new Matrix4().makeScale(1, CLOSED, 1)

function turnTowards(from: number, to: number, maxStep: number) {
  const delta = Math.atan2(Math.sin(to - from), Math.cos(to - from))
  return from + Math.max(-maxStep, Math.min(maxStep, delta))
}

export class ParkAnimals {
  private readonly animals = new Map<number, Presented>()
  private instancesChanged = true
  private created = 0
  private disposed = 0

  constructor(private readonly kit: AnimalKit) {}

  private character(name: string): AnimalCharacter {
    const character = this.kit.characters.get(name)
    if (!character) {
      throw new Error(`zoo-animals has no ${name} character`)
    }
    return character
  }

  /**
   * Brings the instances in line with this frame's poses and advances their clips by `dt`
   * (zero while paused). `still` holds each clip's first frame (reduced motion). Returns whether
   * the instance set changed, which is when the renderer must be handed the new roots.
   */
  update(
    poses: readonly AnimalPose[],
    dt: number,
    options: { still: boolean; visibility: AnimalVisibility },
  ) {
    const seen = new Set<number>()
    for (const pose of poses) {
      seen.add(pose.id)
      let animal = this.animals.get(pose.id)
      // An animal that grows into another model keeps its facing.
      const facing = animal?.yaw
      if (animal && animal.character !== pose.character) {
        this.remove(pose.id)
        animal = undefined
      }
      const character = this.character(pose.character)
      if (!animal) {
        const yaw = facing ?? pose.heading ?? (pose.seed % 628) / 100
        const instance = character.asset.createInstance({ modelMatrix: modelMatrix(pose, yaw) })
        const clip = this.clipFor(character, pose.cue, 0, pose.scale, "idle", 0)
        const duration = character.clips.get(clip) ?? 1
        instance.seek(clip, options.still ? 0 : ((pose.seed % 997) / 997) * duration)
        const joint = (name: string) => instance.root.getObjectByName(name)
        animal = {
          instance,
          character: pose.character,
          scale: pose.scale,
          cue: pose.cue,
          clip,
          played: 0,
          turn: pose.seed,
          yaw,
          x: pose.x,
          z: pose.z,
          speed: 0,
          pending: 0,
          lod: "near",
          look: { at: [0, 0, 0], weight: 0, set: false },
          neck: joint("neck")
            ? [
                ["neck", 0.35],
                ["head", 0.65],
              ]
            : [["head", 1]],
          eyes: [joint("eye_left"), joint("eye_right")].filter((eye) => eye !== undefined),
          blink: 1 + (pose.seed % 40) / 10,
        }
        this.animals.set(pose.id, animal)
        this.instancesChanged = true
        this.created += 1
      }
      this.place(animal, pose, dt)
      this.pose(animal, pose, character, dt, options)
    }
    for (const id of this.animals.keys()) {
      if (!seen.has(id)) {
        this.remove(id)
      }
    }
    const changed = this.instancesChanged
    this.instancesChanged = false
    return changed
  }

  private place(animal: Presented, pose: AnimalPose, dt: number) {
    animal.scale = pose.scale
    if (pose.heading !== null) {
      animal.yaw = turnTowards(animal.yaw, pose.heading, TURN_PER_SECOND * dt)
    }
    const root = animal.instance.root as unknown as MovableRoot
    const length = this.character(animal.character).clips.get(animal.clip) ?? 1
    const yaw = animal.yaw + turnedBy(animal.clip, Math.min(1, animal.played / length))
    root.matrix.fromArray(modelMatrix(pose, yaw))
    root.matrixWorldNeedsUpdate = true
  }

  /** The clip that shows a cue; in play, the one whose turn it is. */
  private clipFor(
    character: AnimalCharacter,
    cue: AnimalCue,
    speed: number,
    scale: number,
    now: AnimalClip,
    turn: number,
  ): AnimalClip {
    switch (cue) {
      case "walk":
        return gaitFor(character, speed, scale, now).clip
      case "sleep":
        return "rest"
      case "play": {
        const known = PLAY.filter((clip) => character.clips.has(clip))
        return known[turn % known.length]!
      }
      case "idle":
      case "feed":
      case "rest":
        return cue
    }
  }

  /** Turns the head towards what the animal looks at, or down while it sleeps. */
  private look(animal: Presented, pose: AnimalPose, dt: number) {
    const { look } = animal
    let goal: Vec3 | null = pose.look
    if (pose.cue === "sleep") {
      const reach = 0.5 * pose.scale
      goal = [
        pose.x + Math.sin(animal.yaw) * reach,
        pose.lift,
        pose.z + Math.cos(animal.yaw) * reach,
      ]
    }
    let local: [number, number, number] | null = null
    if (goal) {
      const ease = look.weight < 0.02 ? 1 : 1 - Math.exp(-dt * 6)
      for (const axis of [0, 1, 2] as const) {
        look.at[axis] += (goal[axis] - look.at[axis]) * ease
      }
    }
    // The point in the model's own frame, which faces +x.
    const angle = animal.yaw + MODEL_FORWARD_YAW
    const scale = ANIMAL_SCALE * pose.scale
    const dx = look.at[0] - pose.x
    const dz = look.at[2] - pose.z
    const ahead = (Math.cos(angle) * dx - Math.sin(angle) * dz) / scale
    const aside = (Math.sin(angle) * dx + Math.cos(angle) * dz) / scale
    // Nobody looks at what is behind them.
    if (goal && ahead > -0.4 * Math.abs(aside)) {
      local = [ahead, (look.at[1] - pose.lift) / scale, aside]
    }
    const step = dt / LOOK_SECONDS
    look.weight = Math.max(0, Math.min(1, look.weight + (local ? step : -step)))
    if (look.weight === 0) {
      if (look.set) {
        animal.instance.setIk([])
        look.set = false
      }
      return
    }
    const target = local ?? [ahead, (look.at[1] - pose.lift) / scale, aside]
    const layer: IkLayer = {
      kind: "lookAt",
      joints: animal.neck,
      forward: [1, 0, 0],
      target,
      maxAngle: LOOK_FARTHEST,
      weight: look.weight * look.weight * (3 - 2 * look.weight),
    }
    animal.instance.setIk([layer])
    look.set = true
  }

  private pose(
    animal: Presented,
    pose: AnimalPose,
    character: AnimalCharacter,
    dt: number,
    { still, visibility }: { still: boolean; visibility: AnimalVisibility },
  ) {
    const speed = dt > 0 ? Math.hypot(pose.x - animal.x, pose.z - animal.z) / dt : 0
    // Eased, so one uneven frame does not change the gait.
    animal.speed = animal.speed > 0 ? animal.speed + (speed - animal.speed) * 0.25 : speed
    animal.x = pose.x
    animal.z = pose.z
    if (still) {
      const clip = this.clipFor(character, pose.cue, 0, pose.scale, animal.clip, 3)
      if (animal.lod !== "still" || animal.clip !== clip) {
        animal.clip = clip
        animal.played = 0
        animal.instance.setIk([])
        animal.look.set = false
        animal.instance.seek(clip, 0)
      }
      animal.lod = "still"
      return
    }
    animal.played += dt
    const length = character.clips.get(animal.clip) ?? 1
    if (pose.cue === "play" && animal.cue === "play" && animal.played >= length) {
      // The turn it has just made stays.
      animal.yaw += turnedBy(animal.clip, 1)
      animal.turn += 1
      animal.played = 0
    }
    animal.cue = pose.cue
    const clip = this.clipFor(
      character,
      pose.cue,
      animal.speed,
      pose.scale,
      animal.clip,
      animal.turn,
    )
    if (animal.clip !== clip) {
      if (pose.cue !== "play") {
        animal.yaw += turnedBy(animal.clip, Math.min(1, animal.played / length))
      }
      animal.clip = clip
      animal.played = 0
      animal.instance.transition(clip, CROSS_FADE_SECONDS)
    }
    const gait = character.gaits.find((candidate) => candidate.clip === clip)
    animal.pending += dt * (gait ? gaitRate(gait, animal.speed, pose.scale) : 1)
    const view = visibility(pose)
    if (!view.visible) {
      animal.lod = "hidden"
    } else {
      animal.lod = view.pixelHeight < FAR_PIXEL_HEIGHT ? "far" : "near"
    }
    // Off-screen animals keep their clip time but are not re-posed; far ones re-pose at a low rate.
    if (animal.lod === "hidden" || (animal.lod === "far" && animal.pending < 1 / FAR_POSE_HZ)) {
      const duration = character.clips.get(animal.clip) ?? 1
      animal.pending %= duration * 4
      return
    }
    if (animal.lod === "near") {
      this.look(animal, pose, dt)
    }
    animal.instance.advance(animal.pending)
    animal.pending = 0
    animal.blink -= dt
    if (animal.blink < -BLINK_SECONDS) {
      animal.blink = 2 + ((pose.seed + animal.turn * 7 + Math.round(animal.x * 13)) % 40) / 10
    }
    if (pose.cue === "sleep" || animal.blink < 0) {
      // The runtime writes every joint anew each time, so this shuts the eyes for one pose.
      for (const eye of animal.eyes) {
        eye.matrix.multiply(EYELIDS)
        eye.matrixWorldNeedsUpdate = true
      }
    }
  }

  private remove(id: number) {
    const animal = this.animals.get(id)
    if (animal) {
      animal.instance.dispose()
      this.animals.delete(id)
      this.instancesChanged = true
      this.disposed += 1
    }
  }

  instances(): ImportedCharacterInstance[] {
    return [...this.animals.values()].map((animal) => animal.instance)
  }

  get state(): ParkAnimalsState {
    const lod = { near: 0, far: 0, hidden: 0, still: 0 }
    const clips: Record<number, AnimalClip> = {}
    const cues: Record<number, AnimalCue> = {}
    const characters: Record<number, string> = {}
    const scales: Record<number, number> = {}
    const speeds: Record<number, number> = {}
    for (const [id, animal] of this.animals) {
      characters[id] = animal.character
      lod[animal.lod] += 1
      clips[id] = animal.clip
      cues[id] = animal.cue
      scales[id] = animal.scale
      speeds[id] = animal.speed
    }
    return {
      instances: this.animals.size,
      clips,
      cues,
      characters,
      scales,
      speeds,
      lod,
      created: this.created,
      disposed: this.disposed,
    }
  }

  /** Disposes every instance, then the mount's character assets. */
  dispose() {
    // Deleting the visited entry while iterating a Map is safe.
    for (const id of this.animals.keys()) {
      this.remove(id)
    }
    this.kit.dispose()
  }
}
