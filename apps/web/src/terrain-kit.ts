import type { ThreeSceneRenderer } from "@moritzbrantner/three-d-renderer"
import {
  adaptImportedItemBundle,
  type ImportedItemAsset,
} from "@moritzbrantner/three-d-renderer/imported-character"
import { Mesh, MeshStandardMaterial } from "three"

import { loadStagedGltfBundle, type StagedGltfBundle } from "./gltf-bundle"
import { PATTERN_SURFACES, patternMaterial, variedGrass, type GroundClock } from "./ground-surfaces"
import {
  loadTerrainManifest,
  TERRAIN_MATERIALS,
  terrainUrl,
  type GroundSurface,
  type TerrainManifest,
  type TerrainMaterial,
} from "./terrain-manifest"

// The asset-tooling `procedural-materials` ground materials (#205), decoded through 3d-lab's
// imported-item bundle adapter. The bytes are fetched and verified once per page; each park-view
// mount decodes its own KTX2 textures (their GPU format depends on its renderer) and disposes them.

/** How much of the texture's own light and dark shows; the rest is the flat palette color. */
const DETAIL: Record<TerrainMaterial, number> = { grass: 0.45, sand: 0.9, dirt: 0.9 }
const LAWN_DETAIL = 0.2
const MEADOW_DETAIL = 0.4

export type TerrainKit = {
  materials: Record<GroundSurface, MeshStandardMaterial>
  /** The clock the water moves by, in seconds. */
  clock: GroundClock
  dispose(): void
}

type Staged = { manifest: TerrainManifest; bundle: StagedGltfBundle }

let pending: Promise<Staged> | null = null

/** Fetches and verifies the staged ground materials; rejects (and retries next call) on mismatch. */
export function loadTerrainBundle(): Promise<Staged> {
  pending ??= (async () => {
    const manifest = await loadTerrainManifest()
    return { manifest, bundle: await loadStagedGltfBundle(manifest.release, manifest) }
  })()
  pending.catch(() => {
    pending = null
  })
  return pending
}

/**
 * The swatch's material with Zoo's palette in charge of color: the texture is divided by its own
 * average (its smallest mip), so the vertex color stays the average ground color, whatever the
 * habitat's tint, and the texture only adds its detail.
 */
function paletteMaterial(
  item: ImportedItemAsset,
  name: TerrainMaterial,
  strength = DETAIL[name],
): MeshStandardMaterial {
  const instance = item.createInstance()
  let source: MeshStandardMaterial | null = null
  instance.root.traverse((object) => {
    if (object instanceof Mesh && object.material instanceof MeshStandardMaterial) {
      source = object.material
    }
  })
  instance.dispose()
  const material = (source as MeshStandardMaterial | null)?.clone()
  if (!material?.map) {
    throw new Error(`procedural-materials: ${name} has no base color texture`)
  }
  material.vertexColors = true
  material.map.anisotropy = 8
  // The ground meshes carry no tangents; glTF normal maps then need the V axis flipped, as
  // three.js' own GLTFLoader does for such meshes.
  material.normalScale.y *= -1
  const detail = strength.toFixed(2)
  material.onBeforeCompile = (shader) => {
    shader.fragmentShader = shader.fragmentShader.replace(
      "#include <map_fragment>",
      `vec3 groundTexel = texture2D( map, vMapUv ).rgb;
      vec3 groundMean = textureLod( map, vMapUv, 16.0 ).rgb;
      diffuseColor.rgb *= mix( vec3( 1.0 ), groundTexel / groundMean, ${detail} );`,
    )
  }
  material.customProgramCacheKey = () => `zoo-ground:${detail}`
  return material
}

/** Decodes the ground materials for one park-view mount; the caller owns `dispose()`. */
export async function loadTerrainKit(
  renderer: Pick<ThreeSceneRenderer, "configureTextureLoader">,
): Promise<TerrainKit> {
  const { manifest, bundle } = await loadTerrainBundle()
  const items: ImportedItemAsset[] = []
  const materials = {} as Record<GroundSurface, MeshStandardMaterial>
  const clock: GroundClock = { value: 0 }
  const dispose = () => {
    for (const material of Object.values(materials)) {
      material.dispose()
    }
    for (const item of items) {
      item.dispose()
    }
  }
  try {
    for (const name of TERRAIN_MATERIALS) {
      const { key, variant, sceneSha256 } = manifest.pieces[name]
      const item = await adaptImportedItemBundle(
        { manifest: bundle.bundle, key, variant, readResource: bundle.readResource },
        { renderer, transcoderPath: terrainUrl("basis/").href },
      )
      items.push(item)
      if (item.resourceKey !== `bundle:${key}/${variant}:${sceneSha256}`) {
        throw new Error(`procedural-materials: ${name} adapted as ${item.resourceKey}`)
      }
      materials[name] = paletteMaterial(item, name)
      if (name === "grass") {
        materials.lawn = variedGrass(paletteMaterial(item, name, LAWN_DETAIL), "zoo-lawn", {
          strength: 0.16,
          flowers: false,
        })
        materials.meadow = variedGrass(paletteMaterial(item, name, MEADOW_DETAIL), "zoo-meadow", {
          strength: 0.34,
          flowers: true,
        })
      }
    }
    for (const name of PATTERN_SURFACES) {
      materials[name] = patternMaterial(name, clock)
    }
  } catch (error) {
    dispose()
    throw error
  }
  return { materials, clock, dispose }
}
