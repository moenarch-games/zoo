// The CC0 zoo sound set (#1229, kits/zoo-sounds.md): its cue list and catalog provenance, and (with hydrated LFS members
// and FFmpeg) the real build, its bundle and its game-audio manifest.
import test from "node:test";
import assert from "node:assert/strict";
import { ZOO_SOUNDS } from "../zoo-sounds.ts";
import { assertBundleBuild, assertRecipeCatalog, buildSkipReason } from "../../../asset-tooling/test/sound-bundle-checks.ts";

test("the recipe gives every cue kind Zoo plays CC0, pinned, LFS-stored clips", () => {
  assert.deepEqual(Object.fromEntries(ZOO_SOUNDS.cues.map((cue) => [cue.kind, cue.clips.length])), {
    "ui.confirm": 1, "ui.denied": 1, "build.placed": 3, "build.removed": 2, "animal.activity": 3, "animal.new": 2,
    "guest.arrival": 2, "staff.work": 2, "park.income": 1, "park.milestone": 1, "alert.warning": 1, "alert.critical": 1,
  });
  assertRecipeCatalog(ZOO_SOUNDS);
});

test("the build packs a verified, deterministic audio-wav-v1 bundle with a game-audio SoundManifest", {
  skip: await buildSkipReason(ZOO_SOUNDS), timeout: 120_000,
}, async () => {
  const { descriptor } = await assertBundleBuild(ZOO_SOUNDS);
  // Background activity stays under every answer to the player.
  const levels = Object.fromEntries(descriptor.cues.map((cue) => [cue.kind, Math.max(...cue.clips.map((clip: any) => clip.rmsDbfs + cue.gainDb))]));
  assert.ok(Math.max(levels["animal.activity"]!, levels["guest.arrival"]!) < Math.min(levels["ui.confirm"]!, levels["ui.denied"]!, levels["build.placed"]!));
});
