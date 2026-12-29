// Provenance of the asset-tooling ground materials staged by scripts/stage-asset-releases.ts (#205).

import { PATTERN_SURFACES, type PatternSurface } from "./ground-surfaces"

export const TERRAIN_MATERIALS = ["grass", "sand", "dirt"] as const
export type TerrainMaterial = (typeof TERRAIN_MATERIALS)[number]
/** The same grass, mown inside the park and wild around it. */
export const GRASS_SURFACES = ["lawn", "meadow"] as const
/** Everything the ground is drawn with: the materials, their variants and ground-surfaces.ts. */
export type GroundSurface = TerrainMaterial | (typeof GRASS_SURFACES)[number] | PatternSurface
export const GROUND_SURFACES: readonly GroundSurface[] = [
  ...TERRAIN_MATERIALS,
  ...GRASS_SURFACES,
  ...PATTERN_SURFACES,
]

export type TerrainManifest = {
  schemaVersion: 1
  release: string
  tarSha256: string
  manifestSha256: string
  assetToolingCommit: string
  profile: string
  generator: { name: string; version: number }
  pieces: Record<
    TerrainMaterial,
    { key: string; variant: string; sceneSha256: string; label: string; presetSha256: string }
  >
}

export const terrainUrl = (file: string) =>
  new URL(`procedural-materials/${file}`, document.baseURI)

let pending: Promise<TerrainManifest> | null = null

/** The staged ground-material manifest, fetched once per page. Rejects when none was staged. */
export function loadTerrainManifest(): Promise<TerrainManifest> {
  pending ??= (async () => {
    const response = await fetch(terrainUrl("materials.json"))
    if (!response.ok) {
      throw new Error(`procedural-materials/materials.json: HTTP ${response.status}`)
    }
    const manifest = (await response.json()) as TerrainManifest
    if (
      manifest.schemaVersion !== 1 ||
      TERRAIN_MATERIALS.some((material) => !manifest.pieces?.[material])
    ) {
      throw new Error("procedural-materials/materials.json does not list every ground material")
    }
    return manifest
  })()
  pending.catch(() => {
    pending = null
  })
  return pending
}
