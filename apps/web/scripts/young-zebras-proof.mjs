// #112 browser acceptance: a zebra herd shows the young models asset-tooling authored for their
// age (`zoo.animal.zebra` `baby` and `juvenile`), not scaled adults; desktop and phone.
//
// Called by capture-park-view-proof.mjs against the same production preview and real headless
// Chromium. The player opens the authored park (crates/zoo-core/tests/fixtures/
// zebra-family-park.json, written by zoo-core's own test) at 23:45 on day 9, reads the baby #8 in
// the inspector, and runs the park through dawn: #8 grows into the juvenile model and #7's
// newborn #9 appears as the baby model. Every stage comes from zoo-core's snapshot.

import { openFixturePark } from "./open-fixture-park.mjs"

const FAMILY = `.animal-card section[aria-label="Family"]`
const FIXTURE = new URL("../../../crates/zoo-core/tests/fixtures/zebra-family-park.json", import.meta.url)

export async function runYoungZebrasAcceptance(context) {
  const { cdp, evaluate, assert, sleep, screenshot, clickButton, frame } = context
  const animals = () => evaluate(`window.__zooParkView?.animals?.() ?? null`)
  const waitFor = async (description, expression, attempts = 150) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    throw new Error(`#112 young zebras timed out waiting for ${description}: ${JSON.stringify(await animals())}`)
  }
  const mouse = (type, point, extra = {}) =>
    cdp.send("Input.dispatchMouseEvent", { type, x: point.x, y: point.y, button: "none", buttons: 0, ...extra })
  /** Selects animal `id` in the 3D park, opens its inspector and moves the camera to it. */
  const inspect = async (id) => {
    const point = await evaluate(`window.__zooParkView.animalPoint(${id})`)
    assert(point?.visible, `#112: zebra #${id} is not on screen`, point)
    await mouse("mouseMoved", point)
    await mouse("mousePressed", point, { button: "left", buttons: 1, clickCount: 1 })
    await mouse("mouseReleased", point, { button: "left", buttons: 0, clickCount: 1 })
    await frame()
    await waitFor(`#${id}'s watch label`, `Boolean(document.querySelector('[data-animal-watch="${id}"] [data-action="animal-details"]'))`)
    await evaluate(`document.querySelector('[data-action="animal-details"]').click()`)
    await waitFor(`#${id}'s inspector`, `document.querySelector('.animal-card')?.dataset.animalId === '${id}'`)
  }
  const zoomTo = async (id, steps) => {
    assert(await clickButton("Locate"), "#112: locate control missing")
    await sleep(200)
    for (let step = 0; step < steps; step += 1) {
      const point = await evaluate(`window.__zooParkView.animalPoint(${id})`)
      await cdp.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: point.x, y: point.y, deltaX: 0, deltaY: -400 })
      await sleep(120)
    }
  }
  const stage = () =>
    evaluate(`({
      text: document.querySelector('${FAMILY} [data-testid="animal-life-stage"]')?.textContent ?? '',
      provisional: Boolean(document.querySelector('${FAMILY} [data-testid="provisional-art"]')),
    })`)

  await openFixturePark(context, {
    name: "zebra-family",
    fixture: FIXTURE,
    opened: `view.animals.some((a) => a.id === 8 && a.species === "zebra" && a.life_stage === "baby")`,
  })
  await waitFor("the zebra characters", `window.__zooParkView.animals().instances === 8`)

  // --- Before dawn: the baby has its own model, at full scale ---------------------------------
  const before = await animals()
  assert(
    before.characters[8] === "zebra:baby" && before.scales[8] === 1 && before.characters[5] === "zebra",
    "#112: the baby zebra is not drawn with its own model",
    before,
  )
  await inspect(8)
  const baby = await stage()
  assert(baby.text.startsWith("Baby") && !baby.provisional, "#112: the baby zebra is still marked provisional", baby)

  // --- Through dawn: #8 grows into the juvenile model, #9 is born -----------------------------
  assert(await clickButton("4×"), "#112: speed control missing")
  await waitFor("the birth at dawn", `window.__zooParkView.animals().characters[9] === 'zebra:baby'`, 300)
  assert(await clickButton("Ⅱ"), "#112: pause control missing")
  await frame()
  const after = await animals()
  assert(
    after.characters[8] === "zebra:juvenile" && after.scales[8] === 1 && after.instances === 9,
    "#112: the grown baby is not drawn with the juvenile model",
    after,
  )
  assert(
    after.created === before.created + 2 && after.disposed === before.disposed + 1,
    "#112: growing up did not replace exactly one instance",
    { before, after },
  )
  const juvenile = await stage()
  assert(juvenile.text.startsWith("Juvenile") && !juvenile.provisional, "#112: the juvenile zebra is marked provisional", juvenile)

  // Into daylight, until the juvenile and the newborn are out in the open near each other.
  assert(await clickButton("4×"), "#112: speed control missing")
  await waitFor(
    "both young zebras side by side by day",
    `(() => {
      const view = JSON.parse(window.__zooSimulation.snapshotJson())
      const [older, newborn] = [8, 9].map((id) => view.animals.find((a) => a.id === id))
      const apart = Math.hypot(older.x - newborn.x, older.y - newborn.y)
      return view.minute_of_day >= 480 && view.minute_of_day < 1080 &&
        [older, newborn].every((a) => a.activity !== "sheltering") &&
        apart >= 1.5 && apart <= 3
    })()`,
    900,
  )
  assert(await clickButton("Ⅱ"), "#112: pause control missing")
  await zoomTo(8, 5)
  await screenshot("test-results/animated-animals-young-zebras-desktop.png")
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true })
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })
  await evaluate(`document.querySelector('.window-title button')?.click()`)
  await sleep(800)
  await screenshot("test-results/animated-animals-young-zebras-phone.png")
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })

  console.log(
    "#112 young zebras acceptance passed: baby #8 was drawn with the authored baby model and grew into the juvenile model at dawn, newborn #9 appeared as the baby model, neither marked provisional; one instance was replaced.",
  )
}
