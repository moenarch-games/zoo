import {
  AnimationMixer,
  BufferGeometry,
  CircleGeometry,
  Color,
  DataTexture,
  DynamicDrawUsage,
  FloatType,
  Float32BufferAttribute,
  InstancedBufferAttribute,
  InstancedMesh,
  Matrix4,
  MeshBasicMaterial,
  NearestFilter,
  Quaternion,
  RGBAFormat,
  Vector3,
  type AnimationClip,
  type Material,
  type MeshStandardMaterial,
  type Object3D,
  type SkinnedMesh,
} from "three"

// Draws many toy people with one draw call per figure model, after asset-tooling's
// src/browser/toy-crowd.ts (docs/toy-people.md, "A crowd"): the clips are baked once into a texture
// of joint matrices and the vertex shader poses every figure from it. Zoo adds the cross-fade
// between two clips, one table of colours for the whole park, and the joints on the CPU, which put
// tools into hands.

const FRAMES_PER_SECOND = 15
/** Texels a joint takes: the three upper rows of its matrix. */
const ROWS = 3
/** Colour slots of a figure (the kit's `slots`). */
const SLOTS = 13

/** Where a clip lies in the baked texture. */
export type BakedClip = { row: number; frames: number }
export type BakedPoses = {
  texture: DataTexture
  data: Float32Array
  width: number
  clips: ReadonlyMap<string, BakedClip>
  joints: ReadonlyMap<string, { index: number; rest: Matrix4 }>
}

function skinOf(figure: Object3D): SkinnedMesh {
  let skinned: SkinnedMesh | null = null
  figure.traverse((node) => {
    if ((node as SkinnedMesh).isSkinnedMesh) {
      skinned = node as SkinnedMesh
    }
  })
  if (!skinned) {
    throw new Error("toy-people: the figure has no skin")
  }
  return skinned
}

/** Lets the page breathe between clips: baking them all takes a phone a second or two. */
const breathe = () => new Promise<void>((resolve) => setTimeout(resolve))

/** Bakes `clips` for the skeleton of `figure`, a person as it was loaded. */
export async function bakePoses(
  figure: Object3D,
  clips: readonly AnimationClip[],
): Promise<BakedPoses> {
  const skinned = skinOf(figure)
  const { bones } = skinned.skeleton
  const width = bones.length * ROWS
  const table = new Map<string, BakedClip>()
  let rows = 0
  for (const clip of clips) {
    const frames = Math.max(2, Math.round(clip.duration * FRAMES_PER_SECOND) + 1)
    table.set(clip.name, { row: rows, frames })
    rows += frames
  }
  const data = new Float32Array(width * rows * 4)
  const mixer = new AnimationMixer(figure)
  const matrix = new Matrix4()
  const toMesh = new Matrix4()
  figure.updateMatrixWorld(true)
  toMesh.copy(skinned.matrixWorld).invert()
  const rest = bones.map((bone) => new Matrix4().multiplyMatrices(toMesh, bone.matrixWorld))
  const undo = rest.map((bone) => bone.clone().invert())
  let started = performance.now()
  for (const clip of clips) {
    const { row, frames } = table.get(clip.name)!
    const action = mixer.clipAction(clip).play()
    for (let frame = 0; frame < frames; frame += 1) {
      action.time = Math.min((clip.duration * frame) / (frames - 1), clip.duration - 1e-4)
      mixer.update(0)
      figure.updateMatrixWorld(true)
      for (const [joint, bone] of bones.entries()) {
        const e = matrix.multiplyMatrices(toMesh, bone.matrixWorld).multiply(undo[joint]!).elements
        for (let k = 0; k < ROWS; k += 1) {
          const at = ((row + frame) * width + joint * ROWS + k) * 4
          data[at] = e[k]!
          data[at + 1] = e[k + 4]!
          data[at + 2] = e[k + 8]!
          data[at + 3] = e[k + 12]!
        }
      }
    }
    action.stop()
    if (performance.now() - started > 12) {
      await breathe()
      started = performance.now()
    }
  }
  mixer.uncacheRoot(figure)
  const texture = new DataTexture(data, width, rows, RGBAFormat, FloatType)
  texture.minFilter = NearestFilter
  texture.magFilter = NearestFilter
  texture.needsUpdate = true
  return {
    texture,
    data,
    width,
    clips: table,
    joints: new Map(
      bones.map((bone, index) => [bone.name, { index, rest: rest[index]! }] as const),
    ),
  }
}

/** A loaded figure's mesh with its points back in metres; the file packs them into small numbers. */
export function figureGeometry(figure: Object3D): BufferGeometry {
  const skinned = skinOf(figure)
  figure.updateMatrixWorld(true)
  const unpack = new Matrix4()
    .copy(skinned.matrixWorld)
    .invert()
    .multiply(skinned.skeleton.bones[0]!.matrixWorld)
    .multiply(skinned.skeleton.boneInverses[0]!)
  const source = skinned.geometry
  const packed = source.getAttribute("position")
  const points = new Float32Array(packed.count * 3)
  const point = new Vector3()
  for (let index = 0; index < packed.count; index += 1) {
    point
      .fromBufferAttribute(packed, index)
      .applyMatrix4(unpack)
      .toArray(points, index * 3)
  }
  const geometry = new BufferGeometry()
  geometry.setIndex(source.index)
  geometry.setAttribute("position", new Float32BufferAttribute(points, 3))
  for (const name of ["normal", "uv", "color", "skinIndex", "skinWeight", "_slot"]) {
    geometry.setAttribute(name, source.getAttribute(name))
  }
  return geometry
}

const PARS = /* glsl */ `
uniform highp sampler2D toyPoses;
uniform highp sampler2D toyColours;
attribute vec4 skinIndex;
attribute vec4 skinWeight;
// Texture row and last row of the clip, for the clip that plays and the one it fades from.
attribute vec4 toyClip;
// Share of the clip it fades from, and the figure's row of colours.
attribute vec2 toyLook;
attribute float _slot;
mat4 toyJoint(int x, int y) {
  vec4 a = texelFetch(toyPoses, ivec2(x, y), 0);
  vec4 b = texelFetch(toyPoses, ivec2(x + 1, y), 0);
  vec4 c = texelFetch(toyPoses, ivec2(x + 2, y), 0);
  return mat4(a.x, b.x, c.x, 0., a.y, b.y, c.y, 0., a.z, b.z, c.z, 0., a.w, b.w, c.w, 1.);
}
mat4 toyPose(float row, float last) {
  float low = floor(row);
  float part = row - low;
  int from = int(low);
  int to = int(min(low + 1., last));
  mat4 pose = mat4(0.);
  for (int k = 0; k < 4; k++) {
    if (skinWeight[k] > 0.) {
      int x = int(skinIndex[k]) * ${ROWS};
      pose += skinWeight[k] * (toyJoint(x, from) * (1. - part) + toyJoint(x, to) * part);
    }
  }
  return pose;
}`

const SKIN = /* glsl */ `
mat4 toyMatrix = toyPose(toyClip.x, toyClip.y);
if (toyLook.x > 0.) toyMatrix = toyMatrix * (1. - toyLook.x) + toyPose(toyClip.z, toyClip.w) * toyLook.x;
vec3 objectNormal = mat3(toyMatrix) * normal;`

const COLOUR = /* glsl */ `
#include <color_vertex>
vec4 toyColour = texelFetch(toyColours, ivec2(int(_slot + .5), int(toyLook.y + .5)), 0);
if (toyColour.a > .5) vColor.rgb = toyColour.rgb;`

/** Everybody's colours: a row per person, a texel per slot; alpha 0 keeps the model's own. */
class ColourTable {
  readonly uniform: { value: DataTexture }
  private rows = 256
  private readonly free: number[] = []
  private used = 0
  private readonly colour = new Color()

  constructor() {
    this.uniform = { value: this.texture(new Float32Array(SLOTS * this.rows * 4)) }
  }

  private texture(data: Float32Array<ArrayBuffer>) {
    const texture = new DataTexture(data, SLOTS, this.rows, RGBAFormat, FloatType)
    texture.minFilter = NearestFilter
    texture.magFilter = NearestFilter
    texture.needsUpdate = true
    return texture
  }

  take(colours: ReadonlyMap<number, string>): number {
    const row = this.free.pop() ?? this.used++
    if (row >= this.rows) {
      const before = this.uniform.value
      this.rows *= 2
      const data = new Float32Array(SLOTS * this.rows * 4)
      data.set(before.image.data as Float32Array)
      before.dispose()
      this.uniform.value = this.texture(data)
    }
    const { value: texture } = this.uniform
    const data = texture.image.data as Float32Array
    for (let slot = 0; slot < SLOTS; slot += 1) {
      const at = (row * SLOTS + slot) * 4
      const wanted = colours.get(slot)
      data[at + 3] = wanted ? 1 : 0
      if (wanted) {
        this.colour.set(wanted).toArray(data, at)
      }
    }
    texture.needsUpdate = true
    return row
  }

  give(row: number) {
    this.free.push(row)
  }

  dispose() {
    this.uniform.value.dispose()
  }
}

/** A clip at a moment: `phase` runs from 0 to 1 over its length. */
export type ClipMoment = { clip: BakedClip; phase: number }

const rowOf = ({ clip, phase }: ClipMoment) => clip.row + phase * (clip.frames - 1)

const UP = new Vector3(0, 1, 0)

/** An instanced mesh that is filled anew every frame and grows as needed. */
class Bucket {
  mesh: InstancedMesh
  count = 0
  readonly extra: Record<string, InstancedBufferAttribute> = {}
  private capacity = 0

  constructor(
    private readonly root: Object3D,
    private readonly source: BufferGeometry,
    private readonly material: Material,
    private readonly sizes: Record<string, number>,
    private readonly order = 0,
  ) {
    this.mesh = this.grow(8)
  }

  private grow(capacity: number) {
    const geometry = new BufferGeometry()
    geometry.setIndex(this.source.index)
    for (const [name, attribute] of Object.entries(this.source.attributes)) {
      geometry.setAttribute(name, attribute)
    }
    for (const [name, size] of Object.entries(this.sizes)) {
      const attribute = new InstancedBufferAttribute(new Float32Array(capacity * size), size)
      attribute.setUsage(DynamicDrawUsage)
      const before = this.extra[name]
      if (before) {
        ;(attribute.array as Float32Array).set(before.array)
      }
      this.extra[name] = attribute
      geometry.setAttribute(name, attribute)
    }
    const mesh = new InstancedMesh(geometry, this.material, capacity)
    mesh.instanceMatrix.setUsage(DynamicDrawUsage)
    mesh.frustumCulled = false
    mesh.renderOrder = this.order
    if (this.capacity > 0) {
      ;(mesh.instanceMatrix.array as Float32Array).set(this.mesh.instanceMatrix.array)
      this.release()
    }
    this.capacity = capacity
    this.root.add(mesh)
    this.mesh = mesh
    return mesh
  }

  /** Only what this bucket owns: the shared attributes belong to the kit. */
  private release() {
    this.root.remove(this.mesh)
    for (const name of Object.keys(this.source.attributes)) {
      this.mesh.geometry.deleteAttribute(name)
    }
    this.mesh.geometry.setIndex(null)
    this.mesh.geometry.dispose()
    this.mesh.dispose()
  }

  next(matrix: Matrix4): number {
    if (this.count === this.capacity) {
      this.grow(this.capacity * 2)
    }
    const index = this.count
    this.count += 1
    matrix.toArray(this.mesh.instanceMatrix.array, index * 16)
    return index
  }

  commit() {
    this.mesh.count = this.count
    this.mesh.visible = this.count > 0
    if (this.count > 0) {
      this.mesh.instanceMatrix.needsUpdate = true
      for (const attribute of Object.values(this.extra)) {
        attribute.needsUpdate = true
      }
    }
  }

  dispose() {
    this.release()
  }
}

/** How one figure stands this frame. */
export type FigureFrame = {
  /** Which mesh of the crowd: the person and the level of detail. */
  model: string
  geometry: BufferGeometry
  poses: BakedPoses
  x: number
  y: number
  z: number
  yaw: number
  scale: number
  now: ClipMoment
  /** The clip it fades from, and how much of it is left. */
  before: ClipMoment | null
  fade: number
  colours: number
}

/** Something held: where its grip is, in the frame of a joint or (`upright`) hanging from it. */
export type HeldItem = {
  item: string
  geometry: BufferGeometry
  joint: string | null
  offset: Matrix4
  upright: boolean
}

export class PeopleCrowd {
  readonly colours = new ColourTable()
  private readonly figures = new Map<string, Bucket>()
  private readonly held = new Map<string, Bucket>()
  private readonly shadows: Bucket
  private readonly materials = new Map<BakedPoses, MeshStandardMaterial>()
  private readonly shadowMaterial = new MeshBasicMaterial({
    color: "#1f3b24",
    transparent: true,
    opacity: 0.25,
    depthWrite: false,
  })
  private readonly shadowDisc = new CircleGeometry(1, 14).rotateX(-Math.PI / 2)
  private readonly figure = new Matrix4()
  private readonly joint = new Matrix4()
  private readonly turn = new Quaternion()
  private readonly at = new Vector3()
  private readonly size = new Vector3()

  constructor(
    private readonly root: Object3D,
    private readonly material: MeshStandardMaterial,
  ) {
    this.shadows = new Bucket(root, this.shadowDisc, this.shadowMaterial, {})
  }

  private posed(poses: BakedPoses): MeshStandardMaterial {
    let material = this.materials.get(poses)
    if (!material) {
      material = this.material.clone()
      material.onBeforeCompile = (shader) => {
        shader.uniforms.toyPoses = { value: poses.texture }
        shader.uniforms.toyColours = this.colours.uniform
        shader.vertexShader = shader.vertexShader
          .replace("#include <common>", `#include <common>\n${PARS}`)
          .replace("#include <beginnormal_vertex>", SKIN)
          .replace(
            "#include <begin_vertex>",
            "vec3 transformed = (toyMatrix * vec4(position, 1.)).xyz;",
          )
          .replace("#include <color_vertex>", COLOUR)
      }
      material.customProgramCacheKey = () => "zoo-people"
      this.materials.set(poses, material)
    }
    return material
  }

  begin() {
    for (const bucket of [this.shadows, ...this.figures.values(), ...this.held.values()]) {
      bucket.count = 0
    }
  }

  /** Adds a figure to this frame, with its shadow and what it holds. */
  add(frame: FigureFrame, held: readonly HeldItem[]) {
    const { now, before, poses, scale } = frame
    this.at.set(frame.x, frame.y, frame.z)
    this.turn.setFromAxisAngle(UP, frame.yaw)
    this.figure.compose(this.at, this.turn, this.size.setScalar(scale))

    let bucket = this.figures.get(frame.model)
    if (!bucket) {
      bucket = new Bucket(this.root, frame.geometry, this.posed(poses), { toyClip: 4, toyLook: 2 })
      this.figures.set(frame.model, bucket)
    }
    const index = bucket.next(this.figure)
    const from = before ?? now
    bucket.extra.toyClip!.setXYZW(
      index,
      rowOf(now),
      now.clip.row + now.clip.frames - 1,
      rowOf(from),
      from.clip.row + from.clip.frames - 1,
    )
    bucket.extra.toyLook!.setXY(index, before ? frame.fade : 0, frame.colours)

    for (const item of held) {
      let items = this.held.get(item.item)
      if (!items) {
        items = new Bucket(this.root, item.geometry, this.material, {})
        this.held.set(item.item, items)
      }
      items.next(this.grip(frame, item))
    }

    this.at.y += 0.012
    this.figure.compose(this.at, this.turn, this.size.setScalar(0.32 * scale))
    this.shadows.next(this.figure)
  }

  /** The matrix of a held item: its joint as the clip that plays has it now. */
  private grip(frame: FigureFrame, item: HeldItem): Matrix4 {
    if (item.joint === null) {
      return this.joint.multiplyMatrices(this.figure, item.offset)
    }
    const { poses, now } = frame
    const joint = poses.joints.get(item.joint)
    if (!joint) {
      throw new Error(`toy-people: nobody has a ${item.joint}`)
    }
    const row = rowOf(now)
    const low = Math.floor(row)
    const high = Math.min(low + 1, now.clip.row + now.clip.frames - 1)
    const part = row - low
    const from = (low * poses.width + joint.index * ROWS) * 4
    const to = (high * poses.width + joint.index * ROWS) * 4
    const value = (k: number) => poses.data[from + k]! * (1 - part) + poses.data[to + k]! * part
    this.joint
      .set(
        value(0),
        value(1),
        value(2),
        value(3),
        value(4),
        value(5),
        value(6),
        value(7),
        value(8),
        value(9),
        value(10),
        value(11),
        0,
        0,
        0,
        1,
      )
      .multiply(joint.rest)
      .multiply(item.offset)
    if (item.upright) {
      this.joint.setPosition(this.size.setFromMatrixPosition(this.joint))
      const { x, y, z } = this.size
      this.joint.makeTranslation(x, y, z)
    }
    return this.joint.premultiply(this.figure)
  }

  commit() {
    for (const bucket of [this.shadows, ...this.figures.values(), ...this.held.values()]) {
      bucket.commit()
    }
  }

  /** Draw calls of the last committed frame. */
  get drawCalls() {
    return [this.shadows, ...this.figures.values(), ...this.held.values()].filter(
      (bucket) => bucket.count > 0,
    ).length
  }

  dispose() {
    for (const bucket of [this.shadows, ...this.figures.values(), ...this.held.values()]) {
      bucket.dispose()
    }
    for (const material of this.materials.values()) {
      material.dispose()
    }
    this.shadowDisc.dispose()
    this.shadowMaterial.dispose()
    this.colours.dispose()
  }
}
