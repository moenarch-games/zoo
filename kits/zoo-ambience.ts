// The looping CC0 ambience beds and music of Zoo (zoo #121, asset-tooling #1292, kits/zoo-ambience.md), as a sound
// bundle recipe (src/sound-bundle.ts, docs/sound-bundles.md). Each cue is one loop: the game starts the beds it wants
// and stops them by key. Mono at 22.05 kHz, so every loop can be long enough not to sound repeated.
import path from "node:path";
import { runGameKit } from "asset-tooling/game-kit.ts";
import { buildSoundBundle } from "asset-tooling/sound-bundle-build.ts";
import { archiveMember, SOUND_RULES, type SoundBundleRecipe, type SoundSource } from "asset-tooling/sound-bundle.ts";

const S = {
  zooVisitors: { id: "freesound.573241-ogg", path: "573241_2061858-hq.ogg" },
  zooFamilies: { id: "freesound.434313-ogg", path: "434313_138-hq.ogg" },
  zooPond: { id: "freesound.563545-ogg", path: "563545_10443988-hq.ogg" },
  birds: { id: "opengameart.ambient-bird-sounds-ogg", path: "birds-isaiah658.ogg" },
  forest: archiveMember("opengameart.australwaves-ambience", "AustralWaves_CC0_Ambience_Pack/08_Autumn_Forest_Morasko.mp3"),
  kalimba: { id: "opengameart.short-kalimba-loop-ogg", path: "Kalimba.ogg" },
  smallFire: { id: "opengameart.a-small-fire-will-do-wav", path: "a_small_fire_will_do.wav" },
} satisfies Record<string, SoundSource>;

const loop = { spatial: false, maxVoices: 1, cooldownMs: 0, pitchJitter: 0 };
const bed = { bus: "ambience" as const, ...loop, priority: 10, loop: { fadeMs: 1500 } };
const music = { bus: "music" as const, ...loop, priority: 20, loop: { fadeMs: 2000 } };

export const ZOO_AMBIENCE: SoundBundleRecipe = {
  release: "zoo-ambience",
  recipeSource: "kits/zoo-ambience.ts", recipeRoot: path.join(import.meta.dirname, ".."),
  descriptorSchema: "sound-bundle-descriptor-v2",
  rules: { ...SOUND_RULES, sampleRate: 22_050 },
  origins: [
    "freesound.573241-ogg", "freesound.434313-ogg", "freesound.563545-ogg",
    "opengameart.ambient-bird-sounds-ogg", "opengameart.australwaves-ambience", "opengameart.short-kalimba-loop-ogg", "opengameart.a-small-fire-will-do-wav",
  ],
  // Every loop peaks at −3 dBFS; `gainDb` brings the beds to about −40 dBFS RMS and the music to about −34, under
  // the zoo-sounds cues.
  cues: [
    {
      kind: "ambience.visitors", event: "guests are in the park", sound: "distant voices and children at a zoo", ...bed, gainDb: -21, durationMs: [15_000, 30_000],
      clips: [{
        // Two crowds over each other, so no single conversation stands out.
        id: "ambience.visitors.1", layers: [{ source: S.zooVisitors, regionMs: [23_000, 47_000] }, { source: S.zooFamilies, regionMs: [6_000, 30_000], gain: [1, 2] }],
        loop: { regionMs: [250, 22_250], crossfadeMs: 1000 },
      }],
    },
    {
      kind: "ambience.birdsong", event: "the park is open by day", sound: "songbirds over a light breeze in the trees", ...bed, gainDb: -15, durationMs: [15_000, 30_000],
      clips: [{
        id: "ambience.birdsong.1", layers: [{ source: S.birds }, { source: S.forest, regionMs: [45_000, 75_700], gain: [1, 3] }],
        loop: { regionMs: [100, 29_600], crossfadeMs: 1000 },
      }],
    },
    {
      kind: "ambience.pond", event: "the view is near water", sound: "small waterfall into a pond", ...bed, gainDb: -19, durationMs: [15_000, 30_000],
      clips: [{ id: "ambience.pond.1", layers: [{ source: S.zooPond, regionMs: [4_000, 22_000] }], loop: { regionMs: [250, 16_250], crossfadeMs: 1000 } }],
    },
    {
      kind: "music.kalimba", event: "the park runs by day", sound: "light, playful kalimba", ...music, gainDb: -13, durationMs: [30_000, 65_000],
      clips: [{ id: "music.kalimba.1", layers: [{ source: S.kalimba }], loop: { regionMs: [0, 46_829], crossfadeMs: 6 } }],
    },
    {
      kind: "music.guitar", event: "a calmer moment: evening, or a menu", sound: "slow, warm guitar", ...music, gainDb: -15, durationMs: [30_000, 65_000],
      clips: [{ id: "music.guitar.1", layers: [{ source: S.smallFire }], loop: { regionMs: [0, 63_992], crossfadeMs: 6 } }],
    },
  ],
};

if (import.meta.main) await runGameKit({ repository: path.join(import.meta.dirname, ".."), name: ZOO_AMBIENCE.release, build: (options) => buildSoundBundle(ZOO_AMBIENCE, options) });
