import type { ImportedCharacterAsset } from "@moritzbrantner/three-d-renderer/imported-character"
import { type BufferGeometry, type Mesh, type Object3D, Vector3 } from "three"

const SAMPLES = 48
/** Parts and vertices this close to the ground in the standing pose make up a foot's sole. */
const SOLE_HEIGHT = 0.02

type Sole = { part: Object3D; centre: Vector3 }

/**
 * The full-size ground speed, in metres per second, that a character's `walk` clip is made for
 * (#112): how fast its feet travel backwards while they carry it (the models face +x and walk on
 * the spot), averaged over the feet. An animal moving at this speed does not slide. 3d-lab's
 * runtime poses the character; this only reads where the soles end up.
 */
export function measureWalkPace(asset: ImportedCharacterAsset): number {
  const walk = asset.clips.find((clip) => clip.name === "walk")
  if (!walk) {
    throw new Error(`${asset.resourceKey} has no walk clip`)
  }
  const instance = asset.createInstance()
  try {
    const pose = (clip: string, seconds: number) => {
      instance.seek(clip, seconds)
      instance.root.updateMatrixWorld(true)
    }
    pose("idle", 0)
    const soles = findSoles(instance.root)
    const tracks = Array.from({ length: SAMPLES }, (_, sample) => {
      pose("walk", (sample / SAMPLES) * walk.duration)
      return soles.map(({ part, centre }) => centre.clone().applyMatrix4(part.matrixWorld).x)
    })
    const paces = soles.map((_, foot) => {
      const backwards = tracks
        .map((track, sample) => track[foot]! - tracks[(sample + 1) % SAMPLES]![foot]!)
        .filter((distance) => distance > 0)
      return (
        (backwards.reduce((sum, distance) => sum + distance, 0) / backwards.length) *
        (SAMPLES / walk.duration)
      )
    })
    const pace = paces.reduce((sum, value) => sum + value, 0) / paces.length
    if (!(pace > 0)) {
      throw new Error(`${asset.resourceKey} has no feet that walk`)
    }
    return pace
  } finally {
    instance.dispose()
  }
}

/** The parts standing on the ground in the current pose, each with the centre of its sole. */
function findSoles(root: Object3D): Sole[] {
  const soles: Sole[] = []
  root.traverse((part) => {
    const geometry = (part as Partial<Mesh>).geometry as BufferGeometry | undefined
    const positions = geometry?.getAttribute("position")
    if (!positions) {
      return
    }
    const sole = Array.from({ length: positions.count }, (_, index) =>
      new Vector3().fromBufferAttribute(positions, index),
    ).filter((vertex) => vertex.clone().applyMatrix4(part.matrixWorld).y < SOLE_HEIGHT)
    if (sole.length > 0) {
      const centre = sole.reduce((sum, vertex) => sum.add(vertex), new Vector3())
      soles.push({ part, centre: centre.divideScalar(sole.length) })
    }
  })
  return soles
}
