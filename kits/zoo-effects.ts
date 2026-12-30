// Build Zoo's baked particle flipbooks (#136 slice 1, kits/zoo-effects.md) from the deterministic 2D recipe in
// zoo-effect-flipbooks.ts:
//   bun kits/zoo-effects.ts
// Each effect is one 256×256 atlas PNG (4×4 cells of 64 px, 16 frames). The PNGs are exported as the
// static-glb-png-v1 package (the zoo-scenery format), packed to target/kits/zoo-effects/zoo-effects.tar (+ .sha256), next to
// the zoo-effects-descriptor-v1 (target/kits/zoo-effects/zoo-effects.descriptor.json) carrying each atlas layout and its
// BurstPresets, lineage.json, export.ref.json and review boards under target/kits/zoo-effects/review/.
import path from "node:path";
import { cp } from "node:fs/promises";
import { runGameKit } from "asset-tooling/game-kit.ts";
import { burstPresetErrors, checkerboard } from "asset-tooling/effect-flipbook-raster.ts";
import { buildEffectFlipbookRelease } from "asset-tooling/effect-flipbook-release.ts";
import {
  ZOO_EFFECT_KINDS, ZOO_EFFECT_LAYOUT, ZOO_EFFECT_RECIPES, rasterizeZooEffectAtlas, transparentRgb, type ZooEffectKind,
} from "./zoo-effect-flipbooks.ts";

export const ZOO_EFFECTS_DESCRIPTOR_SCHEMA = "zoo-effects-descriptor-v1";
export const ZOO_EFFECTS_DESCRIPTOR_FILE = "zoo-effects.descriptor.json";
/** The name of the kit, in the keys and the folder. */
export const ZOO_EFFECTS_KIT = "zoo-effects";
export const ZOO_EFFECT_VARIANT = "toy";
export const zooEffectKey = (kind: ZooEffectKind) => `${kind}.flipbook`;

export async function buildZooEffects({ outDir, log = () => {} }: { outDir: string; log?: (line: string) => void }) {
  const { cell, columns, rows, frameCount, width, height, filter } = ZOO_EFFECT_LAYOUT;
  const parts = ZOO_EFFECT_KINDS.map((kind) => {
    const recipe = ZOO_EFFECT_RECIPES[kind];
    for (const [name, preset] of Object.entries(recipe.presets)) {
      const errors = burstPresetErrors(preset);
      if (errors.length) throw new Error(`${kind}/${name} preset: ${errors.join("; ")}`);
    }
    log(`bake ${kind} flipbook (${columns}×${rows}, ${frameCount} frames)`);
    return {
      name: kind, key: zooEffectKey(kind), variant: ZOO_EFFECT_VARIANT, layout: ZOO_EFFECT_LAYOUT, pixels: rasterizeZooEffectAtlas(kind),
      reviewBackgrounds: [checkerboard, () => [126, 187, 90], () => [38, 44, 52]],
      describe: (png: { sha256: string; byteLength: number }) => ({
        key: zooEffectKey(kind), variant: ZOO_EFFECT_VARIANT, role: kind, description: recipe.description,
        atlas: { width, height, columns, rows, frameCount, filter, cell, colorSpace: "srgb", alpha: "straight", rowOrder: "top-first", transparentRgb: [...transparentRgb(kind)] },
        png, scale: recipe.scale, presets: recipe.presets,
      }),
    };
  });
  return buildEffectFlipbookRelease({
    outDir, release: ZOO_EFFECTS_KIT, recipeSource: "kits/zoo-effect-flipbooks.ts", recipeRoot: path.join(import.meta.dirname, ".."), descriptorFile: ZOO_EFFECTS_DESCRIPTOR_FILE, parts, log,
    descriptor: (effects) => ({ schema: ZOO_EFFECTS_DESCRIPTOR_SCHEMA, units: { time: "second", distance: "metre" }, up: "+Y", renderer: "three-d-renderer frame.effects.bursts", effects }),
  });
}

if (import.meta.main) {
  await runGameKit({
    repository: path.join(import.meta.dirname, ".."), name: ZOO_EFFECTS_KIT,
    // The page's staging script reads the presets from the descriptor, so it goes along with the bundle.
    build: async (options) => {
      const built = await buildZooEffects(options);
      await cp(built.descriptorPath, path.join(built.bundleDir, ZOO_EFFECTS_DESCRIPTOR_FILE));
      return built;
    },
  });
}
