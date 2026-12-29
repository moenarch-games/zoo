import { Group, Matrix4, Quaternion, Vector3 } from "three"

import type { FenceSide, Point, Snapshot, Tile } from "./game-types"
import { PeopleCrowd, type ClipMoment, type HeldItem } from "./people-crowd"
import type { CastMember, ClipFacts, PeopleKit, PersonLevel, Skeleton } from "./people-kit"
import {
  planPeople,
  type Act,
  type FacilityFacing,
  type PersonKind,
  type PersonPlan,
} from "./people-plan"

// Presents zoo-core's guests and staff as `toy-people`. zoo-core says on which tile everybody is
// and what they do (people-plan.ts); this walks them there at the speed their feet show, finds each
// a free place to stand, and picks clips that fit. Everything is cosmetic and per mount: nothing
// here reaches zoo-core, and a figure never waits longer than a tile or two behind its tile.

/** Park units a metre of the kit is drawn at: the same as the animals. */
export const PERSON_SCALE = 0.32
/** Height of a grown-up in park units, for picking and level of detail. */
const PERSON_HEIGHT = 1.6 * PERSON_SCALE
/** Below this projected height the coarser figure is enough. */
const NEAR_PIXEL_HEIGHT = 44

/**
 * How far, in simulated minutes, people trail zoo-core. It turns the tile-by-tile steps into an
 * even walk, lets them slow down before they stop, and costs a tile and a half at a full walk.
 */
const TRAIL_MINUTES = 5
/** Somebody this many tiles behind, or moved this far at once, is put in place. */
const JUMP = 4
const TURN_PER_SECOND = 9
const FADE_SECONDS = 0.22
/**
 * The most strides a second before legs blur. zoo-core moves people a tile every three minutes,
 * which is a jog for legs this short at 1x; fast-forward outruns even that and feet then slide.
 */
const STRIDES_PER_SECOND = 3.2
/** Strides a second up to which grown-ups still walk; children break into a run sooner. */
const BRISK_STRIDES = 3
const CHILD_STRIDES = 1.9
/** How long finished work is shown, in simulated minutes. */
const WORK_MINUTES = 11
/** How long somebody who bought a snack still eats it, in simulated minutes. */
const SNACK_MINUTES = 60
/** People keep this far apart while they pass each other. */
const ELBOW_ROOM = 0.17
const LARGEST_SWAY = 0.16
/** How far outside the gate guests appear and vanish. */
const APPROACH_TILES = 5

/** The bench's seat (zoo-buildings' `bench-family`). */
const SEAT_HEIGHT = 0.14
/** The floor behind a stall's counter. */
const STALL_FLOOR = 0.07

/** Places to stand on a tile: four by four, a shoulder's width apart. */
const CELL_STEPS = [-0.34, -0.115, 0.115, 0.34]
const CELLS: readonly [number, number][] = CELL_STEPS.flatMap((z) =>
  CELL_STEPS.map((x): [number, number] => [x, z]),
)

const CHILDREN = ["visitor-girl", "visitor-boy", "visitor-schoolboy"]
const PARENTS = ["visitor-mum", "visitor-dad"]
const CASTS: Record<string, readonly string[]> = {
  enthusiast: ["visitor-tourist", "visitor-dad", "visitor-student", "visitor-runner"],
  stroller: [
    "visitor-grandma",
    "visitor-grandpa",
    "visitor-woman",
    "visitor-uncle",
    "visitor-teen",
    "visitor-beard",
  ],
  teacher: ["visitor-woman", "visitor-beard", "visitor-student"],
  keeper: ["keeper-woman", "keeper-man", "keeper-old"],
  vet: ["keeper-woman", "keeper-man"],
  janitor: ["janitor-man", "janitor-woman"],
  mechanic: ["mechanic-woman", "mechanic-man"],
}
/** Vets wear white over teal, so they are told from keepers. */
const VET_COLOURS: Record<string, string> = {
  top: "#f4f7f6",
  trim: "#3f8f8a",
  bottom: "#3f8f8a",
  hat: "#3f8f8a",
  hatband: "#f4f7f6",
}

/** Clips of each act; a clip named twice is twice as likely. `idle` is the person's own. */
const ACTS: Record<Act, readonly string[]> = {
  idle: ["idle", "Idle_Look"],
  watch: ["idle", "Idle_Look", "Idle_Shift", "Point", "Talk", "Laugh"],
  puzzled: ["Idle_Look", "Idle_Look", "Idle_Hips", "Shrug", "Shake_Head", "Read_Map"],
  crowded: ["Idle_Look", "Idle_Shift", "Idle_Hips", "Point", "Talk"],
  queue: ["idle", "Idle_Look", "Idle_Shift", "Talk"],
  served: ["idle"],
  meet: ["Talk", "Talk_Explain", "Read_Map", "Idle_Look", "Laugh"],
  rest: ["Sit", "Sit", "Sit_Talk"],
  use: ["Use"],
  sweep: ["Sweep"],
  repair: ["Repair", "Hammer"],
  ready: ["idle", "Idle_Look", "Idle_Hips"],
  feed: ["Feed"],
  water: ["Water"],
  clean: ["Rake", "Sweep"],
  inspect: ["Idle_Hips", "Point", "Pet", "Idle_Look"],
  pet: ["Pet", "Pet_Low"],
  treat: ["Pet_Low", "Use"],
  talk: ["Talk_Explain", "Talk", "Point"],
  coax: ["Feed"],
  sell: ["idle", "Idle_Look", "Talk", "Wave", "Use"],
}
/** What children do as well when there is something to see. */
const CHILD_WATCH = ["Cheer_Jump", "Wave", "Point", "Laugh"]
const PHOTOGRAPHERS = ["visitor-dad", "visitor-tourist", "visitor-student", "visitor-teen"]

type Step =
  | { kind: "to"; x: number; z: number }
  | { kind: "work"; act: Act; seconds: number; look: [number, number] | null }

type Playing = { name: string; facts: ClipFacts; moment: ClipMoment }

type Person = {
  key: string
  id: number
  kind: PersonKind
  cast: string
  member: CastMember
  child: boolean
  scale: number
  colours: number
  /** Where on a tile they walk. */
  lane: [number, number]
  random: () => number
  plan: PersonPlan
  x: number
  z: number
  y: number
  yaw: number
  speed: number
  sway: [number, number]
  path: Step[]
  /** The place zoo-core last put them, to notice when it changes. */
  goal: string
  cell: { tile: string; index: number } | null
  /** At the front of a viewpoint, where there is a rail to lean on. */
  front: boolean
  seated: boolean
  hidden: boolean
  leaving: boolean
  workAt: [number, number] | null
  snack: { item: "ice-cream" | "bread-roll" | "cup"; seconds: number } | null
  playing: Playing
  /** What the clip that plays was chosen for. */
  doing: string
  before: Playing | null
  fade: number
}

export type PersonPose = { key: string; x: number; z: number; y: number; working: boolean }

export type PersonView = (
  x: number,
  y: number,
  z: number,
  height: number,
) => {
  visible: boolean
  pixelHeight: number
}

export type ParkPeopleState = {
  people: number
  drawn: number
  near: number
  drawCalls: number
  /** Key → the person and clip that present them, and whether a building hides them. */
  shown: Record<
    string,
    { cast: string; clip: string; hidden: boolean; speed: number; x: number; z: number }
  >
}

/** FNV-1a over small integers: the same people look the same after every reload. */
function hash(...values: number[]) {
  let h = 2166136261
  for (const value of values) {
    h ^= value | 0
    h = Math.imul(h, 16777619)
    h ^= h >>> 13
  }
  return h >>> 0
}

function seeded(seed: number) {
  let state = seed || 1
  return () => {
    state = Math.imul(state ^ (state >>> 15), 0x2c1b3c6d)
    state = Math.imul(state ^ (state >>> 12), 0x297a2d39)
    state ^= state >>> 15
    return (state >>> 0) / 0x1_0000_0000
  }
}

const pick = <T>(list: readonly T[], value: number): T => list[value % list.length]!

function turnTowards(from: number, to: number, most: number) {
  const delta = Math.atan2(Math.sin(to - from), Math.cos(to - from))
  return from + Math.max(-most, Math.min(most, delta))
}

const OUTWARD: Record<FenceSide, [number, number]> = {
  north: [0, -1],
  south: [0, 1],
  west: [-1, 0],
  east: [1, 0],
}

const tileKey = (x: number, y: number) => `${x},${y}`

export class ParkPeople {
  /** Submitted to the shared renderer as one imported root for the whole mount. */
  readonly root = new Group()
  private readonly crowd: PeopleCrowd
  private readonly people = new Map<string, Person>()
  private readonly cells = new Map<string, (string | null)[]>()
  private readonly sockets = new Map<string, Matrix4>()
  private snapshot: Snapshot | null = null
  private near = 0
  private drawn = 0

  constructor(private readonly kit: PeopleKit) {
    this.root.name = "park-people"
    this.crowd = new PeopleCrowd(this.root, kit.material)
  }

  // --- Following zoo-core -------------------------------------------------------------------

  /**
   * Takes over a new snapshot. While the park runs, people walk to their new places; paused, an
   * edit put them there. `minuteSeconds` is how long a simulated minute lasts on screen.
   */
  follow(
    snapshot: Snapshot,
    view: { facing: FacilityFacing; gate: FenceSide; paused: boolean; minuteSeconds: number },
  ) {
    if (this.snapshot === snapshot) {
      return
    }
    const first = this.snapshot === null
    this.snapshot = snapshot
    const seen = new Set<string>()
    for (const plan of planPeople(snapshot, view.facing)) {
      seen.add(plan.key)
      const known = this.people.get(plan.key)
      const person = known ?? this.welcome(plan)
      if (!known) {
        this.people.set(plan.key, person)
        this.settle(person, plan, snapshot)
        if (!first && !view.paused && plan.guest?.state === "arriving") {
          this.approach(person, snapshot, view.gate)
        }
        continue
      }
      this.direct(person, plan, snapshot, view)
    }
    for (const person of this.people.values()) {
      if (!seen.has(person.key) && !person.leaving) {
        this.depart(person, snapshot, view)
      }
    }
  }

  private welcome(plan: PersonPlan): Person {
    const cast = this.castFor(plan)
    const member = this.kit.manifest.people[cast]
    if (!member) {
      throw new Error(`toy-people: ${cast} was not staged`)
    }
    const seed = hash(plan.id, plan.kind.length, plan.kind.charCodeAt(0))
    const random = seeded(seed)
    const group = plan.guest?.group
    const place = group ? group.members.indexOf(plan.id) : 0
    // A group walks side by side, the next pair behind.
    const lane: [number, number] = group
      ? [
          ((hash(group.id, 1) % 100) / 100 - 0.5) * 0.24 + (place % 2 === 0 ? -0.1 : 0.1),
          ((hash(group.id, 2) % 100) / 100 - 0.5) * 0.24 + (Math.floor(place / 2) % 3) * 0.14 - 0.1,
        ]
      : [(random() - 0.5) * 0.5, (random() - 0.5) * 0.5]
    const name = member.idle
    const facts = this.facts(member.skeleton, name)
    return {
      key: plan.key,
      id: plan.id,
      kind: plan.kind,
      cast,
      member,
      child: member.skeleton === "child",
      scale: PERSON_SCALE * member.scale * (0.96 + random() * 0.08),
      colours: this.crowd.colours.take(this.coloursFor(plan, member, random)),
      lane,
      random,
      plan,
      x: plan.tile.x + 0.5 + lane[0],
      z: plan.tile.y + 0.5 + lane[1],
      y: 0,
      yaw: random() * Math.PI * 2,
      speed: 0,
      sway: [0, 0],
      path: [],
      goal: "",
      cell: null,
      front: false,
      seated: false,
      hidden: false,
      leaving: false,
      workAt: null,
      snack: null,
      playing: {
        name,
        facts,
        moment: { clip: this.kit.poses[member.skeleton].clips.get(name)!, phase: random() },
      },
      doing: "",
      before: null,
      fade: 0,
    }
  }

  private castFor(plan: PersonPlan): string {
    const roll = hash(plan.id, 77)
    if (plan.sells) {
      return plan.sells === "food" ? "vendor-man" : "vendor-woman"
    }
    if (!plan.guest) {
      return pick(CASTS[plan.kind]!, plan.id)
    }
    const { group } = plan.guest
    if (!group) {
      return pick(CASTS.stroller!, roll)
    }
    const place = Math.max(0, group.members.indexOf(plan.id))
    switch (group.profile) {
      case "family": {
        const lead = hash(group.id, 5) % 4
        if (place === 0) {
          return PARENTS[lead % 2]!
        }
        if (place === 1) {
          // The other parent, and now and then a grandparent instead.
          return lead < 3 ? PARENTS[1 - (lead % 2)]! : pick(CASTS.stroller!, lead + place)
        }
        return pick(CHILDREN, hash(group.id, 6) + place)
      }
      case "school":
        return place === 0 ? pick(CASTS.teacher!, group.id) : pick(CHILDREN, plan.id)
      case "enthusiast":
        return pick(CASTS.enthusiast!, hash(group.id, 7) + place)
      case "stroller":
        return pick(CASTS.stroller!, hash(group.id, 8) + place)
    }
  }

  private coloursFor(
    plan: PersonPlan,
    member: CastMember,
    random: () => number,
  ): ReadonlyMap<number, string> {
    const { palette, slots } = this.kit.manifest
    const own = member.colours
    const chosen: Record<string, string> = {}
    // Families look alike.
    const family = plan.guest?.group ? hash(plan.guest.group.id, 3) : hash(plan.id, 3)
    chosen.skin = pick(palette.skin!, family)
    if (own.hands === own.skin) {
      chosen.hands = chosen.skin
    }
    const elder = plan.guest !== null && member.walk === "Walk_Old"
    if (!elder && own.hair) {
      // The palette ends with grey and white.
      const hair = palette.hair!.slice(0, -2)
      chosen.hair = pick(hair, family + (random() < 0.3 ? 1 : 0))
    }
    if (plan.guest) {
      for (const slot of ["top", "bottom", "shoes", "bag", "hat"]) {
        if (own[slot]) {
          chosen[slot] = pick(palette[slot]!, Math.floor(random() * 997))
        }
      }
      if (own.trim) {
        chosen.trim = own.trim === own.top ? chosen.top! : pick(palette.trim!, plan.id)
      }
      if (own.over && own.over === own.bottom) {
        chosen.over = chosen.bottom!
      }
    } else if (plan.kind === "vet") {
      for (const [slot, colour] of Object.entries(VET_COLOURS)) {
        if (own[slot]) {
          chosen[slot] = colour
        }
      }
    }
    return new Map(Object.entries(chosen).map(([slot, colour]) => [slots.indexOf(slot), colour]))
  }

  private facts(skeleton: Skeleton, name: string): ClipFacts {
    const facts = this.kit.manifest.skeletons[skeleton].clips[name]
    if (!facts) {
      throw new Error(`toy-people: ${skeleton} has no ${name}`)
    }
    return facts
  }

  // --- Places -------------------------------------------------------------------------------

  private static goalOf({ tile, place }: PersonPlan) {
    switch (place.kind) {
      case "walk":
        return `walk:${tile.x},${tile.y}`
      case "stand":
        return `stand:${tile.x},${tile.y}:${place.look.join()}`
      case "seat":
      case "post":
      case "inside":
        return `${place.kind}:${place.at.join()}`
    }
  }

  private tile(snapshot: Snapshot, x: number, y: number): Tile | undefined {
    return x < 0 || y < 0 || x >= snapshot.width || y >= snapshot.height
      ? undefined
      : snapshot.tiles[y * snapshot.width + x]
  }

  private open(snapshot: Snapshot, x: number, y: number) {
    const tile = this.tile(snapshot, x, y)
    return tile?.kind === "entrance" || (tile?.kind === "path" && tile.access === "public")
  }

  private leaveCell(person: Person) {
    if (person.cell) {
      const cells = this.cells.get(person.cell.tile)
      if (cells?.[person.cell.index] === person.key) {
        cells[person.cell.index] = null
      }
      person.cell = null
    }
  }

  /**
   * A free place to stand near `look`. When zoo-core has more people on a tile than fit, they
   * spread along the path beside it, as a crowd at a fence does.
   */
  private takeCell(
    person: Person,
    tile: Point,
    look: [number, number],
    snapshot: Snapshot,
  ): [number, number] {
    const dx = look[0] - (tile.x + 0.5)
    const dz = look[1] - (tile.y + 0.5)
    const length = Math.hypot(dx, dz)
    const towards: [number, number] = length > 0 ? [dx / length, dz / length] : [0, 0]
    const along: [number, number] = [Math.round(towards[1]), Math.round(-towards[0])]
    const neighbours: Point[] = [tile]
    if (this.open(snapshot, tile.x, tile.y) && length > 0) {
      for (const reach of [1, -1, 2, -2]) {
        const beside = { x: tile.x + along[0] * reach, y: tile.y + along[1] * reach }
        if (
          this.open(snapshot, beside.x, beside.y) &&
          (Math.abs(reach) === 1 ||
            this.open(snapshot, tile.x + along[0] * (reach / 2), tile.y + along[1] * (reach / 2)))
        ) {
          neighbours.push(beside)
        }
      }
    }
    let best: { tile: string; index: number; score: number; x: number; z: number } | null = null
    for (const [far, place] of neighbours.entries()) {
      const key = tileKey(place.x, place.y)
      let cells = this.cells.get(key)
      if (!cells) {
        cells = CELLS.map(() => null)
        this.cells.set(key, cells)
      }
      for (const [index, [cx, cz]] of CELLS.entries()) {
        if (cells[index] !== null) {
          continue
        }
        const x = place.x + 0.5 + cx
        const z = place.y + 0.5 + cz
        const forward = cx * towards[0] + cz * towards[1]
        const beside = Math.abs(cx * along[0] + cz * along[1])
        // Nobody to look at: anywhere near their lane is good.
        const score =
          length > 0
            ? -forward * 2.2 + beside * 0.8 + far * 0.5 + (hash(person.id, index) % 100) / 700
            : Math.hypot(cx - person.lane[0], cz - person.lane[1])
        if (!best || score < best.score) {
          best = { tile: key, index, score, x, z }
        }
      }
    }
    if (!best) {
      // Everything is full: squeeze in.
      person.front = false
      return [
        tile.x + 0.5 + (person.random() - 0.5) * 0.7,
        tile.y + 0.5 + (person.random() - 0.5) * 0.7,
      ]
    }
    this.cells.get(best.tile)![best.index] = person.key
    person.cell = { tile: best.tile, index: best.index }
    const [cx, cz] = CELLS[best.index]!
    person.front = cx * towards[0] + cz * towards[1] > 0.3
    return [best.x + (person.random() - 0.5) * 0.05, best.z + (person.random() - 0.5) * 0.05]
  }

  /** The steps from where they are to where the plan has them on its tile. */
  private finalSteps(person: Person, plan: PersonPlan, snapshot: Snapshot): Step[] {
    const { place, tile } = plan
    const [cx, cz] = [tile.x + 0.5, tile.y + 0.5]
    switch (place.kind) {
      case "walk":
        return [{ kind: "to", x: cx + person.lane[0], z: cz + person.lane[1] }]
      case "stand": {
        const [x, z] = this.takeCell(person, tile, place.look, snapshot)
        return [{ kind: "to", x, z }]
      }
      case "seat": {
        const [x, z] = place.at
        const front = 0.24
        return [
          { kind: "to", x: x + Math.sin(place.yaw) * front, z: z + Math.cos(place.yaw) * front },
          { kind: "to", x, z },
        ]
      }
      case "post":
        return [{ kind: "to", x: place.at[0], z: place.at[1] }]
      case "inside": {
        const [x, z] = place.at
        const away = Math.hypot(cx - x, cz - z) || 1
        // The door is on the side they come from.
        return [{ kind: "to", x: x + ((cx - x) / away) * 0.3, z: z + ((cz - z) / away) * 0.3 }]
      }
    }
  }

  /** Puts somebody where the plan has them, at once. */
  private settle(person: Person, plan: PersonPlan, snapshot: Snapshot) {
    this.leaveCell(person)
    person.plan = plan
    person.goal = ParkPeople.goalOf(plan)
    const last = this.finalSteps(person, plan, snapshot).at(-1)
    if (last?.kind === "to") {
      person.x = last.x
      person.z = last.z
    }
    person.path = []
    person.speed = 0
    person.hidden = plan.place.kind === "inside"
    person.seated = false
    person.workAt = plan.workAt
    const facing = this.facing(person)
    if (facing !== null) {
      person.yaw = facing
    }
  }

  private direct(
    person: Person,
    plan: PersonPlan,
    snapshot: Snapshot,
    { paused, minuteSeconds }: { paused: boolean; minuteSeconds: number },
  ) {
    const before = person.plan
    const goal = ParkPeople.goalOf(plan)
    const steps = Math.abs(plan.tile.x - before.tile.x) + Math.abs(plan.tile.y - before.tile.y)
    if (steps > JUMP || (paused && goal !== person.goal)) {
      this.settle(person, plan, snapshot)
      return
    }
    // A sale just ended: they have something to eat or drink.
    if (before.act === "served" && plan.act !== "served") {
      const stand = snapshot.concessions.find(({ id }) => id === before.guest?.comfort.facility_id)
      if (stand?.stand) {
        const food = person.id % 2 === 0 ? "ice-cream" : "bread-roll"
        person.snack = {
          item: stand.kind === "food" ? food : "cup",
          seconds: SNACK_MINUTES * minuteSeconds,
        }
      }
    }
    person.plan = plan
    if (goal !== person.goal) {
      person.goal = goal
      this.leaveCell(person)
      if (person.seated && person.path.length === 0) {
        const { yaw } = person
        person.path.push({
          kind: "to",
          x: person.x + Math.sin(yaw) * 0.24,
          z: person.z + Math.cos(yaw) * 0.24,
        })
      }
      if (steps > 0) {
        person.path.push(...this.between(person, before.tile, plan.tile, snapshot))
      }
      person.path.push(...this.finalSteps(person, plan, snapshot))
    }
    if (plan.done > before.done) {
      // zoo-core finishes such work in the minute they arrive; here it takes a moment.
      person.path.push({
        kind: "work",
        act: person.kind === "mechanic" ? "repair" : "sweep",
        seconds: WORK_MINUTES * minuteSeconds,
        look: person.workAt,
      })
    }
    person.workAt = plan.workAt ?? person.workAt
  }

  /** The tiles passed since the last snapshot when zoo-core moved somebody more than one. */
  private between(person: Person, from: Point, to: Point, snapshot: Snapshot): Step[] {
    if (from.x === to.x || from.y === to.y) {
      return []
    }
    const walkable = (x: number, y: number) => this.tile(snapshot, x, y)?.kind === "path"
    const corner = walkable(from.x, to.y) ? { x: from.x, y: to.y } : { x: to.x, y: from.y }
    return [{ kind: "to", x: corner.x + 0.5 + person.lane[0], z: corner.y + 0.5 + person.lane[1] }]
  }

  private outside(person: Person, snapshot: Snapshot, gate: FenceSide, tiles: number): Step {
    const [ox, oz] = OUTWARD[gate]
    return {
      kind: "to",
      x: snapshot.entrance.x + 0.5 + ox * tiles + (oz === 0 ? 0 : person.lane[0]),
      z: snapshot.entrance.y + 0.5 + oz * tiles + (ox === 0 ? 0 : person.lane[1]),
    }
  }

  /** New guests come up the road. */
  private approach(person: Person, snapshot: Snapshot, gate: FenceSide) {
    const goal: Step = { kind: "to", x: person.x, z: person.z }
    const start = this.outside(person, snapshot, gate, 2.4 + person.random() * 0.8)
    if (start.kind === "to") {
      person.x = start.x
      person.z = start.z
      person.path = [goal]
    }
  }

  /** Guests who went out of the gate are seen off down the road; anybody else is gone at once. */
  private depart(
    person: Person,
    snapshot: Snapshot,
    { gate, paused }: { gate: FenceSide; paused: boolean },
  ) {
    this.leaveCell(person)
    const { tile, guest } = person.plan
    const { entrance } = snapshot
    const atGate = Math.abs(tile.x - entrance.x) + Math.abs(tile.y - entrance.y) <= 1
    if (paused || guest?.state !== "walking_to_exit" || !atGate) {
      this.remove(person)
      return
    }
    person.leaving = true
    person.path.push(
      this.outside(person, snapshot, gate, 1),
      this.outside(person, snapshot, gate, APPROACH_TILES),
    )
  }

  private remove(person: Person) {
    this.leaveCell(person)
    this.crowd.colours.give(person.colours)
    this.people.delete(person.key)
  }

  // --- A frame ------------------------------------------------------------------------------

  /** Moves everybody on by `dt` seconds and hands the renderer their figures. */
  update(
    dt: number,
    { minuteSeconds, still, view }: { minuteSeconds: number; still: boolean; view: PersonView },
  ) {
    for (const person of this.people.values()) {
      this.walk(person, dt, TRAIL_MINUTES * minuteSeconds)
      if (person.leaving && person.path.length === 0) {
        this.remove(person)
      }
    }
    if (dt > 0) {
      this.makeRoom(dt)
    }
    this.crowd.begin()
    this.near = 0
    this.drawn = 0
    for (const person of this.people.values()) {
      if (dt > 0) {
        this.act(person, dt, still)
      }
      if (!person.hidden) {
        this.draw(person, still, view)
      }
    }
    this.crowd.commit()
  }

  private walk(person: Person, dt: number, trail: number) {
    const [next] = person.path
    if (person.snack) {
      person.snack.seconds -= dt
      if (person.snack.seconds <= 0) {
        person.snack = null
      }
    }
    if (!next || next.kind === "work") {
      person.speed = 0
      if (next) {
        next.seconds -= dt
        if (next.seconds <= 0 || person.path.length > 3) {
          person.path.shift()
        }
      } else if (person.plan.place.kind === "inside" && !person.leaving) {
        person.hidden = true
      }
      const facing = this.facing(person)
      if (facing !== null) {
        person.yaw = turnTowards(person.yaw, facing, TURN_PER_SECOND * 0.6 * dt)
      }
      return
    }
    if (dt === 0) {
      return
    }
    person.hidden = false
    let left = 0
    let from = { x: person.x, z: person.z }
    for (const step of person.path) {
      if (step.kind === "work") {
        break
      }
      left += Math.hypot(step.x - from.x, step.z - from.z)
      from = step
    }
    const { member } = person
    const stroll = this.facts(member.skeleton, member.walk).speed * person.scale
    const wanted = Math.max(stroll * 1.35, left / trail)
    person.speed += (wanted - person.speed) * (1 - Math.exp(-dt * 5))
    let step = person.speed * dt
    while (step > 0) {
      const [target, after] = person.path
      if (target?.kind !== "to") {
        break
      }
      const dx = target.x - person.x
      const dz = target.z - person.z
      const distance = Math.hypot(dx, dz)
      if (distance > 0.001) {
        person.yaw = turnTowards(person.yaw, Math.atan2(dx, dz), TURN_PER_SECOND * dt)
      }
      // Cut the corner a little rather than turn on the spot.
      if (distance <= step || (distance < 0.2 && after?.kind === "to")) {
        if (distance <= step) {
          person.x = target.x
          person.z = target.z
        }
        person.path.shift()
        step -= Math.min(step, distance)
        continue
      }
      person.x += (dx / distance) * step
      person.z += (dz / distance) * step
      break
    }
  }

  /** People who pass each other step aside. */
  private makeRoom(dt: number) {
    const grid = new Map<number, Person[]>()
    const keyOf = (gx: number, gz: number) => (gx + 1024) * 4096 + gz + 1024
    const at = (person: Person) =>
      keyOf(Math.floor(person.x / ELBOW_ROOM), Math.floor(person.z / ELBOW_ROOM))
    for (const person of this.people.values()) {
      if (!person.hidden) {
        const key = at(person)
        const cell = grid.get(key)
        if (cell) {
          cell.push(person)
        } else {
          grid.set(key, [person])
        }
      }
    }
    const ease = 1 - Math.exp(-dt * 6)
    for (const person of this.people.values()) {
      let pushX = 0
      let pushZ = 0
      if (person.speed > 0 && !person.hidden) {
        const gx = Math.floor(person.x / ELBOW_ROOM)
        const gz = Math.floor(person.z / ELBOW_ROOM)
        for (let ox = -1; ox <= 1; ox += 1) {
          for (let oz = -1; oz <= 1; oz += 1) {
            for (const other of grid.get(keyOf(gx + ox, gz + oz)) ?? []) {
              if (other === person) {
                continue
              }
              const dx = person.x - other.x
              const dz = person.z - other.z
              const distance = Math.hypot(dx, dz)
              if (distance >= ELBOW_ROOM) {
                continue
              }
              const share = other.speed > 0 ? 0.5 : 1
              const push = (ELBOW_ROOM - distance) * share
              // Exactly on top of each other: the ids say who goes where.
              const angle = distance > 0.01 ? Math.atan2(dx, dz) : (person.id - other.id) * 1.7
              pushX += Math.sin(angle) * push
              pushZ += Math.cos(angle) * push
            }
          }
        }
        const size = Math.hypot(pushX, pushZ)
        if (size > LARGEST_SWAY) {
          pushX *= LARGEST_SWAY / size
          pushZ *= LARGEST_SWAY / size
        }
      }
      person.sway[0] += (pushX - person.sway[0]) * ease
      person.sway[1] += (pushZ - person.sway[1]) * ease
    }
  }

  private facing(person: Person): number | null {
    const [step] = person.path
    const { place } = person.plan
    let look: [number, number] | null = null
    if (step?.kind === "work") {
      look = step.look
    } else if (place.kind === "seat" || place.kind === "post") {
      return place.yaw
    } else if (place.kind === "stand") {
      look = place.look
    }
    if (!look || Math.hypot(look[0] - person.x, look[1] - person.z) < 0.25) {
      return null
    }
    return Math.atan2(look[0] - person.x, look[1] - person.z)
  }

  // --- Clips --------------------------------------------------------------------------------

  private act(person: Person, dt: number, still: boolean) {
    const { playing } = person
    const walking = person.path[0]?.kind === "to"
    const sitting = person.plan.place.kind === "seat" && person.path.length === 0
    if (walking) {
      this.stride(person, dt)
      person.seated = false
    } else {
      const { seconds, loop } = playing.facts
      playing.moment.phase += dt / seconds
      const ended = playing.moment.phase >= 1
      if (ended) {
        playing.moment.phase = loop ? playing.moment.phase % 1 : 1
      }
      const moving = playing.facts.speed > 0
      if (sitting && !person.seated) {
        person.seated = true
        this.play(person, "Sit_Down")
      } else if (ended || moving || this.busyWith(person) !== person.doing) {
        // One clip after the other while they do the same; at once when that changes.
        person.doing = this.busyWith(person)
        this.play(person, this.choose(person))
      }
    }
    let lift = person.plan.place.kind === "post" ? STALL_FLOOR : 0
    if (sitting) {
      lift = SEAT_HEIGHT - this.facts(person.member.skeleton, "Sit").seat * person.scale
    }
    person.y += (lift - person.y) * (1 - Math.exp(-dt * 9))
    if (person.before) {
      const { before } = person
      person.fade = still ? 0 : person.fade - dt / FADE_SECONDS
      before.moment.phase = Math.min(1, before.moment.phase + dt / before.facts.seconds)
      if (person.fade <= 0) {
        person.before = null
      }
    }
  }

  private current(person: Person): Act {
    const [step] = person.path
    return step?.kind === "work" ? step.act : person.plan.act
  }

  /** The clips somebody may play now. */
  private repertoire(person: Person): string[] {
    const act = this.current(person)
    const clips = [...ACTS[act]]
    if (act === "rest") {
      return person.snack ? [person.snack.item === "cup" ? "Drink_Sit" : "Eat_Sit"] : clips
    }
    if (person.snack && (act === "watch" || act === "meet" || act === "crowded")) {
      return [person.snack.item === "cup" ? "Drink" : "Eat"]
    }
    if (act === "crowded" && person.front && PHOTOGRAPHERS.includes(person.cast)) {
      clips.push("Take_Photo")
    }
    if (act === "watch") {
      if (person.front) {
        clips.push("Idle_Rail", "Idle_Rail")
      }
      if (person.child) {
        clips.push(...CHILD_WATCH)
      } else if (PHOTOGRAPHERS.includes(person.cast)) {
        clips.push("Take_Photo", "Take_Photo")
      }
      if ((person.plan.guest?.happiness ?? 0) >= 80) {
        clips.push("Clap", "Wave")
      }
    }
    return clips
  }

  private resolve(person: Person, clip: string) {
    return clip === "idle" ? person.member.idle : clip
  }

  /** What decides the clips they may play; a change ends the one under way. */
  private busyWith(person: Person) {
    const [step] = person.path
    const act = step?.kind === "work" ? step.act : person.plan.act
    return person.snack ? `${act}+${person.snack.item}` : act
  }

  private choose(person: Person): string {
    const { clips } = this.kit.manifest.skeletons[person.member.skeleton]
    const known = this.repertoire(person)
      .map((clip) => this.resolve(person, clip))
      .filter((clip) => clips[clip])
    return known[Math.floor(person.random() * known.length)] ?? person.member.idle
  }

  private play(person: Person, name: string, phase = 0) {
    if (person.playing.name === name) {
      if (person.playing.moment.phase >= 1) {
        person.playing.moment.phase = 0
      }
      return
    }
    const { skeleton } = person.member
    person.before = person.playing
    person.fade = 1
    person.playing = {
      name,
      facts: this.facts(skeleton, name),
      moment: { clip: this.kit.poses[skeleton].clips.get(name)!, phase },
    }
  }

  /** The gait for the speed they move at, played as fast as their feet need it. */
  private stride(person: Person, dt: number) {
    const { skeleton, walk } = person.member
    const strides = (gait: string) => {
      const { speed, seconds } = this.facts(skeleton, gait)
      return person.speed / (speed * person.scale * seconds)
    }
    // The first gait that keeps up. The one they are in may hurry a little more, so nobody
    // changes back and forth; Walk_Old is a shuffle that only suits the last steps.
    const slow = walk === "Walk_Old" ? "Walk_Casual" : walk
    const most = person.child ? CHILD_STRIDES : BRISK_STRIDES
    const gaits: [string, number][] = [
      [slow, person.child ? CHILD_STRIDES : 1.5],
      ["Walk_Brisk", most],
      ["Jog", person.child ? 0 : STRIDES_PER_SECOND],
    ]
    const name =
      gaits.find(
        ([gait, limit]) => strides(gait) <= limit * (gait === person.playing.name ? 1.12 : 1),
      )?.[0] ?? "Run"
    if (name !== person.playing.name) {
      const { facts, moment } = person.playing
      this.play(person, name, facts.speed > 0 ? moment.phase : person.random())
    }
    const { moment } = person.playing
    moment.phase = (moment.phase + dt * Math.min(STRIDES_PER_SECOND, strides(name))) % 1
  }

  // --- Drawing ------------------------------------------------------------------------------

  private socket(skeleton: Skeleton, name: string): { joint: string | null; offset: Matrix4 } {
    const socket = this.kit.manifest.skeletons[skeleton].sockets[name]
    if (!socket) {
      return { joint: null, offset: new Matrix4() }
    }
    const key = `${skeleton}:${name}`
    let offset = this.sockets.get(key)
    if (!offset) {
      offset = new Matrix4().compose(
        new Vector3(...socket.translation),
        new Quaternion(...socket.rotation),
        new Vector3().setScalar(socket.scale),
      )
      this.sockets.set(key, offset)
    }
    return { joint: socket.joint, offset }
  }

  private holding(person: Person): HeldItem[] {
    const { playing, member, plan, snack } = person
    const held = playing.facts.props.map(({ item, socket }) => ({
      item: snack && /^(Eat|Drink)/.test(playing.name) ? snack.item : item,
      socket,
      upright: false,
    }))
    if (held.length === 0 && plan.carries && !this.busy(person)) {
      held.push({ item: plan.carries, socket: "hand_r.hang", upright: true })
    }
    return held.map(({ item, socket, upright }) => ({
      item,
      geometry: this.kit.items.get(item)!,
      upright,
      ...this.socket(member.skeleton, socket),
    }))
  }

  private busy(person: Person) {
    return person.path[0]?.kind === "work"
  }

  private draw(person: Person, still: boolean, view: PersonView) {
    const x = person.x + person.sway[0]
    const z = person.z + person.sway[1]
    const { visible, pixelHeight } = view(x, person.y, z, PERSON_HEIGHT)
    if (!visible) {
      return
    }
    const level: PersonLevel = pixelHeight >= NEAR_PIXEL_HEIGHT ? "lod1" : "lod2"
    this.drawn += 1
    if (level === "lod1") {
      this.near += 1
    }
    const { playing, before, member } = person
    const hold = (moment: ClipMoment): ClipMoment => (still ? { ...moment, phase: 0 } : moment)
    this.crowd.add(
      {
        model: `${person.cast}/${level}`,
        geometry: this.kit.figures.get(person.cast)![level],
        poses: this.kit.poses[member.skeleton],
        x,
        y: person.y,
        z,
        yaw: person.yaw,
        scale: person.scale,
        now: hold(playing.moment),
        before: before ? hold(before.moment) : null,
        fade: person.fade,
        colours: person.colours,
      },
      this.holding(person),
    )
  }

  // --- What the rest of the view asks -------------------------------------------------------

  /** Where somebody is presented, or null while a building hides them. */
  pose(key: string): PersonPose | null {
    const person = this.people.get(key)
    return person && !person.hidden
      ? {
          key,
          x: person.x + person.sway[0],
          z: person.z + person.sway[1],
          y: person.y,
          working: /^(Sweep|Rake|Feed)$/.test(person.playing.name),
        }
      : null
  }

  get drawCalls() {
    return this.crowd.drawCalls
  }

  get state(): ParkPeopleState {
    return {
      people: this.people.size,
      drawn: this.drawn,
      near: this.near,
      drawCalls: this.crowd.drawCalls,
      shown: Object.fromEntries(
        [...this.people.values()].map((person) => [
          person.key,
          {
            cast: person.cast,
            clip: person.playing.name,
            hidden: person.hidden,
            speed: person.speed,
            x: person.x,
            z: person.z,
          },
        ]),
      ),
    }
  }

  dispose() {
    this.crowd.dispose()
    this.kit.dispose()
    this.people.clear()
  }
}
