// The asset-tooling sound clips staged by scripts/stage-asset-releases.ts (#121).

/** One cue of the release: which clips it plays and the mix values tuned for those clips. */
export type SoundKitCue = {
  kind: string
  clips: string[]
  gain_db: number
  pitch_jitter: number
}

export type SoundKit = {
  schemaVersion: 1
  release: string
  tarSha256: string
  manifestSha256: string
  assetToolingCommit: string
  profile: string
  recipe: { source: string; sha256: string }
  provenance: string
  /** game-audio's sound manifest; clip URLs are relative to the staged directory. */
  manifest: { clips: { id: string; source: { url: string } }[]; cues: SoundKitCue[] }
  /** Where the recordings come from, one entry per source pack. */
  origins: { id: string; title: string; author: string; license: string; evidenceUrl: string }[]
  /** Every clip with the recordings it is made of. */
  clips: { id: string; sha256: string; sources: string[] }[]
}

export const soundUrl = (file: string) => new URL(`zoo-sounds/${file}`, document.baseURI)

let pending: Promise<SoundKit> | null = null

/** The staged sound kit, fetched once per page. Rejects when it is missing or malformed. */
export function loadSoundKit(): Promise<SoundKit> {
  pending ??= (async () => {
    const response = await fetch(soundUrl("sounds.json"))
    if (!response.ok) {
      throw new Error(`zoo-sounds/sounds.json: HTTP ${response.status}`)
    }
    const kit = (await response.json()) as SoundKit
    if (kit.schemaVersion !== 1 || !kit.manifest?.clips?.length || !kit.manifest.cues?.length) {
      throw new Error("zoo-sounds/sounds.json lists no sounds")
    }
    return kit
  })()
  pending.catch(() => {
    pending = null
  })
  return pending
}
