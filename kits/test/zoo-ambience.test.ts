// Zoo's looping ambience beds and music (#1292, kits/zoo-ambience.md): its cue list and catalog provenance, and (with
// hydrated LFS members and FFmpeg) the real build, its seamless loops, its bundle and its game-audio manifest.
import test from "node:test";
import assert from "node:assert/strict";
import { ZOO_AMBIENCE } from "../zoo-ambience.ts";
import { assertBundleBuild, assertRecipeCatalog, buildSkipReason } from "../../../asset-tooling/test/sound-bundle-checks.ts";

test("the recipe has looping beds and music from CC0, pinned, LFS-stored sources", () => {
  assert.deepEqual(ZOO_AMBIENCE.cues.map((cue) => [cue.kind, cue.bus, Boolean(cue.loop), cue.clips.length]), [
    ["ambience.visitors", "ambience", true, 1], ["ambience.birdsong", "ambience", true, 1], ["ambience.pond", "ambience", true, 1],
    ["music.kalimba", "music", true, 1], ["music.guitar", "music", true, 1],
  ]);
  assertRecipeCatalog(ZOO_AMBIENCE);
});

test("the build packs a verified, deterministic bundle of seamless loops within the size budget", {
  skip: await buildSkipReason(ZOO_AMBIENCE), timeout: 120_000,
}, async () => {
  const { descriptor, tarByteLength } = await assertBundleBuild(ZOO_AMBIENCE);
  assert.ok(tarByteLength < 8_000_000, "the bundle is under 8 MB");
  for (const cue of descriptor.cues) {
    const [clip] = cue.clips;
    assert.ok(clip.byteLength <= (cue.bus === "music" ? 3_000_000 : 1_400_000), `${clip.id} is within its budget`);
    assert.ok(clip.durationMs >= cue.durationTargetMs[0], `${clip.id} is long enough`);
  }
});
