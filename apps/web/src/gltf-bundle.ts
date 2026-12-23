// The verified `gltf-resources-v1` bundles scripts/stage-asset-releases.ts keeps under
// public/<release>/ (zoo-animals, procedural-materials): fetches the bundle manifest and the
// pinned members and checks every byte against its SHA-256 before anything decodes it.

export type GltfBundleManifest = {
  profile: string
  assets: {
    key: string
    variant: string
    path: string
    sha256: string
    resources: { path: string; sha256: string }[]
  }[]
}

export type StagedGltfBundle = {
  bundle: GltfBundleManifest
  /** Reads one verified member by its bundle-relative path. */
  readResource: (file: string) => Promise<Uint8Array>
}

type StagedPieces = Record<string, { key: string; variant: string; sceneSha256: string }>

async function sha256Hex(bytes: Uint8Array<ArrayBuffer>) {
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes))
  return Array.from(digest, (byte) => byte.toString(16).padStart(2, "0")).join("")
}

/** Fetches the staged `pieces` of `release`; rejects when anything is missing or mismatched. */
export async function loadStagedGltfBundle(
  release: string,
  staged: { manifestSha256: string; pieces: StagedPieces },
): Promise<StagedGltfBundle> {
  const fetchVerified = async (file: string, sha256: string, source: string) => {
    const response = await fetch(new URL(`${release}/${file}`, document.baseURI))
    if (!response.ok) {
      throw new Error(`${release}/${file}: HTTP ${response.status}`)
    }
    const bytes = new Uint8Array(await response.arrayBuffer())
    if ((await sha256Hex(bytes)) !== sha256) {
      throw new Error(`${release}/${file} does not match its ${source} SHA-256`)
    }
    return bytes
  }
  const manifest = await fetchVerified("manifest.json", staged.manifestSha256, "staged")
  const bundle = JSON.parse(new TextDecoder().decode(manifest)) as GltfBundleManifest
  const files = new Map<string, Uint8Array>()
  await Promise.all(
    Object.entries(staged.pieces).map(async ([piece, { key, variant, sceneSha256 }]) => {
      const entry = bundle.assets.find((asset) => asset.key === key && asset.variant === variant)
      if (!entry || entry.sha256 !== sceneSha256) {
        throw new Error(`${release}: ${piece} is not the staged ${key}/${variant}`)
      }
      await Promise.all(
        [entry, ...entry.resources].map(async ({ path, sha256 }) => {
          files.set(path, await fetchVerified(path, sha256, "manifest"))
        }),
      )
    }),
  )
  return {
    bundle,
    readResource: (file) => {
      const bytes = files.get(file)
      return bytes
        ? Promise.resolve(bytes)
        : Promise.reject(new Error(`${release}/${file} was not staged`))
    },
  }
}
