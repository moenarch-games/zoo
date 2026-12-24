// The asset-tooling sound releases (one-shot clips, looping ambience and music) staged by scripts/stage-asset-releases.ts (#121).

/** One cue of the release: which clips it plays and the mix values tuned for those clips. */
export type SoundKitCue = {
  kind: string
  clips: string[]
  gain_db: number
  pitch_jitter: number
}

export type SoundKit = {
  schemaVersion: 1
  release: SoundRelease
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

export const SOUND_RELEASES = ["zoo-sounds", "zoo-ambience"] as const
export type SoundRelease = (typeof SOUND_RELEASES)[number]

const kits = new Map<SoundRelease, Promise<SoundKit>>()

/** A staged sound kit, fetched once per page. Rejects when it is missing or malformed. */
export function loadSoundKit(release: SoundRelease): Promise<SoundKit> {
  const known = kits.get(release)
  if (known) {
    return known
  }
  const pending = (async () => {
    const response = await fetch(new URL(`${release}/sounds.json`, document.baseURI))
    if (!response.ok) {
      throw new Error(`${release}/sounds.json: HTTP ${response.status}`)
    }
    const kit = (await response.json()) as SoundKit
    if (kit.schemaVersion !== 1 || !kit.manifest?.clips?.length || !kit.manifest.cues?.length) {
      throw new Error(`${release}/sounds.json lists no sounds`)
    }
    return kit
  })()
  kits.set(release, pending)
  pending.catch(() => kits.delete(release))
  return pending
}
