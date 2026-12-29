import type { ThreeSceneRenderer } from "@moritzbrantner/three-d-renderer"
import {
  BufferGeometry,
  Float32BufferAttribute,
  type AnimationClip,
  type Group,
  type Mesh,
  type MeshStandardMaterial,
  type Object3D,
  type Texture,
} from "three"
import { MeshoptDecoder } from "three/examples/jsm/libs/meshopt_decoder.module.js"
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js"
import { KTX2Loader } from "three/examples/jsm/loaders/KTX2Loader.js"

import { bakePoses, figureGeometry, type BakedPoses } from "./people-crowd"
import { terrainUrl } from "./terrain-manifest"

// The asset-tooling `toy-people` Zoo stages (scripts/stage-asset-releases.ts): visitors, keepers,
// janitors, mechanics and vendors in two levels of detail, the clips they play and what they carry,
// all on one atlas. Every park-view mount loads its own copies, because the atlas' GPU format
// depends on its renderer, and disposes them with it.

export type Skeleton = "adult" | "broad" | "child"
export type PersonRole = "visitor" | "keeper" | "janitor" | "mechanic" | "vendor"
/** From near to far. The park camera never comes near enough for the kit's closest level. */
export type PersonLevel = "lod1" | "lod2"
export const PERSON_LEVELS: readonly PersonLevel[] = ["lod1", "lod2"]

export type CastMember = {
  role: PersonRole
  skeleton: Skeleton
  /** Already in the person's file; the clips' speeds are multiplied by it. */
  scale: number
  walk: string
  idle: string
  /** The person's own colour of each slot they wear. */
  colours: Record<string, string>
}

export type ClipFacts = {
  seconds: number
  loop: boolean
  /** Ground speed of the feet, in metres a second of the skeleton at full size. */
  speed: number
  /** What the clip holds, and the socket that holds it. */
  props: { item: string; socket: string }[]
  /** Where a sitting clip expects the seat. */
  seat: number
}

export type Socket = {
  joint: string
  translation: [number, number, number]
  rotation: [number, number, number, number]
  scale: number
}

export type PeopleManifest = {
  schemaVersion: 1
  release: string
  filesSha256: string
  slots: string[]
  palette: Record<string, string[]>
  people: Record<string, CastMember>
  skeletons: Record<
    Skeleton,
    { files: string[]; clips: Record<string, ClipFacts>; sockets: Record<string, Socket> }
  >
  /** The file with what people hold, a node per item. */
  props: { file: string; items: string[] }
}

export type PeopleKit = {
  manifest: PeopleManifest
  poses: Record<Skeleton, BakedPoses>
  /** Person → level → their mesh, in metres at rest. */
  figures: ReadonlyMap<string, Record<PersonLevel, BufferGeometry>>
  /** Item → its mesh, in metres about its grip. */
  items: ReadonlyMap<string, BufferGeometry>
  /** The one material everybody and everything they carry shares. */
  material: MeshStandardMaterial
  dispose(): void
}

const peopleUrl = (file: string) => new URL(`toy-people/${file}`, document.baseURI).href

/** Hands every file the same decoded atlas; without it each would transcode its own copy. */
class SharedAtlas extends KTX2Loader {
  private readonly textures = new Map<string, Promise<Texture>>()

  override load(
    url: string,
    onLoad: (texture: never) => void,
    _onProgress?: (event: ProgressEvent) => void,
    onError?: (error: unknown) => void,
  ) {
    let texture = this.textures.get(url)
    if (!texture) {
      texture = new Promise<Texture>((resolve, reject) => {
        super.load(url, resolve, undefined, reject)
      })
      this.textures.set(url, texture)
    }
    texture.then((shared) => onLoad(shared as never)).catch((error: unknown) => onError?.(error))
  }
}

const meshOf = (root: Object3D, name: string): Mesh => {
  let found: Mesh | null = null
  root.traverse((node) => {
    if ((node as Mesh).isMesh) {
      found ??= node as Mesh
    }
  })
  if (!found) {
    throw new Error(`toy-people: ${name} has no mesh`)
  }
  return found
}

/** An item's points with its node's unpacking applied, so one matrix places it in a hand. */
function itemGeometry(node: Object3D, name: string): BufferGeometry {
  const mesh = meshOf(node, name)
  node.updateMatrixWorld(true)
  const source = mesh.geometry.clone()
  const position = source.getAttribute("position")
  const points = new Float32Array(position.count * 3)
  const at = mesh.position.clone()
  for (let index = 0; index < position.count; index += 1) {
    at.fromBufferAttribute(position, index).applyMatrix4(mesh.matrixWorld)
    at.toArray(points, index * 3)
  }
  const geometry = new BufferGeometry()
  geometry.setIndex(source.index)
  geometry.setAttribute("position", new Float32BufferAttribute(points, 3))
  for (const attribute of ["normal", "uv", "color"]) {
    geometry.setAttribute(attribute, source.getAttribute(attribute))
  }
  return geometry
}

async function loadManifest(): Promise<PeopleManifest> {
  const response = await fetch(peopleUrl("people.json"))
  if (!response.ok) {
    throw new Error(`toy-people/people.json: HTTP ${response.status}`)
  }
  const manifest = (await response.json()) as PeopleManifest
  if (manifest.schemaVersion !== 1 || manifest.release !== "toy-people") {
    throw new Error("toy-people/people.json is not a staged toy-people release")
  }
  return manifest
}

/** Loads the park's people for one mount; the caller owns `dispose()`. */
export async function loadPeopleKit(
  renderer: Pick<ThreeSceneRenderer, "configureTextureLoader">,
): Promise<PeopleKit> {
  const manifest = await loadManifest()
  const atlas = new SharedAtlas().setTranscoderPath(terrainUrl("basis/").href)
  renderer.configureTextureLoader(atlas)
  const loader = new GLTFLoader().setMeshoptDecoder(MeshoptDecoder).setKTX2Loader(atlas)
  try {
    const people = Object.entries(manifest.people)
    const skeletons = Object.entries(manifest.skeletons) as [
      Skeleton,
      PeopleManifest["skeletons"][Skeleton],
    ][]
    const [scenes, clips, props] = await Promise.all([
      Promise.all(
        people.flatMap(([id]) =>
          PERSON_LEVELS.map(async (level): Promise<[string, PersonLevel, Group]> => [
            id,
            level,
            (await loader.loadAsync(peopleUrl(`toy-people.person.${id}.${level}.glb`))).scene,
          ]),
        ),
      ),
      Promise.all(
        skeletons.map(async ([skeleton, { files, clips: wanted }]) => {
          const loaded = await Promise.all(files.map((file) => loader.loadAsync(peopleUrl(file))))
          const animations = loaded
            .flatMap((file) => file.animations)
            .filter((clip) => wanted[clip.name])
          return [skeleton, animations] as [Skeleton, AnimationClip[]]
        }),
      ),
      loader.loadAsync(peopleUrl(manifest.props.file)),
    ])

    const figures = new Map<string, Record<PersonLevel, BufferGeometry>>()
    const poses = {} as Record<Skeleton, BakedPoses>
    const shared = meshOf(scenes[0]![2], people[0]![0]).material as MeshStandardMaterial
    for (const [id, level, scene] of scenes) {
      const levels = figures.get(id) ?? ({} as Record<PersonLevel, BufferGeometry>)
      levels[level] = figureGeometry(scene)
      figures.set(id, levels)
    }
    for (const [skeleton, animations] of clips) {
      const missing = Object.keys(manifest.skeletons[skeleton].clips).filter(
        (name) => !animations.some((clip) => clip.name === name),
      )
      if (missing.length > 0) {
        throw new Error(`toy-people: the ${skeleton} skeleton lacks ${missing.join(", ")}`)
      }
      const [example] = people.find(([, member]) => member.skeleton === skeleton)!
      const figure = scenes.find(([id, level]) => id === example && level === "lod2")![2]
      poses[skeleton] = await bakePoses(figure, animations)
    }
    const items = new Map(
      manifest.props.items.map((name) => {
        const node = props.scene.getObjectByName(name)
        if (!node) {
          throw new Error(`toy-people: nobody made a ${name}`)
        }
        return [name, itemGeometry(node, name)] as const
      }),
    )
    return {
      manifest,
      poses,
      figures,
      items,
      material: shared,
      dispose: () => {
        for (const levels of figures.values()) {
          for (const geometry of Object.values(levels)) {
            geometry.dispose()
          }
        }
        for (const geometry of items.values()) {
          geometry.dispose()
        }
        for (const { texture } of Object.values(poses)) {
          texture.dispose()
        }
        shared.map?.dispose()
        shared.dispose()
      },
    }
  } finally {
    atlas.dispose()
  }
}
