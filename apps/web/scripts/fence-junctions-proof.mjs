// #258 fence junctions browser proof. Called by capture-park-view-proof.mjs on a fresh park in the
// same production preview and headless Chromium. Four wooden habitats beside a path meet at one
// tile corner; the proof checks which asset-tooling piece stands on the corners that matter (a
// cross, a tee, a habitat corner, the ends beside a service gate and the park wall's own pieces),
// then captures the default camera and a full orbit at both tilt bounds.
import { enterNewPark } from "./park-library-proof.mjs"

export async function runFenceJunctionsAcceptance(context) {
  const { cdp, evaluate, assert, sleep, previewUrl, tile, clickButton, mouse, key, frame, screenshot } =
    context

  const message = () => evaluate(`document.querySelector('.message')?.textContent ?? ''`)
  const waitFor = async (description, expression, attempts = 100) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    throw new Error(`#258 acceptance timed out waiting for ${description}: ${await message()}`)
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
  /** Asserts that `piece` (e.g. "wood:8:10:cross") is what stands on that tile corner. */
  const expectPiece = async (piece) => {
    const corner = piece.slice(0, piece.lastIndexOf(":") + 1)
    const [all, matching] = await evaluate(
      `[${JSON.stringify(corner)}, ${JSON.stringify(piece)}].map((id) => window.__zooParkView.staticNodeCount("fence:" + id))`,
    )
    assert(matching > 0 && matching === all, `#258: ${piece} is not the piece on its tile corner`, {
      all,
      matching,
    })
  }

  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  await cdp.send("Page.navigate", { url: previewUrl })
  assert((await enterNewPark({ evaluate, sleep })) === "started", "#258: new park did not start")
  await waitFor(
    "the shared 3D park renderer",
    `Boolean(window.__zooParkView?.ready && window.__zooParkView.nodeCount() > 500)`,
  )
  assert(await clickButton("Ⅱ"), "#258: pause control missing")
  await key("Home")
  await settleCamera()

  // Paths round a 6 × 6 block, then one 3 × 3 habitat in each quarter of it.
  assert(await clickButton("Path"), "#258: path tool missing")
  await drag([4, 7], [11, 7])
  await drag([4, 7], [4, 1])
  await drag([11, 7], [11, 1])
  assert(await clickButton("Draw habitat"), "#258: habitat tool missing")
  const quarters = [
    [
      [5, 1],
      [7, 3],
    ],
    [
      [8, 1],
      [10, 3],
    ],
    [
      [5, 4],
      [7, 6],
    ],
    [
      [8, 4],
      [10, 6],
    ],
  ]
  for (const [index, [from, to]] of quarters.entries()) {
    await drag(from, to)
    const built = await message()
    assert(built.includes(`Habitat #${index + 1} fenced`), "#258: a habitat did not build", built)
  }

  await expectPiece("wood:8:4:cross")
  await expectPiece("wood:8:1:tee")
  await expectPiece("wood:5:1:corner")
  await expectPiece("wood:6:1:straight")
  // Habitat #1's service gate takes the edge between these two corners, so the first ends there
  // and the tee at the second loses that arm.
  await expectPiece("wood:5:3:end")
  await expectPiece("wood:5:4:corner")
  // The park wall turns its four corners and runs up to the entrance, whose two towers stand on the
  // corners beside it in place of the wall's end posts.
  for (const [x, z] of [
    [0, 0],
    [20, 0],
    [0, 14],
    [20, 14],
  ]) {
    await expectPiece(`boundary:${x}:${z}:corner`)
  }
  await expectPiece("boundary:0:6:straight")
  await expectPiece("boundary:0:9:straight")
  const atGate = await evaluate(
    `["fence:boundary:0:7:", "fence:boundary:0:8:", "building:entrance:gate/"].map((id) => window.__zooParkView.staticNodeCount(id))`,
  )
  assert(
    atGate[0] === 0 && atGate[1] === 0 && atGate[2] === 1,
    "#258: the entrance does not close the gap in the park wall",
    atGate,
  )

  await clickButton("Inspect")
  await settleCamera()
  const overview = await evaluate("window.__zooParkView.camera()")
  assert(
    Math.abs(overview.yawDegrees - 322) < 0.01 && Math.abs(overview.pitchDegrees - 46) < 0.01,
    "#258: the default camera moved",
    overview,
  )
  await screenshot("test-results/fence-junctions-default.png")

  // The same camera angle from nearer by, then a full orbit at both tilt bounds.
  const zoomToCross = async () => {
    const { x, y } = await tile(7, 3)
    const wheel = { type: "mouseWheel", x, y, deltaX: 0, deltaY: -600 }
    await cdp.send("Input.dispatchMouseEvent", wheel)
    await settleCamera()
  }
  await zoomToCross()
  await screenshot("test-results/fence-junctions-close.png")
  for (const [tiltKey, bound] of [
    ["r", "upper"],
    ["f", "lower"],
  ]) {
    await key(tiltKey, 30)
    for (let quarter = 0; quarter < 4; quarter += 1) {
      await settleCamera()
      await screenshot(`test-results/fence-junctions-${bound}-${quarter * 90}.png`)
      await key("e", 6)
    }
  }

  // Rebuilt in steel, one habitat keeps its neighbours' wooden shared edges and each style draws
  // its own pieces where they meet; with all four rebuilt the cross is steel.
  await key("Home")
  await settleCamera()
  await zoomToCross()
  const rebuildInSteel = async (id, x, y) => {
    const point = await tile(x, y)
    await mouse("mouseMoved", point)
    await mouse("mousePressed", point, { button: "left", buttons: 1, clickCount: 1 })
    await mouse("mouseReleased", point, { button: "left", buttons: 0, clickCount: 1 })
    await waitFor(
      `the inspector of habitat #${id}`,
      `document.querySelector('.window-title span')?.textContent === 'Habitat #${id}'`,
    )
    assert(await clickButton("Rebuild fence as Steel mesh"), "#258: steel mesh rebuild missing")
    await waitFor(
      "the steel rebuild",
      `document.querySelector('.message')?.textContent.includes('Habitat #${id} fence rebuilt as Steel mesh') ?? false`,
    )
    await frame()
  }
  await rebuildInSteel(4, 9, 5)
  await expectPiece("steel:11:7:corner")
  await expectPiece("steel:11:4:end")
  await expectPiece("wood:8:4:cross")
  await screenshot("test-results/fence-junctions-mixed.png")
  await rebuildInSteel(1, 6, 2)
  await rebuildInSteel(2, 9, 2)
  await rebuildInSteel(3, 6, 5)
  await expectPiece("steel:8:4:cross")
  await screenshot("test-results/fence-junctions-steel.png")

  console.log(
    "#258 fence junctions dogfood passed: four habitats beside a path meet in a wooden cross with a tee, corners, straights and gate-side ends on their tile corners, the park wall turns its corners and ends beside the entrance, captured at the default camera and over a full orbit at both tilt bounds, then mixed with and rebuilt in steel.",
  )
}
