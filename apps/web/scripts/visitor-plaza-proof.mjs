// #252 (100b) visitor plaza browser proof. Called by capture-park-view-proof.mjs in the same
// production preview and headless Chromium. On a fresh park it lays a path, stands an entrance
// arch over it with the Decorate tool's Visitor plaza theme, joins plaza walls, ticket and kiosk
// fronts and planters to it, and adds the bench and bin guests use from the same panel. It saves
// the frontage as a blueprint, exports it, imports the exported file's text again, places it
// turned by 90°, undoes and redoes it with the renderer's resources unchanged, saves and reloads
// the park, and places a piece by touch on a phone-sized viewport.
import { enterNewPark } from "./park-library-proof.mjs"

// The plaza: a north-south wall across the entrance path at x 6, its fronts facing the gate.
// `[piece, x, y, 45° steps clockwise]`.
const FRONTAGE = [
  ["entrance_arch", 6, 7, 2],
  ["ticket_front", 6, 6, 2],
  ["kiosk_front", 6, 8, 2],
  ["plaza_wall", 6, 5, 2],
  ["plaza_wall", 6, 9, 2],
  ["plaza_corner", 6, 4, 2],
  ["plaza_corner", 6, 10, 0],
  ["flower_trough", 5, 5, 2],
  ["flower_trough", 5, 9, 2],
  ["topiary_tub", 5, 6, 0],
  ["topiary_tub", 5, 8, 0],
  ["signpost", 7, 5, 6],
]
const DECORATIONS = FRONTAGE.length

export async function runVisitorPlazaAcceptance(context) {
  const { cdp, evaluate, assert, sleep, previewUrl, tile, clickButton, mouse, key, frame, screenshot } =
    context

  const message = () => evaluate(`document.querySelector('.message')?.textContent ?? ''`)
  const waitFor = async (description, expression, attempts = 100) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    throw new Error(`#252 acceptance timed out waiting for ${description}: ${await message()}`)
  }
  const expectMessage = (text) =>
    waitFor(
      `the message "${text}"`,
      `document.querySelector('.message')?.textContent.includes(${JSON.stringify(text)}) ?? false`,
    )
  const hover = async (x, y) => {
    await mouse("mouseMoved", await tile(x, y))
    await frame()
  }
  const drag = async (from, to) => {
    const a = await tile(...from)
    const b = await tile(...to)
    await mouse("mouseMoved", a)
    await mouse("mousePressed", a, { button: "left", buttons: 1, clickCount: 1 })
    for (let step = 1; step <= 8; step += 1) {
      const t = step / 8
      const point = { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t }
      await mouse("mouseMoved", point, { button: "left", buttons: 1 })
    }
    await frame()
    await mouse("mouseReleased", b, { button: "left", buttons: 0, clickCount: 1 })
    await frame()
    await sleep(150)
  }
  const tap = (x, y) => drag([x, y], [x, y])
  const click = async (selector) => {
    const pressed = await evaluate(`(() => {
      const button = document.querySelector(${JSON.stringify(selector)})
      if (!button || button.disabled) return false
      button.click()
      return true
    })()`)
    assert(pressed, `#252: ${selector} missing or disabled`)
    await sleep(120)
  }
  const press = async (label) => {
    assert(await clickButton(label), `#252: ${label} control missing or disabled`)
    await sleep(120)
  }
  const count = (prefix) => evaluate(`window.__zooParkView.staticNodeCount(${JSON.stringify(prefix)})`)
  const decorationDrawn = (id) => `window.__zooParkView.staticNodeCount("decoration:${id}/") > 0`
  const facilityDrawn = (id, part) =>
    `window.__zooParkView.staticNodeCount("concession:${id}:${part}") > 0`
  const cash = () => evaluate(`document.querySelector('.stat strong')?.textContent ?? ''`)
  const settleCamera = async () => {
    let last = ""
    for (let attempt = 0; attempt < 60; attempt += 1) {
      const now = JSON.stringify(await evaluate("window.__zooParkView.camera()"))
      if (now === last) return
      last = now
      await sleep(150)
    }
  }
  const ready = () =>
    waitFor(
      "the park renderer",
      `Boolean(window.__zooParkView?.ready && window.__zooParkView.nodeCount() > 500)`,
      200,
    )
  const rotateTo = async (steps) => {
    for (let guard = 0; guard < 8; guard += 1) {
      const now = await evaluate(
        `document.querySelector('[data-decorate-rotation]')?.dataset.decorateRotation`,
      )
      if (now === String(steps)) return
      await press("Rotate right 45°")
    }
    throw new Error(`#252: could not rotate to ${steps}`)
  }

  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  await cdp.send("Page.navigate", { url: previewUrl })
  assert((await enterNewPark({ evaluate, sleep })) === "started", "#252: new park did not start")
  await ready()
  await press("Ⅱ")
  await key("Home")
  await settleCamera()

  // --- Build the entrance: path, then the frontage across it ---------------------------------
  await press("Path")
  await drag([1, 7], [14, 7])
  await press("Decorate")
  await click('[data-decorate-theme="visitor_plaza"]')
  const palette = await evaluate(`({
    decorations: [...document.querySelectorAll('[data-decoration]')].map((b) => b.dataset.decoration),
    furnishings: [...document.querySelectorAll('[data-furnishing]')].map((b) => b.dataset.furnishing),
  })`)
  assert(
    palette.decorations.length === 8 && palette.furnishings.join() === "bench,bin,sign",
    "#252: the plaza palette does not separate decorations from furnishings guests use",
    palette,
  )
  for (const [index, [piece, x, y, steps]] of FRONTAGE.entries()) {
    await click(`[data-decoration="${piece}"]`)
    await rotateTo(steps)
    if (index === 0) {
      // The piece shows on the hovered tile, turned as it will stand, before it is paid for.
      await hover(x, y)
      await waitFor("the ghost of the arch", `window.__zooParkView.staticNodeCount("overlay:decorate-ghost") > 0`)
    }
    await tap(x, y)
    await waitFor(`${piece} at ${x},${y}`, decorationDrawn(index + 1))
  }
  // Only the arch stands over a path.
  await click('[data-decoration="plaza_wall"]')
  const before = await cash()
  await tap(9, 7)
  await expectMessage("Decorations stand beside paths")
  assert((await cash()) === before, "#252: a refused wall spent money")
  await click('[data-furnishing="bench"]')
  await tap(7, 6)
  await waitFor("the bench", facilityDrawn(1, "bench"))
  await press("Decorate")
  await click('[data-furnishing="bin"]')
  await tap(7, 8)
  await waitFor("the zoo-scenery bin", facilityDrawn(2, "bin"))

  // --- Save the entrance as a blueprint, export it and import the export ----------------------
  await press("Decorate")
  await click('[data-decorate-mode="select"]')
  await drag([5, 4], [7, 10])
  await expectMessage(`${DECORATIONS} decorations selected in 3 × 7 tiles`)
  await press("Save as blueprint")
  const summary = `Blueprint 3 × 7: 3 path tiles, ${DECORATIONS} decorations, 0 habitat objects, 2 furnishings`
  await expectMessage(summary)
  await evaluate(`(() => {
    window.__zoo252Export = null
    const original = URL.createObjectURL
    URL.createObjectURL = (blob) => {
      blob.text().then((text) => { window.__zoo252Export = text })
      URL.createObjectURL = original
      return original.call(URL, blob)
    }
  })()`)
  // Scoped: other panels have an Export button too.
  await click(".decorate-blueprint button:nth-of-type(2)")
  await waitFor("the exported blueprint", `typeof window.__zoo252Export === 'string'`, 30)
  assert(
    await evaluate(`(() => {
      const details = document.querySelector('.decorate-blueprint details')
      const input = document.querySelector('textarea[aria-label="Blueprint JSON"]')
      if (!details || !input) return false
      details.open = true
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set
        .call(input, window.__zoo252Export)
      input.dispatchEvent(new Event('input', { bubbles: true }))
      return true
    })()`),
    "#252: blueprint import controls missing",
  )
  await sleep(150)
  await press("Load")
  await expectMessage(summary)

  // --- Place the import turned by 90°, undo and redo it -----------------------------------------
  // 3 × 7 becomes 7 × 3: its path runs north-south at x 14 and joins the main path on row 7.
  await press("Rotate blueprint 90°")
  await tap(11, 4)
  await expectMessage("Blueprint placed")
  const last = 2 * DECORATIONS
  await waitFor("the rotated arch", decorationDrawn(DECORATIONS + 1))
  await waitFor("the last copied decoration", decorationDrawn(last))
  await waitFor("the copied bench", facilityDrawn(3, "bench"))
  await waitFor("the copied bin", facilityDrawn(4, "bin"))
  const archNodes = [await count("decoration:1/"), await count(`decoration:${DECORATIONS + 1}/`)]
  assert(archNodes[0] === archNodes[1], "#252: the copied arch differs", archNodes)
  await press("Inspect")
  await sleep(300)
  const shared = `JSON.stringify((({ geometries, gpuGeometries, gpuTextures }) =>
    ({ geometries, gpuGeometries, gpuTextures }))(window.__zooParkView.resources()))`
  const resources = await evaluate(shared)
  const spent = await cash()
  await press("Undo")
  await expectMessage("Undid blueprint at 11,4")
  await waitFor("the copy to leave", `!(${decorationDrawn(last)}) && !(${facilityDrawn(3, "bench")})`)
  await press("Redo")
  await expectMessage("Redid blueprint at 11,4")
  await waitFor("the copy to return", `${decorationDrawn(last)} && ${facilityDrawn(3, "bench")}`)
  assert((await cash()) === spent, "#252: undo and redo changed the balance")
  await waitFor("the renderer's resources to return", `${shared} === ${JSON.stringify(resources)}`, 50)

  await key("Home")
  await settleCamera()
  await screenshot("test-results/visitor-plaza-default.png")
  const center = await tile(10, 7)
  await cdp.send("Input.dispatchMouseEvent", {
    type: "mouseWheel",
    x: center.x,
    y: center.y,
    deltaX: 0,
    deltaY: -500,
  })
  await settleCamera()
  await screenshot("test-results/visitor-plaza-close.png")
  await key("e", 12)
  await settleCamera()
  await screenshot("test-results/visitor-plaza-behind.png")
  await key("Home")
  await settleCamera()

  // --- The plaza survives a save and a reload ----------------------------------------------------
  await press("Park menu")
  assert(
    await evaluate(`(() => {
      const button = [...document.querySelectorAll('[aria-label="Park menu"] button')]
        .find((candidate) => candidate.textContent.startsWith('Save'))
      button?.click()
      return Boolean(button)
    })()`),
    "#252: Save control missing",
  )
  await waitFor(
    "the save confirmation",
    `document.querySelector('.library-message')?.textContent.startsWith('Saved “') ?? false`,
    50,
  )
  await cdp.send("Page.navigate", { url: previewUrl })
  await waitFor(
    "the Continue button",
    `[...document.querySelectorAll('button')].some((b) => b.textContent.startsWith('Continue'))`,
    200,
  )
  await press("Continue")
  await ready()
  await press("Ⅱ")
  await waitFor(
    "the saved plaza",
    `${decorationDrawn(1)} && ${decorationDrawn(last)} && ${facilityDrawn(1, "bench")} && ${facilityDrawn(4, "bin")}`,
  )

  // --- Phone: the theme fits the compact panel; a touch tap places a piece ----------------------
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true })
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })
  await sleep(600)
  await key("Home")
  await settleCamera()
  await press("Decorate")
  await click('[data-decorate-theme="visitor_plaza"]')
  await click('[data-decoration="topiary_tub"]')
  const panel = await evaluate(`document.querySelector('.decorate-panel')?.getBoundingClientRect().height ?? 999`)
  assert(panel <= 120, "#252: the Decorate panel covers too much of a phone screen", { panel })
  let spot = null
  for (const [x, y] of [[9, 6], [9, 5], [8, 3], [9, 3], [10, 8], [6, 2], [9, 2]]) {
    const point = await tile(x, y)
    if (point.visible && (await evaluate(`document.elementFromPoint(${point.x}, ${point.y})?.tagName === "CANVAS"`))) {
      spot = { ...point, tile: `${x},${y}` }
      break
    }
  }
  assert(spot, "#252: no grass tile is on the phone park canvas")
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: spot.x, y: spot.y, id: 0 }] })
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] })
  await frame()
  await expectMessage(`Place Topiary tub at ${spot.tile}`)
  await waitFor("the tub in the scene", decorationDrawn(last + 1))
  assert(await evaluate("window.__zooParkView.parkFootprintInFrame()"), "#252: the park left the phone frame")
  await screenshot("test-results/visitor-plaza-phone.png")
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })

  console.log(
    "Visitor plaza acceptance passed: an entrance arch over the path with joined ticket, kiosk, wall and corner fronts, planters and the bench and bin guests use; the frontage saved as a blueprint, exported, imported and placed turned by 90° with new IDs; undo and redo restored cash and renderer resources; the park kept it through a save and reload; a tub was placed by touch on a phone with the park in frame.",
  )
}
