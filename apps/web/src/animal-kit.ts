import {
  adaptImportedCharacterBundle,
  type ImportedCharacterAsset,
} from "@moritzbrantner/three-d-renderer/imported-character"

import { loadStagedGltfBundle, type StagedGltfBundle } from "./gltf-bundle"
import { YOUNG_CHARACTERS } from "./life-stage"

// The asset-tooling `zoo-animals` characters staged by scripts/stage-asset-releases.ts (#112):
// rigid node-animated expressive animals with idle/walk/feed/rest clips, loaded through 3d-lab's
// imported-character bundle adapter (whose Rust runtime owns clip sampling and poses). The staged
// bytes are fetched and checked against the bundle manifest's SHA-256 once per page; each
// park-view mount adapts its own assets and disposes them with its renderer.

// The zebra and the capybara come from the newer `animal-animations` release, which adds a trot, a
// gallop and turns on the spot. The other species keep their `zoo-animals` clips: their longer
// strides fit zoo-core's pace better, and the two-legged ones have no newer clips yet.

/** The clips the park view plays; every pinned animal must carry all of them. */
export const ANIMAL_CLIPS = ["idle", "walk", "feed", "rest"] as const
/** What an animal with its whole set of gaits plays as well. */
const GAIT_CLIPS = ["trot", "gallop", "turn_left", "turn_right"] as const
export type AnimalClip = (typeof ANIMAL_CLIPS)[number] | (typeof GAIT_CLIPS)[number]

type GaitsManifest = {
  schemaVersion: 1
  release: string
  manifestSha256: string
  pieces: Record<
    string,
    {
      key: string
      variant: string
      sceneSha256: string
      height: number
      /** Full-size ground speed in m/s of each clip it moves by, from the release's catalogue. */
      paces: Record<string, number>
    }
  >
}

export type AnimalsManifest = {
  schemaVersion: 1
  release: string
  tarSha256: string
  manifestSha256: string
  assetToolingCommit: string
  profile: string
  license: { spdx: string; attribution: string; evidenceUrl: string }
  provenance: string
  /**
   * Keyed by the species' validated presentation `asset_ref`, or `<asset_ref>:<life stage>` for a
   * young stage with its own model (life-stage.ts).
   */
  pieces: Record<
    string,
    {
      key: string
      variant: string
      sceneSha256: string
      /** Full-size height in metres, from the release lineage. */
      height: number
      /** Full-size ground speed of the walk clip in m/s, measured by scripts/walk-pace.ts. */
      walkPace: number
      clips: string[]
      issue: string
      recipe: Record<string, string>
    }
  >
}

export type AnimalCharacter = {
  asset: ImportedCharacterAsset
  /** Full-size height in metres; the park scales every animal uniformly. */
  height: number
  /** The clips it moves by, slowest first, each with the full-size speed in m/s of its feet. */
  gaits: readonly { clip: AnimalClip; pace: number; seconds: number }[]
  /** Clip name → duration in seconds. */
  clips: ReadonlyMap<string, number>
}

export type AnimalKit = {
  manifest: AnimalsManifest
  /** Keyed like the manifest's pieces. */
  characters: ReadonlyMap<string, AnimalCharacter>
  dispose(): void
}

type Staged = {
  manifest: AnimalsManifest
  staged: StagedGltfBundle
  gaits: { manifest: GaitsManifest; staged: StagedGltfBundle }
}

let pending: Promise<Staged> | null = null

/** Fetches the staged animals once per page and checks every byte against the bundle manifest. */
function loadStaged(): Promise<Staged> {
  pending ??= (async () => {
    const response = await fetch(new URL("zoo-animals/animals.json", document.baseURI))
    if (!response.ok) {
      throw new Error(`zoo-animals/animals.json: HTTP ${response.status}`)
    }
    const manifest = (await response.json()) as AnimalsManifest
    if (manifest.schemaVersion !== 1 || manifest.profile !== "gltf-resources-v1") {
      throw new Error("zoo-animals/animals.json is not a staged gltf-resources-v1 release")
    }
    for (const [piece, { clips }] of Object.entries(manifest.pieces)) {
      const missing = ANIMAL_CLIPS.filter((clip) => !clips.includes(clip))
      if (missing.length > 0) {
        throw new Error(`zoo-animals: ${piece} lacks the ${missing.join(", ")} clips`)
      }
    }
    const unstaged = YOUNG_CHARACTERS.filter((character) => !manifest.pieces[character])
    if (unstaged.length > 0) {
      throw new Error(`zoo-animals: ${unstaged.join(", ")} not staged`)
    }
    const gaitsResponse = await fetch(new URL("animal-animations/gaits.json", document.baseURI))
    if (!gaitsResponse.ok) {
      throw new Error(`animal-animations/gaits.json: HTTP ${gaitsResponse.status}`)
    }
    const gaits = (await gaitsResponse.json()) as GaitsManifest
    const [staged, stagedGaits] = await Promise.all([
      loadStagedGltfBundle("zoo-animals", manifest),
      loadStagedGltfBundle("animal-animations", gaits),
    ])
    return { manifest, staged, gaits: { manifest: gaits, staged: stagedGaits } }
  })()
  pending.catch(() => {
    pending = null
  })
  return pending
}

/**
 * Adapts every staged animal for one park-view mount. Rejects (disposing what it adapted) when an
 * asset is missing, mismatched or lacks a clip the park plays; the caller owns `dispose()`.
 */
export async function loadAnimalKit(): Promise<AnimalKit> {
  const { manifest, staged, gaits } = await loadStaged()
  const characters = new Map<string, AnimalCharacter>()
  const dispose = () => {
    for (const character of characters.values()) {
      character.asset.dispose()
    }
    characters.clear()
  }
  try {
    for (const [piece, staging] of Object.entries(manifest.pieces)) {
      const { key, variant, sceneSha256, height, walkPace } = staging
      const asset = await adaptImportedCharacterBundle({
        manifest: staged.bundle,
        key,
        variant,
        readResource: staged.readResource,
      })
      const clips = new Map(asset.clips.map((clip) => [clip.name, clip.duration]))
      characters.set(piece, {
        asset,
        height,
        gaits: [{ clip: "walk", pace: walkPace, seconds: clips.get("walk") ?? 1 }],
        clips,
      })
      if (asset.resourceKey !== `bundle:${key}/${variant}:${sceneSha256}`) {
        throw new Error(`zoo-animals: ${piece} adapted as ${asset.resourceKey}`)
      }
      const missing = ANIMAL_CLIPS.filter((clip) => !asset.clips.some((c) => c.name === clip))
      if (missing.length > 0) {
        throw new Error(`zoo-animals: ${piece} has no ${missing.join(", ")} clip at runtime`)
      }
    }
    await loadGaits(gaits, characters)
  } catch (error) {
    dispose()
    throw error
  }
  return { manifest, characters, dispose }
}

/** Adapts the animals that have their whole set of gaits into `characters`. */
async function loadGaits(
  { manifest, staged }: Staged["gaits"],
  characters: Map<string, AnimalCharacter>,
) {
  await Promise.all(
    Object.entries(manifest.pieces).map(async ([piece, { key, variant, height, paces }]) => {
      const asset = await adaptImportedCharacterBundle({
        manifest: staged.bundle,
        key,
        variant,
        readResource: staged.readResource,
      })
      const clips = new Map(asset.clips.map((clip) => [clip.name, clip.duration]))
      const gaits = Object.entries(paces)
        .map(([clip, pace]) => ({
          clip: clip as AnimalClip,
          pace,
          seconds: clips.get(clip) ?? 1,
        }))
        .sort((a, b) => a.pace - b.pace)
      characters.set(piece, { asset, height, gaits, clips })
      const missing = ANIMAL_CLIPS.filter((clip) => !clips.has(clip))
      if (missing.length > 0) {
        throw new Error(`animal-animations: ${piece} has no ${missing.join(", ")} clip`)
      }
    }),
  )
}
