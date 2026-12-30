// Zoo's buildings and small props (kits/zoo-buildings.md): a verified package of untextured pieces that stand on the ground, fit Zoo's
// people and tiles, stay light and replay to the same tar. Skips without a Blender.
import test from "node:test";
import assert from "node:assert/strict";
import os from "node:os";
import path from "node:path";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { verifyAssetBundleTar } from "asset-tooling/asset-bundle-pack.ts";
import { ZOO_BUILDINGS, buildZooBuildings } from "../zoo-buildings.ts";

/** Zoo's grown-ups are this tall (toy-people at 0.32). */
const PERSON = 0.51;

test("the zoo buildings build into a verified, reproducible package", { skip: process.env.ASSET_TOOLING_BLENDER ? false : "set ASSET_TOOLING_BLENDER to a Blender", timeout: 600_000 }, async () => {
  const outDir = await mkdtemp(path.join(os.tmpdir(), "zoo-buildings-")), replayDir = await mkdtemp(path.join(os.tmpdir(), "zoo-buildings-replay-"));
  try {
    const built = await buildZooBuildings({ outDir });
    await verifyAssetBundleTar(await readFile(built.tar), { sha256: built.tarSha256, ref: built.exportRef });
    for (const [id, document] of Object.entries(built.documents)) {
      const root = document.getRoot();
      assert.equal(root.listTextures().length + root.listSkins().length + root.listAnimations().length, 0, `${id} is untextured and still`);
      for (const material of root.listMaterials()) assert.equal(material.getAlphaMode(), "OPAQUE", `${id} ${material.getName()}`);
    }
    const { assets } = built.descriptor, find = (key: string, variant: string) => assets.find((asset) => asset.key === `${key}.mesh` && asset.variant === variant)!;
    assert.equal(assets.length, Object.values(ZOO_BUILDINGS).flat().length);
    for (const { key, variant, bounds, visual, triangles, materials } of assets) {
      const id = `${key}/${variant}`;
      assert.ok(Math.abs(bounds.min[1]) < .02, `${id} stands on y = 0: ${bounds.min[1]}`);
      // The gate spans the entrance and its two neighbours' edges; everything else keeps to its tile, a large shelter's thatch aside.
      const room = key === "gate.mesh" ? 2.1 : 1.04;
      assert.ok(visual.width <= room && visual.depth <= 1.04, `${id} fits: ${visual.width} x ${visual.depth}`);
      assert.ok(triangles <= (key === "gate.mesh" ? 2000 : 1500) && materials <= 13, `${id}: ${triangles} triangles, ${materials} materials`);
      if (key === "litter.mesh") assert.ok(triangles < 250 && visual.height < .1, `${id} is small`);
    }
    // People pass the gate and the doors, and reach a counter and a seat.
    const facts = (key: string, variant: string) => find(key, variant).piece as Record<string, any>;
    assert.ok(facts("gate", "entrance").opening.height > 1.8 * PERSON && facts("gate", "entrance").opening.width > .9);
    assert.ok(facts("toilets", "park").doorHeight >= PERSON);
    for (const stall of ["food", "drink"]) assert.ok(facts("stall", stall).counterHeight > .6 * PERSON && facts("stall", stall).counterHeight < .8 * PERSON);
    assert.ok(facts("bench", "family").seatHeight < .3 * PERSON);
    assert.equal((await buildZooBuildings({ outDir: replayDir })).tarSha256, built.tarSha256, "an independent rebuild packs the same tar");
  } finally { await rm(outDir, { recursive: true, force: true }); await rm(replayDir, { recursive: true, force: true }); }
});
