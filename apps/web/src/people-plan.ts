import type {
  Animal,
  CareJobCategory,
  Concession,
  FenceSide,
  Guest,
  Janitor,
  Keeper,
  Point,
  Snapshot,
} from "./game-types"

// What zoo-core has each guest and worker do right now, in terms the people on screen understand:
// where they belong, what they face and what they are busy with. Everything here is read from the
// snapshot; park-people.ts walks them there and picks the clips.

/** What somebody is busy with; park-people.ts has the clips of each. */
export type Act =
  | "idle"
  | "watch"
  | "puzzled"
  | "crowded"
  | "queue"
  | "served"
  | "meet"
  | "rest"
  | "use"
  | "sweep"
  | "repair"
  | "ready"
  | "feed"
  | "water"
  | "clean"
  | "inspect"
  | "pet"
  | "treat"
  | "talk"
  | "coax"
  | "sell"

export type Place =
  /** On the way: anywhere on the tile will do. */
  | { kind: "walk" }
  /** On the tile, as close as there is room to what they look at. */
  | { kind: "stand"; look: [number, number] }
  | { kind: "seat"; at: [number, number]; yaw: number }
  /** At one spot, behind a counter. */
  | { kind: "post"; at: [number, number]; yaw: number }
  /** Behind a door. */
  | { kind: "inside"; at: [number, number] }

export type PersonKind = "guest" | "keeper" | "vet" | "janitor" | "mechanic" | "vendor"

export type PersonPlan = {
  key: string
  id: number
  kind: PersonKind
  tile: Point
  place: Place
  act: Act
  /** What they carry on the way. */
  carries: "feed-bucket" | "toolbox" | null
  /** What a vendor sells. */
  sells: "food" | "drink" | null
  guest: Guest | null
  /** What a janitor or mechanic is on the way to work on. */
  workAt: [number, number] | null
  /** Work a janitor or mechanic has finished: zoo-core does it in the moment they arrive. */
  done: number
}

/** The step from a viewing tile into the habitat whose side it looks over. */
const INTO: Record<FenceSide, [number, number]> = {
  north: [0, 1],
  east: [-1, 0],
  south: [0, -1],
  west: [1, 0],
}

const centre = (tile: Point): [number, number] => [tile.x + 0.5, tile.y + 0.5]

/** What the park view knows about a stand or bench beyond its tile. */
export type FacilityFacing = (stand: Concession) => number

/** Seats of a bench, across it, and how far in front of its middle people sit. */
const SEATS = [-0.17, 0.17]
const SEAT_FORWARD = 0.03

function guestPlace(
  guest: Guest,
  snapshot: Snapshot,
  facing: FacilityFacing,
  seats: Map<number, number>,
): { place: Place; act: Act } {
  const standAt = (look: [number, number], act: Act) =>
    ({ place: { kind: "stand", look }, act }) as const
  if (guest.state === "viewing") {
    const habitat = snapshot.habitats.find((candidate) => candidate.id === guest.target_habitat)
    const spot = habitat?.viewing_spots.find(({ x, y }) => x === guest.x && y === guest.y)
    if (!spot) {
      return { place: { kind: "stand", look: centre(guest) }, act: "idle" }
    }
    const [dx, dz] = INTO[spot.side]
    const [x, z] = centre(guest)
    let act: Act = "watch"
    if (spot.visible_animals === 0) {
      act = "puzzled"
    } else if (spot.crowded) {
      act = "crowded"
    } else if (guest.group?.waiting_for_group) {
      act = "meet"
    }
    return standAt([x + dx, z + dz], act)
  }
  if (guest.state === "waiting_for_facility" || guest.state === "using_facility") {
    const facility = snapshot.concessions.find(({ id }) => id === guest.comfort.facility_id)
    if (!facility) {
      return standAt(centre(guest), "idle")
    }
    if (guest.state === "waiting_for_facility") {
      return standAt(centre(facility), "queue")
    }
    if (facility.comfort?.service === "bench") {
      const seat = seats.get(facility.id) ?? 0
      seats.set(facility.id, seat + 1)
      const yaw = facing(facility)
      const across = SEATS[seat % SEATS.length] ?? 0
      const [x, z] = centre(facility)
      return {
        place: {
          kind: "seat",
          at: [
            x + across * Math.cos(yaw) + SEAT_FORWARD * Math.sin(yaw),
            z - across * Math.sin(yaw) + SEAT_FORWARD * Math.cos(yaw),
          ],
          yaw,
        },
        act: "rest",
      }
    }
    if (facility.comfort?.service === "toilet") {
      return { place: { kind: "inside", at: centre(facility) }, act: "idle" }
    }
    return standAt(centre(facility), "served")
  }
  return { place: { kind: "walk" }, act: "idle" }
}

const CARE_ACTS: Record<CareJobCategory, Act> = {
  feeding: "feed",
  cleaning: "clean",
  inspection: "inspect",
  enrichment: "pet",
  treatment: "treat",
  talk: "talk",
}

function nearestAnimal(from: Point, animals: readonly Animal[]): Animal | null {
  let best: Animal | null = null
  let nearest = Infinity
  for (const animal of animals) {
    const distance = Math.hypot(animal.x - from.x, animal.y - from.y)
    if (distance < nearest) {
      best = animal
      nearest = distance
    }
  }
  return best
}

function keeperPlace(keeper: Keeper, snapshot: Snapshot): { place: Place; act: Act } {
  const depot = snapshot.animal_care_depot
  const habitat = snapshot.habitats.find(({ id }) => id === keeper.habitat_id)
  switch (keeper.activity) {
    case "at_depot":
      return { place: { kind: "inside", at: centre(depot) }, act: "ready" }
    case "awaiting_crew":
      return {
        place: { kind: "stand", look: habitat ? centre(habitat.service_gate) : centre(keeper) },
        act: "ready",
      }
    case "coaxing": {
      const animal = nearestAnimal(keeper, snapshot.animals)
      return {
        place: { kind: "stand", look: centre(animal ?? keeper) },
        act: "coax",
      }
    }
    case "working": {
      const job = habitat?.care_jobs.find(({ id }) => id === keeper.job_id)
      let act: Act = job ? CARE_ACTS[job.category] : "inspect"
      const residents = snapshot.animals.filter((animal) => animal.habitat_id === habitat?.id)
      const patient = residents.find((animal) => animal.id === job?.animal_id)
      const animal = patient ?? nearestAnimal(keeper, residents)
      // The first of a crew does the work, the others keep the animals busy.
      if (job && job.keeper_ids[0] !== keeper.id && act !== "talk") {
        act = "pet"
      }
      if (act === "feed" && habitat && habitat.water < 50 && keeper.id % 2 === 0) {
        act = "water"
      }
      if (act === "talk") {
        // To the guests at the nearest viewpoint, not to the animals.
        const spots = [...(habitat?.viewing_spots ?? [])].sort(
          (a, b) =>
            b.occupancy - a.occupancy ||
            Math.hypot(a.x - keeper.x, a.y - keeper.y) - Math.hypot(b.x - keeper.x, b.y - keeper.y),
        )
        return { place: { kind: "stand", look: centre(spots[0] ?? keeper) }, act }
      }
      if (habitat && (act === "feed" || act === "water")) {
        const station = habitat.feeding_station
        const look = station.x === keeper.x && station.y === keeper.y ? animal : station
        return { place: { kind: "stand", look: centre(look ?? station) }, act }
      }
      return { place: { kind: "stand", look: centre(animal ?? keeper) }, act }
    }
    case "collecting_stock":
    case "to_gate":
    case "to_care_spot":
    case "to_depot":
    case "to_loose_animal":
    case "leading":
      return { place: { kind: "walk" }, act: "idle" }
  }
}

/** Everybody in the park, as zoo-core has them. */
export function planPeople(snapshot: Snapshot, facing: FacilityFacing): PersonPlan[] {
  const plans: PersonPlan[] = []
  const seats = new Map<number, number>()
  for (const guest of snapshot.guests) {
    plans.push({
      key: `guest:${guest.id}`,
      id: guest.id,
      kind: "guest",
      tile: guest,
      ...guestPlace(guest, snapshot, facing, seats),
      carries: null,
      sells: null,
      guest,
      workAt: null,
      done: 0,
    })
  }
  const depot = snapshot.animal_care_depot
  const facilities = new Map(snapshot.concessions.map((stand) => [stand.id, stand]))
  const litterAt = (target: Janitor["target"]) => {
    const litter =
      target && "litter" in target && snapshot.litter.find(({ id }) => id === target.litter)
    return litter ? centre(litter) : null
  }
  for (const janitor of depot.janitors) {
    const facility =
      janitor.target && "facility" in janitor.target
        ? facilities.get(janitor.target.facility)
        : undefined
    plans.push({
      key: `janitor:${janitor.id}`,
      id: janitor.id,
      kind: "janitor",
      tile: janitor,
      place: janitor.target ? { kind: "walk" } : { kind: "stand", look: centre(janitor) },
      act: "ready",
      carries: null,
      sells: null,
      guest: null,
      workAt: facility ? centre(facility) : litterAt(janitor.target),
      done: janitor.tasks_completed,
    })
  }
  for (const mechanic of depot.mechanics) {
    const task = snapshot.maintenance.find(({ id }) => id === mechanic.target_maintenance_id)
    plans.push({
      key: `mechanic:${mechanic.id}`,
      id: mechanic.id,
      kind: "mechanic",
      tile: mechanic,
      place:
        mechanic.target_maintenance_id === null
          ? { kind: "stand", look: centre(mechanic) }
          : { kind: "walk" },
      act: "ready",
      carries: "toolbox",
      sells: null,
      guest: null,
      workAt: task ? centre(task) : null,
      done: mechanic.repairs_completed,
    })
  }
  for (const keeper of depot.keepers) {
    plans.push({
      key: `keeper:${keeper.id}`,
      id: keeper.id,
      kind: keeper.role,
      tile: keeper,
      ...keeperPlace(keeper, snapshot),
      carries: keeper.carrying_feed ? "feed-bucket" : null,
      sells: null,
      guest: null,
      workAt: null,
      done: 0,
    })
  }
  // Whoever sells stands behind the counter for as long as the stand is open and staffed.
  for (const stand of snapshot.concessions) {
    if (!stand.stand?.open || stand.stand.vendors === 0 || stand.service_state === "failed") {
      continue
    }
    const food = stand.kind === "food"
    const yaw = facing(stand)
    const [x, z] = centre(stand)
    const forward = food ? -0.03 : 0.06
    plans.push({
      key: `vendor:${stand.id}`,
      id: stand.id,
      kind: "vendor",
      tile: stand,
      place: {
        kind: "post",
        at: [x + Math.sin(yaw) * forward, z + Math.cos(yaw) * forward],
        yaw,
      },
      act: "sell",
      carries: null,
      sells: food ? "food" : "drink",
      guest: null,
      workAt: null,
      done: 0,
    })
  }
  return plans
}
