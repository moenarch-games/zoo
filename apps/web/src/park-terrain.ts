import { BufferGeometry, Color, Float32BufferAttribute, Group, Mesh } from "three"

import type { TerrainQuad } from "./park-scene"
import type { TerrainKit } from "./terrain-kit"
import { TERRAIN_MATERIALS, type TerrainMaterial } from "./terrain-manifest"

// Draws the textured habitat ground (#205): one merged mesh per ground material, built from the
// quads park-scene.ts derives from zoo-core's terrain cells. Texture coordinates come from park
// positions, so a surface runs on across tiles. The meshes are rebuilt only when the quads change.

/** Park tiles one texture repeat covers. */
const REPEAT_TILES: Record<TerrainMaterial, number> = { grass: 1.7, sand: 1.7, dirt: 1.7 }

export type ParkTerrainState = Record<TerrainMaterial, { quads: number; textured: boolean }>

function quadGeometry(quads: readonly TerrainQuad[], repeat: number): BufferGeometry {
  const positions: number[] = []
  const normals: number[] = []
  const uvs: number[] = []
  const colors: number[] = []
  const indices: number[] = []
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
  }
  const geometry = new BufferGeometry()
  geometry.setAttribute("position", new Float32BufferAttribute(positions, 3))
  geometry.setAttribute("normal", new Float32BufferAttribute(normals, 3))
  geometry.setAttribute("uv", new Float32BufferAttribute(uvs, 2))
  geometry.setAttribute("color", new Float32BufferAttribute(colors, 3))
  geometry.setIndex(indices)
  geometry.computeBoundingSphere()
  return geometry
}

export class ParkTerrain {
  /** Submitted to the shared renderer as one imported root for the whole mount. */
  readonly root = new Group()
  private readonly meshes: Record<TerrainMaterial, Mesh>
  private key = ""
  private quads: readonly TerrainQuad[] = []

  constructor(private readonly kit: TerrainKit) {
    this.root.name = "habitat-terrain"
    this.meshes = Object.fromEntries(
      TERRAIN_MATERIALS.map((name) => {
        const mesh: Mesh = new Mesh(new BufferGeometry(), kit.materials[name])
        mesh.name = `habitat-terrain:${name}`
        mesh.visible = false
        this.root.add(mesh)
        return [name, mesh]
      }),
    ) as Record<TerrainMaterial, Mesh>
  }

  update(quads: readonly TerrainQuad[]) {
    const key = JSON.stringify(quads)
    if (key === this.key) {
      return
    }
    this.key = key
    this.quads = quads
    for (const name of TERRAIN_MATERIALS) {
      const mesh = this.meshes[name]
      const own = quads.filter((quad) => quad.material === name)
      mesh.geometry.dispose()
      mesh.geometry = quadGeometry(own, REPEAT_TILES[name])
      mesh.visible = own.length > 0
    }
  }

  get state(): ParkTerrainState {
    return Object.fromEntries(
      TERRAIN_MATERIALS.map((name) => [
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
