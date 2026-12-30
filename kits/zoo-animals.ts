// The Zoo animals (docs/quadruped-rigid.md, kits/zoo-animals.md):
//   ASSET_TOOLING_BLENDER=<blender> bun kits/zoo-animals.ts [--textures half]
// Zoo's existing zebra and giraffe (#128, Atlas Decisions 8.1.2 and 8.1.4) are hash-pinned MIT catalog payloads
// imported offline from hydrated LFS storage, as authored, as the `default` variant. The expressive animals (#589)
// are generated here by the Blender recipe kits/recipes/zoo_animals.py, as the `expressive` variant. Every
// member is checked against the shared quadruped-rigid profile and exported as one gltf-resources-v1 bundle packed
// to <directory>/zoo-animals.tar, next to the measured zoo-animals-descriptor-v1, the licence text, lineage.json and
// export.ref.json.
import path from "node:path";
import { cp, mkdir, readFile } from "node:fs/promises";
import { createAssetCatalog } from "asset-tooling/catalog.ts";
import { importAssetCatalogStorageSource } from "asset-tooling/catalog-storage.ts";
import { blenderScriptSpec, runBlenderRecipe } from "asset-tooling/blender-recipe-run.ts";
import { TOOLING, readKitRecipe, runGameKit } from "asset-tooling/game-kit.ts";
import { runKitCli } from "asset-tooling/kit-bundle.ts";
import { BIPED_RIGID } from "asset-tooling/biped-rigid.ts";
import { packageQuadrupedRigidFamily } from "asset-tooling/quadruped-rigid.ts";
import type { AssetRef } from "asset-tooling/operations.ts";

/** What the kit may cost: materials, megabytes of textures on the graphics card and of download, and what one entry may. */
export const BUDGET = { materials: 6, textureMemoryMB: 1, downloadMB: 4 };
const RECIPES = path.join(import.meta.dirname, "recipes");


/** The name of the kit, in the keys and the folder. */
export const ZOO_ANIMALS_KIT = "zoo-animals";
export const ZOO_ANIMALS_TAR_NAME = "zoo-animals.tar";
export const ZOO_ANIMALS_DESCRIPTOR_SCHEMA = "zoo-animals-descriptor-v1";
export const ZOO_ANIMALS_DESCRIPTOR_ATTACHMENT = "zoo-animals-descriptor";
export const ZOO_ANIMALS_DESCRIPTOR_FILE = "zoo-animals.descriptor.json";
export const ZOO_ANIMALS = [
  { animal: "giraffe", key: "zoo.animal.giraffe", sourceId: "zoo.giraffe-glb" },
  { animal: "zebra", key: "zoo.animal.zebra", sourceId: "zoo.zebra-glb" },
] as const;
/**
 * The expressive animals authored here by kits/recipes/zoo_animals.py (#589), packaged beside Zoo's own
 * models as the `expressive` variant of the same key, so the `default` members stay as they were. A two-legged
 * animal names the `biped-rigid` profile (#605); the rest are quadruped-rigid.
 */
export const ZOO_EXPRESSIVE_VARIANT = "expressive";
export const ZOO_EXPRESSIVE_ANIMALS = [
  { animal: "zebra", key: "zoo.animal.zebra", issue: 589 },
  { animal: "giraffe", key: "zoo.animal.giraffe", issue: 596 },
  { animal: "tiger", key: "zoo.animal.tiger", issue: 590 },
  { animal: "elephant", key: "zoo.animal.elephant", issue: 599 },
  { animal: "capybara", key: "zoo.animal.capybara", issue: 600 },
  { animal: "flamingo", key: "zoo.animal.flamingo", issue: 609, profile: BIPED_RIGID },
  { animal: "penguin", key: "zoo.animal.penguin", issue: 611, profile: BIPED_RIGID },
] as const;
/**
 * Young age stages of an expressive animal (#747), packaged under the adult's key as the variant named by the stage.
 * They share the adult's joints, clip names and material, so a consumer swaps the model, not the animation binding.
 * Age progression stays with the consumer (zoo-core).
 */
export const ZOO_AGE_STAGES = [
  { animal: "zebra", key: "zoo.animal.zebra", stage: "baby", adult: `zoo.animal.zebra/${ZOO_EXPRESSIVE_VARIANT}`, issue: 747 },
  { animal: "zebra", key: "zoo.animal.zebra", stage: "juvenile", adult: `zoo.animal.zebra/${ZOO_EXPRESSIVE_VARIANT}`, issue: 747 },
] as const;
export const ZOO_ANIMALS_RECIPE = "kits/recipes/zoo_animals.py";

export function createZooAnimalAssetSpec({ species, stage, scriptSha256, blenderVersion }: { species: string; stage?: string; scriptSha256: string; blenderVersion: string }) {
  return blenderScriptSpec({
    assetId: `zoo.animal.${species}.${stage ?? ZOO_EXPRESSIVE_VARIANT}`, inputs: { script: { path: "zoo_animals.py", sha256: scriptSha256 } },
    blenderVersion, arguments: { schemaVersion: 1, species, ...(stage ? { stage } : {}) }, output: `${stage ? `${species}-${stage}` : species}.glb`,
  });
}
/** The conventions of Zoo's authored models. They are as authored, and differ from the Greyhaven animals' +Z facing. */
const ZOO_CONVENTIONS = { facing: "+X", origin: "rig-root-on-the-ground-plane" };

export async function buildZooAnimals({ outDir, log = () => {} }: { outDir: string; log?: (line: string) => void }) {
  const root = path.resolve(outDir);
  await mkdir(root, { recursive: true });
  const read = async (file: string) => JSON.parse(await readFile(path.join(TOOLING, file), "utf8"));
  const [providers, sources, storage] = await Promise.all(["catalog/providers.json", "catalog/sources.json", "catalog/storage.json"].map(read));
  const catalog = createAssetCatalog({ providers: providers.providers, sources: sources.sources });
  const licenseText = await readFile(path.join(TOOLING, "licenses/zoo-animals-MIT.txt"), "utf8");
  const members = [];
  let license = null as null | { spdx: string; attribution: string; evidenceUrl: string };
  for (const entry of ZOO_ANIMALS) {
    log(`import ${entry.sourceId} from canonical storage`);
    const source = (await importAssetCatalogStorageSource({ catalog, storage, sourceId: entry.sourceId, storageRoot: TOOLING, objectStoreRoot: root })).asset as AssetRef;
    const catalogEntry = sources.sources.find((candidate: { id: string }) => candidate.id === entry.sourceId);
    license = catalogEntry.license;
    members.push({
      key: entry.key, source,
      provenance: { catalogSource: entry.sourceId, animal: entry.animal, url: catalogEntry.source.url, revision: catalogEntry.source.revision, path: catalogEntry.source.path, generator: catalogEntry.metadata.generator },
    });
  }
  if (!license) throw new Error("no Zoo animal entries");
  const recipe = await readKitRecipe(RECIPES, "zoo_animals.py");
  for (const entry of ZOO_EXPRESSIVE_ANIMALS) {
    log(`generate the ${ZOO_EXPRESSIVE_VARIANT} ${entry.animal} (external.blender.script@1 ${ZOO_ANIMALS_RECIPE})`);
    const { glb, observations } = await runBlenderRecipe(root, {
      workspace: path.join(root, "zoo-animals", entry.animal), files: { "zoo_animals.py": recipe.bytes },
      spec: createZooAnimalAssetSpec({ species: entry.animal, scriptSha256: recipe.sha256, blenderVersion: recipe.blenderVersion }),
    });
    members.push({
      key: entry.key, variant: ZOO_EXPRESSIVE_VARIANT, source: glb, ...("profile" in entry ? { profile: entry.profile } : {}),
      provenance: {
        animal: entry.animal, issue: `https://github.com/moritzbrantner/asset-tooling/issues/${entry.issue}`,
        recipe: { script: ZOO_ANIMALS_RECIPE, sha256: recipe.sha256, blenderVersion: recipe.blenderVersion, name: (observations as { recipe: string }).recipe },
        generator: "procedural: original scripted geometry and clips in this repository; no imported meshes, no third-party assets, no textures",
      },
    });
  }
  for (const entry of ZOO_AGE_STAGES) {
    log(`generate the ${entry.stage} ${entry.animal} (external.blender.script@1 ${ZOO_ANIMALS_RECIPE})`);
    const { glb, observations } = await runBlenderRecipe(root, {
      workspace: path.join(root, "zoo-animals", `${entry.animal}-${entry.stage}`), files: { "zoo_animals.py": recipe.bytes },
      spec: createZooAnimalAssetSpec({ species: entry.animal, stage: entry.stage, scriptSha256: recipe.sha256, blenderVersion: recipe.blenderVersion }),
    });
    members.push({
      key: entry.key, variant: entry.stage, source: glb,
      provenance: {
        animal: entry.animal, ageStage: entry.stage, adult: entry.adult, issue: `https://github.com/moritzbrantner/asset-tooling/issues/${entry.issue}`,
        recipe: { script: ZOO_ANIMALS_RECIPE, sha256: recipe.sha256, blenderVersion: recipe.blenderVersion, name: (observations as { recipe: string }).recipe },
        generator: "procedural: original scripted geometry and clips in this repository; no imported meshes, no third-party assets, no textures",
      },
    });
  }
  return packageQuadrupedRigidFamily(root, {
    release: ZOO_ANIMALS_KIT, tarName: ZOO_ANIMALS_TAR_NAME, descriptorFile: ZOO_ANIMALS_DESCRIPTOR_FILE,
    descriptorSchema: ZOO_ANIMALS_DESCRIPTOR_SCHEMA, descriptorAttachment: ZOO_ANIMALS_DESCRIPTOR_ATTACHMENT,
    conventions: ZOO_CONVENTIONS, members, license: { ...license, text: licenseText }, log,
  });
}

if (import.meta.main) {
  await runGameKit({
    repository: path.join(import.meta.dirname, ".."), name: ZOO_ANIMALS_KIT, budget: BUDGET,
    // The zebra and the giraffe are MIT: their notice travels with the models.
    build: async (options) => {
      const built = await buildZooAnimals(options);
      await cp(path.join(TOOLING, "licenses/zoo-animals-MIT.txt"), path.join(built.bundleDir, "zoo-animals.LICENSE.txt"));
      return built;
    },
  });
}
