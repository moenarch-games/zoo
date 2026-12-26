import type { RendererSceneNode } from "@moritzbrantner/three-d-renderer"
import { staticGlbSceneNodes } from "@moritzbrantner/three-d-renderer/static-glb"

import type {
  Animal,
  ConstructionPreview,
  Decoration,
  FenceSegment,
  FenceSide,
  FenceType,
  GateEvaluation,
  Guest,
  Habitat,
  HabitatObject,
  OverlayView,
  Parcel,
  PlacementEvaluation,
  Point,
  Snapshot,
  SpeciesKey,
  Surface,
  Tile,
  Tool,
  WorkZoneEvaluation,
  ZoneBounds,
} from "./game-types"
import { STAGE_SIZE, stageArt } from "./life-stage"
import { OVERLAY_COLORS } from "./overlay-colors"
import type { SceneryKit } from "./scenery-kit"
import { SCENERY_PIECES, type SceneryPiece } from "./scenery-manifest"
import type { TerrainMaterial } from "./terrain-manifest"
import { NO_ZONE_COLOR, zoneColor } from "./zone-colors"

// Zoo scene composition: maps authoritative zoo-core state onto shared 3d-lab renderer nodes.
// World convention (shared with zoo-scene): park tile (x, y) covers [x, x + 1] × [y, y + 1] on
// the y = 0 ground plane, +y is up. This module owns art direction only; it makes no rule
// decisions and performs no camera or projection math.

export type Vec3 = [number, number, number]
type Hex = `#${string}`
type Quat = [number, number, number, number]
type Triangle = [Vec3, Vec3, Vec3]

type MeshGeometry = Extract<RendererSceneNode["geometry"], { kind: "mesh" }>

export type SceneOverlay = {
  tool: Tool
  hoveredTile: Point | null
  ghostTiles: Point[]
  /** The fence outline being drawn: grid corners in drawing order (#95). */
  outline: Point[]
  placement: PlacementEvaluation | null
  /** Rust's plan for the path stroke, facility or demolition under the pointer (#92). */
  construction: ConstructionPreview | null
  selectedHabitatId: number | null
  selectedGuestId: number | null
  selectedAnimalId: number | null
  selectedDepot: boolean
  /** Rust's evaluation of the fence segment under the pointer while moving a gate. */
  gatePreview: GateEvaluation | null
  /** Work zones are drawn only while the Zones tool is active or a zone is selected. */
  zonesVisible: boolean
  selectedZoneId: number | null
  /** Rust's evaluation of the zone being drawn, resized, or moved. */
  zonePreview: WorkZoneEvaluation | null
  /** The active management overlay (#94), graded by zoo-core. */
  management: OverlayView | null
  /** Purchasable parcels (#99); unbought land is always marked, and the Land tool colours
   * every parcel by its zoo-core status and highlights the selection. */
  land: { parcels: Parcel[]; selected: string[]; active: boolean } | null
  /** The non-binding expansion plan (#99): the tiles of each Rust-evaluated item. */
  plan: { key: string; tiles: Point[]; ok: boolean }[]
  /** Decorations picked with the Decorate tool (#100), outlined in the scene. */
  selectedDecorationIds: number[]
  /** The rectangle being dragged with the Decorate tool, for selection or blueprint capture. */
  decorateArea: { a: Point; b: Point } | null
  /** The decoration the next tap would place, while zoo-core accepts it there. */
  decorateGhost: DecorationPose | null
}

/** What is drawn of a decoration: its piece, tile, cosmetic offset and rotation. */
export type DecorationPose = Pick<
  Decoration,
  "asset" | "x" | "y" | "offset_x" | "offset_y" | "rotation"
>

/** Resolves the presented (smoothed) ground position for a moving actor. */
export type ActorResolver = (key: string, x: number, z: number) => [number, number]

export type SceneFrameInput = {
  snapshot: Snapshot
  overlay: SceneOverlay
  timeSeconds: number
  animate: boolean
  resolveActor: ActorResolver
  /** The same for an animal, which walks from tile to tile at an even speed (walk-glide.ts). */
  resolveAnimal: (animal: Animal, x: number, z: number) => [number, number]
  /**
   * Full-size height in metres of each loaded `zoo-animals` character, keyed by its character
   * name (#112, `stageArt`). Null when the characters failed to load: the animals then
   * fall back to the readable low-poly figures.
   */
  animalHeights: ReadonlyMap<string, number> | null
}

/** The uniform park scale of the `zoo-animals` characters (metres → park units). */
export const ANIMAL_SCALE = 0.32

/** The clip zoo-core's animal state selects (#112); clip timing never feeds back. */
export type AnimalClip = "idle" | "walk" | "feed" | "rest"

/** One animal presented by an imported `zoo-animals` character. */
export type AnimalPose = {
  id: number
  /** The `zoo-animals` character that draws its species and life stage (life-stage.ts). */
  character: string
  x: number
  z: number
  lift: number
  /** Yaw (about +y, 0 facing +z) of the animal's presented travel; null keeps its last facing. */
  heading: number | null
  clip: AnimalClip
  /** Below 1 for a young animal without its own model: a smaller adult stands in (#110). */
  scale: number
  /** Cosmetic seed: desynchronizes clip phases between animals. */
  seed: number
}

/**
 * zoo-core's activity → clip (#107): an animal walks for as long as it is presented `travelling`,
 * so never on the spot while its first tile is due; an eating or drinking one feeds, one resting
 * in a shelter or unwell (zoo-core rests it in place until treated, #109) lies down, and every
 * other animal stands idle. The clip only presents zoo-core's activity.
 */
export function animalClip(animal: Animal, travelling: boolean): AnimalClip {
  if (travelling) {
    return "walk"
  }
  if (animal.activity === "eating" || animal.activity === "drinking") {
    return "feed"
  }
  if (animal.activity === "sheltering" || animal.health.status === "unwell") {
    return "rest"
  }
  return "idle"
}

/** Screen-pickable anchors for entities that do not map 1:1 to a clicked ground tile. */
export type PickAnchor =
  | { kind: "guest"; id: number; point: Vec3; radius: number }
  | { kind: "animal"; id: number; habitatId: number; point: Vec3; radius: number }
  | { kind: "concession"; id: number; tile: Point; point: Vec3; radius: number }
  | { kind: "depot"; point: Vec3; radius: number }

/** A presented actor position, the cue input for cosmetic effects (#86). */
export type Presence = {
  key: string
  kind: "keeper" | "guest" | "animal"
  x: number
  z: number
  /** Keepers only: zoo-core reports the keeper doing care work in a habitat. */
  working: boolean
}

export type SceneFrame = {
  nodes: RendererSceneNode[]
  anchors: PickAnchor[]
  presence: Presence[]
  /** Animals drawn as imported characters; empty while the fallback figures are in use. */
  animals: AnimalPose[]
}

const IDENTITY: Quat = [0, 0, 0, 1]

function yawQuaternion(yaw: number): Quat {
  return [0, Math.sin(yaw / 2), 0, Math.cos(yaw / 2)]
}

function multiplyQuaternion(a: Quat, b: Quat): Quat {
  return [
    a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
    a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
    a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
    a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
  ]
}

function axisQuaternion(axis: "x" | "z", angle: number): Quat {
  const s = Math.sin(angle / 2)
  return axis === "x" ? [s, 0, 0, Math.cos(angle / 2)] : [0, 0, s, Math.cos(angle / 2)]
}

/** Deterministic hash → [0, 1) used for decorative variation. */
function hash(...values: number[]) {
  let h = 2166136261
  for (const value of values) {
    h ^= Math.floor(value * 997) | 0
    h = Math.imul(h, 16777619)
    h ^= h >>> 13
  }
  return ((h >>> 0) % 100_000) / 100_000
}

function shade(color: Hex, amount: number): Hex {
  const value = Number.parseInt(color.slice(1), 16)
  const channel = (shift: number) => {
    const c = (value >> shift) & 0xff
    const next = amount >= 0 ? c + (255 - c) * amount : c * (1 + amount)
    return Math.max(0, Math.min(255, Math.round(next)))
  }
  const rgb = (channel(16) << 16) | (channel(8) << 8) | channel(0)
  return `#${rgb.toString(16).padStart(6, "0")}`
}

// ---------------------------------------------------------------------------------------------
// Faceted meshes. Each triangle owns its vertices so computed normals stay flat (low-poly look).

function facetedMesh(resourceKey: string, triangles: Triangle[]): MeshGeometry {
  const center = triangles
    .flat()
    .reduce<Vec3>((sum, p) => [sum[0] + p[0], sum[1] + p[1], sum[2] + p[2]], [0, 0, 0])
    .map((value) => value / (triangles.length * 3)) as Vec3
  const positions: Vec3[] = []
  const indices: number[] = []
  for (const [a, b, c] of triangles) {
    const ab: Vec3 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
    const ac: Vec3 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]]
    const normal: Vec3 = [
      ab[1] * ac[2] - ab[2] * ac[1],
      ab[2] * ac[0] - ab[0] * ac[2],
      ab[0] * ac[1] - ab[1] * ac[0],
    ]
    const outward: Vec3 = [
      (a[0] + b[0] + c[0]) / 3 - center[0],
      (a[1] + b[1] + c[1]) / 3 - center[1],
      (a[2] + b[2] + c[2]) / 3 - center[2],
    ]
    const facesOut = normal[0] * outward[0] + normal[1] * outward[1] + normal[2] * outward[2] >= 0
    const base = positions.length
    positions.push(a, ...(facesOut ? [b, c] : [c, b]))
    indices.push(base, base + 1, base + 2)
  }
  return { kind: "mesh", resourceKey, positions, indices }
}

/** Gable roof prism: 1 × 1 footprint centered on the origin, ridge along X, height 1. */
const GABLE_ROOF = facetedMesh("zoo:gable-roof:v1", [
  [
    [-0.5, 0, -0.5],
    [0.5, 0, -0.5],
    [0.5, 1, 0],
  ],
  [
    [-0.5, 0, -0.5],
    [0.5, 1, 0],
    [-0.5, 1, 0],
  ],
  [
    [-0.5, 0, 0.5],
    [0.5, 1, 0],
    [0.5, 0, 0.5],
  ],
  [
    [-0.5, 0, 0.5],
    [-0.5, 1, 0],
    [0.5, 1, 0],
  ],
  [
    [-0.5, 0, -0.5],
    [-0.5, 1, 0],
    [-0.5, 0, 0.5],
  ],
  [
    [0.5, 0, -0.5],
    [0.5, 0, 0.5],
    [0.5, 1, 0],
  ],
  [
    [-0.5, 0, -0.5],
    [-0.5, 0, 0.5],
    [0.5, 0, 0.5],
  ],
  [
    [-0.5, 0, -0.5],
    [0.5, 0, 0.5],
    [0.5, 0, -0.5],
  ],
])

// ---------------------------------------------------------------------------------------------
// Node helpers

type PartOptions = { opacity?: number; rotation?: Quat; scale?: Vec3 }

function node(
  id: string,
  translation: Vec3,
  geometry: RendererSceneNode["geometry"],
  color: Hex,
  options: PartOptions = {},
): RendererSceneNode {
  const transform: { translation: Vec3; rotationQuaternion?: Quat; scale?: Vec3 } = { translation }
  if (options.rotation && options.rotation !== IDENTITY) {
    transform.rotationQuaternion = options.rotation
  }
  if (options.scale) {
    transform.scale = options.scale
  }
  const result: RendererSceneNode = { id, transform, geometry, color }
  if (options.opacity !== undefined && options.opacity < 1) {
    result.opacity = options.opacity
  }
  return result
}

const boxGeometry = (size: Vec3) => ({ kind: "box", size }) as const
const cylinderGeometry = (radius: number, height: number) =>
  ({ kind: "cylinder", radius, height }) as const
const sphereGeometry = (radius: number) => ({ kind: "sphere", radius }) as const

/** Places parts in a model-local frame (x right, y up, z forward) at a ground origin and yaw. */
function model(prefix: string, origin: { x: number; z: number }, yaw = 0, lift = 0) {
  const rotation = yaw === 0 ? IDENTITY : yawQuaternion(yaw)
  const cosine = Math.cos(yaw)
  const sine = Math.sin(yaw)
  const at = ([x, y, z]: Vec3): Vec3 => [
    origin.x + x * cosine + z * sine,
    y + lift,
    origin.z - x * sine + z * cosine,
  ]
  const localRotation = (extra?: Quat) => (extra ? multiplyQuaternion(rotation, extra) : rotation)
  return {
    at,
    box: (part: string, local: Vec3, size: Vec3, color: Hex, options: PartOptions = {}) =>
      node(`${prefix}:${part}`, at(local), boxGeometry(size), color, {
        ...options,
        rotation: localRotation(options.rotation),
      }),
    cylinder: (
      part: string,
      local: Vec3,
      radius: number,
      height: number,
      color: Hex,
      options: PartOptions = {},
    ) =>
      node(`${prefix}:${part}`, at(local), cylinderGeometry(radius, height), color, {
        ...options,
        rotation: localRotation(options.rotation),
      }),
    sphere: (part: string, local: Vec3, radius: number, color: Hex, options: PartOptions = {}) =>
      node(`${prefix}:${part}`, at(local), sphereGeometry(radius), color, {
        ...options,
        rotation: localRotation(options.rotation),
      }),
    mesh: (
      part: string,
      geometry: MeshGeometry,
      local: Vec3,
      scale: Vec3,
      color: Hex,
      options: PartOptions = {},
    ) =>
      node(`${prefix}:${part}`, at(local), geometry, color, {
        ...options,
        scale,
        rotation: localRotation(options.rotation),
      }),
    /** An asset-tooling `zoo-scenery` piece in this frame (#190), facing the model's front. */
    piece: (kit: SceneryKit, piece: SceneryPiece, part: string, local: Vec3 = [0, 0, 0]) =>
      staticGlbSceneNodes(kit.pieces[piece], {
        id: `${prefix}:${part}`,
        transform: { translation: at(local), rotationQuaternion: rotation },
      }),
  }
}

function blobShadow(id: string, x: number, z: number, radius: number, opacity = 0.22, lift = 0) {
  return node(id, [x, 0.012 + lift, z], cylinderGeometry(radius, 0.01), "#1f3b24", { opacity })
}

// ---------------------------------------------------------------------------------------------
// Palette

const GRASS_A: Hex = "#7fbb5a"
const GRASS_B: Hex = "#78b456"
const OUTER_GRASS: Hex = "#6aa650"
const SOIL: Hex = "#8a6a45"
const PATH: Hex = "#dcc59a"
const STAFF_PATH: Hex = "#9a9d93"
const PATH_EDGE: Hex = "#c2a979"
const ENTRANCE_PLAZA: Hex = "#d4b98a"
const WATER: Hex = "#4f8fb8"

const HABITAT_GROUND: Record<SpeciesKey, Hex> = {
  empty: "#a58f62",
  capybara: "#7aa75a",
  flamingo: "#9cc7a6",
  zebra: "#d8c27e",
  giraffe: "#d3b06f",
  elephant: "#c9a46e",
  penguin: "#dfeaf0",
  tiger: "#8fae5c",
}

// ---------------------------------------------------------------------------------------------
// Habitat environment (#97): zoo-core's terrain cells and furnishings, drawn as they are. The
// renderer never invents water, shelter or height; it only colours and lifts what Rust holds.

/** Visual lift of one elevation step, in world units (tiles are 1 wide). */
const ELEVATION_STEP = 0.2

const SURFACE_COLOR: Record<Surface, Hex> = {
  grass: "#7aa75a",
  sand: "#dcc48c",
  shallow_water: "#79c0d8",
  deep_water: "#3c7fae",
}

type Cell = { surface: Surface; height: number }

const cellKey = (x: number, y: number) => `${x},${y}`

/** Every non-default habitat cell in the park, keyed by tile. */
function environmentCells(snapshot: Snapshot): Map<string, Cell> {
  const cells = new Map<string, Cell>()
  for (const habitat of snapshot.habitats) {
    for (const cell of habitat.environment.terrain) {
      cells.set(cellKey(cell.x, cell.y), { surface: cell.surface, height: cell.height })
    }
  }
  return cells
}

function surfaceColor(surface: Surface, x: number, y: number): Hex {
  const base = SURFACE_COLOR[surface]
  return hash(x, y, 13) > 0.5 ? base : shade(base, -0.04)
}

/** How high an actor or object stands on a tile: raised land lifts it, water lowers it. */
function standingLift(cells: Map<string, Cell>, x: number, y: number): number {
  const cell = cells.get(cellKey(Math.floor(x), Math.floor(y)))
  if (!cell) {
    return 0
  }
  if (cell.surface === "shallow_water") {
    return -0.02
  }
  return cell.height * ELEVATION_STEP
}

function habitatObjectNodes(
  prefix: string,
  object: HabitatObject,
  lift: number,
): RendererSceneNode[] {
  const m = model(
    `${prefix}:object:${object.id}`,
    { x: object.x + 0.5, z: object.y + 0.5 },
    Math.PI,
    lift,
  )
  if (object.role === "shelter") {
    const s = object.key === "large_shelter" ? 1.25 : 1
    return [
      m.box("back", [0, 0.3 * s, 0.18 * s], [0.72 * s, 0.6 * s, 0.08], "#8d6a45"),
      m.box("left", [-0.32 * s, 0.3 * s, 0], [0.08, 0.6 * s, 0.44 * s], "#8d6a45"),
      m.box("right", [0.32 * s, 0.3 * s, 0], [0.08, 0.6 * s, 0.44 * s], "#8d6a45"),
      m.mesh("roof", GABLE_ROOF, [0, 0.6 * s, 0], [0.86 * s, 0.26 * s, 0.6 * s], "#6c7a4a"),
    ]
  }
  if (object.key === "log_pile") {
    return [
      m.box("log-a", [0, 0.06, -0.1], [0.62, 0.12, 0.12], "#7a5536"),
      m.box("log-b", [0, 0.06, 0.06], [0.58, 0.12, 0.12], "#86603d"),
      m.box("log-c", [0, 0.17, -0.02], [0.54, 0.11, 0.11], "#6f4d30"),
    ]
  }
  return [
    m.sphere("boulder", [0, 0.2, 0], 0.26, "#9a958a", { scale: [1.2, 0.8, 1] }),
    m.sphere("pebble", [0.24, 0.07, 0.16], 0.09, "#86817a"),
  ]
}

// ---------------------------------------------------------------------------------------------
// Terrain

function tileColor(tile: Tile, habitatSpecies: Map<number, SpeciesKey | null>): Hex {
  switch (tile.kind) {
    case "path":
      // Staff-only service routes read as grey service tarmac beside the sandy public paths.
      return tile.access === "staff" ? STAFF_PATH : PATH
    case "entrance":
      return ENTRANCE_PLAZA
    case "concession":
      return PATH_EDGE
    case "habitat": {
      const species =
        tile.habitat_id === null ? null : (habitatSpecies.get(tile.habitat_id) ?? null)
      const base = HABITAT_GROUND[species ?? "empty"]
      if (!base) {
        throw new Error(`Unsupported habitat presentation: ${species}`)
      }
      return hash(tile.x, tile.y, 7) > 0.5 ? base : shade(base, -0.04)
    }
    case "water":
      return hash(tile.x, tile.y, 11) > 0.5 ? WATER : shade(WATER, 0.05)
    case "grass":
      return (tile.x + tile.y) % 2 === 0 ? GRASS_A : GRASS_B
  }
}

/** One tile's ground box, and the ground material it wears when it is textured (#205). */
type GroundTile = { height: number; top: number; color: Hex; material: TerrainMaterial | null }

/** Where ground boxes stand; the plateau's soil hides everything below. */
const GROUND_BASE = -0.06

/** The ground of every tile as zoo-core holds it: kind, habitat surface and height step. */
function groundTiles(snapshot: Snapshot): (tile: Tile) => GroundTile {
  // A mixed habitat (#108) takes the ground of its first resident species.
  const habitatSpecies = new Map(snapshot.habitats.map((h) => [h.id, h.species[0] ?? null]))
  const cells = environmentCells(snapshot)
  return (tile) => {
    const raised = tile.kind === "path" || tile.kind === "entrance" || tile.kind === "concession"
    // Water sits a little lower than grass, paths and stands a little higher.
    const sunken = tile.kind === "water"
    let height = 0.06
    if (raised) {
      height = 0.08
    } else if (sunken) {
      height = 0.045
    }
    let color = tileColor(tile, habitatSpecies)
    let material: TerrainMaterial | null = null
    if (tile.kind === "habitat") {
      // Habitat terrain (#97) is exactly zoo-core's cells: surface colour and height steps. A
      // missing cell is level grass.
      const cell = cells.get(cellKey(tile.x, tile.y)) ?? { surface: "grass", height: 0 }
      color = cell.surface === "grass" ? color : surfaceColor(cell.surface, tile.x, tile.y)
      if (cell.surface === "shallow_water") {
        height = 0.04
      } else if (cell.surface === "deep_water") {
        height = 0.02
      } else {
        height = 0.06 + cell.height * ELEVATION_STEP
        material = cell.surface
      }
    }
    return { height, top: GROUND_BASE + height + (raised ? 0.01 : 0), color, material }
  }
}

/** One textured ground face: corners counter-clockwise seen from outside, in park units. */
export type TerrainQuad = {
  material: TerrainMaterial
  color: Hex
  normal: Vec3
  corners: [Vec3, Vec3, Vec3, Vec3]
}

/**
 * The textured faces of the habitats' land (#205): grass and sand tops where zoo-core's cells say
 * so, and bare earth on every side that stands above its neighbour. Water stays flat color.
 */
export function habitatTerrainQuads(snapshot: Snapshot): TerrainQuad[] {
  snapshot = presentationSnapshot(snapshot)
  const ground = groundTiles(snapshot)
  const quads: TerrainQuad[] = []
  for (const tile of snapshot.tiles) {
    const { material, color, top } = ground(tile)
    if (!material) {
      continue
    }
    const { x, y } = tile
    quads.push({
      material,
      color,
      normal: [0, 1, 0],
      corners: [
        [x, top, y + 1],
        [x + 1, top, y + 1],
        [x + 1, top, y],
        [x, top, y],
      ],
    })
    for (const [side, dx, dy] of PARK_SIDES) {
      const neighbour = tileAt(snapshot, x + dx, y + dy)
      const bottom = neighbour ? ground(neighbour).top : GROUND_BASE
      if (bottom >= top) {
        continue
      }
      const [from, to] = SIDE_EDGES[side]
      quads.push({
        material: "dirt",
        color: SOIL,
        normal: [dx, 0, dy],
        corners: [
          [x + from[0], bottom, y + from[1]],
          [x + to[0], bottom, y + to[1]],
          [x + to[0], top, y + to[1]],
          [x + from[0], top, y + from[1]],
        ],
      })
    }
  }
  return quads
}

/** Each tile side's edge from left to right, seen from outside the tile. */
const SIDE_EDGES: Record<
  FenceSide,
  readonly [readonly [number, number], readonly [number, number]]
> = {
  north: [
    [1, 0],
    [0, 0],
  ],
  east: [
    [1, 1],
    [1, 0],
  ],
  south: [
    [0, 1],
    [1, 1],
  ],
  west: [
    [0, 0],
    [0, 1],
  ],
}

function terrainNodes(snapshot: Snapshot): RendererSceneNode[] {
  const nodes: RendererSceneNode[] = []
  const span = Math.max(snapshot.width, snapshot.height)
  const cx = snapshot.width / 2
  const cz = snapshot.height / 2

  // Surrounding meadow sits slightly below the park plateau; the plateau's soil edge is visible.
  nodes.push(
    node("world:meadow", [cx, -0.16, cz], boxGeometry([span * 7, 0.2, span * 7]), OUTER_GRASS),
    node(
      "world:plateau",
      // Its top stays below the lowest ground, deep habitat water, so the soil never covers it.
      [cx, -0.1, cz],
      boxGeometry([snapshot.width + 0.08, 0.1, snapshot.height + 0.08]),
      SOIL,
    ),
  )

  const ground = groundTiles(snapshot)
  for (const tile of snapshot.tiles) {
    const { height, top, color, material } = ground(tile)
    const box = node(
      `tile:${tile.x}:${tile.y}`,
      [tile.x + 0.5, top - height / 2, tile.y + 0.5],
      boxGeometry([1, height, 1]),
      color,
    )
    // The textured habitat ground (#205) draws these tiles; their boxes stay in the scene as
    // undrawn records of zoo-core's layout.
    nodes.push(material ? { ...box, visible: false } : box)
  }

  // Approach road leading from the gate out into the world.
  const side = entranceSide(snapshot)
  const outward = sideNormal(side)
  const along = side === "west" || side === "east" ? "x" : "z"
  for (let step = 1; step <= Math.ceil(span * 1.8); step += 1) {
    const x = snapshot.entrance.x + 0.5 + outward.x * step
    const z = snapshot.entrance.y + 0.5 + outward.z * step
    nodes.push(
      node(
        `world:approach:${step}`,
        [x, -0.045, z],
        boxGeometry(along === "x" ? [1, 0.03, 1.4] : [1.4, 0.03, 1]),
        step % 2 === 0 ? PATH : shade(PATH, -0.03),
      ),
    )
  }
  return nodes
}

// ---------------------------------------------------------------------------------------------
// Pond rims (#190): asset-tooling rim stones along every water edge that meets land inside the
// park, corner stones where two such edges meet, and a few seeded reed clumps at the margins.
// They only dress the water zoo-core already holds (park water tiles and habitat water cells);
// the extents, and the #86 splash cue that reads them, are unchanged.

/** Share of marginal water tiles that get a reed clump, and the park-wide cap. */
const REED_DENSITY = 0.3
const REED_CAP = 24

const PARK_SIDES: readonly (readonly [FenceSide, number, number])[] = [
  ["north", 0, -1],
  ["east", 1, 0],
  ["south", 0, 1],
  ["west", -1, 0],
]

function pondNodes(snapshot: Snapshot, kit: SceneryKit): RendererSceneNode[] {
  const cells = environmentCells(snapshot)
  const isWater = (x: number, y: number) => {
    const cell = cells.get(cellKey(x, y))
    if (cell) {
      return cell.surface === "shallow_water" || cell.surface === "deep_water"
    }
    return tileAt(snapshot, x, y)?.kind === "water"
  }
  const nodes: RendererSceneNode[] = []
  let reeds = 0
  for (const tile of snapshot.tiles) {
    if (!isWater(tile.x, tile.y)) {
      continue
    }
    const shore = PARK_SIDES.filter(
      ([, dx, dy]) =>
        tileAt(snapshot, tile.x + dx, tile.y + dy) !== undefined &&
        !isWater(tile.x + dx, tile.y + dy),
    )
    for (const [side, dx, dy] of shore) {
      const [start, end] = fenceEndpoints(tile.x, tile.y, side)
      const lift = standingLift(cells, tile.x + dx, tile.y + dy)
      const m = model(
        `pond:${tile.x}:${tile.y}:${side}`,
        { x: (start[0] + end[0]) / 2, z: (start[2] + end[2]) / 2 },
        yawFacing(side),
        lift,
      )
      nodes.push(...m.piece(kit, "pond-edge", "rim"))
    }
    // An outer corner: two shore sides that meet (north+east, east+south, ...).
    for (const [index, [side, dx, dy]] of PARK_SIDES.entries()) {
      const [next, nx, ny] = PARK_SIDES[(index + 1) % PARK_SIDES.length]!
      if (!shore.some(([s]) => s === side) || !shore.some(([s]) => s === next)) {
        continue
      }
      const m = model(
        `pond:${tile.x}:${tile.y}:corner:${side}`,
        { x: tile.x + 0.5 + (dx + nx) / 2, z: tile.y + 0.5 + (dy + ny) / 2 },
        0,
        Math.max(
          standingLift(cells, tile.x + dx, tile.y + dy),
          standingLift(cells, tile.x + nx, tile.y + ny),
        ),
      )
      nodes.push(...m.piece(kit, "pond-corner", "stone"))
    }
    // Reeds grow in shallow margins, never in deep water.
    const [first] = shore
    const deep = cells.get(cellKey(tile.x, tile.y))?.surface === "deep_water"
    if (first && !deep && reeds < REED_CAP && hash(tile.x, tile.y, 41) < REED_DENSITY) {
      reeds += 1
      const [, dx, dy] = first
      const m = model(
        `pond:${tile.x}:${tile.y}:reeds`,
        { x: tile.x + 0.5 + dx * 0.28, z: tile.y + 0.5 + dy * 0.28 },
        hash(tile.x, tile.y, 42) * Math.PI * 2,
        -0.02,
      )
      nodes.push(...m.piece(kit, "pond-reeds", "reeds"))
    }
  }
  return nodes
}

// ---------------------------------------------------------------------------------------------
// Scenery outside the park: deterministic placements of asset-tooling's `zoo-scenery` trees,
// bushes and rocks (#59 S2). Each piece stands on its 1 m footprint centre, so a placement is
// just the tile point, a yaw and a uniform scale; Zoo adds a blob shadow under each one.

/** Blob-shadow radius per unit scale; every other piece sits flat enough to need none. */
const SCENERY_SHADOW: Partial<Record<SceneryPiece, number>> = {
  "tree-round": 0.45,
  "tree-pine": 0.38,
  "tree-acacia": 0.5,
  "planter-small": 0.27,
}

/** Pieces whose foliage flutters leaves when someone walks past (#86). */
const LEAFY: ReadonlySet<SceneryPiece> = new Set([
  "tree-round",
  "tree-pine",
  "tree-acacia",
  "bush-round",
])

/** Cumulative share of each piece in the near ring; the remainder are rocks. */
const NEAR_SCENERY_MIX: ReadonlyArray<readonly [number, SceneryPiece]> = [
  [0.4, "tree-round"],
  [0.7, "tree-pine"],
  [0.82, "bush-round"],
  [0.9, "grass-tuft"],
  [0.95, "rock-boulder"],
]

/** Upper bound on decorative grass tufts per habitat, whatever its size. */
const HABITAT_GRASS_CAP = 6

/** One decorative scenery placement; cosmetic only, never read by the simulation. */
type SceneryPlacement = {
  piece: SceneryPiece
  id: string
  x: number
  z: number
  scale: number
  yaw: number
}

function sceneryPiece(
  kit: SceneryKit,
  piece: SceneryPiece,
  id: string,
  x: number,
  z: number,
  scale: number,
  yaw: number,
  lift = 0,
): RendererSceneNode[] {
  const nodes = staticGlbSceneNodes(kit.pieces[piece], {
    id,
    transform: {
      translation: [x, lift, z],
      rotationQuaternion: yawQuaternion(yaw),
      scale: [scale, scale, scale],
    },
  })
  const shadow = SCENERY_SHADOW[piece]
  return shadow !== undefined
    ? [blobShadow(`${id}:shadow`, x, z, shadow * scale, 0.22, lift), ...nodes]
    : nodes
}

const placementNodes = (kit: SceneryKit, placement: SceneryPlacement) =>
  sceneryPiece(
    kit,
    placement.piece,
    placement.id,
    placement.x,
    placement.z,
    placement.scale,
    placement.yaw,
  )

function sceneryPlacements(snapshot: Snapshot): SceneryPlacement[] {
  const placements: SceneryPlacement[] = []
  const side = entranceSide(snapshot)
  const outward = sideNormal(side)
  const entrance = { x: snapshot.entrance.x + 0.5, z: snapshot.entrance.y + 0.5 }
  const reach = 9
  for (let gx = -reach; gx < snapshot.width + reach; gx += 1) {
    for (let gz = -reach; gz < snapshot.height + reach; gz += 1) {
      const inside = gx >= -1 && gz >= -1 && gx <= snapshot.width && gz <= snapshot.height
      if (inside) {
        continue
      }
      const roll = hash(gx, gz, 1)
      const edgeDistance = Math.max(-gx - 1, gx - snapshot.width, -gz - 1, gz - snapshot.height)
      const density = edgeDistance < 2 ? 0.18 : 0.34
      if (roll > density) {
        continue
      }
      const x = gx + 0.5 + (hash(gx, gz, 2) - 0.5) * 0.7
      const z = gz + 0.5 + (hash(gx, gz, 3) - 0.5) * 0.7
      // Keep the approach road and a little breathing room around it clear.
      const alongRoad = (x - entrance.x) * outward.x + (z - entrance.z) * outward.z
      const acrossRoad = Math.abs((x - entrance.x) * outward.z - (z - entrance.z) * outward.x)
      if (alongRoad > -0.5 && acrossRoad < 2.2) {
        continue
      }
      const variant = hash(gx, gz, 4)
      const scale = 0.75 + hash(gx, gz, 5) * 0.6
      const piece = NEAR_SCENERY_MIX.find(([limit]) => variant < limit)?.[1] ?? "rock-round"
      const yaw = hash(gx, gz, 6) * Math.PI * 2
      placements.push({ piece, id: `scenery:${gx}:${gz}`, x, z, scale, yaw })
    }
  }
  // Sparse outer woodland (trees only) so framings that fit a narrow viewport by width, such as
  // phones in portrait, don't show a bare meadow above and below the park.
  const farReach = 22
  for (let gx = -farReach; gx < snapshot.width + farReach; gx += 1) {
    for (let gz = -farReach; gz < snapshot.height + farReach; gz += 1) {
      const nearRing =
        gx >= -reach && gz >= -reach && gx < snapshot.width + reach && gz < snapshot.height + reach
      if (nearRing || hash(gx, gz, 11) > 0.09) {
        continue
      }
      const x = gx + 0.5 + (hash(gx, gz, 12) - 0.5) * 0.8
      const z = gz + 0.5 + (hash(gx, gz, 13) - 0.5) * 0.8
      const alongRoad = (x - entrance.x) * outward.x + (z - entrance.z) * outward.z
      const acrossRoad = Math.abs((x - entrance.x) * outward.z - (z - entrance.z) * outward.x)
      if (alongRoad > -0.5 && acrossRoad < 2.2) {
        continue
      }
      const scale = 1 + hash(gx, gz, 14) * 0.6
      const piece: SceneryPiece = hash(gx, gz, 15) < 0.5 ? "tree-round" : "tree-pine"
      const yaw = hash(gx, gz, 16) * Math.PI * 2
      placements.push({ piece, id: `scenery:far:${gx}:${gz}`, x, z, scale, yaw })
    }
  }
  return placements
}

/** Whether the habitat fills its bounding box (every pre-#95 habitat does). */
function isRectangular(habitat: Habitat): boolean {
  return habitat.tiles.length === habitat.width * habitat.height
}

/** A representative tile near the middle of the enclosure, for centred furnishing. */
function middleTile(habitat: Habitat): Point {
  return habitat.tiles[Math.floor(habitat.tiles.length / 2)] ?? habitat
}

/** The enclosure's centre: the bounding-box centre for rectangles, else a middle tile's. */
function habitatCentre(habitat: Habitat): { x: number; z: number } {
  if (isRectangular(habitat)) {
    return { x: habitat.x + habitat.width / 2, z: habitat.y + habitat.height / 2 }
  }
  const tile = middleTile(habitat)
  return { x: tile.x + 0.5, z: tile.y + 0.5 }
}

/** The habitat's real wading water (#97): one splash zone per shallow water tile. */
function habitatPonds(habitat: Habitat): { id: string; x: number; z: number; radius: number }[] {
  return habitat.environment.terrain
    .filter((cell) => cell.surface === "shallow_water")
    .map((cell) => ({
      id: `habitat:${habitat.id}:pond:${cell.x}:${cell.y}`,
      x: cell.x + 0.5,
      z: cell.y + 0.5,
      radius: 0.5,
    }))
}

/**
 * Decorative pieces inside a habitat, seeded by the habitat id and capped per habitat. They
 * keep off water and furnishings and never stand in for either.
 */
function habitatPlacements(habitat: Habitat): SceneryPlacement[] {
  const blocked = new Set([
    ...habitat.environment.terrain
      .filter((cell) => cell.surface !== "grass" || cell.height > 0)
      .map((cell) => cellKey(cell.x, cell.y)),
    ...habitat.environment.objects.map((object) => cellKey(object.x, object.y)),
  ])
  return habitatPieces(habitat).filter(
    (placement) => !blocked.has(cellKey(Math.floor(placement.x), Math.floor(placement.z))),
  )
}

function habitatPieces(habitat: Habitat): SceneryPlacement[] {
  const id = `habitat:${habitat.id}`
  const placements: SceneryPlacement[] = []
  const rectangular = isRectangular(habitat)
  const spot = (salt: number, index: number) => {
    const yaw = hash(habitat.id, index, salt + 2) * Math.PI * 2
    if (rectangular) {
      return {
        x: habitat.x + 0.4 + hash(habitat.id, index, salt) * (habitat.width - 0.8),
        z: habitat.y + 0.4 + hash(habitat.id, index, salt + 1) * (habitat.height - 0.8),
        yaw,
      }
    }
    // Any other shape: a seeded tile of the enclosure, then a seeded point inside it.
    const tiles = habitat.tiles
    const tile = tiles[Math.floor(hash(habitat.id, index, salt + 3) * tiles.length)] ?? habitat
    return {
      x: tile.x + 0.2 + hash(habitat.id, index, salt) * 0.6,
      z: tile.y + 0.2 + hash(habitat.id, index, salt + 1) * 0.6,
      yaw,
    }
  }
  // One small rock and one boulder for texture.
  const rock = spot(11, 0)
  placements.push({
    piece: "rock-round",
    id: `${id}:rock:0`,
    ...rock,
    scale: 0.6 + hash(habitat.id, 0, 13) * 0.2,
  })
  const boulder = spot(11, 1)
  placements.push({
    piece: "rock-boulder",
    id: `${id}:rock:1`,
    ...boulder,
    scale: 0.55 + hash(habitat.id, 1, 13) * 0.2,
  })
  // Grass tufts: about one per three tiles, never more than the cap.
  const tufts = Math.min(HABITAT_GRASS_CAP, Math.floor(habitat.tiles.length / 3))
  for (let index = 0; index < tufts; index += 1) {
    placements.push({
      piece: "grass-tuft",
      id: `${id}:grass:${index}`,
      ...spot(21, index),
      scale: 0.8 + hash(habitat.id, index, 24) * 0.5,
    })
  }
  if (habitat.species.some((key) => key === "giraffe" || key === "zebra" || key === "elephant")) {
    placements.push({
      piece: "tree-acacia",
      id: `${id}:acacia`,
      // The last row-major tile: the south-east corner of a rectangle.
      x: (habitat.tiles.at(-1)?.x ?? habitat.x) + 0.4,
      z: (habitat.tiles.at(-1)?.y ?? habitat.y) + 0.4,
      scale: 1,
      yaw: hash(habitat.id, 31) * Math.PI * 2,
    })
  }
  return placements
}

function sceneryNodes(snapshot: Snapshot, kit: SceneryKit): RendererSceneNode[] {
  return sceneryPlacements(snapshot).flatMap((placement) => placementNodes(kit, placement))
}

// Player-placed decorations (#100): the same zoo-scenery pieces, drawn exactly where zoo-core
// anchors them: the tile centre plus the quarter-tile cosmetic offset, turned in 45° steps
// clockwise seen from above, standing on raised habitat ground. No random variation is added.

const isSceneryPiece = (asset: string): asset is SceneryPiece =>
  (SCENERY_PIECES as readonly string[]).includes(asset)

function decorationPlacement(decoration: DecorationPose, id: string): SceneryPlacement | null {
  if (!isSceneryPiece(decoration.asset)) {
    return null
  }
  return {
    piece: decoration.asset,
    id,
    x: decoration.x + 0.5 + decoration.offset_x * 0.25,
    z: decoration.y + 0.5 + decoration.offset_y * 0.25,
    scale: 1,
    yaw: (-decoration.rotation * Math.PI) / 4,
  }
}

function decorationNodes(
  snapshot: Snapshot,
  kit: SceneryKit,
  selected: readonly number[],
): RendererSceneNode[] {
  const cells = environmentCells(snapshot)
  const chosen = new Set(selected)
  return snapshot.decorations.flatMap((decoration) => {
    const placement = decorationPlacement(decoration, `decoration:${decoration.id}`)
    if (!placement) {
      return []
    }
    const lift = standingLift(cells, decoration.x, decoration.y)
    const { piece, id, x, z, scale, yaw } = placement
    const nodes = sceneryPiece(kit, piece, id, x, z, scale, yaw, lift)
    if (chosen.has(decoration.id)) {
      nodes.push(
        node(
          `${id}:selected`,
          [decoration.x + 0.5, 0.06 + lift, decoration.y + 0.5],
          boxGeometry([0.92, 0.02, 0.92]),
          "#f6d36f",
          { opacity: 0.55 },
        ),
      )
    }
    return nodes
  })
}

/** The piece the next tap places (#252), turned and nudged as it will stand, so which way an
 * arch or a frontage faces shows before it is paid for. */
function decorateGhostNodes(
  snapshot: Snapshot,
  kit: SceneryKit,
  ghost: DecorationPose | null,
): RendererSceneNode[] {
  const placement = ghost && decorationPlacement(ghost, "overlay:decorate-ghost")
  if (!placement) {
    return []
  }
  const { piece, id, x, z, scale, yaw } = placement
  const lift = standingLift(environmentCells(snapshot), ghost.x, ghost.y)
  return sceneryPiece(kit, piece, id, x, z, scale, yaw, lift)
}

/** The Decorate tool's dragged rectangle: a translucent frame over the covered tiles. */
function decorateAreaNodes(area: SceneOverlay["decorateArea"]): RendererSceneNode[] {
  if (!area) {
    return []
  }
  const x0 = Math.min(area.a.x, area.b.x)
  const y0 = Math.min(area.a.y, area.b.y)
  const width = Math.abs(area.a.x - area.b.x) + 1
  const height = Math.abs(area.a.y - area.b.y) + 1
  return [
    node(
      "overlay:decorate-area",
      [x0 + width / 2, 0.04, y0 + height / 2],
      boxGeometry([width, 0.02, height]),
      "#9fd0f6",
      { opacity: 0.3 },
    ),
  ]
}

// ---------------------------------------------------------------------------------------------
// Service gates. A moved gate's preview is a gap framed by two coloured posts and a threshold.

function gateMarker(
  id: string,
  segment: FenceSegment,
  color: Hex,
  options: { highlighted: boolean; opacity?: number },
): RendererSceneNode[] {
  const [start, end] = fenceEndpoints(segment.x, segment.y, segment.side)
  const alongX = segment.side === "north" || segment.side === "south"
  const height = options.highlighted ? 0.85 : 0.62
  const opacity = options.opacity ?? 1
  const nodes = [start, end].map((point, index) =>
    node(
      `${id}:post:${index}`,
      [point[0], height / 2, point[2]],
      boxGeometry([0.12, height, 0.12]),
      color,
      { opacity },
    ),
  )
  const cx = (start[0] + end[0]) / 2
  const cz = (start[2] + end[2]) / 2
  nodes.push(
    node(
      `${id}:threshold`,
      [cx, 0.035, cz],
      boxGeometry(alongX ? [0.9, 0.03, 0.22] : [0.22, 0.03, 0.9]),
      color,
      { opacity: opacity * 0.85 },
    ),
  )
  if (options.highlighted) {
    nodes.push(
      node(
        `${id}:lintel`,
        [cx, height, cz],
        boxGeometry(alongX ? [1.05, 0.08, 0.1] : [0.1, 0.08, 1.05]),
        color,
        { opacity },
      ),
    )
  }
  return nodes
}

/**
 * A committed service gate: asset-tooling's keeper gate fills the fence gap (#190), facing out
 * of the habitat, over a Zoo-drawn threshold in the gate's state colour; selection adds a lintel.
 */
function serviceGateNodes(
  kit: SceneryKit,
  id: string,
  segment: FenceSegment,
  color: Hex,
  highlighted: boolean,
): RendererSceneNode[] {
  const [start, end] = fenceEndpoints(segment.x, segment.y, segment.side)
  const m = model(
    id,
    { x: (start[0] + end[0]) / 2, z: (start[2] + end[2]) / 2 },
    yawFacing(segment.side),
  )
  const nodes = [
    ...m.piece(kit, "gate-service", "gate"),
    m.box("threshold", [0, 0.035, 0], [0.9, 0.03, 0.22], color, { opacity: 0.85 }),
  ]
  if (highlighted) {
    nodes.push(m.box("lintel", [0, 0.78, 0], [1.05, 0.08, 0.1], color))
  }
  return nodes
}

function gateNodes(
  snapshot: Snapshot,
  overlay: SceneOverlay,
  kit: SceneryKit,
): RendererSceneNode[] {
  const nodes: RendererSceneNode[] = []
  for (const habitat of snapshot.habitats) {
    const gate = habitat.service_gate
    const selected = habitat.id === overlay.selectedHabitatId
    let color: Hex = selected ? "#ffb347" : "#d98a2b"
    if (!gate.reachable) {
      color = "#d0584a"
    }
    if (overlay.zonesVisible) {
      color = habitat.work_zone_id === null ? NO_ZONE_COLOR : zoneColor(habitat.work_zone_id)
      if (habitat.work_zone_id === null) {
        nodes.push(...noZoneMarker(`gate:${habitat.id}:no-zone`, gate))
      }
    }
    nodes.push(...serviceGateNodes(kit, `gate:${habitat.id}`, gate, color, selected))
    if (selected && gate.access) {
      nodes.push(
        node(
          `gate:${habitat.id}:access`,
          [gate.access.x + 0.5, 0.045, gate.access.y + 0.5],
          boxGeometry([0.9, 0.02, 0.9]),
          color,
          { opacity: 0.3 },
        ),
      )
    }
  }
  const preview = overlay.gatePreview
  if (preview?.segment) {
    nodes.push(
      ...gateMarker("gate:preview", preview.segment, preview.ok ? "#9fe07a" : "#e0604f", {
        highlighted: true,
        opacity: 0.75,
      }),
    )
  }
  return nodes
}

/** A red flag above a service gate that no work zone covers ("No zone"). */
function noZoneMarker(id: string, segment: FenceSegment): RendererSceneNode[] {
  const [start, end] = fenceEndpoints(segment.x, segment.y, segment.side)
  const cx = (start[0] + end[0]) / 2
  const cz = (start[2] + end[2]) / 2
  return [
    node(`${id}:pole`, [cx, 0.75, cz], boxGeometry([0.05, 1.5, 0.05]), "#5b4636"),
    node(`${id}:flag`, [cx, 1.38, cz], sphereGeometry(0.18), NO_ZONE_COLOR),
  ]
}

// ---------------------------------------------------------------------------------------------
// Keeper work zones: a translucent fill plus an outline per map-aligned rectangle.

function zoneRect(id: string, bounds: ZoneBounds, color: Hex, fill: number): RendererSceneNode[] {
  const { x, y, width, height } = bounds
  const cx = x + width / 2
  const cz = y + height / 2
  const edge = 0.08
  const lift = 0.06
  return [
    node(`${id}:fill`, [cx, 0.04, cz], boxGeometry([width, 0.01, height]), color, {
      opacity: fill,
    }),
    node(`${id}:n`, [cx, lift, y + edge / 2], boxGeometry([width, 0.03, edge]), color),
    node(`${id}:s`, [cx, lift, y + height - edge / 2], boxGeometry([width, 0.03, edge]), color),
    node(`${id}:w`, [x + edge / 2, lift, cz], boxGeometry([edge, 0.03, height]), color),
    node(`${id}:e`, [x + width - edge / 2, lift, cz], boxGeometry([edge, 0.03, height]), color),
  ]
}

function zoneNodes(snapshot: Snapshot, overlay: SceneOverlay): RendererSceneNode[] {
  const nodes: RendererSceneNode[] = []
  if (!overlay.zonesVisible) {
    return nodes
  }
  for (const zone of snapshot.work_zones) {
    const selected = zone.id === overlay.selectedZoneId
    nodes.push(...zoneRect(`zone:${zone.id}`, zone, zoneColor(zone.id), selected ? 0.32 : 0.18))
  }
  const preview = overlay.zonePreview
  if (preview) {
    nodes.push(...zoneRect("zone:preview", preview.bounds, preview.ok ? "#9fe07a" : "#e0604f", 0.3))
  }
  return nodes
}

// ---------------------------------------------------------------------------------------------
// Fences

/** A committed fence's look: a habitat fence's content material (#95) or the park wall. */
type FenceStyle = FenceType["material"] | "boundary"

/** One fenced tile edge, from its north or west corner to its south or east one. */
type FenceEdge = { start: Vec3; end: Vec3; style: FenceStyle }

function tileCorners(x: number, z: number): [Vec3, Vec3, Vec3, Vec3] {
  return [
    [x, 0, z],
    [x + 1, 0, z],
    [x + 1, 0, z + 1],
    [x, 0, z + 1],
  ]
}

function fenceEndpoints(x: number, z: number, side: FenceSide): [Vec3, Vec3] {
  const [northWest, northEast, southEast, southWest] = tileCorners(x, z)
  switch (side) {
    case "north":
      return [northWest, northEast]
    case "east":
      return [northEast, southEast]
    case "south":
      return [southWest, southEast]
    case "west":
      return [northWest, southWest]
  }
}

const pointKey = ([x, , z]: Vec3) => `${x}:${z}`
const edgeKey = (a: Vec3, b: Vec3) => [pointKey(a), pointKey(b)].sort().join("--")

export function entranceSide(snapshot: Snapshot): FenceSide {
  if (snapshot.entrance.y <= 0) {
    return "north"
  }
  if (snapshot.entrance.y >= snapshot.height - 1) {
    return "south"
  }
  if (snapshot.entrance.x <= 0) {
    return "west"
  }
  return "east"
}

function sideNormal(side: FenceSide) {
  switch (side) {
    case "north":
      return { x: 0, z: -1 }
    case "south":
      return { x: 0, z: 1 }
    case "west":
      return { x: -1, z: 0 }
    case "east":
      return { x: 1, z: 0 }
  }
}

/** Yaw that turns a model's local +z (its front) to face outward across `side`. */
function yawFacing(side: FenceSide) {
  switch (side) {
    case "south":
      return 0
    case "east":
      return Math.PI / 2
    case "north":
      return Math.PI
    case "west":
      return -Math.PI / 2
  }
}

/** Every committed fenced edge. Where a habitat's fence lies on the park wall, the wall wins. */
function fenceEdges(snapshot: Snapshot): FenceEdge[] {
  const edges = new Map<string, FenceEdge>()
  const push = (x: number, z: number, side: FenceSide, style: FenceStyle) => {
    const [start, end] = fenceEndpoints(x, z, side)
    const key = edgeKey(start, end)
    if (style === "boundary" || !edges.has(key)) {
      edges.set(key, { start, end, style })
    }
  }

  for (const habitat of snapshot.habitats) {
    const gate = habitat.service_gate
    for (const { x, y, side } of habitat.fence_segments) {
      // The service gate is a gap in the fence; gateNodes marks it.
      if (x !== gate.x || y !== gate.y || side !== gate.side) {
        push(x, y, side, habitat.fence.material)
      }
    }
  }

  const entrance = entranceSide(snapshot)
  const boundary = (x: number, z: number, side: FenceSide) => {
    if (side !== entrance || x !== snapshot.entrance.x || z !== snapshot.entrance.y) {
      push(x, z, side, "boundary")
    }
  }
  for (let x = 0; x < snapshot.width; x += 1) {
    boundary(x, 0, "north")
    boundary(x, snapshot.height - 1, "south")
  }
  for (let z = 0; z < snapshot.height; z += 1) {
    boundary(0, z, "west")
    boundary(snapshot.width - 1, z, "east")
  }
  return [...edges.values()]
}

/** The edges at a tile corner as port bits, in the order quarter turns (yaw +90°) take them. */
const EAST = 1
const NORTH = 2
const WEST = 4
const SOUTH = 8

/** Each junction piece's ports before any turn (asset-tooling's `piece.ports`). */
const JUNCTION_PORTS = [
  ["end", EAST],
  ["straight", EAST | WEST],
  ["corner", EAST | NORTH],
  ["tee", EAST | NORTH | WEST],
  ["cross", EAST | NORTH | WEST | SOUTH],
] as const

/** The junction piece and quarter turns whose ports are exactly `ports` (one or more edges). */
function fenceJunction(ports: number) {
  for (const [junction, base] of JUNCTION_PORTS) {
    for (let turns = 0; turns < 4; turns += 1) {
      if ((((base << turns) | (base >> (4 - turns))) & 15) === ports) {
        return { junction, turns }
      }
    }
  }
  throw new Error(`No fence junction has ports ${ports}`)
}

/**
 * Committed fences are asset-tooling's junction pieces (#258): one per tile corner and style, its
 * arms reaching half way along each fenced edge that meets there, so ends, corners, tees and
 * crosses each share one post. Where styles meet, each draws its own piece. This only presents
 * zoo-core's segments. Placement previews stay Zoo-drawn so they can carry the ok/refused colour.
 */
function fenceNodes(snapshot: Snapshot, placement: PlacementEvaluation | null, kit: SceneryKit) {
  const nodes: RendererSceneNode[] = []
  const corners = new Map<string, { x: number; z: number; style: FenceStyle; ports: number }>()
  const connect = ([x, , z]: Vec3, style: FenceStyle, port: number) => {
    const key = `${style}:${x}:${z}`
    const corner = corners.get(key) ?? { x, z, style, ports: 0 }
    corner.ports |= port
    corners.set(key, corner)
  }
  for (const { start, end, style } of fenceEdges(snapshot)) {
    const alongX = start[2] === end[2]
    connect(start, style, alongX ? EAST : SOUTH)
    connect(end, style, alongX ? WEST : NORTH)
  }
  for (const [key, { x, z, style, ports }] of corners) {
    const { junction, turns } = fenceJunction(ports)
    const m = model(`fence:${key}`, { x, z }, (turns * Math.PI) / 2)
    nodes.push(...m.piece(kit, `fence-${junction}-${style}`, junction))
  }

  const posts = new Map<string, Vec3>()
  const previewColor: Hex = placement?.ok ? "#f1d66b" : "#d0584a"
  for (const [index, { x, y, side }] of (placement?.fence_segments ?? []).entries()) {
    const [start, end] = fenceEndpoints(x, y, side)
    const rail: Vec3 = start[2] === end[2] ? [1, 0.06, 0.05] : [0.05, 0.06, 1]
    const cx = (start[0] + end[0]) / 2
    const cz = (start[2] + end[2]) / 2
    nodes.push(
      node(`fence:preview:${index}:rail-low`, [cx, 0.2, cz], boxGeometry(rail), previewColor, {
        opacity: 0.85,
      }),
      node(`fence:preview:${index}:rail-high`, [cx, 0.42, cz], boxGeometry(rail), previewColor, {
        opacity: 0.85,
      }),
    )
    for (const point of [start, end]) {
      posts.set(pointKey(point), point)
    }
  }

  for (const [key, [x, , z]] of [...posts.entries()].sort(([a], [b]) => a.localeCompare(b))) {
    nodes.push(
      node(`fence:post:${key}`, [x, 0.26, z], cylinderGeometry(0.045, 0.52), previewColor, {
        opacity: 0.85,
      }),
    )
  }

  return nodes
}

// ---------------------------------------------------------------------------------------------
// Buildings

function entranceGateNodes(snapshot: Snapshot): RendererSceneNode[] {
  const side = entranceSide(snapshot)
  const normal = sideNormal(side)
  // The gate straddles the park boundary edge of the entrance tile, front facing outward.
  const origin = {
    x: snapshot.entrance.x + 0.5 + normal.x * 0.5,
    z: snapshot.entrance.y + 0.5 + normal.z * 0.5,
  }
  const m = model("building:entrance", origin, yawFacing(side))
  const stone: Hex = "#e2d3aa"
  const trim: Hex = "#f1e8cc"
  const roof: Hex = "#b4523c"
  const nodes: RendererSceneNode[] = []

  for (const sign of [-1, 1]) {
    const s = sign < 0 ? "left" : "right"
    nodes.push(
      m.box(`pillar-${s}`, [0.62 * sign, 0.72, 0], [0.26, 1.44, 0.34], stone),
      m.box(`pillar-cap-${s}`, [0.62 * sign, 1.49, 0], [0.34, 0.08, 0.42], trim),
      m.cylinder(`flagpole-${s}`, [0.62 * sign, 1.85, 0], 0.018, 0.64, "#dcdcdc"),
      m.box(
        `flag-${s}`,
        [0.62 * sign + 0.13 * sign, 2.06, 0],
        [0.24, 0.15, 0.02],
        sign < 0 ? "#e0bf65" : "#4d9b7c",
      ),
      // Ticket booths flank the gate outside the park.
      m.box(`booth-${s}`, [1.28 * sign, 0.4, 0.58], [0.72, 0.8, 0.72], stone),
      m.mesh(`booth-roof-${s}`, GABLE_ROOF, [1.28 * sign, 0.8, 0.58], [0.9, 0.38, 0.9], roof),
      m.box(
        `booth-window-${s}`,
        [1.28 * sign - 0.36 * sign, 0.5, 0.58],
        [0.03, 0.26, 0.4],
        "#8fcbd9",
      ),
      m.box(`booth-counter-${s}`, [1.28 * sign - 0.4 * sign, 0.36, 0.58], [0.1, 0.04, 0.44], trim),
    )
  }
  nodes.push(
    m.box("lintel", [0, 1.68, 0], [1.66, 0.36, 0.2], "#2f6b58"),
    m.box("sign", [0, 1.68, 0.11], [1.2, 0.24, 0.03], "#e0bf65"),
    m.box("sign-back", [0, 1.68, -0.11], [1.2, 0.24, 0.03], "#e0bf65"),
    m.box("roof", [0, 1.92, 0], [1.8, 0.1, 0.36], roof),
  )
  // "ZOO" lettering as raised blocks on the outward face of the sign.
  const letter = (part: string, x: number, y: number, w: number, h: number, tilt = 0) =>
    m.box(
      `letter-${part}`,
      [x, 1.68 + y, 0.13],
      [w, h, 0.02],
      "#2f4a3d",
      tilt === 0 ? {} : { rotation: axisQuaternion("z", tilt) },
    )
  nodes.push(
    letter("z-top", -0.3, 0.07, 0.18, 0.035),
    letter("z-mid", -0.3, 0, 0.035, 0.2, -0.85),
    letter("z-bottom", -0.3, -0.07, 0.18, 0.035),
    ...[0, 0.3].flatMap((offset, index) => [
      letter(`o${index}-l`, offset - 0.07, 0, 0.035, 0.17),
      letter(`o${index}-r`, offset + 0.07, 0, 0.035, 0.17),
      letter(`o${index}-t`, offset, 0.07, 0.17, 0.035),
      letter(`o${index}-b`, offset, -0.07, 0.17, 0.035),
    ]),
  )
  return nodes
}

function depotNodes(snapshot: Snapshot): RendererSceneNode[] {
  const depot = snapshot.animal_care_depot
  const x = depot.x + 0.5
  const z = depot.y + 0.5
  const m = model("building:depot", { x, z })
  const nodes: RendererSceneNode[] = [
    blobShadow("building:depot:shadow", x, z, 0.62, 0.18),
    m.box("plinth", [0, 0.04, 0], [0.98, 0.08, 0.92], "#a9a68f"),
    m.box("shell", [0, 0.42, -0.02], [0.88, 0.7, 0.78], "#d1cbb2"),
    m.mesh("roof", GABLE_ROOF, [0, 0.77, -0.02], [1.0, 0.36, 0.92], "#56706c"),
    m.box("garage-door", [0, 0.32, 0.375], [0.5, 0.5, 0.03], "#42695f"),
    m.box("sign", [0, 0.68, 0.38], [0.5, 0.12, 0.03], "#e0bf65"),
    m.box("window", [0.33, 0.47, 0.375], [0.14, 0.14, 0.02], "#8fcbd9"),
    m.cylinder("vent", [-0.25, 1.05, -0.1], 0.05, 0.2, "#6f7e7b"),
  ]
  for (const [index, y] of [0.16, 0.26, 0.36, 0.46].entries()) {
    nodes.push(m.box(`slat:${index}`, [0, y, 0.393], [0.46, 0.018, 0.01], "#e8dfc2"))
  }
  // Feed crates stacked beside the depot reflect current stock.
  const crates = Math.min(depot.feed_crates, 6)
  for (let index = 0; index < crates; index += 1) {
    const column = index % 3
    const layer = Math.floor(index / 3)
    nodes.push(
      m.box(
        `crate:${index}`,
        [-0.34 + column * 0.12, 0.05 + layer * 0.1, 0.42],
        [0.1, 0.09, 0.1],
        "#b8874f",
      ),
    )
  }
  return nodes
}

function concessionNodes(snapshot: Snapshot, kit: SceneryKit): RendererSceneNode[] {
  const nodes: RendererSceneNode[] = []
  for (const stand of snapshot.concessions) {
    const x = stand.x + 0.5
    const z = stand.y + 0.5
    const yaw = facingNearestPath(snapshot, stand.x, stand.y)
    const m = model(`concession:${stand.id}`, { x, z }, yaw)
    if (stand.comfort) {
      nodes.push(
        blobShadow(`concession:${stand.id}:shadow`, x, z, 0.45, 0.14),
        ...comfortFacilityNodes(m, stand.comfort, kit),
      )
      continue
    }
    if (stand.utility) {
      nodes.push(
        blobShadow(`concession:${stand.id}:shadow`, x, z, 0.48, 0.15),
        ...utilityPlantNodes(m, stand.utility, stand.service_state),
      )
      continue
    }
    if (stand.sign) {
      nodes.push(
        blobShadow(`concession:${stand.id}:shadow`, x, z, 0.3, 0.12),
        ...educationSignNodes(m, stand.sign, kit),
      )
      continue
    }
    const accent: Hex = stand.kind === "food" ? "#e0913f" : "#4fa9c7"
    let awning: Hex = accent
    if (stand.service_state === "failed") {
      awning = "#7c4a44"
    } else if (stand.service_state === "degraded") {
      awning = shade(accent, -0.3)
    }

    nodes.push(
      blobShadow(`concession:${stand.id}:shadow`, x, z, 0.5, 0.16),
      m.box("booth", [0, 0.34, -0.06], [0.72, 0.62, 0.56], "#f2ead2"),
      m.box("service-window", [0, 0.44, 0.225], [0.5, 0.24, 0.02], "#4a3a26"),
      m.box("counter", [0, 0.3, 0.29], [0.64, 0.06, 0.14], "#caa06a"),
      m.cylinder("post-left", [-0.36, 0.52, 0.34], 0.02, 1.0, "#f2ead2"),
      m.cylinder("post-right", [0.36, 0.52, 0.34], 0.02, 1.0, "#f2ead2"),
      m.box("sign", [0, 0.86, -0.06], [0.46, 0.2, 0.06], awning),
    )
    for (const [index, stripeX] of [-0.32, -0.16, 0, 0.16, 0.32].entries()) {
      nodes.push(
        m.box(
          `awning:${index}`,
          [stripeX, 0.72, 0.18],
          [0.16, 0.05, 0.5],
          index % 2 ? "#fbf6ea" : awning,
          {
            rotation: axisQuaternion("x", 0.22),
          },
        ),
      )
    }
    if (stand.kind === "food") {
      nodes.push(
        m.cylinder("bun-bottom", [0, 1.0, -0.06], 0.1, 0.04, "#d99b4a"),
        m.cylinder("patty", [0, 1.045, -0.06], 0.095, 0.035, "#6b4b33"),
        m.sphere("bun-top", [0, 1.07, -0.06], 0.1, "#e0a653", { scale: [1, 0.5, 1] }),
      )
    } else {
      nodes.push(
        m.cylinder("cup", [0, 1.05, -0.06], 0.07, 0.17, "#fbf6ea"),
        m.cylinder("straw", [0.03, 1.18, -0.06], 0.012, 0.14, "#c9483b"),
      )
    }
    if (stand.service_state === "failed") {
      nodes.push(m.box("closed-board", [0, 0.44, 0.245], [0.52, 0.2, 0.02], "#6b4e32"))
    }
  }
  return nodes
}

/** Toilets (#101), composed from primitives like the stands, and asset-tooling's park bench
 * (#190) and bin (#252). Closed toilets and full bins show it; the state itself is zoo-core's. */
function comfortFacilityNodes(
  m: ReturnType<typeof model>,
  comfort: NonNullable<Snapshot["concessions"][number]["comfort"]>,
  kit: SceneryKit,
): RendererSceneNode[] {
  switch (comfort.service) {
    case "toilet": {
      const door: Hex = comfort.open ? "#4f7fa3" : "#7c4a44"
      const nodes = [
        m.box("block", [0, 0.38, -0.05], [0.72, 0.76, 0.56], "#e4edf1"),
        m.box("roof", [0, 0.8, -0.05], [0.8, 0.08, 0.64], "#5f8fb0"),
        m.box("door-left", [-0.17, 0.3, 0.235], [0.24, 0.5, 0.02], door),
        m.box("door-right", [0.17, 0.3, 0.235], [0.24, 0.5, 0.02], door),
        m.box("sign", [0, 0.66, 0.24], [0.26, 0.12, 0.02], "#fbfbf7"),
      ]
      if (!comfort.open) {
        nodes.push(m.box("closed-board", [0, 0.3, 0.255], [0.6, 0.12, 0.02], "#6b4e32"))
      }
      return nodes
    }
    case "bench":
      return m.piece(kit, "bench-park", "bench")
    case "bin": {
      const nodes = m.piece(kit, "bin-park", "bin", [0, 0, 0.12])
      if (comfort.fill !== null && comfort.fill >= comfort.capacity) {
        nodes.push(m.sphere("overflow", [0.02, 0.56, 0.12], 0.08, "#e8d9a8"))
      }
      return nodes
    }
  }
}

/** Water pumps and climate plants (#113), composed from primitives like the stands. A failed
 * plant goes dark and an overloaded one shows an amber lamp; the state itself is zoo-core's. */
function utilityPlantNodes(
  m: ReturnType<typeof model>,
  utility: NonNullable<Snapshot["concessions"][number]["utility"]>,
  state: Snapshot["concessions"][number]["service_state"],
): RendererSceneNode[] {
  let lamp: Hex = "#6fd38a"
  if (!utility.working) {
    lamp = "#c9483b"
  } else if (utility.overloaded || state === "degraded") {
    lamp = "#e0b03f"
  }
  const nodes =
    utility.kind === "water"
      ? [
          m.box("plinth", [0, 0.05, 0], [0.7, 0.1, 0.6], "#9aa3a6"),
          m.cylinder("tank", [-0.12, 0.38, -0.05], 0.2, 0.56, "#4f8fbf"),
          m.cylinder("tank-cap", [-0.12, 0.68, -0.05], 0.21, 0.04, "#3c6f96"),
          m.box("pump", [0.2, 0.22, 0.08], [0.2, 0.24, 0.22], "#5d6b70"),
          m.cylinder("pipe", [0.05, 0.2, 0.08], 0.035, 0.3, "#3c6f96", {
            rotation: axisQuaternion("z", Math.PI / 2),
          }),
        ]
      : [
          m.box("plinth", [0, 0.05, 0], [0.74, 0.1, 0.64], "#9aa3a6"),
          m.box("cabinet", [0, 0.36, -0.04], [0.62, 0.52, 0.5], "#d9e4ea"),
          m.cylinder("fan", [0, 0.64, -0.04], 0.2, 0.05, "#5f8fb0"),
          m.box("grille", [0, 0.36, 0.215], [0.46, 0.34, 0.02], "#7d98a8"),
        ]
  nodes.push(m.sphere("lamp", [0.26, 0.6, 0.2], 0.05, lamp))
  if (!utility.working) {
    nodes.push(m.box("out-of-order", [0, 0.2, 0.3], [0.5, 0.1, 0.02], "#6b4e32"))
  }
  return nodes
}

/** Education signs (#116): asset-tooling's framed board (#190), with a Zoo-drawn coloured badge
 * only while the sign teaches; the decision is zoo-core's. */
function educationSignNodes(
  m: ReturnType<typeof model>,
  sign: NonNullable<Snapshot["concessions"][number]["sign"]>,
  kit: SceneryKit,
): RendererSceneNode[] {
  const nodes = m.piece(kit, "sign-education", "sign")
  if (sign.status === "teaching") {
    nodes.push(m.sphere("badge", [0.16, 0.56, 0.07], 0.05, "#3f8f6b"))
  }
  return nodes
}

function facingNearestPath(snapshot: Snapshot, x: number, y: number) {
  const candidates: [FenceSide, number, number][] = [
    ["south", x, y + 1],
    ["east", x + 1, y],
    ["north", x, y - 1],
    ["west", x - 1, y],
  ]
  for (const [side, tx, ty] of candidates) {
    const tile = tileAt(snapshot, tx, ty)
    // A stand faces its public customer side, never its staff-only service back (#98).
    if (tile && ((tile.kind === "path" && tile.access === "public") || tile.kind === "entrance")) {
      return yawFacing(side)
    }
  }
  return 0
}

function tileAt(snapshot: Snapshot, x: number, y: number): Tile | undefined {
  if (x < 0 || y < 0 || x >= snapshot.width || y >= snapshot.height) {
    return undefined
  }
  const tile = snapshot.tiles[y * snapshot.width + x]
  if (tile && tile.x === x && tile.y === y) {
    return tile
  }
  return snapshot.tiles.find((candidate) => candidate.x === x && candidate.y === y)
}

// ---------------------------------------------------------------------------------------------
// Habitat furnishing

function habitatNodes(habitat: Habitat, selected: boolean, kit: SceneryKit): RendererSceneNode[] {
  const nodes: RendererSceneNode[] = []
  const id = `habitat:${habitat.id}`
  // Water trough against the north fence.
  const first = habitat.tiles[0] ?? habitat
  const trough = model(`${id}:trough`, { x: first.x + 0.55, z: first.y + 0.3 })
  nodes.push(
    trough.box("basin", [0, 0.08, 0], [0.5, 0.14, 0.22], "#7d6a52"),
    trough.box(
      "water",
      [0, 0.155, 0],
      [0.42, 0.02, 0.15],
      habitat.water > 30 ? "#5fb3d1" : "#8e8a6d",
    ),
  )

  // zoo-scenery rocks, a boulder, grass tufts and (savanna species) an acacia.
  for (const placement of habitatPlacements(habitat)) {
    nodes.push(...placementNodes(kit, placement))
  }

  // Shelters and enrichment stand exactly on their zoo-core tiles.
  const cells = new Map(
    habitat.environment.terrain.map((cell) => [cellKey(cell.x, cell.y), cell] as const),
  )
  for (const object of habitat.environment.objects) {
    nodes.push(...habitatObjectNodes(id, object, standingLift(cells, object.x, object.y)))
  }

  if (habitat.animals === 0) {
    // asset-tooling's signpost (#190) marks an empty enclosure; Zoo draws the "+" glyph on it.
    const sign = model(`${id}:vacant`, habitatCentre(habitat))
    nodes.push(
      ...sign.piece(kit, "sign-post", "post"),
      sign.box("plus-h", [0, 0.58, 0.045], [0.2, 0.05, 0.01], "#2f6b58"),
      sign.box("plus-v", [0, 0.58, 0.045], [0.05, 0.2, 0.01], "#2f6b58"),
    )
  }

  if (selected && isRectangular(habitat)) {
    const x = habitat.x + habitat.width / 2
    const z = habitat.y + habitat.height / 2
    nodes.push(
      node(
        `${id}:selection`,
        [x, 0.03, z],
        boxGeometry([habitat.width - 0.1, 0.02, habitat.height - 0.1]),
        "#f6d36f",
        {
          opacity: 0.28,
        },
      ),
    )
  } else if (selected) {
    // Any other shape highlights tile by tile.
    for (const tile of habitat.tiles) {
      nodes.push(
        node(
          `${id}:selection:${tile.x}:${tile.y}`,
          [tile.x + 0.5, 0.03, tile.y + 0.5],
          boxGeometry([1, 0.02, 1]),
          "#f6d36f",
          { opacity: 0.28 },
        ),
      )
    }
  }
  return nodes
}

// ---------------------------------------------------------------------------------------------
// Animals — imported `zoo-animals` characters (#112), posed by the park view's presenter, with
// the low-poly figures (built facing local +z) as the readable fallback when they fail to load.

type Figure = ReturnType<typeof model>

function legs(
  m: Figure,
  spreadX: number,
  spreadZ: number,
  height: number,
  radius: number,
  color: Hex,
) {
  const feet: [number, number][] = [
    [-spreadX, -spreadZ],
    [spreadX, -spreadZ],
    [-spreadX, spreadZ],
    [spreadX, spreadZ],
  ]
  return feet.map(([lx, lz], index) =>
    m.cylinder(`leg:${index}`, [lx, height / 2, lz], radius, height, color),
  )
}

const ANIMAL_SHADOW_SIZE: Partial<Record<SpeciesKey, number>> = {
  elephant: 0.4,
  giraffe: 0.3,
  tiger: 0.32,
}
const ANIMAL_PICK_HEIGHT: Partial<Record<SpeciesKey, number>> = { giraffe: 0.7, elephant: 0.45 }

function animalFigure(m: Figure, species: SpeciesKey, stride: number): RendererSceneNode[] {
  switch (species) {
    case "capybara":
      return [
        ...legs(m, 0.07, 0.09, 0.08, 0.025, "#6b4a30"),
        m.sphere("body", [0, 0.15, 0], 0.13, "#9a6b43", { scale: [0.85, 0.75, 1.3] }),
        m.box("head", [0, 0.19, 0.17], [0.12, 0.12, 0.14], "#8f623c"),
        m.box("snout", [0, 0.17, 0.25], [0.1, 0.08, 0.05], "#5b3d26"),
      ]
    case "flamingo":
      return [
        m.cylinder("leg:0", [-0.025, 0.14, 0], 0.01, 0.28, "#e07a8e"),
        m.cylinder("leg:1", [0.025, 0.14 + stride * 0.02, 0], 0.01, 0.28, "#e07a8e"),
        m.sphere("body", [0, 0.33, -0.02], 0.09, "#f29bb0", { scale: [0.8, 0.75, 1.3] }),
        m.cylinder("neck", [0, 0.45, 0.07], 0.015, 0.22, "#f29bb0", {
          rotation: axisQuaternion("x", 0.35),
        }),
        m.sphere("head", [0, 0.56, 0.11], 0.035, "#f5a8bb"),
        m.box("beak", [0, 0.55, 0.15], [0.02, 0.02, 0.05], "#2c2c2c"),
      ]
    case "zebra":
      return [
        ...legs(m, 0.07, 0.13, 0.22, 0.025, "#f4f4f0"),
        m.box("body", [0, 0.3, 0], [0.18, 0.17, 0.38], "#f4f4f0"),
        ...[-0.12, -0.04, 0.04, 0.12].map((sz, i) =>
          m.box(`stripe:${i}`, [0, 0.3, sz], [0.185, 0.175, 0.03], "#262626"),
        ),
        m.box("neck", [0, 0.4, 0.2], [0.08, 0.18, 0.08], "#f4f4f0", {
          rotation: axisQuaternion("x", 0.5),
        }),
        m.box("head", [0, 0.47, 0.28], [0.08, 0.08, 0.16], "#e9e9e4"),
        m.box("mane", [0, 0.45, 0.18], [0.03, 0.12, 0.12], "#262626", {
          rotation: axisQuaternion("x", 0.5),
        }),
      ]
    case "giraffe":
      return [
        ...legs(m, 0.07, 0.11, 0.42, 0.025, "#d9a64f"),
        m.box("body", [0, 0.5, 0], [0.18, 0.18, 0.34], "#e3b35a"),
        m.box("spot:0", [0.092, 0.52, 0.05], [0.01, 0.07, 0.07], "#9a6128"),
        m.box("spot:1", [-0.092, 0.48, -0.07], [0.01, 0.07, 0.07], "#9a6128"),
        m.cylinder("neck", [0, 0.8, 0.17], 0.035, 0.52, "#e3b35a", {
          rotation: axisQuaternion("x", 0.3),
        }),
        m.box("head", [0, 1.06, 0.26], [0.07, 0.07, 0.15], "#e3b35a"),
        m.cylinder("ossicone", [0, 1.12, 0.22], 0.01, 0.06, "#6b4a30"),
      ]
    case "elephant":
      return [
        ...legs(m, 0.12, 0.14, 0.24, 0.055, "#8c8f93"),
        m.sphere("body", [0, 0.42, 0], 0.24, "#9a9da1", { scale: [0.9, 0.85, 1.2] }),
        m.sphere("head", [0, 0.5, 0.3], 0.14, "#9a9da1"),
        m.box("ear-left", [-0.14, 0.52, 0.26], [0.03, 0.2, 0.16], "#8a8d91"),
        m.box("ear-right", [0.14, 0.52, 0.26], [0.03, 0.2, 0.16], "#8a8d91"),
        m.cylinder("trunk", [0, 0.3, 0.43], 0.035, 0.3, "#8c8f93", {
          rotation: axisQuaternion("x", 0.25 + stride * 0.1),
        }),
      ]
    case "penguin":
      return [
        m.sphere("body", [0, 0.16, 0], 0.09, "#26282c", { scale: [0.9, 1.6, 0.85] }),
        m.sphere("belly", [0, 0.15, 0.035], 0.07, "#f4f4f0", { scale: [0.85, 1.5, 0.7] }),
        m.sphere("head", [0, 0.31, 0.01], 0.055, "#26282c"),
        m.box("beak", [0, 0.31, 0.07], [0.025, 0.02, 0.04], "#f0a53a"),
        m.box("feet", [0, 0.01, 0.03], [0.1, 0.02, 0.06], "#f0a53a"),
      ]
    case "tiger":
      return [
        ...legs(m, 0.07, 0.13, 0.16, 0.03, "#d9792b"),
        m.box("body", [0, 0.24, 0], [0.17, 0.15, 0.4], "#e07f2c"),
        m.box("belly", [0, 0.17, 0], [0.13, 0.02, 0.3], "#f3e6d0"),
        ...[-0.14, -0.06, 0.02, 0.1].map((sz, i) =>
          m.box(`stripe:${i}`, [0, 0.245, sz], [0.175, 0.155, 0.025], "#22201d"),
        ),
        m.box("head", [0, 0.3, 0.25], [0.14, 0.12, 0.12], "#e07f2c"),
        m.box("muzzle", [0, 0.27, 0.32], [0.08, 0.05, 0.04], "#f3e6d0"),
        m.box("ear-left", [-0.05, 0.37, 0.24], [0.03, 0.03, 0.02], "#22201d"),
        m.box("ear-right", [0.05, 0.37, 0.24], [0.03, 0.03, 0.02], "#22201d"),
        m.cylinder("tail", [0, 0.24, -0.27], 0.015, 0.18, "#e07f2c", {
          rotation: axisQuaternion("x", -0.9 + stride * 0.15),
        }),
      ]
    default:
      throw new Error(`Unsupported animal presentation: ${species}`)
  }
}

function animalNodes(animals: Animal[], input: SceneFrameInput, presence: Presence[]) {
  const nodes: RendererSceneNode[] = []
  const anchors: PickAnchor[] = []
  const poses: AnimalPose[] = []
  const cells = environmentCells(input.snapshot)
  for (const animal of animals) {
    // A stable cosmetic offset keeps animals sharing a tile apart.
    const spot = animal.cosmetic_seed % 6
    const slotX = ((spot % 3) - 1) * 0.26
    const slotZ = ((Math.floor(spot / 3) % 2) - 0.5) * 0.3
    const goalX = animal.x + 0.5 + slotX
    const goalZ = animal.y + 0.5 + slotZ
    const [x, z] = input.resolveAnimal(animal, goalX, goalZ)
    const travelling = x !== goalX || z !== goalZ
    const lift = standingLift(cells, x, z)
    const size = (ANIMAL_SHADOW_SIZE[animal.species] ?? 0.22) * STAGE_SIZE[animal.life_stage]
    nodes.push(blobShadow(`animal:${animal.id}:shadow`, x, z, size, 0.22, lift))
    const { character, scale } = stageArt(animal.species, animal.life_stage)
    const height = input.animalHeights?.get(character)
    let pickHeight = ANIMAL_PICK_HEIGHT[animal.species] ?? 0.25
    let pickRadius = size + 0.1
    if (height !== undefined) {
      // Face the presented travel, else the tile zoo-core is walking it to.
      let heading: number | null = null
      if (Math.hypot(goalX - x, goalZ - z) > 0.03) {
        heading = Math.atan2(goalX - x, goalZ - z)
      } else if (animal.moving && animal.target) {
        const dx = animal.target.x - animal.x
        const dz = animal.target.y - animal.y
        heading = dx === 0 && dz === 0 ? null : Math.atan2(dx, dz)
      }
      poses.push({
        id: animal.id,
        character,
        x,
        z,
        lift,
        heading,
        clip: animalClip(animal, travelling),
        scale,
        seed: animal.cosmetic_seed,
      })
      pickHeight = height * ANIMAL_SCALE * scale * 0.55
      pickRadius = Math.max(pickRadius, height * ANIMAL_SCALE * scale * 0.45)
    } else {
      const phase = animal.animation_phase * 0.37 + animal.id
      const wander = input.animate ? Math.sin(input.timeSeconds * 0.35 + phase) * 0.8 : 0
      const stride = input.animate && travelling ? Math.sin(input.timeSeconds * 4 + phase) : 0
      const m = model(`animal:${animal.id}`, { x, z }, phase + wander, lift)
      nodes.push(...animalFigure(m, animal.species, stride))
    }
    if (animal.id === input.overlay.selectedAnimalId) {
      nodes.push(
        node(
          `animal:${animal.id}:ring`,
          [x, 0.02 + lift, z],
          cylinderGeometry(size + 0.08, 0.015),
          "#f6d36f",
          {
            opacity: 0.8,
          },
        ),
      )
    }
    presence.push({ key: `animal:${animal.id}`, kind: "animal", x, z, working: false })
    anchors.push({
      kind: "animal",
      id: animal.id,
      habitatId: animal.habitat_id,
      point: [x, pickHeight + lift, z],
      radius: pickRadius,
    })
  }
  return { nodes, anchors, poses }
}

// ---------------------------------------------------------------------------------------------
// People

const SHIRTS: Hex[] = [
  "#e0604f",
  "#4d8fd1",
  "#f2c14e",
  "#7cc3a5",
  "#b77fd1",
  "#f08a3e",
  "#5bb7d6",
  "#e67fa2",
]
const SKIN: Hex[] = ["#f1c9a5", "#d9a47a", "#b07a52", "#7a5237", "#e8b894"]

function person(
  id: string,
  x: number,
  z: number,
  yaw: number,
  bob: number,
  colors: { shirt: Hex; skin: Hex; legs: Hex; hat?: Hex },
) {
  const m = model(id, { x, z }, yaw, bob)
  const nodes = [
    blobShadow(`${id}:shadow`, x, z, 0.1, 0.25),
    m.cylinder("legs", [0, 0.09, 0], 0.045, 0.18, colors.legs),
    m.cylinder("torso", [0, 0.25, 0], 0.06, 0.16, colors.shirt),
    m.sphere("head", [0, 0.39, 0], 0.055, colors.skin),
  ]
  if (colors.hat) {
    nodes.push(m.cylinder("hat", [0, 0.445, 0], 0.058, 0.03, colors.hat))
  }
  return nodes
}

/** Stable per-id offset inside a tile so co-located people do not overlap. */
function jitter(id: number, salt: number) {
  return (hash(id, salt) - 0.5) * 0.56
}

function guestNodes(guests: Guest[], input: SceneFrameInput, presence: Presence[]) {
  const nodes: RendererSceneNode[] = []
  const anchors: PickAnchor[] = []
  for (const guest of guests) {
    const key = `guest:${guest.id}`
    const [x, z] = input.resolveActor(
      key,
      guest.x + 0.5 + jitter(guest.id, 1),
      guest.y + 0.5 + jitter(guest.id, 2),
    )
    const walking =
      guest.state !== "viewing" &&
      guest.state !== "waiting_for_facility" &&
      guest.state !== "using_facility"
    const bob =
      input.animate && walking ? Math.abs(Math.sin(input.timeSeconds * 9 + guest.id)) * 0.03 : 0
    const yaw = hash(guest.id, Math.floor(input.timeSeconds / 3)) * Math.PI * 2
    nodes.push(
      ...person(key, x, z, yaw, bob, {
        shirt: SHIRTS[guest.id % SHIRTS.length] ?? "#ffffff",
        skin: SKIN[(guest.id * 7) % SKIN.length] ?? "#f1c9a5",
        legs: "#3d4b63",
      }),
    )
    if (guest.id === input.overlay.selectedGuestId) {
      nodes.push(
        node(`${key}:ring`, [x, 0.02, z], cylinderGeometry(0.2, 0.015), "#f6d36f", {
          opacity: 0.8,
        }),
        node(
          `${key}:marker`,
          [x, 0.68 + Math.sin(input.timeSeconds * 3) * 0.04, z],
          sphereGeometry(0.06),
          "#f6d36f",
        ),
      )
    }
    presence.push({ key, kind: "guest", x, z, working: false })
    anchors.push({ kind: "guest", id: guest.id, point: [x, 0.25, z], radius: 0.22 })
  }
  return { nodes, anchors }
}

function staffNodes(
  snapshot: Snapshot,
  input: SceneFrameInput,
  presence: Presence[],
): RendererSceneNode[] {
  const nodes: RendererSceneNode[] = []
  for (const janitor of snapshot.animal_care_depot.janitors) {
    const key = `janitor:${janitor.id}`
    const [x, z] = input.resolveActor(
      key,
      janitor.x + 0.5 + jitter(janitor.id, 3) * 0.5,
      janitor.y + 0.5 + jitter(janitor.id, 4) * 0.5,
    )
    const yaw = hash(janitor.id, 9) * Math.PI * 2
    nodes.push(
      ...person(key, x, z, yaw, 0, {
        shirt: "#3f8f5f",
        skin: SKIN[janitor.id % SKIN.length] ?? "#f1c9a5",
        legs: "#2e5e43",
        hat: "#2e5e43",
      }),
      model(key, { x, z }, yaw).cylinder("broom", [0.09, 0.2, 0.04], 0.01, 0.4, "#a07b4f", {
        rotation: axisQuaternion("z", 0.3),
      }),
    )
  }
  for (const mechanic of snapshot.animal_care_depot.mechanics) {
    const key = `mechanic:${mechanic.id}`
    const [x, z] = input.resolveActor(
      key,
      mechanic.x + 0.5 + jitter(mechanic.id, 5) * 0.5,
      mechanic.y + 0.5 + jitter(mechanic.id, 6) * 0.5,
    )
    const yaw = hash(mechanic.id, 10) * Math.PI * 2
    nodes.push(
      ...person(key, x, z, yaw, 0, {
        shirt: "#e0873a",
        skin: SKIN[(mechanic.id + 2) % SKIN.length] ?? "#f1c9a5",
        legs: "#40506a",
        hat: "#f2c14e",
      }),
      model(key, { x, z }, yaw).box("toolbox", [0.1, 0.08, 0], [0.08, 0.06, 0.05], "#c9483b"),
    )
  }
  for (const keeper of snapshot.animal_care_depot.keepers) {
    // Keepers at the depot are inside the building; walking and working keepers are shown
    // exactly where zoo-core puts them.
    if (keeper.activity === "at_depot") {
      continue
    }
    const key = `keeper:${keeper.id}`
    const [x, z] = input.resolveActor(key, keeper.x + 0.5, keeper.y + 0.5)
    presence.push({
      key,
      kind: "keeper",
      x,
      z,
      working: keeper.activity === "working" && keeper.habitat_id !== null,
    })
    const yaw = hash(keeper.id, 11) * Math.PI * 2
    const bob =
      input.animate &&
      (keeper.activity === "collecting_stock" ||
        keeper.activity === "to_gate" ||
        keeper.activity === "to_care_spot" ||
        keeper.activity === "to_depot" ||
        keeper.activity === "to_loose_animal" ||
        keeper.activity === "leading")
        ? Math.abs(Math.sin(input.timeSeconds * 9 + keeper.id)) * 0.03
        : 0
    nodes.push(
      ...person(key, x, z, yaw, bob, {
        shirt: "#c99a3c",
        skin: SKIN[(keeper.id + 4) % SKIN.length] ?? "#f1c9a5",
        legs: "#5b4a2f",
        hat: "#8a6d3b",
      }),
      node(`${key}:marker`, [x, 0.62, z], sphereGeometry(0.05), "#ffb347"),
    )
    if (keeper.carrying_feed) {
      // The feed crate zoo-core says this keeper carries (#104).
      nodes.push(
        model(`${key}:crate`, { x, z }, yaw).box(
          "crate",
          [0, 0.3, 0.09],
          [0.11, 0.09, 0.09],
          "#a7743a",
        ),
      )
    }
    if (keeper.habitat_id !== null && keeper.habitat_id === input.overlay.selectedHabitatId) {
      for (const [index, step] of keeper.route.slice(1).entries()) {
        nodes.push(
          node(
            `${key}:route:${index}`,
            [step.x + 0.5, 0.06, step.y + 0.5],
            cylinderGeometry(0.06, 0.02),
            "#ffb347",
            { opacity: 0.7 },
          ),
        )
      }
    }
  }
  return nodes
}

function litterNodes(snapshot: Snapshot): RendererSceneNode[] {
  return snapshot.litter.flatMap((task) => {
    const x = task.x + 0.5 + jitter(task.id, 7) * 0.6
    const z = task.y + 0.5 + jitter(task.id, 8) * 0.6
    const m = model(`litter:${task.id}`, { x, z }, hash(task.id) * 6)
    return [
      m.box("paper", [0, 0.035, 0], [0.09, 0.02, 0.07], "#f4f1e6"),
      m.cylinder(
        "can",
        [0.07, 0.04, 0.03],
        0.02,
        0.05,
        task.assigned_janitor_id === null ? "#d0584a" : "#e0bf65",
      ),
    ]
  })
}

function maintenanceNodes(snapshot: Snapshot, input: SceneFrameInput): RendererSceneNode[] {
  return snapshot.maintenance.map((task) => {
    const bob = input.animate ? Math.sin(input.timeSeconds * 3 + task.id) * 0.06 : 0
    const spin = input.timeSeconds * 1.5
    return node(
      `maintenance:${task.id}`,
      [task.x + 0.5, 1.45 + bob, task.y + 0.5],
      boxGeometry([0.16, 0.16, 0.16]),
      task.assigned_mechanic_id === null ? "#e0473a" : "#f0a53a",
      { rotation: multiplyQuaternion(yawQuaternion(spin), axisQuaternion("x", Math.PI / 4)) },
    )
  })
}

// ---------------------------------------------------------------------------------------------
// Interaction overlays (hover, habitat drag ghost)

function toolColor(tool: Tool): Hex {
  switch (tool) {
    case "bulldoze":
      return "#e0473a"
    case "path":
      return "#f3e3b8"
    case "habitat":
    case "gate":
    case "reshape":
    case "terrain":
      return "#f6d36f"
    case "zone":
      return "#9fd0f6"
    case "decorate":
      return "#9fe07a"
    case "land":
      return "#4f8fd6"
    case "select":
      return "#ffffff"
    default:
      return "#f6d36f"
  }
}

/** The outline being drawn: a post at each corner (the first one larger, as the closing
 * target) and a low rail along each axis-aligned leg; Rust joins diagonal legs. */
function outlineNodes(overlay: SceneOverlay): RendererSceneNode[] {
  const corners = overlay.outline
  if (corners.length === 0) {
    return []
  }
  const color: Hex = overlay.placement?.ok ? "#f1d66b" : "#e0a04f"
  const nodes: RendererSceneNode[] = corners.map((corner, index) =>
    node(
      `overlay:outline:post:${index}`,
      [corner.x, 0.18, corner.y],
      boxGeometry(index === 0 ? [0.16, 0.36, 0.16] : [0.09, 0.3, 0.09]),
      index === 0 ? "#ffffff" : color,
    ),
  )
  for (let index = 1; index < corners.length; index += 1) {
    const from = corners[index - 1]
    const to = corners[index]
    if (!from || !to || (from.x !== to.x && from.y !== to.y)) {
      continue
    }
    const length = Math.abs(to.x - from.x) + Math.abs(to.y - from.y)
    nodes.push(
      node(
        `overlay:outline:rail:${index}`,
        [(from.x + to.x) / 2, 0.22, (from.y + to.y) / 2],
        boxGeometry(from.y === to.y ? [length, 0.05, 0.05] : [0.05, 0.05, length]),
        color,
        { opacity: 0.9 },
      ),
    )
  }
  const blocked = overlay.placement?.blocked_corner
  if (blocked) {
    nodes.push(
      node(
        "overlay:outline:blocked",
        [blocked.x, 0.2, blocked.y],
        boxGeometry([0.22, 0.4, 0.22]),
        "#e0473a",
      ),
    )
  }
  return nodes
}

function overlayNodes(overlay: SceneOverlay): RendererSceneNode[] {
  const nodes: RendererSceneNode[] = outlineNodes(overlay)
  // A reshape preview marks the tiles the new fence gives up.
  for (const tile of overlay.placement?.removed_tiles ?? []) {
    nodes.push(
      node(
        `overlay:removed:${tile.x}:${tile.y}`,
        [tile.x + 0.5, 0.045, tile.y + 0.5],
        boxGeometry([0.96, 0.02, 0.96]),
        "#e0473a",
        { opacity: 0.42 },
      ),
    )
  }
  if (overlay.ghostTiles.length > 0) {
    const color: Hex = overlay.placement?.ok ? "#9fe07a" : "#e0604f"
    for (const tile of overlay.ghostTiles) {
      nodes.push(
        node(
          `overlay:ghost:${tile.x}:${tile.y}`,
          [tile.x + 0.5, 0.045, tile.y + 0.5],
          boxGeometry([0.96, 0.02, 0.96]),
          color,
          {
            opacity: 0.42,
          },
        ),
      )
    }
  } else if (
    overlay.construction &&
    overlay.construction.tiles.length + overlay.construction.blocked_tiles.length > 0
  ) {
    // Exactly the tiles Rust would build on or clear, plus the tiles that block the action.
    const { construction } = overlay
    const demolish = construction.action === "demolish"
    let planned: Hex = demolish ? "#e0473a" : "#9fe07a"
    if (!construction.ok) {
      planned = "#e0a04f"
    }
    const ghost = (tile: Point, color: Hex, kind: string) =>
      node(
        `overlay:${kind}:${tile.x}:${tile.y}`,
        [tile.x + 0.5, 0.05, tile.y + 0.5],
        boxGeometry([0.96, 0.02, 0.96]),
        color,
        { opacity: 0.45 },
      )
    for (const tile of construction.tiles) {
      nodes.push(ghost(tile, planned, "plan"))
    }
    for (const tile of construction.blocked_tiles) {
      nodes.push(ghost(tile, "#e0473a", "blocked"))
    }
  } else if (overlay.hoveredTile) {
    const { x, y } = overlay.hoveredTile
    nodes.push(
      node(
        "overlay:hover",
        [x + 0.5, 0.05, y + 0.5],
        boxGeometry([0.98, 0.02, 0.98]),
        toolColor(overlay.tool),
        {
          opacity: overlay.tool === "select" ? 0.22 : 0.4,
        },
      ),
    )
  }
  return nodes
}

/**
 * A management overlay tints each graded tile; shape carries the grade too, so color is never
 * the only signal: warnings add a low block and problems a tall post.
 */
function managementNodes(view: OverlayView | null): RendererSceneNode[] {
  if (!view) {
    return []
  }
  const nodes: RendererSceneNode[] = []
  for (const cell of view.cells) {
    const color = OVERLAY_COLORS[cell.level]
    const center: [number, number] = [cell.x + 0.5, cell.y + 0.5]
    nodes.push(
      node(
        `management:${cell.x}:${cell.y}`,
        [center[0], 0.07, center[1]],
        boxGeometry([0.94, 0.02, 0.94]),
        color,
        { opacity: cell.level === "good" ? 0.3 : 0.5 },
      ),
    )
    if (cell.level === "warn") {
      nodes.push(
        node(
          `management:${cell.x}:${cell.y}:mark`,
          [center[0], 0.16, center[1]],
          boxGeometry([0.22, 0.18, 0.22]),
          color,
        ),
      )
    } else if (cell.level === "bad") {
      nodes.push(
        node(
          `management:${cell.x}:${cell.y}:mark`,
          [center[0], 0.42, center[1]],
          boxGeometry([0.12, 0.7, 0.12]),
          color,
        ),
      )
    }
  }
  return nodes
}

const LAND_COLORS: Record<Parcel["status"], Hex> = {
  owned: "#3fae6a",
  available: "#4f8fd6",
  unaffordable: "#e3b23c",
  locked: "#8a8a8a",
}

/**
 * Land (#99). Unbought parcels always wear a muted tint so the park's edge is readable; with the
 * Land tool every parcel takes its zoo-core status colour, and selected parcels are raised and
 * marked at their corners. This is decoration only: ownership and placement stay in zoo-core.
 */
function landNodes(land: SceneOverlay["land"]): RendererSceneNode[] {
  if (!land) {
    return []
  }
  const nodes: RendererSceneNode[] = []
  for (const parcel of land.parcels) {
    if (parcel.owned && !land.active) {
      continue
    }
    const selected = land.selected.includes(parcel.id)
    let color: Hex = LAND_COLORS[parcel.status]
    let opacity = parcel.owned ? 0.18 : 0.42
    if (!land.active) {
      color = "#4a5a3a"
      opacity = 0.32
    } else if (selected) {
      color = "#f6d36f"
      opacity = 0.6
    }
    for (const area of parcel.areas) {
      for (let y = area.y; y < area.y + area.height; y += 1) {
        for (let x = area.x; x < area.x + area.width; x += 1) {
          nodes.push(
            node(
              `land:${parcel.id}:${x}:${y}`,
              [x + 0.5, selected ? 0.075 : 0.06, y + 0.5],
              boxGeometry([0.98, 0.02, 0.98]),
              color,
              { opacity },
            ),
          )
        }
      }
      // Corner posts mark the parcel boundary; the selection's are taller.
      const corners: [number, number][] = [
        [area.x, area.y],
        [area.x + area.width, area.y],
        [area.x, area.y + area.height],
        [area.x + area.width, area.y + area.height],
      ]
      const height = selected ? 0.8 : 0.4
      for (const [index, [x, z]] of corners.entries()) {
        nodes.push(
          node(
            `land:${parcel.id}:${area.x}:${area.y}:post:${index}`,
            [x, height / 2, z],
            boxGeometry([0.08, height, 0.08]),
            land.active ? color : "#d8cfa8",
          ),
        )
      }
    }
  }
  return nodes
}

/** The expansion plan (#99): blueprint tiles for valid items, amber for ones that cannot build. */
function planNodes(plan: SceneOverlay["plan"]): RendererSceneNode[] {
  const nodes: RendererSceneNode[] = []
  for (const item of plan) {
    for (const tile of item.tiles) {
      nodes.push(
        node(
          `plan:${item.key}:${tile.x}:${tile.y}`,
          [tile.x + 0.5, 0.065, tile.y + 0.5],
          boxGeometry([0.9, 0.02, 0.9]),
          item.ok ? "#7ec8f0" : "#e0a04f",
          { opacity: 0.5 },
        ),
      )
    }
  }
  return nodes
}

// ---------------------------------------------------------------------------------------------

/** Identity of everything outside the park that scenery depends on: park size and gate. */
export function sceneryKey(snapshot: Snapshot): string {
  return `${snapshot.width}x${snapshot.height}@${snapshot.entrance.x},${snapshot.entrance.y}`
}

/** Trees, bushes, and rocks around the park; they change only when `sceneryKey` changes. */
export function buildSceneryNodes(snapshot: Snapshot, kit: SceneryKit): RendererSceneNode[] {
  return sceneryNodes(snapshot, kit)
}

/** Where cosmetic particle effects may start (#86): leafy scenery and habitat ponds. */
export type EffectSources = {
  /** Foliage that flutters leaves when someone passes; `height` is the crown height. */
  foliage: { id: string; x: number; z: number; height: number }[]
  ponds: { id: string; x: number; z: number; radius: number }[]
}

/** Effect sources for a snapshot; like scenery, they never feed back into the simulation. */
export function effectSources(snapshot: Snapshot): EffectSources {
  snapshot = presentationSnapshot(snapshot)
  const foliage = [
    ...sceneryPlacements(snapshot).filter((placement) => !placement.id.startsWith("scenery:far:")),
    ...snapshot.habitats.flatMap(habitatPlacements),
    ...snapshot.decorations.flatMap(
      (decoration) => decorationPlacement(decoration, `decoration:${decoration.id}`) ?? [],
    ),
  ]
    .filter((placement) => LEAFY.has(placement.piece))
    .map(({ id, x, z, piece, scale }) => ({
      id,
      x,
      z,
      height: (piece === "bush-round" ? 0.35 : 1.05) * scale,
    }))
  const ponds = snapshot.habitats.flatMap(habitatPonds)
  return { foliage, ponds }
}

/**
 * Nodes that depend only on the snapshot and interaction overlay (scenery excluded). Callers cache this per
 * snapshot/overlay identity so per-frame actor animation does not rebuild terrain and scenery.
 */
export function buildStaticNodes(
  snapshot: Snapshot,
  overlay: SceneOverlay,
  kit: SceneryKit,
): RendererSceneNode[] {
  snapshot = presentationSnapshot(snapshot)
  const depot = snapshot.animal_care_depot
  const nodes = [
    ...terrainNodes(snapshot),
    ...pondNodes(snapshot, kit),
    ...snapshot.habitats.flatMap((habitat) =>
      habitatNodes(habitat, habitat.id === overlay.selectedHabitatId, kit),
    ),
    ...fenceNodes(snapshot, overlay.placement, kit),
    ...zoneNodes(snapshot, overlay),
    ...gateNodes(snapshot, overlay, kit),
    ...entranceGateNodes(snapshot),
    ...depotNodes(snapshot),
    ...concessionNodes(snapshot, kit),
    ...decorationNodes(snapshot, kit, overlay.selectedDecorationIds),
    ...litterNodes(snapshot),
    ...decorateGhostNodes(snapshot, kit, overlay.decorateGhost),
    ...decorateAreaNodes(overlay.decorateArea),
    ...overlayNodes(overlay),
    ...managementNodes(overlay.management),
    ...landNodes(overlay.land),
    ...planNodes(overlay.plan),
  ]
  if (overlay.selectedDepot) {
    nodes.push(
      node(
        "building:depot:selection",
        [depot.x + 0.5, 0.03, depot.y + 0.5],
        boxGeometry([1, 0.02, 1]),
        "#f6d36f",
        {
          opacity: 0.35,
        },
      ),
    )
  }
  return nodes
}

/** Animated actors and markers, rebuilt every rendered frame, plus screen-pick anchors. */
export function buildActorFrame(input: SceneFrameInput): SceneFrame {
  const snapshot = presentationSnapshot(input.snapshot)
  const presence: Presence[] = []
  const animals = animalNodes(snapshot.animals, input, presence)
  const guests = guestNodes(snapshot.guests, input, presence)
  const depot = snapshot.animal_care_depot

  const nodes = [
    ...animals.nodes,
    ...guests.nodes,
    ...staffNodes(snapshot, input, presence),
    ...maintenanceNodes(snapshot, input),
  ]

  const anchors: PickAnchor[] = [
    ...guests.anchors,
    ...animals.anchors,
    ...snapshot.concessions.map(
      (stand) =>
        ({
          kind: "concession",
          id: stand.id,
          tile: { x: stand.x, y: stand.y },
          point: [stand.x + 0.5, 0.5, stand.y + 0.5],
          radius: 0.5,
        }) satisfies PickAnchor,
    ),
    { kind: "depot", point: [depot.x + 0.5, 0.5, depot.y + 0.5], radius: 0.55 },
  ]
  return { nodes, anchors, presence, animals: animals.poses }
}

/** Resolve validated content IDs to the renderer's existing presentation profiles.
 * This adapter never changes simulation records or selects gameplay rules.
 */
function presentationSnapshot(snapshot: Snapshot): Snapshot {
  const speciesAsset = (key: string | null) => {
    if (key === null) {
      return null
    }
    const offer = snapshot.species_catalog.find((entry) => entry.key === key)
    if (!offer) {
      throw new Error(`species/${key}/asset_ref: absent validated presentation`)
    }
    return offer.asset_ref
  }
  return {
    ...snapshot,
    habitats: snapshot.habitats.map((habitat) => ({
      ...habitat,
      species: habitat.species.map((key) => speciesAsset(key) ?? key),
    })),
    animals: snapshot.animals.map((animal) => ({
      ...animal,
      species: speciesAsset(animal.species) ?? animal.species,
    })),
    concessions: snapshot.concessions.map((stand) => {
      const offer = snapshot.facility_catalog.find((entry) => entry.key === stand.kind)
      if (!offer) {
        throw new Error(`facilities/${stand.kind}/asset_ref: absent validated presentation`)
      }
      return { ...stand, kind: offer.service }
    }),
  }
}
