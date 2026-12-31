// Stages the kits for the web build (#59 S2, #86, #112, #205, #121):
// `zoo-scenery` and `zoo-buildings` meshes, `zoo-effects` particle flipbooks, the animated `zoo-animals` characters,
// the `procedural-materials` ground materials, the `zoo-sounds` clips and the `zoo-ambience` loops.
//
// Zoo's own kits lie unpacked in assets/kits/<kit>/ (kits/README.md); assets/<dir>/<kit>.kit.json names the
// pieces the page uses. The kits it shares with other games are releases of asset-tooling and of moenarch-games/kit-*:
//
// Per release Zoo pins one immutable `<release>-v<N>` build in assets/<dir>/<release>.pin.json: its
// tar URL and SHA-256, which Renovate moves to newer builds (asset-tooling's
// renovate/asset-releases.json preset, README "Following a release with Renovate"). The release's
// export.ref.json, lineage.json and, for `zoo-effects`, the descriptor (atlas layouts and burst
// presets) are read from that same versioned release, or from the own kit.
// `zoo-animals` and `procedural-materials` are `gltf-resources-v1` bundles, and their staged
// directories keep the verified bundle layout (manifest.json, each pinned scene and its resources)
// so 3d-lab's bundle adapter reads them unchanged. The materials' textures are KTX2, so three.js'
// Basis transcoder is staged beside them. `zoo-sounds` and `zoo-ambience` are `audio-wav-v1`
// bundles whose own sound manifests name the clips to stage.
//
// For a release the script downloads the tar and its files (cached under .artifacts/), checks the pinned
// SHA-256, verifies the tar with asset-tooling's own `pack-asset-bundle.ts --verify --ref` at the
// pinned asset-tooling commit, and writes the files plus a provenance manifest to
// apps/web/public/<release>/. Any mismatch fails the build.
//
//   bun scripts/stage-asset-releases.ts
//
// ZOO_ASSET_TOOLING_DIR overrides the asset-tooling checkout (default .consumer-tools/asset-tooling,
// which CI checks out at the pinned commit; it is cloned there when missing).

import { spawnSync } from "node:child_process"
import { createHash } from "node:crypto"
import { existsSync } from "node:fs"
import { copyFile, mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises"
import path from "node:path"
import { fileURLToPath } from "node:url"

import { adaptImportedCharacterBundle } from "@moritzbrantner/three-d-renderer/imported-character"

import { measureWalkPace } from "./walk-pace"

/** What Zoo uses of a kit. */
type Pieces = {
  release: string
  profile: string
  pieces: Record<string, { key: string; variant: string }>
}
/** A kit that other games use too, by its immutable release. */
type Pin = Pieces & { tarUrl: string; tarSha256: string; assetToolingCommit: string }
/** A kit of this repository (kits/README.md): `assets/kits/<release>`, the unpacked bundle and what it was made from. */
type Own = Pieces & { tarUrl?: undefined }
type ManifestEntry = {
  key: string
  variant: string
  path: string
  source: { sha256: string; byteLength: number; mediaType: string }
}
type Lineage = {
  recipe: Record<string, string>
  provenance: string
  release: string
  parts: Record<string, { sha256: string; byteLength: number }>
}
type BundleEntry = {
  key: string
  variant: string
  path: string
  sha256: string
  source: { sha256: string }
  resources: { path: string; sha256: string; byteLength: number }[]
  attachments?: { name: string; path: string }[]
}
type AnimalLineage = {
  release: string
  profile: string
  license: { spdx: string; attribution: string; evidenceUrl: string }
  /** Asset key → variant → that packaged member. */
  animals: Record<
    string,
    Record<
      string,
      {
        imported: { sha256: string }
        provenance: { issue: string; recipe: Record<string, string>; generator: string }
        observations: {
          size: { width: number; depth: number; height: number }
          clips: Record<string, { seconds: number }>
        }
      }
    >
  >
}
type MaterialDescriptor = {
  schema: string
  generator: { name: string; version: number }
  materials: { key: string; label: string; presetSha256: string }[]
}
type SoundLineage = { release: string; recipe: Record<string, string>; provenance: string }
type SoundManifest = { clips: { id: string; source: { url: string } }[]; cues: unknown[] }
type SoundDescriptor = {
  schema: string
  archives: {
    id: string
    title: string
    author: string
    license: string
    evidenceUrl: string
  }[]
  cues: { clips: { id: string; sha256: string; layers: { title: string; license: string }[] }[] }[]
}
type EffectDescriptor = {
  schema: string
  effects: {
    key: string
    variant: string
    role: string
    scale: number
    atlas: Record<string, unknown>
    png: { sha256: string; byteLength: number }
    presets: { standard: Record<string, unknown>; subtle: Record<string, unknown> }
  }[]
}

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..")
const ownKits = path.join(root, "assets/kits")
/** The page fetches every sound clip at start, so each release's total size is capped. */
const SOUND_BUDGET_BYTES: Record<string, number> = {
  "zoo-sounds": 1_500_000,
  "zoo-ambience": 8_000_000,
}
/** Version 2 adds looping cues; the fields read here are the same in both. */
const SOUND_DESCRIPTORS = ["sound-bundle-descriptor-v1", "sound-bundle-descriptor-v2"]
const sha256 = (bytes: Uint8Array) => createHash("sha256").update(bytes).digest("hex")

function run(command: string, args: string[], cwd?: string) {
  const result = spawnSync(command, args, { cwd, stdio: ["ignore", "pipe", "inherit"] })
  if (result.status !== 0) {
    throw new Error(`${command} ${args.join(" ")} failed (exit ${result.status})`)
  }
  return result.stdout.toString().trim()
}

const readJson = async <T>(file: string) => JSON.parse(await readFile(file, "utf8")) as T

/**
 * One file of the pinned versioned release, beside its tar, cached per release tag. The caller
 * checks it against the hash-pinned tar before using it.
 */
async function releaseFile(pin: Pin | Own, file: string): Promise<string> {
  if (!pin.tarUrl) {
    return path.join(ownKits, pin.release, file)
  }
  const base = pin.tarUrl.slice(0, pin.tarUrl.lastIndexOf("/"))
  const cached = path.join(root, `.artifacts/${pin.release}/${path.basename(base)}/${file}`)
  if (!existsSync(cached)) {
    const response = await fetch(`${base}/${file}`)
    if (!response.ok) {
      throw new Error(`${pin.release}: GET ${base}/${file} returned HTTP ${response.status}`)
    }
    await mkdir(path.dirname(cached), { recursive: true })
    await writeFile(cached, new Uint8Array(await response.arrayBuffer()))
  }
  return cached
}

const releases = [
  { dir: path.join(root, "assets/scenery"), pinFile: "zoo-scenery.pin.json", extension: "glb" },
  { dir: path.join(root, "assets/scenery"), pinFile: "zoo-buildings.kit.json", extension: "glb" },
  { dir: path.join(root, "assets/effects"), pinFile: "zoo-effects.kit.json", extension: "png" },
  { dir: path.join(root, "assets/animals"), pinFile: "zoo-animals.kit.json", extension: "gltf" },
  {
    dir: path.join(root, "assets/animals"),
    pinFile: "animal-animations.pin.json",
    extension: "gltf",
  },
  {
    dir: path.join(root, "assets/materials"),
    pinFile: "procedural-materials.pin.json",
    extension: "gltf",
  },
  { dir: path.join(root, "assets/sounds"), pinFile: "zoo-sounds.kit.json", extension: "wav" },
  { dir: path.join(root, "assets/sounds"), pinFile: "zoo-ambience.kit.json", extension: "wav" },
] as const
const pins = await Promise.all(
  releases.map(({ dir, pinFile }) => readJson<Pin | Own>(path.join(dir, pinFile))),
)
const pinned = pins.filter((pin) => pin.tarUrl !== undefined) as Pin[]
const commit = pinned[0]!.assetToolingCommit
if (pinned.some((pin) => pin.assetToolingCommit !== commit)) {
  throw new Error("every staged asset-tooling release must pin the same asset-tooling commit")
}

// The pinned asset-tooling checkout that verifies the tars.
const tooling = path.resolve(
  process.env.ZOO_ASSET_TOOLING_DIR ?? path.join(root, ".consumer-tools/asset-tooling"),
)
if (!existsSync(path.join(tooling, ".git"))) {
  await mkdir(tooling, { recursive: true })
  run("git", ["init", "--quiet"], tooling)
  run(
    "git",
    [
      "fetch",
      "--quiet",
      "--depth=1",
      "https://github.com/moritzbrantner/asset-tooling.git",
      commit,
    ],
    tooling,
  )
  run("git", ["checkout", "--quiet", "--detach", "FETCH_HEAD"], tooling)
}
const head = run("git", ["rev-parse", "HEAD"], tooling)
if (head !== commit) {
  throw new Error(
    `${tooling} is at ${head}, but the releases are pinned to asset-tooling ${commit}`,
  )
}
if (!existsSync(path.join(tooling, "node_modules"))) {
  run("bun", ["install", "--frozen-lockfile", "--silent"], tooling)
}
const { readAssetBundleTar } = (await import(path.join(tooling, "src/asset-bundle-pack.ts"))) as {
  readAssetBundleTar: (tar: Uint8Array) => { path: string; bytes: Uint8Array }[]
}

/** The files of the kit's bundle: as they lie in this repository, or out of the release's verified tar. */
async function bundleFiles(pin: Pin | Own, refPath: string, ref: { sha256: string }) {
  const name = pin.release
  if (!pin.tarUrl) {
    const folder = path.join(ownKits, name)
    const entries = await readdir(folder, { recursive: true, withFileTypes: true })
    const read = entries
      .filter((entry) => entry.isFile())
      .map(async (entry) => {
        const file = path.join(entry.parentPath, entry.name)
        const inside = path.relative(folder, file).split(path.sep).join("/")
        return [inside, new Uint8Array(await readFile(file))] as const
      })
    return new Map<string, Uint8Array>(await Promise.all(read))
  }
  if (!/\/releases\/download\/[a-z0-9-]+-v\d+\/[^/]+\.tar$/.test(pin.tarUrl)) {
    throw new Error(
      `${name}: tarUrl must name an immutable ${name}-v<N> release, not ${pin.tarUrl}`,
    )
  }

  // Download (or reuse) the tar and check the pin before anything reads it.
  const cache = path.join(root, `.artifacts/${name}`)
  const tarPath = path.join(cache, `${name}.tar`)
  await mkdir(cache, { recursive: true })
  let tar = existsSync(tarPath) ? new Uint8Array(await readFile(tarPath)) : null
  if (!tar || sha256(tar) !== pin.tarSha256) {
    const response = await fetch(pin.tarUrl)
    if (!response.ok) {
      throw new Error(`${name}: GET ${pin.tarUrl} returned HTTP ${response.status}`)
    }
    tar = new Uint8Array(await response.arrayBuffer())
    if (sha256(tar) !== pin.tarSha256) {
      throw new Error(
        `${name}: release tar sha256 ${sha256(tar)} does not match the pinned ${pin.tarSha256}`,
      )
    }
    await writeFile(tarPath, tar)
  }
  // The sidecar carries Zoo's pin, never the downloaded one.
  await writeFile(`${tarPath}.sha256`, `${pin.tarSha256}  ${name}.tar\n`)
  const verified = JSON.parse(
    run("bun", [
      path.join(tooling, "scripts/pack-asset-bundle.ts"),
      "--verify",
      tarPath,
      "--ref",
      refPath,
    ]),
  ) as { verified: boolean; profile: string; manifest: string }
  if (!verified.verified || verified.profile !== pin.profile || verified.manifest !== ref.sha256) {
    throw new Error(`${name}: unexpected verification result ${JSON.stringify(verified)}`)
  }

  // Extract the verified closure with asset-tooling's own strict tar reader.
  return new Map(readAssetBundleTar(tar).map((entry) => [entry.path, entry.bytes]))
}

/** Which build a staged kit is, for its provenance file. */
const origin = (pin: Pin | Own, manifestSha256: string) =>
  pin.tarUrl
    ? { tarSha256: pin.tarSha256, manifestSha256, assetToolingCommit: pin.assetToolingCommit }
    : { manifestSha256 }
const from = (pin: Pin | Own) =>
  pin.tarUrl
    ? `release ${pin.release} (tar ${pin.tarSha256.slice(0, 12)})`
    : `assets/kits/${pin.release}`

for (const [index, { extension }] of releases.entries()) {
  const pin = pins[index]!
  const name = pin.release
  const lineage = await readJson<Lineage | AnimalLineage | SoundLineage>(
    await releaseFile(pin, "lineage.json"),
  )
  const refPath = await releaseFile(pin, "export.ref.json")
  if (lineage.release !== name) {
    throw new Error(`${name}: lineage.json is for release ${lineage.release}`)
  }
  const ref = await readJson<{ sha256: string }>(refPath)
  const files = await bundleFiles(pin, refPath, ref)
  if (extension === "wav") {
    await stageSoundBundle(pin, lineage as SoundLineage, ref.sha256, files)
    continue
  }
  if (extension === "gltf") {
    if (name === "animal-animations") {
      await stageGaits(pin, ref.sha256, files)
    } else if ("animals" in lineage) {
      await stageCharacterBundle(pin, lineage, ref.sha256, files)
    } else {
      await stageMaterialBundle(pin, ref.sha256, files)
    }
    continue
  }
  const manifest = JSON.parse(Buffer.from(files.get("manifest.json")!).toString("utf8")) as {
    assets: ManifestEntry[]
  }
  const plain = lineage as Lineage
  const descriptor =
    extension === "png"
      ? await readJson<EffectDescriptor>(await releaseFile(pin, `${name}.descriptor.json`))
      : null
  if (descriptor && descriptor.schema !== "zoo-effects-descriptor-v1") {
    throw new Error(`${name}: unsupported descriptor ${descriptor.schema}`)
  }

  const out = path.join(root, `apps/web/public/${name}`)
  await rm(out, { recursive: true, force: true })
  await mkdir(out, { recursive: true })
  const pieces: Record<string, Record<string, unknown>> = {}
  for (const [piece, { key, variant }] of Object.entries(pin.pieces)) {
    const entry = manifest.assets.find((asset) => asset.key === key && asset.variant === variant)
    if (!entry) {
      throw new Error(`${name}: the release has no ${key} variant ${variant}`)
    }
    const bytes = files.get(entry.path)!
    if (
      sha256(bytes) !== entry.source.sha256 ||
      plain.parts[piece]?.sha256 !== entry.source.sha256
    ) {
      throw new Error(`${name}: ${piece} does not match the pinned lineage`)
    }
    const file = `${piece}.${extension}`
    await writeFile(path.join(out, file), bytes)
    pieces[piece] = { key, variant, file, sha256: entry.source.sha256, byteLength: bytes.length }
    if (descriptor) {
      const effect = descriptor.effects.find((e) => e.key === key && e.variant === variant)
      if (!effect || effect.png.sha256 !== entry.source.sha256) {
        throw new Error(`${name}: the pinned descriptor does not describe ${key}/${variant}`)
      }
      Object.assign(pieces[piece]!, {
        scale: effect.scale,
        atlas: effect.atlas,
        presets: effect.presets,
      })
    }
  }
  await writeFile(
    path.join(out, `${name.replace(/^zoo-/, "")}.json`),
    `${JSON.stringify(
      {
        schemaVersion: 1,
        release: name,
        ...origin(pin, ref.sha256),
        profile: pin.profile,
        recipe: plain.recipe,
        provenance: plain.provenance,
        pieces,
      },
      null,
      2,
    )}\n`,
  )
  console.log(`Staged ${Object.keys(pieces).length} ${name} pieces from ${from(pin)}`)
}

/**
 * Stages the pinned members of a verified `gltf-resources-v1` bundle into a fresh
 * public/<release>/: the bundle's own manifest.json and each pinned scene with its resources at
 * their bundle-relative paths. Returns every bundle entry and the pinned pieces' own.
 */
async function stageBundleMembers(pin: Pin | Own, files: Map<string, Uint8Array>) {
  const name = pin.release
  const manifestBytes = files.get("manifest.json")!
  const manifest = JSON.parse(Buffer.from(manifestBytes).toString("utf8")) as {
    assets: BundleEntry[]
  }
  const out = path.join(root, `apps/web/public/${name}`)
  await rm(out, { recursive: true, force: true })
  await mkdir(out, { recursive: true })
  await writeFile(path.join(out, "manifest.json"), manifestBytes)
  const write = async (relative: string, bytes: Uint8Array) => {
    await mkdir(path.dirname(path.join(out, relative)), { recursive: true })
    await writeFile(path.join(out, relative), bytes)
  }
  const entries = new Map<string, BundleEntry>()
  for (const [piece, { key, variant }] of Object.entries(pin.pieces)) {
    const entry = manifest.assets.find((asset) => asset.key === key && asset.variant === variant)
    if (!entry) {
      throw new Error(`${name}: the release has no ${key} variant ${variant}`)
    }
    const scene = files.get(entry.path)
    if (!scene || sha256(scene) !== entry.sha256) {
      throw new Error(`${name}: ${piece} does not match its manifest`)
    }
    await write(entry.path, scene)
    for (const resource of entry.resources) {
      const bytes = files.get(resource.path)
      if (!bytes || sha256(bytes) !== resource.sha256) {
        throw new Error(`${name}: ${piece} resource ${resource.path} does not match its manifest`)
      }
      await write(resource.path, bytes)
    }
    entries.set(piece, entry)
  }
  return { out, assets: manifest.assets, entries }
}

/**
 * Stages the pinned ground materials (#205): their bundle members, a provenance manifest with the
 * generator and preset facts of the bundle's own descriptor, and the Basis transcoder that
 * three.js' KTX2 loader needs, from the three.js version the renderer uses.
 */
async function stageMaterialBundle(
  pin: Pin | Own,
  manifestSha256: string,
  files: Map<string, Uint8Array>,
) {
  const name = pin.release
  const { out, assets, entries } = await stageBundleMembers(pin, files)
  // The bundle carries its descriptor as an attachment inside the hash-pinned tar.
  const attachment = assets
    .flatMap((asset) => asset.attachments ?? [])
    .find((candidate) => candidate.name === "procedural-materials-descriptor")
  const descriptorBytes = attachment && files.get(attachment.path)
  if (!descriptorBytes) {
    throw new Error(`${name}: the release has no procedural-materials-descriptor attachment`)
  }
  const descriptor = JSON.parse(Buffer.from(descriptorBytes).toString("utf8")) as MaterialDescriptor
  if (descriptor.schema !== "procedural-materials-kit-descriptor-v1") {
    throw new Error(`${name}: unsupported descriptor ${descriptor.schema}`)
  }
  const pieces: Record<string, Record<string, unknown>> = {}
  for (const [piece, entry] of entries) {
    const material = descriptor.materials.find((candidate) => candidate.key === entry.key)
    if (!material) {
      throw new Error(`${name}: the pinned descriptor does not describe ${entry.key}`)
    }
    pieces[piece] = {
      key: entry.key,
      variant: entry.variant,
      sceneSha256: entry.sha256,
      label: material.label,
      presetSha256: material.presetSha256,
    }
  }
  await writeFile(
    path.join(out, "materials.json"),
    `${JSON.stringify(
      {
        schemaVersion: 1,
        release: name,
        ...origin(pin, manifestSha256),
        profile: pin.profile,
        generator: descriptor.generator,
        pieces,
      },
      null,
      2,
    )}\n`,
  )
  const basis = path.join(root, "apps/web/node_modules/three/examples/jsm/libs/basis")
  await mkdir(path.join(out, "basis"))
  for (const file of ["basis_transcoder.js", "basis_transcoder.wasm"]) {
    await copyFile(path.join(basis, file), path.join(out, "basis", file))
  }
  console.log(`Staged ${entries.size} ${name} materials from ${from(pin)}`)
}

/**
 * Stages the pinned sounds (#121): every clip the bundle's own sound manifest names, at its
 * bundle-relative path, and a provenance manifest with that sound manifest and the clip credits
 * from the bundle's descriptor.
 */
async function stageSoundBundle(
  pin: Pin | Own,
  lineage: SoundLineage,
  manifestSha256: string,
  files: Map<string, Uint8Array>,
) {
  const name = pin.release
  const { assets } = JSON.parse(Buffer.from(files.get("manifest.json")!).toString("utf8")) as {
    assets: ManifestEntry[]
  }
  const pinnedJson = <T>(piece: string) => {
    const wanted = pin.pieces[piece]
    const entry = assets.find(
      (asset) => asset.key === wanted?.key && asset.variant === wanted.variant,
    )
    if (!entry) {
      throw new Error(`${name}: the release has no pinned ${piece}`)
    }
    return JSON.parse(Buffer.from(files.get(entry.path)!).toString("utf8")) as T
  }
  const manifest = pinnedJson<SoundManifest>("manifest")
  const descriptor = pinnedJson<SoundDescriptor>("descriptor")
  if (!SOUND_DESCRIPTORS.includes(descriptor.schema)) {
    throw new Error(`${name}: unsupported descriptor ${descriptor.schema}`)
  }
  const described = new Map(
    descriptor.cues.flatMap((cue) => cue.clips).map((clip) => [clip.id, clip]),
  )

  const out = path.join(root, `apps/web/public/${name}`)
  await rm(out, { recursive: true, force: true })
  await mkdir(path.join(out, "assets"), { recursive: true })
  const clips: { id: string; sha256: string; sources: string[] }[] = []
  let byteLength = 0
  for (const { id, source } of manifest.clips) {
    const bytes = files.get(source.url)
    const clip = described.get(id)
    if (!bytes || !clip || sha256(bytes) !== clip.sha256) {
      throw new Error(`${name}: ${id} does not match the pinned descriptor`)
    }
    if (clip.layers.some((layer) => layer.license !== "CC0-1.0")) {
      throw new Error(`${name}: ${id} has a source that is not CC0-1.0`)
    }
    await writeFile(path.join(out, source.url), bytes)
    byteLength += bytes.length
    const sources = [...new Set(clip.layers.map((layer) => layer.title))]
    clips.push({ id, sha256: clip.sha256, sources })
  }
  const budget = SOUND_BUDGET_BYTES[name] ?? 0
  if (byteLength > budget) {
    throw new Error(`${name}: ${byteLength} clip bytes exceed the ${budget} budget`)
  }
  await writeFile(
    path.join(out, "sounds.json"),
    `${JSON.stringify(
      {
        schemaVersion: 1,
        release: name,
        ...origin(pin, manifestSha256),
        profile: pin.profile,
        recipe: lineage.recipe,
        provenance: lineage.provenance,
        manifest,
        origins: descriptor.archives.map(({ id, title, author, license, evidenceUrl }) => ({
          id,
          title,
          author,
          license,
          evidenceUrl,
        })),
        clips,
      },
      null,
      2,
    )}\n`,
  )
  console.log(`Staged ${clips.length} ${name} clips from ${from(pin)}`)
}

/**
 * Stages the pinned animals: their bundle members and a provenance manifest with the lineage
 * facts the park view needs (clip names, full-size height), plus each walk clip's measured pace.
 */
async function stageCharacterBundle(
  pin: Pin | Own,
  lineage: AnimalLineage,
  manifestSha256: string,
  files: Map<string, Uint8Array>,
) {
  const name = pin.release
  if (lineage.profile !== "quadruped-rigid") {
    throw new Error(`${name}: unexpected lineage profile ${lineage.profile}`)
  }
  const { out, entries } = await stageBundleMembers(pin, files)
  const pieces: Record<string, Record<string, unknown>> = {}
  for (const [piece, entry] of entries) {
    const { key, variant } = entry
    const animal = lineage.animals[key]?.[variant]
    if (animal?.imported.sha256 !== entry.source.sha256) {
      throw new Error(`${name}: ${piece} does not match the pinned lineage`)
    }
    const character = await adaptImportedCharacterBundle({
      manifest: JSON.parse(Buffer.from(files.get("manifest.json")!).toString("utf8")),
      key,
      variant,
      readResource: async (file) => files.get(file)!,
    })
    const walkPace = Number(measureWalkPace(character).toFixed(3))
    character.dispose()
    pieces[piece] = {
      key,
      variant,
      sceneSha256: entry.sha256,
      height: animal.observations.size.height,
      walkPace,
      clips: Object.keys(animal.observations.clips),
      issue: animal.provenance.issue,
      recipe: animal.provenance.recipe,
    }
  }
  await writeFile(
    path.join(out, `${name.replace(/^zoo-/, "")}.json`),
    `${JSON.stringify(
      {
        schemaVersion: 1,
        release: name,
        ...origin(pin, manifestSha256),
        profile: pin.profile,
        license: lineage.license,
        provenance:
          Object.values(lineage.animals).flatMap((variants) => Object.values(variants))[0]
            ?.provenance.generator ?? "",
        pieces,
      },
      null,
      2,
    )}\n`,
  )
  console.log(`Staged ${Object.keys(pieces).length} ${name} pieces from ${from(pin)}`)
}

/**
 * Stages the animals that have their whole set of gaits (`animal-animations`): their bundle members
 * and gaits.json with their heights and the speeds their catalogues give each gait.
 */
async function stageGaits(pin: Pin | Own, manifestSha256: string, files: Map<string, Uint8Array>) {
  const name = pin.release
  const { out, assets, entries } = await stageBundleMembers(pin, files)
  const attached = <T>(entry: BundleEntry, wanted: string) => {
    const attachment = entry.attachments?.find((candidate) => candidate.name === wanted)
    const bytes = attachment && files.get(attachment.path)
    if (!bytes) {
      throw new Error(`${name}: ${entry.key}/${entry.variant} has no ${wanted}`)
    }
    return JSON.parse(Buffer.from(bytes).toString("utf8")) as T
  }
  // One entry of the bundle carries the descriptor of all.
  const describing = assets.find((asset) =>
    asset.attachments?.some(
      ({ name: attachment }) => attachment === "animal-animations-descriptor",
    ),
  )
  const { animals } = attached<{
    animals: { key: string; variant: string; heightMetres: number }[]
  }>(describing!, "animal-animations-descriptor")
  const pieces: Record<string, unknown> = {}
  for (const [piece, entry] of entries) {
    const { key, variant } = entry
    const animal = animals.find((each) => each.key === key && each.variant === variant)
    if (!animal) {
      throw new Error(`${name}: the descriptor does not describe ${key}/${variant}`)
    }
    const { clips } = attached<ClipCatalogue>(entry, "animation-catalogue")
    pieces[piece] = {
      key,
      variant,
      sceneSha256: entry.sha256,
      height: animal.heightMetres,
      paces: Object.fromEntries(
        clips
          .filter((clip) => ["walk", "trot", "gallop"].includes(clip.name))
          .map((clip) => [clip.name, clip.travel!.metresPerSecond]),
      ),
    }
  }
  await writeFile(
    path.join(out, "gaits.json"),
    `${JSON.stringify(
      {
        schemaVersion: 1,
        release: name,
        ...origin(pin, manifestSha256),
        pieces,
      },
      null,
      2,
    )}\n`,
  )
  console.log(`Staged ${entries.size} animals with gaits from ${from(pin)}`)
}

/** One release that is taken file by file, pinned by the list of its files' hashes. */
type FilesPin = { release: string; filesUrl: string; filesSha256: string }

/**
 * Downloads single files of a pinned `<release>-v<N>` (asset-tooling's README, "Following a release
 * with Renovate"): its SHA256SUMS is checked against the pin and every file against that list.
 */
async function pinnedFiles(pin: FilesPin) {
  const { release, filesUrl, filesSha256 } = pin
  const base = filesUrl.slice(0, filesUrl.lastIndexOf("/"))
  if (!/\/releases\/download\/[a-z0-9-]+-v\d+\/SHA256SUMS$/.test(filesUrl)) {
    throw new Error(`${release}: filesUrl must name an immutable ${release}-v<N> release`)
  }
  const cache = path.join(root, `.artifacts/${release}/${path.basename(base)}`)
  await mkdir(cache, { recursive: true })
  const take = async (file: string, wanted: string) => {
    const cached = path.join(cache, file)
    if (existsSync(cached)) {
      const bytes = new Uint8Array(await readFile(cached))
      if (sha256(bytes) === wanted) {
        return bytes
      }
    }
    const response = await fetch(`${base}/${file}`)
    if (!response.ok) {
      throw new Error(`${release}: GET ${base}/${file} returned HTTP ${response.status}`)
    }
    const bytes = new Uint8Array(await response.arrayBuffer())
    if (sha256(bytes) !== wanted) {
      throw new Error(`${release}: ${file} is ${sha256(bytes)}, not the pinned ${wanted}`)
    }
    await writeFile(cached, bytes)
    return bytes
  }
  const list = new TextDecoder().decode(await take("SHA256SUMS", filesSha256))
  const sums = new Map(
    list
      .trim()
      .split("\n")
      .map((line) => {
        const [hash, name] = line.split(/\s+\*?/)
        return [name!, hash!] as const
      }),
  )
  return async (file: string) => {
    const wanted = sums.get(file)
    if (!wanted) {
      throw new Error(`${release}: the pinned release has no ${file}`)
    }
    return take(file, wanted)
  }
}

type PeoplePin = FilesPin & {
  descriptor: string
  people: string[]
  levels: string[]
  families: string[]
  clips: string[]
  items: { file: string; names: string[] }
}
type PeopleDescriptor = {
  schema: string
  slots: string[]
  palette: Record<string, string[]>
  people: {
    id: string
    role: string
    skeleton: string
    scale?: number
    walk: string
    idle: string
    colours: Record<string, string>
  }[]
}
type ClipCatalogue = {
  clips: {
    name: string
    family: string
    seconds: number
    loop: boolean
    props?: { item: string; socket: string }[]
    anchors?: { seatHeightMeters?: number }
    travel?: { metresPerSecond: number }
  }[]
}
type Sockets = {
  sockets: {
    id: string
    joint: string
    translation: number[]
    rotation: number[]
    scale?: number[]
  }[]
}

/**
 * Stages the people of the park: the pinned figures in the levels of detail the park camera needs,
 * the clips they play, what they carry, and people.json with the facts of each from the release.
 */
async function stagePeople() {
  const pin = await readJson<PeoplePin>(path.join(root, "assets/people/toy-people.pin.json"))
  const file = await pinnedFiles(pin)
  const json = async <T>(name: string) =>
    JSON.parse(new TextDecoder().decode(await file(name))) as T
  const out = path.join(root, `apps/web/public/${pin.release}`)
  await rm(out, { recursive: true, force: true })
  await mkdir(out, { recursive: true })
  let byteLength = 0
  const stage = async (name: string) => {
    const bytes = await file(name)
    byteLength += bytes.length
    await writeFile(path.join(out, name), bytes)
    return bytes
  }
  const descriptor = await json<PeopleDescriptor>(pin.descriptor)
  if (descriptor.schema !== "toy-people-v1") {
    throw new Error(`${pin.release}: unsupported descriptor ${descriptor.schema}`)
  }
  const people: Record<string, unknown> = {}
  const skeletons = new Set<string>()
  const textures = new Set<string>()
  for (const id of pin.people) {
    const person = descriptor.people.find((candidate) => candidate.id === id)
    if (!person) {
      throw new Error(`${pin.release}: the release has no ${id}`)
    }
    const { role, skeleton, scale = 1, walk, idle, colours } = person
    skeletons.add(skeleton)
    people[id] = { role, skeleton, scale, walk, idle, colours }
    for (const level of pin.levels) {
      const glb = await stage(`${pin.release}.person.${id}.${level}.glb`)
      const length = new DataView(glb.buffer, glb.byteOffset).getUint32(12, true)
      const scene = JSON.parse(new TextDecoder().decode(glb.subarray(20, 20 + length))) as {
        images?: { uri: string }[]
      }
      for (const { uri } of scene.images ?? []) {
        textures.add(uri)
      }
    }
  }
  for (const texture of textures) {
    await stage(texture)
  }
  const moves: Record<string, unknown> = {}
  for (const skeleton of skeletons) {
    const prefix = `${pin.release}.clips.${skeleton}`
    const { clips } = await json<ClipCatalogue>(`${prefix}.everyday.animation-catalogue.json`)
    const { sockets } = await json<Sockets>(`${prefix}.everyday.humanoid-sockets.json`)
    const files = pin.families.map((family) => `${prefix}.${family}.glb`)
    for (const name of files) {
      await stage(name)
    }
    const wanted = clips.filter(({ name }) => pin.clips.includes(name))
    // Children have no clips for heavy work; everybody else has all of them.
    if (skeleton !== "child" && wanted.length !== pin.clips.length) {
      throw new Error(`${pin.release}: ${skeleton} lacks some of the pinned clips`)
    }
    const held = new Set([
      "hand_r.hang",
      ...wanted.flatMap((clip) => (clip.props ?? []).map((prop) => prop.socket)),
    ])
    moves[skeleton] = {
      files,
      clips: Object.fromEntries(
        wanted.map(({ name, seconds, loop, props = [], anchors, travel }) => [
          name,
          {
            seconds,
            loop,
            speed: travel?.metresPerSecond ?? 0,
            props: props.map(({ item, socket }) => ({ item, socket })),
            seat: anchors?.seatHeightMeters ?? 0,
          },
        ]),
      ),
      sockets: Object.fromEntries(
        sockets
          .filter(({ id }) => held.has(id))
          .map(({ id, joint, translation, rotation, scale }) => [
            id,
            { joint, translation, rotation, scale: scale?.[0] ?? 1 },
          ]),
      ),
    }
  }
  await stage(pin.items.file)
  await writeFile(
    path.join(out, "people.json"),
    `${JSON.stringify(
      {
        schemaVersion: 1,
        release: pin.release,
        filesSha256: pin.filesSha256,
        slots: descriptor.slots,
        palette: descriptor.palette,
        people,
        skeletons: moves,
        props: { file: pin.items.file, items: pin.items.names },
      },
      null,
      2,
    )}\n`,
  )
  console.log(
    `Staged ${pin.people.length} ${pin.release} figures (${(byteLength / 1e6).toFixed(1)} MB) from ${pin.filesUrl.split("/").at(-2)}`,
  )
}

/** Stages the HUD's icons, which HudIcon.tsx names: the SVG files of assets/icons/zoo-hud. */
async function stageIcons() {
  const from = path.join(root, "assets/icons/zoo-hud")
  const out = path.join(root, "apps/web/public/zoo-hud")
  await rm(out, { recursive: true, force: true })
  await mkdir(out, { recursive: true })
  const icons = (await readdir(from)).filter((file) => file.endsWith(".svg"))
  await Promise.all(icons.map((file) => copyFile(path.join(from, file), path.join(out, file))))
  console.log(`Staged ${icons.length} icons from assets/icons/zoo-hud`)
}

await stagePeople()
await stageIcons()
