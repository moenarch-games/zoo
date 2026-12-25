// Zoo's restrained sound layer (#121), on the shared `@moritzbrantner/game-audio` director.
//
// Zoo owns the cue catalog and the event-to-cue policy; game-audio owns playback, voice limits,
// cooldowns, key deduplication, first-gesture unlock and hidden-tab suspension. Cues follow
// authoritative state only: zoo-core's read-only `presentation_feed` (domain events and command
// outcomes after a cursor) and the snapshot's alerts. Nothing here calls a command or touches
// the simulation, so sound settings and cue variation can never change gameplay, timing or
// saves. Every sound duplicates information the HUD already shows (message bar, alerts,
// panels); muted play loses nothing.
//
// The clips are asset-tooling's CC0 `zoo-sounds` release (sound-kit.ts). The catalog's generated
// tones stand in for any cue the release does not cover, and for every cue when the staged kit
// fails to load. Cues with a place in the park (an animal, a mended fence, the entrance) are
// quieter and panned by where the camera is.
//
// Under them play the loops of the CC0 `zoo-ambience` release: beds that follow the snapshot
// (guests, daylight, ponds) and one quiet music track. They carry no information. Without the
// release the park simply has no ambience or music.
import { createGameAudio, type GameAudioHandle } from "@moritzbrantner/game-audio"
import { useCallback, useEffect, useRef } from "react"

import type { Alert, Point, Snapshot } from "./game-types"
import { loadSoundKit, type SoundKit } from "./sound-kit"

/** Browser-only sound settings: linear 0..1 slider positions and mute. Never game state. */
export type SoundSettings = {
  master: number
  effects: number
  ui: number
  ambience: number
  music: number
  muted: boolean
}

export const DEFAULT_SOUND: SoundSettings = {
  master: 0.8,
  effects: 1,
  ui: 0.7,
  ambience: 1,
  music: 0.7,
  muted: false,
}

const SOUND_KEY = "zoo.sound"

const unit = (value: unknown, fallback: number) =>
  typeof value === "number" && Number.isFinite(value) ? Math.min(1, Math.max(0, value)) : fallback

export function loadSoundSettings(): SoundSettings {
  try {
    const stored = JSON.parse(window.localStorage.getItem(SOUND_KEY) ?? "null") as unknown
    if (stored && typeof stored === "object") {
      const value = stored as Partial<Record<keyof SoundSettings, unknown>>
      return {
        master: unit(value.master, DEFAULT_SOUND.master),
        effects: unit(value.effects, DEFAULT_SOUND.effects),
        ui: unit(value.ui, DEFAULT_SOUND.ui),
        ambience: unit(value.ambience, DEFAULT_SOUND.ambience),
        music: unit(value.music, DEFAULT_SOUND.music),
        muted: value.muted === true,
      }
    }
  } catch (error) {
    console.warn("Zoo sound settings could not be read; using defaults", error)
  }
  return DEFAULT_SOUND
}

export function storeSoundSettings(settings: SoundSettings) {
  try {
    window.localStorage.setItem(SOUND_KEY, JSON.stringify(settings))
  } catch (error) {
    console.warn("Zoo sound settings could not be stored", error)
  }
}

type Waveform = "sine" | "triangle" | "square" | "saw" | "noise"
/** A generated tone; `end` sweeps the pitch linearly (noise ignores the frequency). */
const tone = (
  id: string,
  frequency_hz: number,
  duration_ms: number,
  waveform: Waveform,
  end?: number,
) => ({
  id,
  source: {
    tone:
      end === undefined
        ? { frequency_hz, duration_ms, waveform }
        : { frequency_hz, end_frequency_hz: end, duration_ms, waveform },
  },
})

/**
 * Zoo's cue catalog with its fallback tones: soft sine/triangle, quiet by default; only alerts
 * use the brighter square wave. Cooldowns and voice limits keep a busy or fast-forwarded park from stacking
 * sounds, and alerts outrank everything else when the global voice limit is reached.
 */
export const ZOO_SOUND_MANIFEST = {
  // In tiles from the camera. The whole starter park is in view from about 50.
  attenuation: { min_distance: 8, max_distance: 100 },
  clips: [
    tone("ui-confirm", 880, 60, "sine"),
    tone("ui-denied", 262, 150, "triangle", 175),
    tone("build-a", 294, 110, "triangle", 392),
    tone("build-b", 330, 110, "triangle", 440),
    tone("build-removed", 1, 90, "noise"),
    tone("animal-a", 523, 90, "sine"),
    tone("animal-b", 587, 90, "sine"),
    tone("animal-c", 659, 90, "sine"),
    tone("animal-new-a", 784, 160, "sine"),
    tone("animal-new-b", 988, 160, "sine"),
    tone("guests", 440, 50, "sine"),
    tone("staff", 494, 80, "triangle"),
    tone("income", 1047, 70, "sine"),
    tone("milestone", 523, 320, "triangle", 1047),
    tone("alert-warning", 330, 160, "square"),
    tone("alert-critical", 220, 240, "square"),
  ],
  cues: [
    {
      kind: "ui.confirm",
      clips: ["ui-confirm"],
      bus: "ui",
      gain_db: -12,
      cooldown_ms: 60,
      max_voices: 2,
    },
    {
      kind: "ui.denied",
      clips: ["ui-denied"],
      bus: "ui",
      gain_db: -9,
      cooldown_ms: 250,
      max_voices: 1,
    },
    {
      kind: "build.placed",
      clips: ["build-a", "build-b"],
      gain_db: -8,
      cooldown_ms: 80,
      max_voices: 2,
      pitch_jitter: 0.03,
    },
    {
      kind: "build.removed",
      clips: ["build-removed"],
      gain_db: -18,
      cooldown_ms: 120,
      max_voices: 1,
    },
    {
      kind: "animal.activity",
      spatial: true,
      clips: ["animal-a", "animal-b", "animal-c"],
      variants: "random",
      gain_db: -18,
      cooldown_ms: 1500,
      max_voices: 1,
      priority: 30,
      pitch_jitter: 0.04,
    },
    {
      kind: "animal.new",
      spatial: true,
      clips: ["animal-new-a", "animal-new-b"],
      gain_db: -10,
      cooldown_ms: 300,
      max_voices: 2,
      priority: 60,
    },
    {
      kind: "guest.arrival",
      spatial: true,
      clips: ["guests"],
      gain_db: -22,
      cooldown_ms: 1500,
      max_voices: 1,
      priority: 20,
      pitch_jitter: 0.05,
    },
    {
      kind: "staff.work",
      spatial: true,
      clips: ["staff"],
      gain_db: -16,
      cooldown_ms: 600,
      max_voices: 1,
      priority: 40,
    },
    {
      kind: "park.income",
      clips: ["income"],
      gain_db: -16,
      cooldown_ms: 500,
      max_voices: 1,
      priority: 40,
    },
    {
      kind: "park.milestone",
      clips: ["milestone"],
      gain_db: -8,
      cooldown_ms: 1000,
      max_voices: 1,
      priority: 90,
    },
    {
      kind: "alert.warning",
      clips: ["alert-warning"],
      gain_db: -16,
      cooldown_ms: 3000,
      max_voices: 1,
      priority: 80,
    },
    {
      kind: "alert.critical",
      clips: ["alert-critical"],
      gain_db: -11,
      cooldown_ms: 4000,
      max_voices: 1,
      priority: 100,
    },
  ],
}

/** The looping cues Zoo plays from `zoo-ambience`; each kind is also its loop's key. */
const LOOPS = [
  "ambience.visitors",
  "ambience.birdsong",
  "ambience.pond",
  "music.kalimba",
  "music.guitar",
] as const
type Loop = (typeof LOOPS)[number]

/** The pond bed sounds from the water nearest to the camera, under this entity ID. */
const POND = 1
/** A music track plays at least this long, so a fast-forwarded park does not keep switching. */
const MUSIC_HOLD_MS = 90_000

/** The park on screen; null outside play. */
export type AudioScene = { snapshot: Snapshot; paused: boolean } | null
type Position = [number, number, number]
type Listener = { eye: Position; right: Position }

const onTile = (tile: Point): Position => [tile.x + 0.5, 0, tile.y + 0.5]

const isDaytime = ({ conditions }: Snapshot) =>
  conditions.light.phase === "dawn" || conditions.light.phase === "day"

/** The ambience beds the park calls for. They are its own sounds, so a paused park has none. */
function bedsFor(scene: AudioScene, hasWater: boolean): Loop[] {
  if (!scene || scene.paused) {
    return []
  }
  const beds: Loop[] = []
  if (scene.snapshot.guest_count > 0) {
    beds.push("ambience.visitors")
  }
  if (isDaytime(scene.snapshot)) {
    beds.push("ambience.birdsong")
  }
  if (hasWater) {
    beds.push("ambience.pond")
  }
  return beds
}

/** Every water tile, in the open park and in habitats. */
const waterTiles = (snapshot: Snapshot): Position[] => [
  ...snapshot.tiles.filter(({ kind }) => kind === "water").map(onTile),
  ...snapshot.habitats.flatMap((habitat) =>
    habitat.environment.terrain
      .filter(({ surface }) => surface === "shallow_water" || surface === "deep_water")
      .map(onTile),
  ),
]

function nearest(positions: Position[], [x, y, z]: Position): Position | undefined {
  let best: Position | undefined
  let bestDistance = Infinity
  for (const position of positions) {
    const distance = Math.hypot(position[0] - x, position[1] - y, position[2] - z)
    if (distance < bestDistance) {
      best = position
      bestDistance = distance
    }
  }
  return best
}

/** Clip URLs in one manifest are relative to the page, so both releases can share it. */
const releaseClips = (kit: SoundKit) =>
  kit.manifest.clips.map((clip) => ({
    ...clip,
    source: { url: `${kit.release}/${clip.source.url}` },
  }))

type Manifest = {
  attenuation: typeof ZOO_SOUND_MANIFEST.attenuation
  clips: unknown[]
  cues: { kind: string }[]
}

/** Adds the release's loops as they are; only the pond has a place in the park. */
const withAmbience = (manifest: Manifest, kit: SoundKit): Manifest => ({
  ...manifest,
  clips: [...manifest.clips, ...releaseClips(kit)],
  cues: [
    ...manifest.cues,
    ...kit.manifest.cues.map((cue) => ({ ...cue, spatial: cue.kind === "ambience.pond" })),
  ],
})

/**
 * The catalog playing the release's clips, with the gain and pitch variation tuned for them.
 * Zoo's buses, priorities, cooldowns and voice limits stay. A cue without clips keeps its tones.
 */
function manifestWithClips(kit: SoundKit): Manifest {
  const recorded = new Map(kit.manifest.cues.map((cue) => [cue.kind, cue]))
  return {
    ...ZOO_SOUND_MANIFEST,
    clips: [...ZOO_SOUND_MANIFEST.clips, ...releaseClips(kit)],
    cues: ZOO_SOUND_MANIFEST.cues.map((cue) => {
      const release = recorded.get(cue.kind)
      if (!release?.clips.length) {
        console.warn(`zoo-sounds has no ${cue.kind} clip; playing its generated tone`)
        return cue
      }
      const { clips, gain_db, pitch_jitter } = release
      return { ...cue, clips, gain_db, pitch_jitter }
    }),
  }
}

/** Eight one-shots over three beds and two music tracks while one fades into the other. */
const MAX_VOICES = 13

/** Successful commands that build something in the park. */
const BUILD_COMMANDS = new Set([
  "build_path_stroke",
  "build_plaza",
  "place_concession",
  "place_habitat",
  "place_habitat_rect",
  "place_habitat_outline",
  "reshape_habitat",
  "upgrade_fence",
  "add_shelter",
  "paint_habitat_terrain",
  "set_habitat_elevation",
  "place_habitat_object",
  "place_decoration",
  "duplicate_decorations",
  "place_blueprint",
  "set_service_gate",
  "replace_utility",
  "redo_construction",
])

/** Successful commands that remove something. */
const REMOVE_COMMANDS = new Set([
  "bulldoze",
  "remove_habitat_object",
  "remove_decorations",
  "undo_construction",
])

/** Cue for one recorded command outcome; test-only fault injection stays silent. */
export function cueForCommand(kind: string, ok: boolean): string | null {
  if (kind === "inject_fault") {
    return null
  }
  if (!ok) {
    return "ui.denied"
  }
  if (BUILD_COMMANDS.has(kind)) {
    return "build.placed"
  }
  if (REMOVE_COMMANDS.has(kind)) {
    return "build.removed"
  }
  return "ui.confirm"
}

const EVENT_CUES: Record<string, string> = {
  animal_ate: "animal.activity",
  animal_drank: "animal.activity",
  animal_sheltered: "animal.activity",
  animal_used_enrichment: "animal.activity",
  animal_socialised: "animal.activity",
  animal_arrived: "animal.new",
  animal_born: "animal.new",
  animal_recovered: "animal.new",
  group_arrived: "guest.arrival",
  talk_given: "staff.work",
  animal_treated: "staff.work",
  fence_repaired: "staff.work",
  donation: "park.income",
  grant_awarded: "park.income",
  objective_completed: "park.milestone",
  achievement_earned: "park.milestone",
  tutorial_completed: "park.milestone",
}

/**
 * Cue for one domain event. Problems (escapes, breaches, illness, missed care) sound through
 * the alert list instead, so a problem is announced once, together with its visible alert.
 */
export function cueForEvent(kind: string): string | null {
  return EVENT_CUES[kind] ?? null
}

/** Where an event happened, from the snapshot's entity positions; null for the whole park. */
function placeOf(kind: string, id: number | null, snapshot: Snapshot): Position | null {
  if (kind === "group_arrived") {
    return onTile(snapshot.entrance)
  }
  if (kind === "fence_repaired") {
    const habitat = snapshot.habitats.find((candidate) => candidate.id === id)
    return (
      (habitat &&
        onTile({ x: habitat.x + habitat.width / 2, y: habitat.y + habitat.height / 2 })) ??
      null
    )
  }
  const animal = kind.startsWith("animal_") && snapshot.animals.find((entry) => entry.id === id)
  return animal ? onTile(animal) : null
}

/** Stable identity of one alert occurrence. */
export function alertKey(alert: Alert) {
  const subject =
    "id" in alert.subject ? `${alert.subject.kind}:${alert.subject.id}` : alert.subject.kind
  return `${alert.code}:${subject}:${alert.first_minute}`
}

type Feed = {
  events: { seq: number; kind: string; entity_id: number | null }[]
  events_total: number
  commands: { seq: number; kind: string; ok: boolean }[]
  commands_total: number
}

/** Reads zoo-core's presentation feed from the given cursors; undefined when stopped. */
export type FeedReader = (afterEvent: number, afterCommand: number) => string | undefined

/**
 * One game-audio director for the page. `follow` sounds what happened since the last call,
 * `setScene` picks the loops for the park on screen and `setListener` places the camera;
 * `resync` must be called whenever the active park is replaced so the new park's history and
 * the old park's remaining cues stay silent.
 */
export function useZooAudio(settings: SoundSettings) {
  const audioRef = useRef<GameAudioHandle | null>(null)
  const settingsRef = useRef(settings)
  settingsRef.current = settings
  const cursorRef = useRef<{
    generation: number
    event: number
    command: number
    alerts: Set<string>
  } | null>(null)
  const generationRef = useRef(0)
  const sceneRef = useRef<{ beds: Loop[]; music: Loop | null; water: Position[] }>({
    beds: [],
    music: null,
    water: [],
  })
  const listenerRef = useRef<Listener | null>(null)
  const trackRef = useRef<{ loop: Loop; since: number } | null>(null)

  const placeSounds = useCallback(() => {
    const audio = audioRef.current
    const listener = listenerRef.current
    if (!audio || !listener) {
      return
    }
    audio.setListener(listener.eye, listener.right)
    const pond = nearest(sceneRef.current.water, listener.eye)
    if (pond) {
      audio.setEntityPosition(POND, pond)
    }
  }, [])

  /** Starts the wanted loops and fades out the others; a loop already playing is left alone. */
  const playLoops = useCallback((audio: GameAudioHandle) => {
    const { beds, music } = sceneRef.current
    const now = performance.now()
    const track = trackRef.current
    if (!music) {
      trackRef.current = null
    } else if (!track || (track.loop !== music && now - track.since >= MUSIC_HOLD_MS)) {
      trackRef.current = { loop: music, since: now }
    }
    for (const kind of LOOPS) {
      if (kind === trackRef.current?.loop || beds.includes(kind)) {
        audio.trigger(
          kind === "ambience.pond" ? { key: kind, kind, entity: POND } : { key: kind, kind },
        )
      } else {
        audio.stopKey(kind)
      }
    }
  }, [])

  useEffect(() => {
    let disposed = false
    let handle: GameAudioHandle | null = null
    const unavailable = (error: unknown) =>
      console.warn("Zoo audio is unavailable; play continues silently", error)
    const start = async () => {
      const [cues, ambience] = await Promise.all([
        loadSoundKit("zoo-sounds").then(manifestWithClips, (error: unknown) => {
          console.warn("Zoo's sound clips are unavailable; playing generated tones", error)
          return ZOO_SOUND_MANIFEST
        }),
        loadSoundKit("zoo-ambience").catch((error: unknown) => {
          console.warn("Zoo's ambience and music are unavailable", error)
          return null
        }),
      ])
      const manifest = ambience ? withAmbience(cues, ambience) : cues
      if (disposed) {
        return
      }
      const created = await createGameAudio({
        manifest,
        config: { max_voices: MAX_VOICES },
        baseUrl: new URL(".", document.baseURI).href,
        onError: unavailable,
      })
      if (disposed) {
        created.dispose()
        return
      }
      handle = created
      audioRef.current = created
      created.applySettings(settingsRef.current)
      placeSounds()
    }
    start().catch(unavailable)
    const pump = window.setInterval(() => {
      if (audioRef.current) {
        playLoops(audioRef.current)
        audioRef.current.pump()
      }
      // A clip that failed to load leaves its cue silent; the others keep playing.
      for (const error of audioRef.current?.takeErrors() ?? []) {
        console.warn("A Zoo sound clip failed to load", error)
      }
    }, 100)
    return () => {
      disposed = true
      window.clearInterval(pump)
      handle?.dispose()
      audioRef.current = null
    }
  }, [placeSounds, playLoops])

  useEffect(() => {
    audioRef.current?.applySettings(settings)
  }, [settings])

  const resync = useCallback(() => {
    generationRef.current += 1
    cursorRef.current = null
    audioRef.current?.reset()
  }, [])

  const setListener = useCallback(
    (eye: Position, right: Position) => {
      listenerRef.current = { eye, right }
      placeSounds()
    },
    [placeSounds],
  )

  const setScene = useCallback(
    (scene: AudioScene) => {
      const water = scene ? waterTiles(scene.snapshot) : []
      sceneRef.current = {
        beds: bedsFor(scene, water.length > 0),
        music: scene && (isDaytime(scene.snapshot) ? "music.kalimba" : "music.guitar"),
        water,
      }
      placeSounds()
    },
    [placeSounds],
  )

  const follow = useCallback((read: FeedReader, snapshot: Snapshot) => {
    const { alerts } = snapshot
    const text = read(
      cursorRef.current?.event ?? Number.MAX_SAFE_INTEGER,
      cursorRef.current?.command ?? Number.MAX_SAFE_INTEGER,
    )
    if (text === undefined) {
      return
    }
    const feed = JSON.parse(text) as Feed
    const keys = new Set(alerts.map(alertKey))
    const cursor = cursorRef.current
    // First look at a park (or its session restarted underneath us): adopt its current
    // history silently.
    if (!cursor || feed.events_total < cursor.event || feed.commands_total < cursor.command) {
      if (cursor) {
        generationRef.current += 1
      }
      cursorRef.current = {
        generation: generationRef.current,
        event: feed.events_total,
        command: feed.commands_total,
        alerts: keys,
      }
      return
    }
    const audio = audioRef.current
    const tag = cursor.generation
    if (audio) {
      for (const command of feed.commands) {
        const kind = cueForCommand(command.kind, command.ok)
        if (kind) {
          audio.trigger({ key: `${tag}:c${command.seq}`, kind })
        }
      }
      for (const event of feed.events) {
        const kind = cueForEvent(event.kind)
        if (kind) {
          const position = placeOf(event.kind, event.entity_id, snapshot)
          audio.trigger({ key: `${tag}:e${event.seq}`, kind, position })
        }
      }
      // A newly raised alert sounds once, at its severity; notices stay silent.
      const raised = alerts.filter((alert) => !cursor.alerts.has(alertKey(alert)))
      const worst =
        raised.find((alert) => alert.severity === "critical") ??
        raised.find((alert) => alert.severity === "warning")
      if (worst) {
        audio.trigger({ key: `${tag}:a:${alertKey(worst)}`, kind: `alert.${worst.severity}` })
      }
      audio.pump()
    }
    cursorRef.current = {
      generation: tag,
      event: feed.events_total,
      command: feed.commands_total,
      alerts: keys,
    }
  }, [])

  return { follow, resync, setListener, setScene }
}
