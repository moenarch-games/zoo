// #140 first-minute living-habitat acceptance (docs/acceptance/living-habitat.md). Called by
// capture-park-view-proof.mjs against the same production preview and real headless Chromium;
// `ZOO_PROOF=living-habitat` runs it alone.
//
// A player opens the authored Riverside zoo and, without touching the camera, lands on the first
// objective: the scenario's own focus, its real objective checklist, both stocked exhibits, the
// pinned animal characters and arriving guests. Guests reach zoo-core's `viewing` state at an
// exhibit. The player clicks one individual animal, which is watched (name + zoo-core activity),
// followed through an orbit without changing the park, and followed while the park runs until
// that same individual's zoo-core activity changes. The player releases it and navigates
// normally. The opening and the watch are repeated with touch on a phone. Expectations come from
// the scenario file in the repository, never from the page; no command is issued by the script.
//
// Writes test-results/living-habitat-report.json: scenario identity, the build revision, each
// step, the automated assertions, observed activities/guest viewing, the frames, and the owner
// visual signoff, which automation never sets.
import { execSync } from "node:child_process"
import { readFileSync, writeFileSync } from "node:fs"
import { enterNewPark } from "./park-library-proof.mjs"

const SCENARIO_ID = "living-starter"
const DESKTOP = { width: 1440, height: 900 }
const PHONE = { width: 390, height: 844, deviceScaleFactor: 2, mobile: true }
const REPORT = "test-results/living-habitat-report.json"

const scenarioFile = () =>
  JSON.parse(
    readFileSync(new URL(`../../../crates/zoo-core/scenarios/${SCENARIO_ID}.json`, import.meta.url)),
  )

const revision = () => {
  try {
    return execSync("git rev-parse HEAD", { encoding: "utf8" }).trim()
  } catch {
    return process.env.GITHUB_SHA ?? null
  }
}

export async function runLivingHabitatAcceptance(context) {
  const { cdp, evaluate, assert: check, sleep, previewUrl, clickButton, mouse, key, frame, screenshot } =
    context
  const definition = scenarioFile()
  const started = Date.now()
  const report = {
    issue: 140,
    status: "running",
    revision: revision(),
    previewUrl,
    scenario: { id: definition.id, title: definition.title, seed: definition.seed },
    steps: [],
    assertions: [],
    observed: {},
    frames: [],
    ownerVisualSignoff: {
      status: "pending",
      note: "Automation never sets this. The owner judges the frames below.",
      checks: [
        "The opening reads as a miniature living zoo, not a placeholder or an asset viewer.",
        "The animals read as recognizable, appealing cartoon characters.",
        "The exhibits read as themed habitats with guests around them.",
        "The watched animal is easy to recognize and the compact label does not cover it.",
      ],
    },
  }
  const step = (name, detail = {}) => report.steps.push({ at: Date.now() - started, step: name, ...detail })
  const assert = (condition, message, details) => {
    report.assertions.push({ message, pass: Boolean(condition) })
    check(condition, `#140: ${message}`, details)
  }
  const shot = async (name) => {
    const path = `test-results/${name}.png`
    await screenshot(path)
    report.frames.push(path)
  }
  const waitFor = async (description, expression, attempts = 150) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    throw new Error(`#140 acceptance timed out waiting for ${description}`)
  }
  const snapshot = () => evaluate(`JSON.parse(window.__zooSimulation.snapshotJson())`)
  const parkState = () => evaluate(`window.__zooSimulation.stateJson()`)
  const camera = () => evaluate(`window.__zooParkView.camera()`)
  const following = () => evaluate(`window.__zooParkView.followAnimalId()`)
  /** Whether a screen point is on the canvas itself, not under the HUD. */
  const onCanvas = (point) =>
    `(document.elementFromPoint(${point}.x, ${point}.y)?.classList.contains('park-canvas') ?? false)`
  /** Animals and guests whose rendered position is on the uncovered canvas. */
  const visibleEntities = () =>
    evaluate(`(() => {
      const view = window.__zooParkView
      const snapshot = JSON.parse(window.__zooSimulation.snapshotJson())
      const shown = (point) => point?.visible && ${onCanvas("point")}
      return {
        animals: snapshot.animals.filter((a) => shown(view.animalPoint(a.id))).map((a) => ({ id: a.id, species: a.species })),
        guests: snapshot.guests.filter((g) => shown(view.projectWorld([g.x + 0.5, 0.25, g.y + 0.5]))).map((g) => g.id),
      }
    })()`)
  const watchLabel = () =>
    evaluate(`(() => {
      const label = document.querySelector('[data-animal-watch]')
      return label && {
        id: Number(label.dataset.animalWatch),
        name: label.querySelector('b')?.textContent ?? '',
        activity: label.querySelector('[data-testid="watch-activity"]')?.dataset.activity ?? '',
      }
    })()`)
  const settledOn = (id) =>
    waitFor(
      `the camera to settle on animal #${id}`,
      `(() => {
        const point = window.__zooParkView.animalPoint(${id})
        const rect = document.querySelector('.park-canvas').getBoundingClientRect()
        return point?.visible && Math.hypot(point.x - rect.left - rect.width / 2, point.y - rect.top - rect.height / 2) < 32
      })()`,
    )
  /** An on-screen animal no other animal or panel crowds, so a click cannot land on a neighbour. */
  const clearAnimal = (preferMoving) =>
    evaluate(`(() => {
      const view = window.__zooParkView
      const animals = JSON.parse(window.__zooSimulation.snapshotJson()).animals
      const clear = animals.filter((animal) => {
        const own = view.animalPoint(animal.id)
        if (!own?.visible || !${onCanvas("own")}) return false
        return animals.every((other) => {
          const point = other.id === animal.id ? null : view.animalPoint(other.id)
          return !point?.visible || Math.hypot(point.x - own.x, point.y - own.y) > 32
        })
      })
      return (${preferMoving} && clear.find((animal) => animal.moving)?.id) || clear[0]?.id || null
    })()`)

  /** Opens Riverside zoo on a fresh page and checks the untouched opening frame. */
  const opening = async (label, viewport, touch) => {
    if (viewport === DESKTOP) {
      await cdp.send("Emulation.clearDeviceMetricsOverride")
    } else {
      await cdp.send("Emulation.setDeviceMetricsOverride", viewport)
    }
    await cdp.send("Emulation.setTouchEmulationEnabled", touch ? { enabled: true, maxTouchPoints: 5 } : { enabled: false })
    await cdp.send("Page.navigate", { url: previewUrl })
    assert(
      (await enterNewPark({ evaluate, sleep }, { scenario: SCENARIO_ID, wholePark: false })) === "started",
      `${label}: Riverside zoo starts from New park`,
    )
    await waitFor(
      `${label} renderer`,
      `Boolean(window.__zooParkView?.ready && window.__zooParkView.camera() && window.__zooParkView.nodeCount() > 500)`,
      200,
    )
    await waitFor(`${label} animal characters`, `(window.__zooParkView.animals().instances ?? 0) > 0`, 200)

    const state = await snapshot()
    assert(
      state.scenario.id === definition.id && state.scenario.seed === definition.seed,
      `${label}: the park runs the authored scenario`,
      state.scenario,
    )
    const first = definition.objectives[0]
    assert(
      first.focus.x === definition.opening_focus.x && first.focus.y === definition.opening_focus.y,
      "the scenario opens on its first objective",
    )
    const target = (await camera()).target
    assert(
      Math.abs(target[0] - (first.focus.x + 0.5)) < 0.01 && Math.abs(target[2] - (first.focus.y + 0.5)) < 0.01,
      `${label}: the untouched camera opens on the first objective`,
      target,
    )
    const checklist = await evaluate(`(() => {
      const card = document.querySelector('details.tutorial-card')
      return card && {
        summary: card.querySelector('summary')?.textContent ?? '',
        ids: [...card.querySelectorAll('li')].map((li) => li.dataset.objective),
        next: card.querySelector('li.next')?.dataset.objective ?? null,
        height: card.getBoundingClientRect().height,
      }
    })()`)
    assert(
      checklist &&
        JSON.stringify(checklist.ids) === JSON.stringify(definition.objectives.map((objective) => objective.id)) &&
        checklist.summary.startsWith(definition.title) &&
        checklist.next === state.scenario.objectives.find((objective) => !objective.done)?.id,
      `${label}: the objective checklist is the scenario's, with zoo-core's next objective`,
      checklist,
    )
    assert(checklist.height < viewport.height * 0.4, `${label}: the objective checklist stays compact`, checklist)

    // Fail closed on placeholders: the pinned zoo-animals characters, not fallback figures.
    const characters = await evaluate(`window.__zooParkView.animals()`)
    assert(characters.loaded === true, `${label}: animals are the pinned characters, not fallback figures`, characters)
    const species = [...new Set(state.animals.map((animal) => animal.species))].sort()
    const stocked = definition.setup.filter((entry) => entry.kind === "adopt")
    assert(
      JSON.stringify(species) === JSON.stringify([...new Set(stocked.map((entry) => entry.species))].sort()) &&
        state.animals.length === stocked.reduce((sum, entry) => sum + entry.count, 0),
      `${label}: zoo-core animals are the scenario's stocked individuals`,
      { species, count: state.animals.length },
    )
    assert(
      new Set(state.animals.map((animal) => animal.id)).size === state.animals.length &&
        state.animals.every((animal) => animal.name && animal.activity),
      `${label}: every animal has a stable ID, a name and an activity`,
    )
    const habitats = await evaluate(`window.__zooParkView.staticNodeCount('habitat:')`)
    assert(habitats > 0, `${label}: the exhibits are rendered`, habitats)

    // Run until guests are on screen; the exhibits' animals are already in frame.
    assert(await clickButton("1×"), `${label}: play control`)
    let seen = { animals: [], guests: [] }
    for (let attempt = 0; attempt < 300; attempt += 1) {
      seen = await visibleEntities()
      if (seen.animals.length > 0 && seen.guests.length > 0) break
      await sleep(100)
    }
    assert(seen.animals.length > 0, `${label}: animals are visible in the opening frame`, seen)
    assert(seen.guests.length > 0, `${label}: guests are visible in the opening frame`, seen)
    assert(await clickButton("Ⅱ"), `${label}: pause control`)
    await sleep(400)
    await shot(`living-opening-${label}`)
    step(`${label} opening`, { visibleAnimals: seen.animals.length, visibleGuests: seen.guests.length })
    return seen
  }

  /** Picks animal `id` with a real click or tap: it is watched, not inspected. */
  const watch = async (label, id, touch) => {
    const point = await evaluate(`window.__zooParkView.animalPoint(${id})`)
    if (touch) {
      await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: point.x, y: point.y, id: 0 }] })
      await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] })
    } else {
      await mouse("mouseMoved", point)
      await mouse("mousePressed", point, { button: "left", buttons: 1, clickCount: 1 })
      await mouse("mouseReleased", point, { button: "left", buttons: 0, clickCount: 1 })
    }
    await frame()
    await waitFor(`${label}: animal #${id}'s watch label`, `document.querySelector('[data-animal-watch]')?.dataset.animalWatch === '${id}'`)
    await waitFor(`${label}: the camera to follow animal #${id}`, `window.__zooParkView.followAnimalId() === ${id}`)
    const shown = await watchLabel()
    const core = (await snapshot()).animals.find((animal) => animal.id === id)
    assert(
      shown.name === core.name && shown.activity === core.activity,
      `${label}: the watch label is zoo-core's name and activity`,
      { shown, core },
    )
    assert(!(await evaluate(`Boolean(document.querySelector('.animal-card'))`)), `${label}: watching does not open an inspector`)
    const height = await evaluate(`document.querySelector('[data-animal-watch]').getBoundingClientRect().height`)
    assert(height < 80, `${label}: the watch label is compact`, height)
    await settledOn(id)
    return core
  }

  try {
    // --- Desktop: opening, guests viewing, watch, follow through a change of activity ----------
    const desktopOpening = await opening("desktop", DESKTOP, false)

    // Guests reach zoo-core's viewing state at an exhibit while the park runs.
    assert(await clickButton("1×"), "desktop: play control")
    let viewers = []
    for (let attempt = 0; attempt < 400 && viewers.length === 0; attempt += 1) {
      viewers = (await snapshot()).guests.filter((guest) => guest.state === "viewing").map((guest) => ({ id: guest.id, habitat: guest.target_habitat }))
      if (viewers.length === 0) await sleep(100)
    }
    assert(viewers.length > 0, "desktop: guests view an exhibit (zoo-core viewing state)")
    report.observed.guestViewing = viewers
    step("guests viewing", { viewers: viewers.length })
    assert(await clickButton("Ⅱ"), "desktop: pause control")
    await sleep(400)

    // Pick an individual (preferring a walking one, so its activity is about to change).
    assert(await clickButton("Inspect"), "desktop: inspect tool")
    let picked = await clearAnimal(true)
    for (let turn = 0; turn < 24 && picked === null; turn += 1) {
      await key("e")
      picked = await clearAnimal(true)
    }
    assert(picked !== null, "desktop: an individual animal is clear to pick", desktopOpening)
    const overview = await camera()
    const before = await parkState()
    const watched = await watch("desktop", picked, false)
    const close = await camera()
    assert(close.zoom > overview.zoom, "desktop: watching brings the camera closer", { overview, close })
    step("watch", { animal: watched.id, name: watched.name, activity: watched.activity })

    // Camera-only: an orbit keeps following and changes nothing authoritative.
    for (let turn = 0; turn < 24; turn += 1) await key("e")
    await settledOn(watched.id)
    assert((await following()) === watched.id, "desktop: an orbit keeps following the animal")
    assert((await parkState()) === before, "desktop: watching and orbiting leave the park unchanged")

    // Unpaused: the same individual's zoo-core activity changes while the camera follows it; the
    // label then shows the new activity.
    const activities = [watched.activity]
    assert(await clickButton("1×"), "desktop: play control")
    for (let attempt = 0; attempt < 600 && activities.length < 2; attempt += 1) {
      const activity = await evaluate(
        `JSON.parse(window.__zooSimulation.snapshotJson()).animals.find((a) => a.id === ${watched.id}).activity`,
      )
      if (activity !== activities.at(-1)) activities.push(activity)
      if (activities.length < 2) await sleep(100)
    }
    assert(activities.length >= 2, `desktop: animal #${watched.id}'s own zoo-core activity changes in the first minute`, activities)
    await sleep(600)
    assert(await clickButton("Ⅱ"), "desktop: pause control")
    await sleep(400)
    const after = (await snapshot()).animals.find((animal) => animal.id === watched.id)
    const shown = await watchLabel()
    assert(
      shown?.id === watched.id && shown.activity === after.activity && shown.name === after.name,
      "desktop: the label shows the same individual's current zoo-core activity",
      { shown, after },
    )
    assert((await following()) === watched.id, "desktop: follow stays on the same individual while the park runs")
    await settledOn(watched.id)
    report.observed.watched = { id: watched.id, name: watched.name, species: watched.species, activities, finalActivity: after.activity }
    report.observed.clip = (await evaluate(`window.__zooParkView.animals()`)).clips?.[watched.id] ?? null
    step("activity change", { activities, clip: report.observed.clip })
    await shot("living-watch-desktop")

    // Release and navigate normally: a drag pans, a wheel zooms, Home resets.
    await key("Escape")
    await waitFor("Escape to end follow", `window.__zooParkView.followAnimalId() === null && !document.querySelector('[data-animal-watch]')`)
    const released = await camera()
    const canvas = await evaluate(`(() => { const r = document.querySelector('.park-canvas').getBoundingClientRect(); return { x: r.left + r.width * 0.5, y: r.top + r.height * 0.55 } })()`)
    await mouse("mouseMoved", canvas)
    await mouse("mousePressed", canvas, { button: "left", buttons: 1, clickCount: 1 })
    for (let move = 1; move <= 8; move += 1) {
      await mouse("mouseMoved", { x: canvas.x + move * 15, y: canvas.y }, { button: "left", buttons: 1 })
    }
    await mouse("mouseReleased", { x: canvas.x + 120, y: canvas.y }, { button: "left", buttons: 0, clickCount: 1 })
    await frame()
    const panned = await camera()
    assert(
      Math.hypot(panned.target[0] - released.target[0], panned.target[2] - released.target[2]) > 0.3,
      "desktop: a drag pans the camera after release",
      { released, panned },
    )
    await cdp.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: canvas.x, y: canvas.y, deltaX: 0, deltaY: 300 })
    await frame()
    assert((await camera()).zoom < panned.zoom, "desktop: the wheel zooms after release")
    await key("Home")
    await sleep(300)
    assert(await evaluate(`window.__zooParkView.parkFootprintInFrame()`), "desktop: Home returns to the whole park")
    step("release and navigate")

    // --- Phone: the same opening and a touch watch -------------------------------------------
    await opening("phone", PHONE, true)
    await evaluate(`document.querySelectorAll('details[open] > summary').forEach((summary) => summary.click())`)
    await sleep(300)
    assert(await clickButton("Inspect"), "phone: inspect tool")
    let tapped = await clearAnimal(false)
    for (let turn = 0; turn < 24 && tapped === null; turn += 1) {
      await key("e")
      tapped = await clearAnimal(false)
    }
    assert(tapped !== null, "phone: an individual animal is clear to tap")
    const phoneBefore = await parkState()
    const phoneWatched = await watch("phone", tapped, true)
    await shot("living-watch-phone")
    step("phone watch", { animal: phoneWatched.id, name: phoneWatched.name })
    const stop = await evaluate(`(() => {
      const r = document.querySelector('[data-action="release-follow"]')?.getBoundingClientRect()
      return r && r.width >= 44 && r.height >= 44 ? { x: r.left + r.width / 2, y: r.top + r.height / 2 } : null
    })()`)
    assert(stop, "phone: a touch-sized stop control")
    await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: stop.x, y: stop.y, id: 0 }] })
    await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] })
    await waitFor("the stop control to end follow", `window.__zooParkView.followAnimalId() === null && !document.querySelector('[data-animal-watch]')`)
    assert((await parkState()) === phoneBefore, "phone: watching leaves the park unchanged")
    step("phone release")

    report.status = "passed"
  } catch (error) {
    report.status = "failed"
    report.error = String(error?.message ?? error)
    try {
      await shot("living-failure")
    } catch {
      // The failure frame is best effort; the report keeps the error.
    }
    throw error
  } finally {
    report.durationMs = Date.now() - started
    writeFileSync(REPORT, `${JSON.stringify(report, null, 2)}\n`)
    await cdp.send("Emulation.clearDeviceMetricsOverride")
    await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  }

  console.log(
    `Living-habitat first-minute acceptance passed: ${definition.title} opened on its first objective with animals and guests in frame, guests viewed an exhibit, ${report.observed.watched.name} (#${report.observed.watched.id}) was watched and followed through ${report.observed.watched.activities.join(" → ")}, released for normal navigation, and a phone tap watched an animal. Owner visual signoff: pending (${REPORT}).`,
  )
}
