// Build Zoo's buildings, stalls and small props (kits/zoo-buildings.md) from the scripted Blender recipe
// kits/recipes/zoo_buildings.py, which shares the shapes and the palette of kits/recipes/zoo_scenery.py as its
// declared Python input `zoo`:
//   ASSET_TOOLING_BLENDER=<blender> bun kits/zoo-buildings.ts [--textures half]
// The package is the zoo-scenery one: self-contained, untextured GLBs (static-glb-png-v1), packed to
// <directory>/zoo-buildings.tar (+ .sha256) beside the measured zoo-buildings.descriptor.json, lineage.json and export.ref.json.
import path from "node:path";
import { mkdir, writeFile } from "node:fs/promises";
import type { Document } from "asset-tooling/gltf.ts";
import { STATIC_ASSET_BUNDLE_PROFILE } from "asset-tooling/asset-bundle.ts";
import { blenderScriptSpec } from "asset-tooling/blender-script-spec.ts";
import { readKitRecipe, runGameKit } from "asset-tooling/game-kit.ts";
import { canonicalJson } from "asset-tooling/canonical.ts";
import { buildKitPart, documentBounds, exportKitBundle, triangles, type KitPart } from "asset-tooling/kit-bundle.ts";


const RECIPES = path.join(import.meta.dirname, "recipes");

/** Kind → its variants, the first of each being the default. The logical key of a piece is `<kind>.mesh`. */
export const ZOO_BUILDINGS = {
  gate: ["entrance"], booth: ["ticket"], depot: ["care"], crate: ["feed"], stall: ["food", "drink"], toilets: ["park"], board: ["closed"], plant: ["water", "climate"],
  sign: ["repair"], marker: ["waiting", "assigned"], litter: ["peel", "cup", "can"], shelter: ["basic", "large"], play: ["logs", "boulder"], trough: ["full", "low"], bench: ["family"],
} as const;
/** The name of the kit, in the keys and the folder. */
export const ZOO_BUILDINGS_KIT = "zoo-buildings";
export const ZOO_BUILDINGS_TAR_NAME = "zoo-buildings.tar";
export const ZOO_BUILDINGS_DESCRIPTOR_SCHEMA = "zoo-buildings-descriptor-v1";
export const ZOO_BUILDINGS_DESCRIPTOR_FILE = "zoo-buildings.descriptor.json";
const pieces = Object.entries(ZOO_BUILDINGS).flatMap(([kind, variants]) => variants.map((variant) => ({ kind, variant, key: `${kind}.mesh`, id: `${kind}-${variant}` })));

export async function buildZooBuildings({ outDir, log = () => {} }: { outDir: string; log?: (line: string) => void }) {
  const root = path.resolve(outDir);
  await mkdir(root, { recursive: true });
  const source = await readKitRecipe(RECIPES, "zoo_buildings.py"), zoo = await readKitRecipe(RECIPES, "zoo_scenery.py");
  const parts = new Map<string, KitPart & (typeof pieces)[number]>();
  for (const piece of pieces) {
    log(`generate ${piece.id}`);
    parts.set(piece.id, { ...piece, ...await buildKitPart(root, {
      workspace: path.join(root, "zoo-buildings", piece.id), files: { "zoo_buildings.py": source.bytes, "zoo_scenery.py": zoo.bytes }, use: "source",
      spec: blenderScriptSpec({
        assetId: `zoo.${piece.kind}.${piece.variant}`, blenderVersion: source.blenderVersion, output: `${piece.id}.glb`,
        inputs: { script: { path: "zoo_buildings.py", sha256: source.sha256 }, zoo: { path: "zoo_scenery.py", sha256: zoo.sha256 } },
        arguments: { schemaVersion: 1, kind: piece.kind, variant: piece.variant },
      }),
    }) });
  }
  const descriptor = {
    schema: ZOO_BUILDINGS_DESCRIPTOR_SCHEMA, units: "metre", tile: 1, up: "+Y", facing: "+Z", handedness: "right", origin: "footprint-ground-center",
    assets: [...parts.values()].map(({ key, variant, document, observations }) => {
      const bounds = documentBounds(document), size = (axis: 0 | 1 | 2) => +(bounds.max[axis] - bounds.min[axis]).toFixed(6);
      return { key, variant, triangles: triangles(document), materials: document.getRoot().listMaterials().length, visual: { width: size(0), height: size(1), depth: size(2) }, bounds, piece: observations.piece };
    }),
  };
  const descriptorPath = path.join(root, ZOO_BUILDINGS_DESCRIPTOR_FILE);
  await writeFile(descriptorPath, `${canonicalJson(descriptor)}\n`);
  const ordered = [...parts.values()].sort((a, b) => a.key.localeCompare(b.key) || a.variant.localeCompare(b.variant));
  const packed = await exportKitBundle(root, {
    tarName: ZOO_BUILDINGS_TAR_NAME, log,
    invocation: { parameters: { profile: STATIC_ASSET_BUNDLE_PROFILE, assets: ordered.map(({ key, variant }) => ({ key, variant })) }, inputs: { assets: ordered.map(({ asset }) => asset) } },
  });
  return {
    ...packed, descriptor, descriptorPath, documents: Object.fromEntries([...parts].map(([id, { document }]) => [id, document])) as Record<string, Document>,
    lineage: {
      recipe: { script: "kits/recipes/zoo_buildings.py", sha256: source.sha256, zoo: { script: "kits/recipes/zoo_scenery.py", sha256: zoo.sha256 }, blenderVersion: source.blenderVersion },
      provenance: "procedural: original scripted geometry, no imported meshes, no third-party assets, no textures",
      release: ZOO_BUILDINGS_KIT, parts: Object.fromEntries([...parts].map(([id, { asset }]) => [id, asset])),
    },
  };
}

if (import.meta.main) await runGameKit({ repository: path.join(import.meta.dirname, ".."), name: "zoo-buildings", build: buildZooBuildings });
