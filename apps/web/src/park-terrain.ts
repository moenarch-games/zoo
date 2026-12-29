import { BufferGeometry, Color, Float32BufferAttribute, Group, Mesh } from "three"

import type { TerrainQuad } from "./park-scene"
import type { TerrainKit } from "./terrain-kit"
import { GROUND_SURFACES, type GroundSurface } from "./terrain-manifest"

// Draws the ground (#205): one merged mesh per surface, built from the quads park-scene.ts derives
// from zoo-core's tiles and terrain cells. Texture coordinates come from park
// positions, so a surface runs on across tiles. The meshes are rebuilt only when the quads change.

/** Park tiles one texture repeat covers. */
const REPEAT_TILES = 1.7

export type ParkTerrainState = Record<GroundSurface, { quads: number; textured: boolean }>

function quadGeometry(quads: readonly TerrainQuad[]): BufferGeometry {
  const repeat = REPEAT_TILES
  const positions: number[] = []
  const normals: number[] = []
  const uvs: number[] = []
  const colors: number[] = []
  const indices: number[] = []
  const banks: number[] = []
  const places: number[] = []
  const color = new Color()
  for (const quad of quads) {
    const base = positions.length / 3
    color.set(quad.color)
    for (const [x, y, z] of quad.corners) {
      positions.push(x, y, z)
      normals.push(...quad.normal)
      colors.push(color.r, color.g, color.b)
      // Level ground is mapped from above; an upright side runs along its edge and up.
      if (quad.normal[1] === 1) {
        uvs.push(x / repeat, -z / repeat)
      } else {
        uvs.push((quad.normal[0] === 0 ? x : z) / repeat, y / repeat)
      }
    }
    indices.push(base, base + 1, base + 2, base, base + 2, base + 3)
    if (quad.banks) {
      // Corners run from the south-west: where each lies on its tile, and which edges are land.
      places.push(0, 1, 1, 1, 1, 0, 0, 0)
      for (let corner = 0; corner < 4; corner += 1) {
        banks.push(...quad.banks)
      }
    }
  }
  const geometry = new BufferGeometry()
  geometry.setAttribute("position", new Float32BufferAttribute(positions, 3))
  geometry.setAttribute("normal", new Float32BufferAttribute(normals, 3))
  geometry.setAttribute("uv", new Float32BufferAttribute(uvs, 2))
  geometry.setAttribute("color", new Float32BufferAttribute(colors, 3))
  if (banks.length > 0) {
    geometry.setAttribute("bank", new Float32BufferAttribute(banks, 4))
    geometry.setAttribute("place", new Float32BufferAttribute(places, 2))
  }
  geometry.setIndex(indices)
  geometry.computeBoundingSphere()
  return geometry
}

export class ParkTerrain {
  /** Submitted to the shared renderer as one imported root for the whole mount. */
  readonly root = new Group()
  private readonly meshes: Record<GroundSurface, Mesh>
  private key = ""
  private quads: readonly TerrainQuad[] = []

  constructor(private readonly kit: TerrainKit) {
    this.root.name = "park-ground"
    this.meshes = Object.fromEntries(
      GROUND_SURFACES.map((name) => {
        const mesh: Mesh = new Mesh(new BufferGeometry(), kit.materials[name])
        mesh.name = `park-ground:${name}`
        mesh.visible = false
        this.root.add(mesh)
        return [name, mesh]
      }),
    ) as Record<GroundSurface, Mesh>
  }

  /** Rebuilds the ground when `key`, all it depends on, has changed. */
  update(key: string, build: () => readonly TerrainQuad[]) {
    if (key === this.key) {
      return
    }
    this.key = key
    const quads = build()
    this.quads = quads
    for (const name of GROUND_SURFACES) {
      const mesh = this.meshes[name]
      const own = quads.filter((quad) => quad.material === name)
      mesh.geometry.dispose()
      mesh.geometry = quadGeometry(own)
      mesh.visible = own.length > 0
    }
  }

  /** Moves the water on; a paused park's stands still. */
  advance(seconds: number) {
    this.kit.clock.value += seconds
  }

  get state(): ParkTerrainState {
    return Object.fromEntries(
      GROUND_SURFACES.map((name) => [
        name,
        {
          quads: this.quads.filter((quad) => quad.material === name).length,
          textured: Boolean(this.kit.materials[name].map),
        },
      ]),
    ) as ParkTerrainState
  }

  dispose() {
    for (const mesh of Object.values(this.meshes)) {
      mesh.geometry.dispose()
    }
    this.kit.dispose()
  }
}
