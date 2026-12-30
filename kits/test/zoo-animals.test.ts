// The zoo-animals release (#128, #589; kits/zoo-animals.md): Zoo's pinned zebra and giraffe stay as authored, and
// the expressive zebra, giraffe, tiger, elephant, capybara, flamingo and penguin built by adapters/blender/zoo_animals.py join them as the `expressive` variant
// (and the zebra's `baby` and `juvenile` age stages, #747), with in-place idle, walk, feed and rest clips whose legs swing
// about the animal's side axis. The build replays to the same tar.
// It skips unless ASSET_TOOLING_BLENDER names a Blender and the two canonical Zoo sources are hydrated.
import test from "node:test";
import assert from "node:assert/strict";
import os from "node:os";
import path from "node:path";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { NodeIO, type Document } from "asset-tooling/gltf.ts";
import { verifyAssetBundleTar } from "asset-tooling/asset-bundle-pack.ts";
import { readAssetBundleGltf, verifyAssetBundle, type GltfResourcesBundleManifest } from "asset-tooling/asset-bundle.ts";
import { TOOLING } from "asset-tooling/game-kit.ts";
import { BIPED_RIGID } from "asset-tooling/biped-rigid.ts";
import { QUADRUPED_RIGID, assertRigidAnimal } from "asset-tooling/quadruped-rigid.ts";
import {
  ZOO_AGE_STAGES, ZOO_ANIMALS, ZOO_ANIMALS_DESCRIPTOR_FILE, ZOO_ANIMALS_RECIPE, ZOO_EXPRESSIVE_ANIMALS, ZOO_EXPRESSIVE_VARIANT, buildZooAnimals, createZooAnimalAssetSpec,
} from "../zoo-animals.ts";

const root = TOOLING;
const storage: { entries: { sourceId: string; path: string }[] } = JSON.parse(await readFile(path.join(root, "catalog/storage.json"), "utf8"));
const pointers = [];
for (const { sourceId } of ZOO_ANIMALS) {
  const entry = storage.entries.find((item) => item.sourceId === sourceId)!;
  if ((await readFile(path.join(root, entry.path))).subarray(0, 64).toString().startsWith("version https://git-lfs.github.com/spec/v1")) pointers.push(entry.path);
}
const skip = !process.env.ASSET_TOOLING_BLENDER ? "set ASSET_TOOLING_BLENDER to a Blender (snap Blender: TMPDIR under $HOME)"
  : pointers.length ? "requires the hydrated canonical Zoo animals (git lfs pull)" : false;

const CLIPS = ["feed", "idle", "rest", "walk"];
const JOINTS = ["animal_root", "body", "ear_left", "ear_right", "eye_left", "eye_right", "head", "leg_0", "leg_0_lower", "leg_1", "leg_1_lower",
  "leg_2", "leg_2_lower", "leg_3", "leg_3_lower", "neck", "tail"];
/** The flamingo and penguin (biped-rigid, #605): two legs, wings and no ears. */
const BIRD_JOINTS = ["animal_root", "body", "eye_left", "eye_right", "head", "leg_0", "leg_0_lower", "leg_1", "leg_1_lower", "tail", "wing_left", "wing_right"];

test("the expressive spec runs the packaged recipe for one species, with no other input", () => {
  const spec = createZooAnimalAssetSpec({ species: "zebra", scriptSha256: "a".repeat(64), blenderVersion: "5.2.2" });
  assert.deepEqual(spec.parameters, { blenderVersion: "5.2.2", arguments: { schemaVersion: 1, species: "zebra" } });
  assert.deepEqual(Object.keys(spec.inputs), ["script"]);
  assert.equal(spec.assetId, "zoo.animal.zebra.expressive");
  assert.deepEqual(ZOO_EXPRESSIVE_ANIMALS.map((entry) => entry.key), ["zoo.animal.zebra", "zoo.animal.giraffe", "zoo.animal.tiger", "zoo.animal.elephant", "zoo.animal.capybara", "zoo.animal.flamingo", "zoo.animal.penguin"]);
});

/** Per animal: its full-size height and length (m), its triangle budget, one colour of its coat (linear COLOR_0) and any
 * joints of its own beyond the shared ones; a `biped` checks against biped-rigid, with the bird joints. */
const EXPECTED: Record<string, { height: [number, number]; length: [number, number]; triangles: number; coat: string; coatName: string; joints?: string[]; biped?: boolean }> = {
  "zoo.animal.zebra": { height: [1.4, 1.9], length: [1.4, 2], triangles: 4500, coat: "0.01,0.01", coatName: "the black stripes" },
  "zoo.animal.giraffe": { height: [3.2, 3.9], length: [1.9, 2.6], triangles: 6000, coat: "0.64,0.23", coatName: "the tan patches" },
  "zoo.animal.tiger": { height: [1.0, 1.5], length: [1.7, 2.5], triangles: 5500, coat: "0.91,0.23", coatName: "the orange coat" },
  "zoo.animal.elephant": { height: [1.9, 2.7], length: [2.6, 3.5], triangles: 5000, coat: "0.32,0.35", coatName: "the grey skin", joints: ["trunk", "trunk_tip"] },
  "zoo.animal.capybara": { height: [0.6, 1.0], length: [1.2, 1.8], triangles: 3000, coat: "0.39,0.17", coatName: "the brown coat" },
  "zoo.animal.flamingo": { height: [1.5, 1.9], length: [0.6, 0.95], triangles: 2500, coat: "0.96,0.34", coatName: "the pink plumage", joints: ["neck", "neck_upper"], biped: true },
  "zoo.animal.penguin": { height: [0.7, 1.0], length: [0.4, 0.65], triangles: 2500, coat: "0.02,0.02", coatName: "the black back", biped: true },
  // The young zebras (#747), keyed by key/variant: a foal's brown stripes, the juvenile's adult black.
  "zoo.animal.zebra/baby": { height: [0.8, 1.1], length: [0.55, 0.85], triangles: 4500, coat: "0.09,0.04", coatName: "the foal's brown stripes" },
  "zoo.animal.zebra/juvenile": { height: [1.1, 1.45], length: [0.95, 1.3], triangles: 4500, coat: "0.01,0.01", coatName: "the black stripes" },
};

/** The rotation axis of a quaternion in the leg's channel, or null when it barely turns. */
function axisOf([x, y, z]: number[]): number[] | null {
  const length = Math.hypot(x!, y!, z!);
  return length < 1e-4 ? null : [x! / length, y! / length, z! / length];
}

function checkExpressive(document: Document, label: string) {
  const expected = EXPECTED[label] ?? EXPECTED[label.split("/")[0]!]!;
  const observations = assertRigidAnimal(document, expected.biped ? BIPED_RIGID : QUADRUPED_RIGID, label);
  const gltf = document.getRoot();
  assert.deepEqual(gltf.listNodes().map((node) => node.getName()).sort(), [...(expected.biped ? BIRD_JOINTS : JOINTS), ...(expected.joints ?? [])].sort(), `${label}: the joints`);
  assert.deepEqual(gltf.listAnimations().map((clip) => clip.getName()).sort(), CLIPS, `${label}: idle, walk, feed and rest`);
  assert.deepEqual(gltf.listMaterials().map((material) => material.getName()), ["zoo-animal"], `${label}: one shared material`);
  assert.equal(gltf.listTextures().length, 0, `${label}: no textures`);
  const palette = new Set<string>();
  for (const mesh of gltf.listMeshes()) for (const primitive of mesh.listPrimitives()) {
    const colours = primitive.getAttribute("COLOR_0");
    assert.ok(colours, `${label}: ${mesh.getName()} carries its palette in COLOR_0`);
    const value: number[] = [];
    for (let index = 0; index < colours.getCount(); index += 1) palette.add(colours.getElement(index, value).map((c) => c.toFixed(2)).join());
    assert.equal(primitive.getMaterial()?.getAlphaMode(), "OPAQUE");
  }
  // coat colours, muzzle or nose, inner ear, hoof, eye white and pupil
  assert.ok(palette.size >= 6, `${label}: COLOR_0 holds ${palette.size} colours`);
  assert.ok([...palette].some((colour) => colour.startsWith(expected.coat)), `${label}: COLOR_0 has ${expected.coatName}`);
  assert.ok(observations.triangles < expected.triangles, `${label}: ${observations.triangles} triangles`);
  const within = (value: number, [low, high]: [number, number]) => value > low && value < high;
  assert.ok(within(observations.size.height, expected.height), `${label}: height ${observations.size.height} m`);
  assert.ok(within(observations.size.width, expected.length), `${label}: length ${observations.size.width} m along +X`);
  const at = (name: string) => gltf.listNodes().find((node) => node.getName() === name)!.getWorldTranslation()[0]!;
  assert.ok(at("head") > 0 && at("head") > at("tail"), `${label}: the head is towards +X, the tail behind`);

  // Cross-fade safety: every clip keys the same channels, so switching clips never leaves a joint in another pose.
  const channels = Object.values(observations.clips).map((clip) => clip.channels.join());
  assert.equal(new Set(channels).size, 1, `${label}: every clip keys the same channels`);
  for (const [name, clip] of Object.entries(observations.clips)) {
    assert.ok(clip.lowestPoint! >= -0.005, `${label}: ${name} sinks to ${clip.lowestPoint}`);
  }
  assert.equal(observations.clips.walk!.walkTravel, 0);
  assert.equal(observations.clips.feed!.travel, 0);
  assert.equal(observations.clips.rest!.travel, 0);
  assert.ok(observations.clips.rest!.lowestPoint! < 0.05, `${label}: rest lies on the ground`);

  // No lateral splay: in the walk every leg and knee turns only about the side axis (glTF Z, the animal faces +X).
  const walk = gltf.listAnimations().find((clip) => clip.getName() === "walk")!;
  const phases: number[] = [];
  for (const channel of walk.listChannels()) {
    const name = channel.getTargetNode()!.getName();
    if (!/^leg_\d(_lower)?$/.test(name) || channel.getTargetPath() !== "rotation") continue;
    const values = channel.getSampler()!.getOutput()!.getArray()!;
    let peak = 0, peakAt = 0;
    for (let index = 0; index < values.length; index += 4) {
      const axis = axisOf([values[index]!, values[index + 1]!, values[index + 2]!]);
      if (axis) assert.ok(Math.abs(axis[2]!) > 0.999, `${label}: ${name} turns about ${axis.map((v) => v.toFixed(3))}, not the side axis`);
      if (!name.endsWith("_lower") && values[index + 2]! > peak) { peak = values[index + 2]!; peakAt = index / 4; }
    }
    if (!name.endsWith("_lower")) phases.push(peakAt);
  }
  assert.equal(new Set(phases).size, phases.length, `${label}: the legs step at different times`);
  assert.equal(phases.length, expected.biped ? 2 : 4);
  return observations;
}

/** Young proportions, not a scaled adult: the head's share of the standing height and the hip's share grow as the animal gets younger. */
function proportions(document: Document) {
  const nodes = document.getRoot().listNodes();
  const world = (name: string) => nodes.find((node) => node.getName() === name)!.getWorldTranslation()[1]!;
  const head = nodes.find((node) => node.getName() === "head")!;
  const position = head.getMesh()!.listPrimitives()[0]!.getAttribute("POSITION")!;
  const height = Math.max(...nodes.filter((node) => node.getMesh()).map((node) => {
    const values = node.getMesh()!.listPrimitives()[0]!.getAttribute("POSITION")!;
    const matrix = node.getWorldMatrix();
    let top = -Infinity;
    for (let index = 0; index < values.getCount(); index += 1) {
      const [x, y, z] = values.getElement(index, []);
      top = Math.max(top, matrix[1]! * x! + matrix[5]! * y! + matrix[9]! * z! + matrix[13]!);
    }
    return top;
  }));
  return { head: (position.getMax([])[1]! - position.getMin([])[1]!) / height, hip: world("leg_0") / height };
}

test("zoo-animals builds the old members unchanged and the expressive animals, reproducibly", { skip, timeout: 600_000 }, async () => {
  const outDir = await mkdtemp(path.join(os.tmpdir(), "zoo-animals-"));
  const replayDir = await mkdtemp(path.join(os.tmpdir(), "zoo-animals-replay-"));
  try {
    const built = await buildZooAnimals({ outDir });
    await verifyAssetBundleTar(await readFile(built.tar), { sha256: built.tarSha256, ref: built.exportRef });
    const manifest = (await verifyAssetBundle(built.bundleDir, built.exportRef, { profile: "gltf-resources-v1" })).manifest as GltfResourcesBundleManifest;
    assert.deepEqual(manifest.assets.map((item) => `${item.key}/${item.variant}`).sort(),
      [`zoo.animal.capybara/${ZOO_EXPRESSIVE_VARIANT}`, `zoo.animal.elephant/${ZOO_EXPRESSIVE_VARIANT}`, `zoo.animal.flamingo/${ZOO_EXPRESSIVE_VARIANT}`, "zoo.animal.giraffe/default", `zoo.animal.giraffe/${ZOO_EXPRESSIVE_VARIANT}`, `zoo.animal.penguin/${ZOO_EXPRESSIVE_VARIANT}`, `zoo.animal.tiger/${ZOO_EXPRESSIVE_VARIANT}`,
        "zoo.animal.zebra/baby", "zoo.animal.zebra/default", `zoo.animal.zebra/${ZOO_EXPRESSIVE_VARIANT}`, "zoo.animal.zebra/juvenile"]);

    const descriptor = JSON.parse(await readFile(path.join(outDir, ZOO_ANIMALS_DESCRIPTOR_FILE), "utf8"));
    assert.deepEqual(descriptor.clips.activity, ["feed", "rest"]);
    const io = new NodeIO();
    const zebras: Record<string, { channels: string; size: { height: number }; proportions: { head: number; hip: number } }> = {};
    for (const asset of descriptor.assets) {
      const item = await readAssetBundleGltf(built.bundleDir, manifest, asset.key, asset.variant);
      const document = await io.readJSON({ json: JSON.parse(item.gltf.toString()), resources: Object.fromEntries(item.resources) });
      if (asset.variant === "default") {
        // Zoo's own animals stay as authored: same pinned source, the same two clips.
        assert.match(asset.provenance.catalogSource, /^zoo\.(zebra|giraffe)-glb$/);
        assert.deepEqual(Object.keys(asset.clips).sort(), ["idle", "walk"]);
        continue;
      }
      assert.equal(asset.provenance.recipe.script, ZOO_ANIMALS_RECIPE);
      assert.match(asset.provenance.generator, /no third-party assets/);
      const observations = checkExpressive(document, `${asset.key}/${asset.variant}`);
      if (asset.key === "zoo.animal.zebra") {
        zebras[asset.variant] = { channels: observations.clips.walk!.channels.join(), size: observations.size, proportions: proportions(document) };
      }
      const stage = ZOO_AGE_STAGES.find((entry) => entry.key === asset.key && entry.stage === asset.variant);
      if (stage) assert.deepEqual([asset.provenance.ageStage, asset.provenance.adult], [stage.stage, stage.adult]);
    }
    // The age stages bind to the adult's clips unchanged, are smaller, and are young in build, not shrunk adults.
    const { expressive: adult, juvenile, baby } = zebras as Record<string, (typeof zebras)[string]>;
    for (const young of [juvenile!, baby!]) assert.equal(young.channels, adult!.channels, "the young zebras key the adult's channels");
    assert.ok(baby!.size.height < juvenile!.size.height && juvenile!.size.height < adult!.size.height, "baby < juvenile < adult");
    for (const ratio of ["head", "hip"] as const) {
      assert.ok(baby!.proportions[ratio] > juvenile!.proportions[ratio] + 0.01 && juvenile!.proportions[ratio] > adult!.proportions[ratio] + 0.01,
        `${ratio} share of the height: baby ${baby!.proportions[ratio]}, juvenile ${juvenile!.proportions[ratio]}, adult ${adult!.proportions[ratio]}`);
    }

    const replay = await buildZooAnimals({ outDir: replayDir });
    assert.equal(replay.tarSha256, built.tarSha256, "a rebuild packs the same tar");
  } finally {
    await Promise.all([outDir, replayDir].map((dir) => rm(dir, { recursive: true, force: true })));
  }
});
