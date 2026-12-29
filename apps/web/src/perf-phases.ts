// Advisory browser phase timings for the #123 performance workloads. Present only with
// `?zoo-perf=1`: each phase keeps a bounded window of recent samples, and the proof script
// reads the summary through `window.__zooPerf`. Milliseconds from a headless shared runner are
// not device frame times (#248); zoo-core's work counters are the deterministic gate.

export type PerfPhase =
  | "simulation"
  | "snapshotTransfer"
  | "snapshotParse"
  | "staticScene"
  | "people"
  | "actorFrame"
  | "render"
  | "frame"

const MAX_SAMPLES = 600

type Summary = { count: number; medianMs: number; p95Ms: number; maxMs: number }

export type PerfReport = {
  phases: Partial<Record<PerfPhase, Summary>>
  /** Scene data the view rebuilt or submitted (deterministic for a fixed snapshot sequence). */
  scene: { staticRebuilds: number; lastNodes: number; lastDrawCalls: number }
}

function summarize(samples: number[]): Summary {
  const sorted = [...samples].sort((left, right) => left - right)
  const at = (fraction: number) =>
    sorted[Math.min(sorted.length - 1, Math.floor(fraction * sorted.length))] ?? 0
  return { count: sorted.length, medianMs: at(0.5), p95Ms: at(0.95), maxMs: at(1) }
}

class PerfPhases {
  private samples = new Map<PerfPhase, number[]>()
  private scene = { staticRebuilds: 0, lastNodes: 0, lastDrawCalls: 0 }

  constructor(readonly enabled: boolean) {}

  /** Runs `work`, recording its duration under `phase` when enabled. */
  measure<T>(phase: PerfPhase, work: () => T): T {
    if (!this.enabled) {
      return work()
    }
    const started = performance.now()
    try {
      return work()
    } finally {
      this.record(phase, performance.now() - started)
    }
  }

  record(phase: PerfPhase, milliseconds: number) {
    if (!this.enabled) {
      return
    }
    const list = this.samples.get(phase) ?? []
    list.push(milliseconds)
    if (list.length > MAX_SAMPLES) {
      list.shift()
    }
    this.samples.set(phase, list)
  }

  sceneSubmitted(nodes: number, drawCalls: number, staticRebuilt: boolean) {
    if (!this.enabled) {
      return
    }
    this.scene.lastNodes = nodes
    this.scene.lastDrawCalls = drawCalls
    if (staticRebuilt) {
      this.scene.staticRebuilds += 1
    }
  }

  reset() {
    this.samples.clear()
    this.scene = { staticRebuilds: 0, lastNodes: 0, lastDrawCalls: 0 }
  }

  report(): PerfReport {
    const phases: PerfReport["phases"] = {}
    for (const [phase, list] of this.samples) {
      phases[phase] = summarize(list)
    }
    return { phases, scene: { ...this.scene } }
  }
}

function queryFlag(name: string) {
  try {
    return new URLSearchParams(window.location.search).get(name)
  } catch {
    return null
  }
}

export const perf = new PerfPhases(queryFlag("zoo-perf") === "1")

/** The `?zoo-workload=` performance park to open instead of the start screen, if any. */
export const requestedWorkload = queryFlag("zoo-workload")

declare global {
  // oxlint-disable-next-line typescript/consistent-type-definitions -- global augmentation requires interface merging.
  interface Window {
    __zooPerf?: { report: () => PerfReport; reset: () => void; work: () => string | null }
  }
}

export function installPerfHook(work: () => string | null) {
  if (perf.enabled) {
    window.__zooPerf = { report: () => perf.report(), reset: () => perf.reset(), work }
  }
}
