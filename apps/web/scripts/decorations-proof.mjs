// #100 (100a) decorative scenery and blueprint browser proof. Called by
// capture-park-view-proof.mjs in the same production preview and headless Chromium. On the
// Riverside zoo it places asset-tooling zoo-scenery pieces with the Decorate tool on park grass
// (turned and nudged) and inside a habitat, sees a path tile refused with nothing spent, selects
// an area, duplicates and deletes it (and undoes the delete with the renderer's resources back
// where they were), saves the area as a blueprint, places a 90°-rotated copy with new IDs, sees an
// unsupported blueprint version rejected with its diagnostic, and places a piece by touch on a
// phone-sized viewport with the compact panel leaving the park visible.
import { enterNewPark } from "./park-library-proof.mjs"

export async function runDecorationsAcceptance(context) {
  const { cdp, evaluate, assert, sleep, previewUrl, tile, clickButton, mouse, key, frame, screenshot } =
    context

  const message = () => evaluate(`document.querySelector('.message')?.textContent ?? ''`)
  const waitFor = async (description, expression, attempts = 100) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    throw new Error(`#100 acceptance timed out waiting for ${description}: ${await message()}`)
  }
  const expectMessage = async (text) =>
    waitFor(`the message "${text}"`, `document.querySelector('.message')?.textContent.includes(${JSON.stringify(text)}) ?? false`)
  const cashText = () => evaluate(`document.querySelector('.stat strong')?.textContent ?? ''`)
  const press = (point) => mouse("mousePressed", point, { button: "left", buttons: 1, clickCount: 1 })
  const release = async (point) => {
    await mouse("mouseReleased", point, { button: "left", buttons: 0, clickCount: 1 })
    await frame()
  }
  const tap = async (x, y) => {
    const point = await tile(x, y)
    await mouse("mouseMoved", point)
    await frame()
    await press(point)
    await release(point)
    await sleep(150)
  }
  const drag = async (from, to) => {
    const a = await tile(...from)
    const b = await tile(...to)
    await mouse("mouseMoved", a)
    await press(a)
    for (let step = 1; step <= 8; step += 1) {
      const t = step / 8
      await mouse("mouseMoved", { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t }, { button: "left", buttons: 1 })
    }
    await frame()
    await release(b)
    await sleep(150)
  }
  const click = async (selector) => {
    const pressed = await evaluate(`(() => {
      const button = document.querySelector(${JSON.stringify(selector)})
      if (!button || button.disabled) return false
      button.click()
      return true
    })()`)
    assert(pressed, `#100: ${selector} missing or disabled`)
    await sleep(150)
  }
  const press100 = async (label) => {
    assert(await clickButton(label), `#100: ${label} control missing or disabled`)
    await sleep(150)
  }
  const drawn = (id) => `window.__zooParkView.staticNodeCount("decoration:${id}/") > 0`
  const gone = (id) => `window.__zooParkView.staticNodeCount("decoration:${id}/") === 0`
  const settleCamera = async () => {
    let last = ""
    for (let attempt = 0; attempt < 60; attempt += 1) {
      const now = JSON.stringify(await evaluate("window.__zooParkView.camera()"))
      if (now === last) return
      last = now
      await sleep(150)
    }
  }

  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  await cdp.send("Page.navigate", { url: previewUrl })
  assert(
    (await enterNewPark({ evaluate, sleep }, { scenario: "living-starter" })) === "started",
    "#100: Riverside zoo did not start",
  )
  await waitFor("the park renderer", `Boolean(window.__zooParkView?.ready && window.__zooParkView.nodeCount() > 500)`, 200)
  assert(await clickButton("Ⅱ"), "#100: pause control missing")
  await key("Home")
  await settleCamera()

  // --- Place: on park grass (turned and nudged) and inside habitat #1 ------------------------
  await press100("Decorate")
  await waitFor("the Decorate panel", `Boolean(document.querySelector('.decorate-panel'))`)
  const pieces = await evaluate(`document.querySelectorAll('[data-decoration]').length`)
  assert(pieces === 7, "#100: the palette does not offer the seven natural pieces", { pieces })
  await click('[data-decoration="tree_acacia"]')
  await press100("Rotate right 45°")
  await press100("Rotate right 45°")
  await press100("Nudge east")
  assert(
    (await evaluate(`document.querySelector('[data-decorate-rotation]')?.dataset.decorateRotation`)) === "2",
    "#100: rotation did not turn in 45° steps",
  )
  const cashStart = await cashText()
  await tap(16, 6)
  await expectMessage("Place Acacia tree at 16,6")
  await waitFor("the acacia in the scene", drawn(1))
  assert((await cashText()) !== cashStart, "#100: the decoration was free", { cashStart })
  await click('[data-decoration="rock_boulder"]')
  await press100("Snap to tile centre")
  await tap(5, 6)
  await expectMessage("Place Boulder at 5,6")
  await waitFor("the boulder inside habitat #1", drawn(2))

  // A path tile is refused whole: nothing spent, nothing drawn.
  const cashBefore = await cashText()
  await tap(3, 10)
  await expectMessage("Decorations stand beside paths")
  assert((await cashText()) === cashBefore, "#100: a refused decoration spent money")
  await waitFor("no third decoration", gone(3))

  await click('[data-decoration="tree_round"]')
  await tap(17, 6)
  await expectMessage("Place Round tree at 17,6")
  await click('[data-decoration="bush_round"]')
  await tap(16, 7)
  await expectMessage("Place Berry bush at 16,7")
  await screenshot("test-results/decorations-placed.png")

  // --- Select an area, duplicate it, delete the copy and undo the delete ----------------------
  await click('[data-decorate-mode="select"]')
  await drag([16, 6], [17, 7])
  await expectMessage("3 decorations selected in 2 × 2 tiles")
  await waitFor("the selection outline", `window.__zooParkView.staticNode("decoration:1:selected") !== null`)
  await press100("Duplicate east")
  await expectMessage("Duplicate 3 decorations")
  for (const id of [5, 6, 7]) await waitFor(`copy #${id} in the scene`, drawn(id))
  assert(
    (await evaluate(`document.querySelector('[data-decorate-selected]')?.dataset.decorateSelected`)) === "3",
    "#100: the copies are not selected",
  )
  // Shared GLB geometry and materials are reused per piece and released on delete: undoing the
  // delete brings the geometry counts back exactly. (Materials are left out: the selection
  // outline's material goes away with the selection the delete clears.)
  const shared = `JSON.stringify((({ geometries, gpuGeometries, gpuTextures }) =>
    ({ geometries, gpuGeometries, gpuTextures }))(window.__zooParkView.resources()))`
  const resources = await evaluate(shared)
  await press100("Delete")
  await expectMessage("Deleted 3 decorations")
  for (const id of [5, 6, 7]) await waitFor(`copy #${id} to leave the scene`, gone(id))
  await press100("Undo")
  await expectMessage("Undid 3 deleted decorations")
  for (const id of [5, 6, 7]) await waitFor(`copy #${id} back in the scene`, drawn(id))
  await frame()
  let restored = ""
  for (let attempt = 0; attempt < 50 && restored !== resources; attempt += 1) {
    restored = await evaluate(shared)
    await sleep(100)
  }
  assert(restored === resources, "#100: renderer resources leaked or were not reused", { resources, restored })

  // --- Blueprint: capture the area, rotate a quarter turn and place a copy ---------------------
  await drag([16, 6], [17, 7])
  await expectMessage("3 decorations selected in 2 × 2 tiles")
  await press100("Save as blueprint")
  await expectMessage("Blueprint 2 × 2: 0 path tiles, 3 decorations, 0 habitat objects")
  await press100("Rotate blueprint 90°")
  await tap(21, 3)
  await expectMessage("Blueprint placed")
  for (const id of [8, 9, 10]) await waitFor(`blueprint decoration #${id}`, drawn(id))
  await screenshot("test-results/decorations-blueprint.png")

  // An unsupported version is rejected with its diagnostic and places nothing.
  const newer = JSON.stringify({ format: "zoo-blueprint", version: 2, width: 1, height: 1 })
  assert(
    await evaluate(`(() => {
      const details = document.querySelector('.decorate-blueprint details')
      const input = document.querySelector('textarea[aria-label="Blueprint JSON"]')
      if (!details || !input) return false
      details.open = true
      const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set
      setter.call(input, ${JSON.stringify(newer)})
      input.dispatchEvent(new Event('input', { bubbles: true }))
      return true
    })()`),
    "#100: blueprint import controls missing",
  )
  await sleep(150)
  await press100("Load")
  await expectMessage("Unsupported blueprint version 2")
  await waitFor("the visible diagnostic", `document.querySelector('.decorate-blueprint .invalid')?.textContent.includes('version 2') ?? false`)
  await tap(23, 3)
  await waitFor("no blueprint placed", gone(11))

  // --- Phone: the compact panel leaves the park visible; a touch tap places a piece -----------
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true })
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })
  await sleep(600)
  await key("Home")
  await settleCamera()
  await click('[data-decorate-mode="place"]')
  await click('[data-decoration="grass_tuft"]')
  const panel = await evaluate(`document.querySelector('.decorate-panel')?.getBoundingClientRect().height ?? 999`)
  assert(panel <= 120, "#100: the Decorate panel covers too much of a phone screen", { panel })
  // The first open grass tile the park canvas shows (the goals card may cover the south).
  let spot = null
  let chosen = null
  for (const [x, y] of [[3, 7], [2, 4], [3, 3], [10, 3], [16, 3], [2, 2], [20, 2]]) {
    const point = await tile(x, y)
    if (point.visible && (await evaluate(`document.elementFromPoint(${point.x}, ${point.y})?.tagName === "CANVAS"`))) {
      spot = point
      chosen = [x, y]
      break
    }
  }
  assert(spot, "#100: no grass tile is on the phone park canvas")
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: spot.x, y: spot.y, id: 0 }] })
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] })
  await frame()
  await expectMessage(`Place Grass tuft at ${chosen[0]},${chosen[1]}`)
  await waitFor("the tuft in the scene", drawn(11))
  assert(await evaluate("window.__zooParkView.parkFootprintInFrame()"), "#100: the park left the phone frame")
  await screenshot("test-results/decorations-phone.png")
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })

  console.log(
    "Decorations acceptance passed: placed turned and nudged zoo-scenery pieces on park grass and inside a habitat, saw a path tile refused with nothing spent, selected an area, duplicated and deleted it with undo restoring the renderer's resource counts, saved the area as a blueprint and placed a 90°-rotated copy with new IDs, saw an unsupported blueprint version rejected with its diagnostic, and placed a tuft by touch on a phone with the park in frame.",
  )
}
