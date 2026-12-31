// Stages the kits for the web build (#59 S2, #86, #112, #205, #121):
// `zoo-scenery` and `zoo-buildings` meshes, `zoo-effects` particle flipbooks, the animated `zoo-animals` characters,
// the `procedural-materials` ground materials, the `zoo-sounds` clips, the `zoo-ambience` loops and the `toy-people`.
//
// assets/<dir>/<kit>.kit.json names the pieces the page uses of a kit. Zoo's own kits lie unpacked in
// assets/kits/<kit>/ (kits/README.md). A kit it shares with other games is one immutable `<release>-v<N>`
// build, pinned in assets/kits/<release>.pin.json, which Renovate moves to newer builds. scripts/fetch-kits.sh
// downloads it, checks it against the pin and puts it into target/kits/<release>/: a tar unpacked, with the
// tar beside it as kit.tar, single files as they are named (asset-tooling docs/kits-in-games.md). This script
// downloads nothing.
//
// `zoo-animals`, `animal-animations` and `procedural-materials` are `gltf-resources-v1` bundles, and their
// staged directories keep the bundle layout (manifest.json, each named scene and its resources) so 3d-lab's
// bundle adapter reads them unchanged. The materials' textures are KTX2, so three.js' Basis transcoder is
// staged beside them. `zoo-sounds` and `zoo-ambience` are `audio-wav-v1` bundles whose own sound manifests
// name the clips to stage.
//
// Every staged file is checked against its bundle's manifest, and the files plus a provenance manifest go to
// apps/web/public/<release>/. Any mismatch fails the build.
//
//   bun run assets        # scripts/fetch-kits.sh, then this script

import { createHash } from "node:crypto"
import { existsSync } from "node:fs"
import { copyFile, mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises"
import path from "node:path"
import { fileURLToPath } from "node:url"

import { adaptImportedCharacterBundle } from "@moritzbrantner/three-d-renderer/imported-character"

import { measureWalkPace } from "./walk-pace"

/** What Zoo uses of a kit: assets/<dir>/<kit>.kit.json. */
type Pieces = {
  release: string
  profile: string
  pieces: Record<string, { key: string; variant: string }>
}
/** A kit with the folder its bundle lies in, and for a shared kit the pinned tar it was fetched from. */
type Kit = Pieces & { folder: string; tarSha256?: string }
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
/** Where scripts/fetch-kits.sh puts the pinned builds of the shared kits. */
const fetchedKits = path.join(root, "target/kits")
/** The page fetches every sound clip at start, so each release's total size is capped. */
const SOUND_BUDGET_BYTES: Record<string, number> = {
  "zoo-sounds": 1_500_000,
  "zoo-ambience": 8_000_000,
}
/** Version 2 adds looping cues; the fields read here are the same in both. */
const SOUND_DESCRIPTORS = ["sound-bundle-descriptor-v1", "sound-bundle-descriptor-v2"]
const sha256 = (bytes: Uint8Array) => createHash("sha256").update(bytes).digest("hex")

const readJson = async <T>(file: string) => JSON.parse(await readFile(file, "utf8")) as T
const parse = <T>(bytes: Uint8Array) => JSON.parse(Buffer.from(bytes).toString("utf8")) as T

/** A shared kit's pin, or null for a kit of this repository. */
async function readPin<T>(release: string) {
  const file = path.join(ownKits, `${release}.pin.json`)
  return existsSync(file) ? readJson<T>(file) : null
}
const notFetched = (release: string, what: string) =>
  new Error(
    `${release}: target/kits/${release} has no ${what} of the build that assets/kits/${release}.pin.json names: run scripts/fetch-kits.sh`,
  )

/** What the page takes of a kit and where the kit lies: in this repository, or fetched by its pin. */
async function readKit(file: string): Promise<Kit> {
  const pieces = await readJson<Pieces>(path.join(root, file))
  const name = pieces.release
  const pin = await readPin<{ tarSha256: string }>(name)
  if (!pin) {
    return { ...pieces, folder: path.join(ownKits, name) }
  }
  const folder = path.join(fetchedKits, name)
  const tar = path.join(folder, "kit.tar")
  if (!existsSync(tar) || sha256(await readFile(tar)) !== pin.tarSha256) {
    throw notFetched(name, "kit.tar")
  }
  return { ...pieces, folder, tarSha256: pin.tarSha256 }
}

/** The files of a kit's bundle by their path in it. Beside a fetched one lie its tar and the fetch script's notes. */
async function bundleFiles(kit: Kit) {
  const entries = await readdir(kit.folder, { recursive: true, withFileTypes: true })
  const read = entries
    .filter((entry) => entry.isFile() && entry.name !== "kit.tar" && !entry.name.startsWith("."))
    .map(async (entry) => {
      const file = path.join(entry.parentPath, entry.name)
      const inside = path.relative(kit.folder, file).split(path.sep).join("/")
      return [inside, new Uint8Array(await readFile(file))] as const
    })
  return new Map<string, Uint8Array>(await Promise.all(read))
}

/** Which build a staged kit is, for its provenance file. */
const origin = (kit: Kit, manifestSha256: string) =>
  kit.tarSha256 ? { tarSha256: kit.tarSha256, manifestSha256 } : { manifestSha256 }
const from = (kit: Kit) =>
  kit.tarSha256
    ? `release ${kit.release} (tar ${kit.tarSha256.slice(0, 12)})`
    : `assets/kits/${kit.release}`

const releases = [
  { file: "assets/scenery/zoo-scenery.kit.json", extension: "glb" },
  { file: "assets/scenery/zoo-buildings.kit.json", extension: "glb" },
  { file: "assets/effects/zoo-effects.kit.json", extension: "png" },
  { file: "assets/animals/zoo-animals.kit.json", extension: "gltf" },
  { file: "assets/animals/animal-animations.kit.json", extension: "gltf" },
  { file: "assets/materials/procedural-materials.kit.json", extension: "gltf" },
  { file: "assets/sounds/zoo-sounds.kit.json", extension: "wav" },
  { file: "assets/sounds/zoo-ambience.kit.json", extension: "wav" },
] as const

for (const { file, extension } of releases) {
  const kit = await readKit(file)
  const name = kit.release
  const files = await bundleFiles(kit)
  const manifestSha256 = sha256(files.get("manifest.json")!)
  // A kit of this repository says what it was made from; a shared kit's tar does not carry that.
  const lineageBytes = files.get("lineage.json")
  const lineage = lineageBytes ? parse<Lineage | AnimalLineage | SoundLineage>(lineageBytes) : null
  if (lineage && lineage.release !== name) {
    throw new Error(`${name}: lineage.json is for release ${lineage.release}`)
  }
  if (extension === "wav") {
    await stageSoundBundle(kit, lineage as SoundLineage, manifestSha256, files)
    continue
  }
  if (extension === "gltf") {
    if (name === "animal-animations") {
      await stageGaits(kit, manifestSha256, files)
    } else if (lineage && "animals" in lineage) {
      await stageCharacterBundle(kit, lineage, manifestSha256, files)
    } else {
      await stageMaterialBundle(kit, manifestSha256, files)
    }
    continue
  }
  const manifest = parse<{ assets: ManifestEntry[] }>(files.get("manifest.json")!)
  const plain = lineage as Lineage | null
  const descriptor =
    extension === "png" ? parse<EffectDescriptor>(files.get(`${name}.descriptor.json`)!) : null
  if (descriptor && descriptor.schema !== "zoo-effects-descriptor-v1") {
    throw new Error(`${name}: unsupported descriptor ${descriptor.schema}`)
  }

  const out = path.join(root, `apps/web/public/${name}`)
  await rm(out, { recursive: true, force: true })
  await mkdir(out, { recursive: true })
  const pieces: Record<string, Record<string, unknown>> = {}
  for (const [piece, { key, variant }] of Object.entries(kit.pieces)) {
    const entry = manifest.assets.find((asset) => asset.key === key && asset.variant === variant)
    if (!entry) {
      throw new Error(`${name}: the release has no ${key} variant ${variant}`)
    }
    const bytes = files.get(entry.path)
    if (!bytes || sha256(bytes) !== entry.source.sha256) {
      throw new Error(`${name}: ${piece} does not match its manifest`)
    }
    if (plain && plain.parts[piece]?.sha256 !== entry.source.sha256) {
      throw new Error(`${name}: ${piece} does not match the lineage`)
    }
    const file = `${piece}.${extension}`
    await writeFile(path.join(out, file), bytes)
    pieces[piece] = { key, variant, file, sha256: entry.source.sha256, byteLength: bytes.length }
    if (descriptor) {
      const effect = descriptor.effects.find((e) => e.key === key && e.variant === variant)
      if (!effect || effect.png.sha256 !== entry.source.sha256) {
        throw new Error(`${name}: the descriptor does not describe ${key}/${variant}`)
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
        ...origin(kit, manifestSha256),
        profile: kit.profile,
        ...(plain && { recipe: plain.recipe, provenance: plain.provenance }),
        pieces,
      },
      null,
      2,
    )}\n`,
  )
  console.log(`Staged ${Object.keys(pieces).length} ${name} pieces from ${from(kit)}`)
}

/**
 * Stages the pinned members of a verified `gltf-resources-v1` bundle into a fresh
 * public/<release>/: the bundle's own manifest.json and each pinned scene with its resources at
 * their bundle-relative paths. Returns every bundle entry and the pinned pieces' own.
 */
async function stageBundleMembers(kit: Kit, files: Map<string, Uint8Array>) {
  const name = kit.release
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
  for (const [piece, { key, variant }] of Object.entries(kit.pieces)) {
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
  kit: Kit,
  manifestSha256: string,
  files: Map<string, Uint8Array>,
) {
  const name = kit.release
  const { out, assets, entries } = await stageBundleMembers(kit, files)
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
        ...origin(kit, manifestSha256),
        profile: kit.profile,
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
  console.log(`Staged ${entries.size} ${name} materials from ${from(kit)}`)
}

/**
 * Stages the pinned sounds (#121): every clip the bundle's own sound manifest names, at its
 * bundle-relative path, and a provenance manifest with that sound manifest and the clip credits
 * from the bundle's descriptor.
 */
async function stageSoundBundle(
  kit: Kit,
  lineage: SoundLineage,
  manifestSha256: string,
  files: Map<string, Uint8Array>,
) {
  const name = kit.release
  const { assets } = JSON.parse(Buffer.from(files.get("manifest.json")!).toString("utf8")) as {
    assets: ManifestEntry[]
  }
  const pinnedJson = <T>(piece: string) => {
    const wanted = kit.pieces[piece]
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
        ...origin(kit, manifestSha256),
        profile: kit.profile,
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
  console.log(`Staged ${clips.length} ${name} clips from ${from(kit)}`)
}

/**
 * Stages the pinned animals: their bundle members and a provenance manifest with the lineage
 * facts the park view needs (clip names, full-size height), plus each walk clip's measured pace.
 */
async function stageCharacterBundle(
  kit: Kit,
  lineage: AnimalLineage,
  manifestSha256: string,
  files: Map<string, Uint8Array>,
) {
  const name = kit.release
  if (lineage.profile !== "quadruped-rigid") {
    throw new Error(`${name}: unexpected lineage profile ${lineage.profile}`)
  }
  const { out, entries } = await stageBundleMembers(kit, files)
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
        ...origin(kit, manifestSha256),
        profile: kit.profile,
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
  console.log(`Staged ${Object.keys(pieces).length} ${name} pieces from ${from(kit)}`)
}

/**
 * Stages the animals that have their whole set of gaits (`animal-animations`): their bundle members
 * and gaits.json with their heights and the speeds their catalogues give each gait.
 */
async function stageGaits(kit: Kit, manifestSha256: string, files: Map<string, Uint8Array>) {
  const name = kit.release
  const { out, assets, entries } = await stageBundleMembers(kit, files)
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
        ...origin(kit, manifestSha256),
        pieces,
      },
      null,
      2,
    )}\n`,
  )
  console.log(`Staged ${entries.size} animals with gaits from ${from(kit)}`)
}

/** What Zoo uses of the people's kit: assets/people/toy-people.kit.json. */
type PeopleKit = {
  release: string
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
  const kit = await readJson<PeopleKit>(path.join(root, "assets/people/toy-people.kit.json"))
  // The kit is pinned by the list of its files' hashes; the fetch script checked every file against it.
  const pin = await readPin<{ filesUrl: string; filesSha256: string }>(kit.release)
  if (!pin) {
    throw new Error(`${kit.release}: assets/kits/${kit.release}.pin.json is missing`)
  }
  const file = async (name: string) => {
    const fetched = path.join(fetchedKits, kit.release, name)
    if (!existsSync(fetched)) {
      throw notFetched(kit.release, name)
    }
    return new Uint8Array(await readFile(fetched))
  }
  const json = async <T>(name: string) => parse<T>(await file(name))
  const out = path.join(root, `apps/web/public/${kit.release}`)
  await rm(out, { recursive: true, force: true })
  await mkdir(out, { recursive: true })
  let byteLength = 0
  const stage = async (name: string) => {
    const bytes = await file(name)
    byteLength += bytes.length
    await writeFile(path.join(out, name), bytes)
    return bytes
  }
  const descriptor = await json<PeopleDescriptor>(kit.descriptor)
  if (descriptor.schema !== "toy-people-v1") {
    throw new Error(`${kit.release}: unsupported descriptor ${descriptor.schema}`)
  }
  const people: Record<string, unknown> = {}
  const skeletons = new Set<string>()
  const textures = new Set<string>()
  for (const id of kit.people) {
    const person = descriptor.people.find((candidate) => candidate.id === id)
    if (!person) {
      throw new Error(`${kit.release}: the release has no ${id}`)
    }
    const { role, skeleton, scale = 1, walk, idle, colours } = person
    skeletons.add(skeleton)
    people[id] = { role, skeleton, scale, walk, idle, colours }
    for (const level of kit.levels) {
      const glb = await stage(`${kit.release}.person.${id}.${level}.glb`)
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
    const prefix = `${kit.release}.clips.${skeleton}`
    const { clips } = await json<ClipCatalogue>(`${prefix}.everyday.animation-catalogue.json`)
    const { sockets } = await json<Sockets>(`${prefix}.everyday.humanoid-sockets.json`)
    const files = kit.families.map((family) => `${prefix}.${family}.glb`)
    for (const name of files) {
      await stage(name)
    }
    const wanted = clips.filter(({ name }) => kit.clips.includes(name))
    // Children have no clips for heavy work; everybody else has all of them.
    if (skeleton !== "child" && wanted.length !== kit.clips.length) {
      throw new Error(`${kit.release}: ${skeleton} lacks some of the pinned clips`)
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
  await stage(kit.items.file)
  await writeFile(
    path.join(out, "people.json"),
    `${JSON.stringify(
      {
        schemaVersion: 1,
        release: kit.release,
        filesSha256: pin.filesSha256,
        slots: descriptor.slots,
        palette: descriptor.palette,
        people,
        skeletons: moves,
        props: { file: kit.items.file, items: kit.items.names },
      },
      null,
      2,
    )}\n`,
  )
  console.log(
    `Staged ${kit.people.length} ${kit.release} figures (${(byteLength / 1e6).toFixed(1)} MB) from ${pin.filesUrl.split("/").at(-2)}`,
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
