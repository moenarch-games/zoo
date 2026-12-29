import type { RendererSceneNode } from "@moritzbrantner/three-d-renderer"
import { adaptStaticGlb, type StaticGlbAsset } from "@moritzbrantner/three-d-renderer/static-glb"

import {
  BUILDING_PIECES,
  loadBuildingsManifest,
  loadSceneryManifest,
  pieceUrl,
  SCENERY_PIECES,
  type BuildingPiece,
  type PieceManifest,
  type SceneryPiece,
} from "./scenery-manifest"

// The asset-tooling `zoo-scenery` and `zoo-buildings` pieces lowered through 3d-lab's static-GLB
// adapter. Adapted once per page and shared by every park-view mount; each mount's renderer owns
// its GPU copies.

export type KitPiece = SceneryPiece | BuildingPiece
type PieceGeometry = Extract<RendererSceneNode["geometry"], { kind: "mesh" }>
export type SceneryKit = { pieces: Record<KitPiece, PieceGeometry> }

let pending: Promise<SceneryKit> | null = null

/**
 * One geometry per piece, its materials' colours on the vertices: a piece then costs one draw call
 * however many colours it has, and a node's colour tints the whole piece.
 */
function onePiece(asset: StaticGlbAsset): PieceGeometry {
  const positions: [number, number, number][] = []
  const normals: [number, number, number][] = []
  const colors: [number, number, number][] = []
  const indices: number[] = []
  for (const { geometry, material, matrix: m } of asset.drawables) {
    const first = positions.length
    const value = Number.parseInt(material.baseColor.slice(1), 16)
    const color: [number, number, number] = [
      ((value >> 16) & 0xff) / 255,
      ((value >> 8) & 0xff) / 255,
      (value & 0xff) / 255,
    ]
    // The kits place their one mesh node without turning or scaling it.
    for (const [x, y, z] of geometry.positions) {
      positions.push([
        m[0] * x + m[4] * y + m[8] * z + m[12],
        m[1] * x + m[5] * y + m[9] * z + m[13],
        m[2] * x + m[6] * y + m[10] * z + m[14],
      ])
      colors.push(color)
    }
    for (const [x, y, z] of geometry.normals ?? []) {
      normals.push([
        m[0] * x + m[4] * y + m[8] * z,
        m[1] * x + m[5] * y + m[9] * z,
        m[2] * x + m[6] * y + m[10] * z,
      ])
    }
    for (const index of geometry.indices) {
      indices.push(first + index)
    }
  }
  if (normals.length !== positions.length) {
    throw new Error(`${asset.resourceKey} has no normals`)
  }
  return {
    kind: "mesh",
    resourceKey: `${asset.resourceKey}#piece`,
    positions,
    indices,
    normals,
    colors,
  }
}

async function loadPieces<Piece extends string>(
  loadManifest: () => Promise<PieceManifest<Piece>>,
  pieces: readonly Piece[],
) {
  const manifest = await loadManifest()
  const { release } = manifest
  const loaded = await Promise.all(
    pieces.map(async (piece) => {
      const entry = manifest.pieces[piece]
      const response = await fetch(pieceUrl(release, entry.file))
      if (!response.ok) {
        throw new Error(`${release}/${entry.file}: HTTP ${response.status}`)
      }
      const asset = await adaptStaticGlb(await response.arrayBuffer())
      // The adapter keys geometry by the SHA-256 of the exact bytes; it must be the staged one.
      if (asset.resourceKey !== `glb-sha256:${entry.sha256}`) {
        throw new Error(`${release}/${entry.file} does not match its staged SHA-256`)
      }
      return [piece, onePiece(asset)] as const
    }),
  )
  return Object.fromEntries(loaded) as Record<Piece, PieceGeometry>
}

/** Fetches and adapts the pieces; rejects (and retries next call) on any mismatch. */
export function loadSceneryKit(): Promise<SceneryKit> {
  pending ??= (async () => {
    const [scenery, buildings] = await Promise.all([
      loadPieces(loadSceneryManifest, SCENERY_PIECES),
      loadPieces(loadBuildingsManifest, BUILDING_PIECES),
    ])
    return { pieces: { ...scenery, ...buildings } }
  })()
  pending.catch(() => {
    pending = null
  })
  return pending
}
