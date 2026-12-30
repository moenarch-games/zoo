// The CC0 sound set for Zoo (zoo #121, asset-tooling #1229, kits/zoo-sounds.md), as a sound bundle recipe
// (src/sound-bundle.ts, docs/sound-bundles.md). The cue kinds, buses, priorities, cooldowns and voice limits are those of
// Zoo's own cue catalog (its apps/web/src/zoo-audio.ts). The set is quiet and gentle: soft clicks and chimes, wood and
// earth thuds, park birds, and a bell for alerts.
import path from "node:path";
import { runGameKit } from "asset-tooling/game-kit.ts";
import { buildSoundBundle } from "asset-tooling/sound-bundle-build.ts";
import {
  kenneyImpact as impact, kenneyInterface as ui, kenneyJingle as jingle, kenneyRpg as rpg, oneShot as one, SOUND_RULES,
  type SoundBundleRecipe, type SoundLayer, type SoundSource,
} from "asset-tooling/sound-bundle.ts";

const S = {
  drop2: ui("drop_002"), question4: ui("question_004"),
  woodMedium0: impact("impactWood_medium_000"), woodMedium1: impact("impactWood_medium_001"), woodMedium3: impact("impactWood_medium_003"),
  woodLight0: impact("impactWood_light_000"), woodLight2: impact("impactWood_light_002"),
  softMedium0: impact("impactSoft_medium_000"), softMedium1: impact("impactSoft_medium_001"), softMedium2: impact("impactSoft_medium_002"),
  plank0: impact("impactPlank_medium_000"), plank4: impact("impactPlank_medium_004"),
  grass0: impact("footstep_grass_000"), grass2: impact("footstep_grass_002"),
  step0: impact("footstep_concrete_000"), step1: impact("footstep_concrete_001"), step2: impact("footstep_concrete_002"), step3: impact("footstep_concrete_003"),
  bell0: impact("impactBell_heavy_000"), bell3: impact("impactBell_heavy_003"),
  leather: rpg("handleSmallLeather"), metalClick: rpg("metalClick"), coins2: rpg("handleCoins2"),
  pizzi4: jingle("Pizzicato jingles", "jingles_PIZZI04"), pizzi16: jingle("Pizzicato jingles", "jingles_PIZZI16"),
  steel10: jingle("Steel jingles", "jingles_STEEL10"),
  birds: { id: "opengameart.bird-chirping-wav", path: "birdchirping071414.wav" },
  quail: { id: "opengameart.quail-sound-ogg", path: "quail_0.ogg" },
} satisfies Record<string, SoundSource>;

/** The two clear calls in the 2014 backyard recording, and the rising second half of the bobwhite whistle. */
const CHIRP_FALLING: SoundLayer = { source: S.birds, regionMs: [700, 1300] };
const CHIRP_DOUBLE: SoundLayer = { source: S.birds, regionMs: [1980, 2650] };
const QUAIL_WHISTLE: SoundLayer = { source: S.quail, regionMs: [540, 880] };

const effects = { bus: "effects" as const, spatial: false };

export const ZOO_SOUNDS: SoundBundleRecipe = {
  release: "zoo-sounds",
  recipeSource: "kits/zoo-sounds.ts", recipeRoot: path.join(import.meta.dirname, ".."),
  descriptorSchema: "sound-bundle-descriptor-v1",
  // Softer edges than the combat set: a slower attack, and a longer fade where a clip is cut.
  rules: { ...SOUND_RULES, fadeInMs: 2, fadeOutMs: 10, cutFadeOutMs: 80 },
  origins: [
    "kenney.impact-sounds", "kenney.interface-sounds", "kenney.rpg-audio", "kenney.music-jingles",
    "opengameart.bird-chirping-wav", "opengameart.quail-sound-ogg",
  ],
  // Every clip peaks at −3 dBFS, so `gainDb` sets the mix: background cues sit near −35 dBFS RMS, answers to the
  // player and good news near −27, and a critical alert keeps the highest peak (−6 dBFS).
  cues: [
    {
      kind: "ui.confirm", event: "a command that builds or removes nothing succeeded", sound: "soft rising water-drop blip", bus: "ui", spatial: false,
      priority: 50, maxVoices: 2, cooldownMs: 60, pitchJitter: 0, gainDb: -8, durationMs: [60, 200],
      clips: [one("ui.confirm.1", S.drop2)],
    },
    {
      kind: "ui.denied", event: "a command was rejected", sound: "soft two-note fall", bus: "ui", spatial: false,
      priority: 50, maxVoices: 1, cooldownMs: 250, pitchJitter: 0, gainDb: -15, durationMs: [100, 350],
      clips: [one("ui.denied.1", S.question4)],
    },
    {
      kind: "build.placed", event: "something was built or placed", sound: "wood knock settling on earth", ...effects,
      priority: 50, maxVoices: 2, cooldownMs: 80, pitchJitter: 0.03, gainDb: -6, durationMs: [100, 350],
      clips: [
        { id: "build.placed.1", layers: [{ source: S.woodMedium0 }, { source: S.softMedium0, offsetMs: 45, gain: [1, 2] }] },
        { id: "build.placed.2", layers: [{ source: S.woodMedium1 }, { source: S.softMedium1, offsetMs: 45, gain: [1, 2] }] },
        { id: "build.placed.3", layers: [{ source: S.woodMedium3 }, { source: S.softMedium2, offsetMs: 45, gain: [1, 2] }] },
      ],
    },
    {
      kind: "build.removed", event: "something was removed or undone", sound: "loose plank and brushed earth", ...effects,
      priority: 50, maxVoices: 1, cooldownMs: 120, pitchJitter: 0.03, gainDb: -10, durationMs: [100, 450],
      clips: [
        { id: "build.removed.1", layers: [{ source: S.plank0 }, { source: S.grass0, offsetMs: 90, gain: [1, 3] }] },
        { id: "build.removed.2", layers: [{ source: S.plank4 }, { source: S.grass2, offsetMs: 90, gain: [1, 3] }] },
      ],
    },
    {
      kind: "animal.activity", event: "an animal ate, drank, sheltered, played or socialised", sound: "a bird calling in the park", ...effects,
      variants: "random", priority: 30, maxVoices: 1, cooldownMs: 1500, pitchJitter: 0.04, gainDb: -18, durationMs: [200, 700],
      clips: [
        { id: "animal.activity.1", layers: [CHIRP_FALLING] },
        { id: "animal.activity.2", layers: [CHIRP_DOUBLE] },
        { id: "animal.activity.3", layers: [QUAIL_WHISTLE] },
      ],
    },
    {
      kind: "animal.new", event: "an animal arrived, was born or recovered", sound: "rising pizzicato pair answered by a bird", ...effects,
      priority: 60, maxVoices: 2, cooldownMs: 300, pitchJitter: 0, gainDb: -10, durationMs: [400, 1000],
      clips: [
        { id: "animal.new.1", layers: [{ source: S.pizzi16 }, { ...CHIRP_FALLING, offsetMs: 240, gain: [4, 1] }] },
        { id: "animal.new.2", layers: [{ source: S.pizzi4 }, { ...QUAIL_WHISTLE, offsetMs: 280, gain: [2, 5] }] },
      ],
    },
    {
      kind: "guest.arrival", event: "a group of guests arrived", sound: "a few footsteps on a paved path", ...effects,
      priority: 20, maxVoices: 1, cooldownMs: 1500, pitchJitter: 0.05, gainDb: -12, durationMs: [250, 800],
      clips: [
        { id: "guest.arrival.1", layers: [{ source: S.step0 }, { source: S.step2, offsetMs: 130, gain: [3, 5] }, { source: S.step1, offsetMs: 290, gain: [9, 10] }, { source: S.step3, offsetMs: 440, gain: [1, 2] }] },
        { id: "guest.arrival.2", layers: [{ source: S.step3, gain: [4, 5] }, { source: S.step1, offsetMs: 180 }, { source: S.step0, offsetMs: 310, gain: [1, 2] }, { source: S.step2, offsetMs: 470, gain: [7, 10] }] },
      ],
    },
    {
      kind: "staff.work", event: "a talk was given, an animal treated or a fence repaired", sound: "tool belt and tool, or two light hammer taps", ...effects,
      priority: 40, maxVoices: 1, cooldownMs: 600, pitchJitter: 0.03, gainDb: -10, durationMs: [150, 550],
      clips: [
        { id: "staff.work.1", layers: [{ source: S.leather }, { source: S.metalClick, offsetMs: 150, gain: [1, 3] }] },
        { id: "staff.work.2", layers: [{ source: S.woodLight0 }, { source: S.woodLight2, offsetMs: 180, gain: [3, 4] }] },
      ],
    },
    {
      kind: "park.income", event: "a donation or grant came in", sound: "a few coins in the hand", ...effects,
      priority: 40, maxVoices: 1, cooldownMs: 500, pitchJitter: 0.03, gainDb: -10, durationMs: [150, 400],
      clips: [one("park.income.1", S.coins2)],
    },
    {
      kind: "park.milestone", event: "an objective, achievement or the tutorial was completed", sound: "rising four-note steel-drum chime", ...effects,
      priority: 90, maxVoices: 1, cooldownMs: 1000, pitchJitter: 0, gainDb: -9, durationMs: [500, 1200],
      clips: [one("park.milestone.1", S.steel10)],
    },
    {
      kind: "alert.warning", event: "a new warning alert", sound: "one soft bell", ...effects,
      priority: 80, maxVoices: 1, cooldownMs: 3000, pitchJitter: 0, gainDb: -6, durationMs: [250, 700],
      clips: [one("alert.warning.1", S.bell3)],
    },
    {
      kind: "alert.critical", event: "a new critical alert", sound: "the bell struck twice, brighter", ...effects,
      priority: 100, maxVoices: 1, cooldownMs: 4000, pitchJitter: 0, gainDb: -3, durationMs: [500, 1200],
      clips: [{ id: "alert.critical.1", layers: [{ source: S.bell0 }, { source: S.bell0, offsetMs: 300 }] }],
    },
  ],
};

if (import.meta.main) await runGameKit({ repository: path.join(import.meta.dirname, ".."), name: ZOO_SOUNDS.release, build: (options) => buildSoundBundle(ZOO_SOUNDS, options) });
