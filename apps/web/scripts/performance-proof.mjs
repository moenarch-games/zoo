// #123 advisory browser performance run and stress-workload input smoke (`make perf`).
//
// Opens a production preview on a generated zoo-core workload (`?zoo-workload=<name>`, default
// `large`) with the phase recorder on (`?zoo-perf=1`), lets the park run at 4× for a while,
// then reads the browser phase summary (simulation, snapshot transfer and parse, static scene
// preparation, actor frame, render, frame interval, nodes and draw calls) and zoo-core's
// deterministic work counters. Afterwards it checks that camera, selection and building still
// respond on the stressed park. Headless SwiftShader milliseconds are advisory: they are not
// device frame times (#248). Writes test-results/performance-<workload>.json.

import {spawn} from "node:child_process"
import {existsSync, mkdirSync, rmSync, writeFileSync} from "node:fs"
import {tmpdir} from "node:os"
import {join} from "node:path"

const previewUrl = process.env.PREVIEW_URL ?? "http://127.0.0.1:4173/"
const workload = process.env.ZOO_WORKLOAD ?? "large"
const runSeconds = Number(process.env.ZOO_PERF_SECONDS ?? 20)
const debuggingPort = Number(process.env.CHROME_DEBUG_PORT ?? 9241)
const chromePath = [
  process.env.CHROME_PATH,
  "/usr/bin/google-chrome",
  "/usr/bin/google-chrome-stable",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
].filter(Boolean).find((candidate) => existsSync(candidate))
if (!chromePath) throw new Error("No Chrome/Chromium binary found; set CHROME_PATH")

const sleep = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds))
const profileDir = join(tmpdir(), `zoo-performance-proof-${process.pid}`)
const chrome = spawn(chromePath, [
  "--headless=new",
  "--no-sandbox",
  "--disable-gpu",
  `--remote-debugging-port=${debuggingPort}`,
  `--user-data-dir=${profileDir}`,
  "--window-size=1440,900",
  "--use-angle=swiftshader",
  "--enable-unsafe-swiftshader",
  "about:blank",
], {stdio: "ignore"})

async function pageSocket() {
  for (let attempt = 0; attempt < 240; attempt += 1) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${debuggingPort}/json`)).json()
      const page = targets.find((target) => target.type === "page")
      if (page?.webSocketDebuggerUrl) return page.webSocketDebuggerUrl
    } catch {
      // DevTools is not listening yet.
    }
    await sleep(250)
  }
  throw new Error("Chrome did not expose a page target")
}

function connect(url) {
  const socket = new WebSocket(url)
  const pending = new Map()
  let nextId = 1
  socket.addEventListener("message", (event) => {
    const message = JSON.parse(String(event.data))
    const request = message.id && pending.get(message.id)
    if (!request) return
    pending.delete(message.id)
    if (message.error) request.reject(new Error(message.error.message))
    else request.resolve(message.result)
  })
  return {
    opened: new Promise((resolve, reject) => {
      socket.addEventListener("open", resolve, {once: true})
      socket.addEventListener("error", reject, {once: true})
    }),
    close: () => socket.close(),
    send: (method, params = {}) => new Promise((resolve, reject) => {
      const id = nextId++
      pending.set(id, {resolve, reject})
      socket.send(JSON.stringify({id, method, params}))
    }),
  }
}

let cdp = null
try {
  cdp = connect(await pageSocket())
  await cdp.opened
  await cdp.send("Page.enable")
  await cdp.send("Runtime.enable")
  const evaluate = async (expression) => {
    const response = await cdp.send("Runtime.evaluate", {expression, awaitPromise: true, returnByValue: true})
    if (response.exceptionDetails) {
      throw new Error(response.exceptionDetails.exception?.description ?? response.exceptionDetails.text)
    }
    return response.result.value
  }
  const assert = (condition, message, details) => {
    if (!condition) throw new Error(`${message}${details === undefined ? "" : `: ${JSON.stringify(details)}`}`)
  }
  const waitFor = async (description, expression, attempts = 600) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    throw new Error(`Timed out waiting for ${description}: ${await evaluate(
      `document.querySelector('.message')?.textContent ?? document.body.textContent.slice(0, 300)`)}`)
  }
  const mouse = (type, point, extra = {}) =>
    cdp.send("Input.dispatchMouseEvent", {type, x: point.x, y: point.y, button: "none", ...extra})
  const drag = async (from, to, button = "left") => {
    const buttons = button === "left" ? 1 : 2
    await mouse("mouseMoved", from)
    await mouse("mousePressed", from, {button, buttons, clickCount: 1})
    for (let step = 1; step <= 8; step += 1) {
      const t = step / 8
      await mouse("mouseMoved", {x: from.x + (to.x - from.x) * t, y: from.y + (to.y - from.y) * t}, {button, buttons})
    }
    await mouse("mouseReleased", to, {button, buttons: 0, clickCount: 1})
    await sleep(300)
  }
  const click = (point) => drag(point, point)
  const tile = (x, y) => evaluate(`window.__zooParkView.projectWorld([${x + 0.5}, 0, ${y + 0.5}])`)
  const camera = () => evaluate(`window.__zooParkView.camera()`)
  const message = () => evaluate(`document.querySelector('.message')?.textContent ?? ''`)
  const clickButton = (label) => evaluate(`(() => {
    const button = [...document.querySelectorAll('button')].find((candidate) =>
      (candidate.getAttribute('aria-label') ?? candidate.textContent ?? '').includes(${JSON.stringify(label)}))
    if (!button || button.disabled) return false
    button.click()
    return true
  })()`)

  const url = new URL(previewUrl)
  url.search = `?zoo-workload=${encodeURIComponent(workload)}&zoo-perf=1`
  const loadStarted = Date.now()
  await cdp.send("Page.navigate", {url: url.href})
  await waitFor(`the ${workload} workload park`, `Boolean(
    window.__zooPerf && window.__zooParkView?.ready &&
    document.querySelector('.park-view[data-renderer="ready"] canvas.park-canvas') &&
    JSON.parse(window.__zooSimulation?.snapshotJson() ?? '{}').guest_count > 0)`)
  const loadMs = Date.now() - loadStarted
  const snapshot = await evaluate(`(() => {
    const s = JSON.parse(window.__zooSimulation.snapshotJson())
    return {width: s.width, height: s.height, guests: s.guest_count, habitats: s.habitats.length}
  })()`)

  // --- Advisory phase timings while the stressed park runs ------------------------------------
  assert(await clickButton("4×"), "4× speed control missing")
  await evaluate(`window.__zooPerf.reset()`)
  await sleep(runSeconds * 1000)
  const report = await evaluate(`window.__zooPerf.report()`)
  const work = JSON.parse(await evaluate(`window.__zooPerf.work()`))
  assert((report.phases.simulation?.count ?? 0) > 0, "No simulation step ran during the run", report)
  assert((report.phases.render?.count ?? 0) > 0, "No frame was rendered during the run", report)

  // --- Input smoke on the stressed park ---------------------------------------------------------
  // Camera: keyboard orbit and wheel zoom move the shared rig.
  const before = await camera()
  await cdp.send("Input.dispatchKeyEvent", {type: "keyDown", key: "e", code: "KeyE", text: "e"})
  await cdp.send("Input.dispatchKeyEvent", {type: "keyUp", key: "e", code: "KeyE"})
  await sleep(300)
  const orbited = await camera()
  assert(orbited.yawDegrees !== before.yawDegrees, "Camera orbit did not respond under load", {before, orbited})
  const centre = await tile(snapshot.width / 2, snapshot.height / 2)
  await cdp.send("Input.dispatchMouseEvent", {type: "mouseWheel", x: centre.x, y: centre.y, deltaX: 0, deltaY: -400})
  await sleep(300)
  assert((await camera()).zoom > orbited.zoom, "Wheel zoom did not respond under load", await camera())
  assert(await clickButton("Reset view"), "Reset view control missing")
  assert(await clickButton("Ⅱ"), "Pause control missing")
  await sleep(300)

  // Selection: the first habitat's fence corner (5..9 × 1..5 in every workload).
  let selected = ""
  for (const [x, y] of [[5, 1], [9, 1], [5, 5], [9, 5]]) {
    await click(await tile(x, y))
    selected = await message()
    if (selected.includes("Habitat #1")) break
  }
  assert(selected.includes("Habitat #1"), "Selecting a habitat did not respond under load", selected)

  // Building: a short path stroke on the free column east of the first street's habitats.
  const main = Math.floor(snapshot.height / 2)
  await evaluate(`document.querySelector('.window-title button')?.click()`)
  await sleep(300)
  const tools = await evaluate(`[...document.querySelectorAll('nav[aria-label="Build tools"] button')].map((b) => b.textContent)`)
  assert(await clickButton("Path"), "Path tool missing", tools)
  await drag(await tile(10, main - 1), await tile(10, main - 2))
  const built = await message()
  assert(built.includes("Path"), "Building a path did not respond under load", built)

  const result = {
    schemaVersion: 1,
    suite: "zoo/browser-workload",
    workload,
    revision: process.env.GITHUB_SHA ?? "local",
    browser: "headless Chromium, SwiftShader WebGL",
    timing: "advisory shared-runner milliseconds; not a device frame-time claim (#248)",
    park: snapshot,
    loadMs,
    runSeconds,
    phases: report.phases,
    scene: report.scene,
    work,
    inputSmoke: {cameraOrbit: true, wheelZoom: true, habitatSelection: true, pathBuild: true},
  }
  mkdirSync("test-results", {recursive: true})
  writeFileSync(`test-results/performance-${workload}.json`, `${JSON.stringify(result, null, 2)}\n`)
  console.log(JSON.stringify(result, null, 2))
} finally {
  cdp?.close()
  chrome.kill("SIGTERM")
  await sleep(500)
  rmSync(profileDir, {recursive: true, force: true, maxRetries: 3})
}
