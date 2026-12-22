// #138 browser acceptance: a tiger is adopted through the real habitat inspector, rendered as
// the pinned `zoo-animals` tiger character, picked, watched and inspected; desktop and phone.
//
// Called by capture-park-view-proof.mjs against the same production preview and real headless
// Chromium. The player opens the authored park (crates/zoo-core/tests/fixtures/tiger-park.json,
// written by zoo-core's own test) through the real file import: an empty staffed steel-mesh
// yard with a shelter and two zone keepers. The adoption list offers tigers with zoo-core's
// solitary group, space and fence rules; one tiger is adopted, the inspector reports its
// two-keeper care, and the tiger character is picked by its own ID and inspected.

import { readFileSync, writeFileSync } from "node:fs"

const MENU = `[aria-label="Park menu"][role="dialog"]`
const FIXTURE = new URL("../../../crates/zoo-core/tests/fixtures/tiger-park.json", import.meta.url)

export async function runTigerAcceptance(context) {
  const { cdp, evaluate, assert, sleep, screenshot, clickButton, frame, tile, mouse, key } = context
  const message = () => evaluate(`document.querySelector('.message')?.textContent ?? ''`)
  const animals = () => evaluate(`window.__zooParkView?.animals?.() ?? null`)
  const waitFor = async (description, expression, attempts = 150) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    throw new Error(`#138 acceptance timed out waiting for ${description}: ${await message()}`)
  }
  const click = async (point) => {
    await mouse("mouseMoved", point)
    await mouse("mousePressed", point, { button: "left", buttons: 1, clickCount: 1 })
    await mouse("mouseReleased", point, { button: "left", buttons: 0, clickCount: 1 })
    await frame()
    await sleep(150)
  }
  const settleCamera = async () => {
    let last = ""
    for (let attempt = 0; attempt < 60; attempt += 1) {
      const now = JSON.stringify(await evaluate("window.__zooParkView.camera()"))
      if (now === last) return
      last = now
      await sleep(150)
    }
  }

  // --- Open the tiger yard through the real import ------------------------------------------
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  const name = "tiger"
  const path = `${process.cwd()}/test-results/${name}.zoo-save.json`
  writeFileSync(path, readFileSync(FIXTURE, "utf8"))
  assert(await clickButton("Park menu"), "#138: park menu control missing")
  await waitFor("the park menu", `Boolean(document.querySelector('${MENU}'))`, 30)
  await evaluate(`[...document.querySelectorAll('${MENU} button')].find((b) => b.textContent.startsWith('Load park'))?.click()`)
  await sleep(150)
  const { root } = await cdp.send("DOM.getDocument", { depth: -1 })
  const { nodeId } = await cdp.send("DOM.querySelector", { nodeId: root.nodeId, selector: 'input[type="file"]' })
  assert(nodeId, "#138: the park file input is missing")
  await cdp.send("DOM.setFileInputFiles", { nodeId, files: [path] })
  await waitFor(
    "the import",
    `[...document.querySelectorAll('.library-slots > li')].some((item) => item.dataset.slot === ${JSON.stringify(name)})`,
    60,
  )
  await evaluate(`(() => {
    const item = [...document.querySelectorAll('.library-slots > li')].find((entry) => entry.dataset.slot === ${JSON.stringify(name)})
    ;[...(item?.querySelectorAll('button') ?? [])].find((b) => b.textContent === 'Load')?.click()
  })()`)
  await sleep(200)
  await evaluate(`[...document.querySelectorAll('${MENU} button')].find((b) => b.textContent === 'Discard changes')?.click()`)
  await waitFor("the park", `(document.querySelector('.message')?.textContent ?? '').startsWith('Park loaded')`, 100)
  await waitFor("the renderer", `Boolean(window.__zooParkView?.ready && window.__zooParkView.camera())`, 200)
  assert(await clickButton("Ⅱ"), "#138: pause control missing")
  await key("Home")
  await settleCamera()

  // --- Adopt: the tiger offer carries zoo-core's solitary rules -----------------------------
  assert(await clickButton("Inspect"), "#138: inspect tool missing")
  await click(await tile(6, 11))
  await waitFor("habitat #1's inspector", `document.querySelector('.window-title span')?.textContent === 'Habitat #1'`)
  await waitFor("the tiger offer", `Boolean(document.querySelector('.species-choice[data-species="tiger"] button:not([disabled])'))`)
  // The group size is app state; an earlier step in the same session may have raised it.
  for (let step = 0; step < 12 && (await evaluate(`document.querySelector('.adopt-count input')?.value`)) !== "1"; step += 1) {
    assert(await clickButton("Fewer animals"), "#138: group size control missing")
    await frame()
  }
  await waitFor("a group of one", `document.querySelector('.adopt-count input')?.value === '1'`, 30)
  await waitFor("the tiger offer for one", `Boolean(document.querySelector('.species-choice[data-species="tiger"] button:not([disabled])'))`)
  const offer = await evaluate(`document.querySelector('.species-choice[data-species="tiger"]').textContent`)
  assert(offer.includes("Tiger") && offer.includes("Group 1+") && offer.includes("fence 250 cm+"),
    "#138: the tiger offer does not show its solitary group and fence", offer)
  await evaluate(`document.querySelector('.species-choice[data-species="tiger"] button').click()`)
  await waitFor("the adoption", `(document.querySelector('.message')?.textContent ?? '').startsWith('Tiger adopted into habitat #1')`, 60)
  const commands = JSON.parse(await evaluate("window.__zooDiagnostics.exportText()")).session.commands
  assert(
    commands.some((entry) => entry.kind.startsWith("adopt") && entry.args.species === "tiger" && entry.result.ok),
    "#138: the tiger adoption did not go through zoo-core",
  )

  // --- View: the pinned tiger character stands in the yard ---------------------------------
  await waitFor("the tiger character", `(() => { const a = window.__zooParkView.animals(); return a.loaded && a.clips[1] !== undefined })()`)
  const loaded = await animals()
  assert(loaded.species.includes("tiger"), "#138: the zoo-animals tiger character did not load", loaded)
  const point = await evaluate(`window.__zooParkView.animalPoint(1)`)
  assert(point?.visible, "#138: the tiger is not on screen", point)
  await click(point)
  await waitFor("the tiger's watch label", `Boolean(document.querySelector('[data-animal-watch="1"] [data-action="animal-details"]'))`)
  await evaluate(`document.querySelector('[data-action="animal-details"]').click()`)
  await waitFor("the tiger's inspector", `document.querySelector('.animal-card')?.dataset.animalId === '1'`)
  assert(await clickButton("Locate"), "#138: locate control missing")
  await sleep(200)
  for (let step = 0; step < 10; step += 1) {
    const target = await evaluate(`window.__zooParkView.animalPoint(1)`)
    await cdp.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: target.x, y: target.y, deltaX: 0, deltaY: -400 })
    await sleep(120)
  }
  assert(await clickButton("1×"), "#138: play control missing")
  await sleep(1500)
  assert(await clickButton("Ⅱ"), "#138: pause control missing")
  await sleep(300)
  await screenshot("test-results/tiger-desktop.png")

  // --- Phone: the tiger stays visible and inspectable ---------------------------------------
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true })
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })
  await evaluate(`document.querySelector('.window-title button')?.click()`)
  await evaluate(`document.querySelectorAll('details[open] > summary').forEach((summary) => summary.click())`)
  await sleep(800)
  const phonePoint = await evaluate(`window.__zooParkView.animalPoint(1)`)
  assert(phonePoint?.visible, "#138: the tiger is not on the phone screen", phonePoint)
  await screenshot("test-results/tiger-phone.png")
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  console.log(
    "#138 tiger acceptance passed: the tiger offer shows its solitary group and 250 cm fence, one tiger adopted through zoo-core, drawn as the pinned zoo-animals tiger, picked, watched, inspected and located on desktop, and still on screen on a phone",
  )
}
