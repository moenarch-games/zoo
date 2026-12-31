// Provenance of the scenery and the buildings staged by scripts/stage-asset-releases.ts
// (#59 S2).

export const SCENERY_PIECES = [
  "tree-round",
  "tree-pine",
  "tree-acacia",
  "bush-round",
  "grass-tuft",
  "rock-round",
  "rock-boulder",
  // Fence junctions (#258): five shapes per style, one piece per tile corner.
  "fence-end-wood",
  "fence-straight-wood",
  "fence-corner-wood",
  "fence-tee-wood",
  "fence-cross-wood",
  "fence-end-steel",
  "fence-straight-steel",
  "fence-corner-steel",
  "fence-tee-steel",
  "fence-cross-steel",
  "fence-end-boundary",
  "fence-straight-boundary",
  "fence-corner-boundary",
  "fence-tee-boundary",
  "fence-cross-boundary",
  // Park pieces (#190): the service gate, furniture, signs and pond rims.
  "gate-service",
  "bench-park",
  "sign-education",
  "sign-post",
  // The visitor plaza (#252): decorations, and the litter bin guests use.
  "arch-entrance",
  "frontage-wall",
  "frontage-corner",
  "frontage-ticket",
  "frontage-kiosk",
  "planter-small",
  "planter-large",
  "bin-park",
  "pond-edge",
  "pond-corner",
  "pond-reeds",
] as const
export type SceneryPiece = (typeof SCENERY_PIECES)[number]

/** The `zoo-buildings` pieces: what the park is run with, and what stands in a habitat. */
export const BUILDING_PIECES = [
  "gate-entrance",
  "booth-ticket",
  "depot-care",
  "crate-feed",
  "stall-food",
  "stall-drink",
  "toilets-park",
  "board-closed",
  "plant-water",
  "plant-climate",
  "sign-repair",
  "marker-waiting",
  "marker-assigned",
  "litter-peel",
  "litter-cup",
  "litter-can",
  "shelter-basic",
  "shelter-large",
  "play-logs",
  "play-boulder",
  "trough-full",
  "trough-low",
  "bench-family",
] as const
export type BuildingPiece = (typeof BUILDING_PIECES)[number]

export type PieceManifest<Piece extends string> = {
  schemaVersion: 1
  release: string
  manifestSha256: string
  profile: string
  pieces: Record<
    Piece,
    { key: string; variant: string; file: string; sha256: string; byteLength: number }
  >
}

/** The scenery is a shared kit: the build that assets/kits/zoo-scenery.pin.json names, by its tar. */
export type SceneryManifest = PieceManifest<SceneryPiece> & { tarSha256: string }
/** The buildings are Zoo's own kit, which says what it was made from. */
export type BuildingsManifest = PieceManifest<BuildingPiece> & {
  recipe: { script: string; sha256: string; blenderVersion: string }
  provenance: string
}

export const pieceUrl = (release: string, file: string) =>
  new URL(`${release}/${file}`, document.baseURI)

/** A staged piece manifest, fetched once per page. Rejects when the build staged none. */
function manifestLoader<Piece extends string>(
  release: string,
  file: string,
  pieces: readonly Piece[],
) {
  let pending: Promise<PieceManifest<Piece>> | null = null
  return () => {
    pending ??= (async () => {
      const response = await fetch(pieceUrl(release, file))
      if (!response.ok) {
        throw new Error(`${release}/${file}: HTTP ${response.status}`)
      }
      const manifest = (await response.json()) as PieceManifest<Piece>
      if (manifest.schemaVersion !== 1 || pieces.some((piece) => !manifest.pieces?.[piece])) {
        throw new Error(`${release}/${file} does not list every piece`)
      }
      return manifest
    })()
    pending.catch(() => {
      pending = null
    })
    return pending
  }
}

export const loadSceneryManifest = manifestLoader(
  "zoo-scenery",
  "scenery.json",
  SCENERY_PIECES,
) as () => Promise<SceneryManifest>
export const loadBuildingsManifest = manifestLoader(
  "zoo-buildings",
  "buildings.json",
  BUILDING_PIECES,
)
