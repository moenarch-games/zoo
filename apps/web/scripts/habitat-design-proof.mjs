// #97 habitat design browser proof. Called by capture-park-view-proof.mjs in the same production
// preview and headless Chromium. On the Riverside zoo it turns the capybara habitat into a
// suitable one with the design panel and terrain tool (wading water, a deep pool, a raised tile,
// a shelter and a play boulder) and checks every capybara requirement turns met, with the scene
// showing zoo-core's water, height and furnishings. It then sees a bad edit (flooding the service
// gate) refused with nothing spent, makes an unsuitable edit (removing the boulder) and recovers
// from it, checks those actions played the recorded zoo-sounds clips (#121), paints sand into the
// textured ground (#205), paints a tile by touch on a phone-sized viewport, captures the finished
// ground close up and checks the ambience and music loops (#121): birdsong and water while
// time runs, a louder pond up close, and only music in a paused park.
import { enterNewPark } from "./park-library-proof.mjs"

const LAYOUT_PARTS = ["shelter", "enrichment", "ground_cover", "shallow_water", "deep_water"]

export async function runHabitatDesignAcceptance(context) {
  const { cdp, evaluate, assert, sleep, previewUrl, tile, clickButton, mouse, key, frame, screenshot } =
    context

  const message = () => evaluate(`document.querySelector('.message')?.textContent ?? ''`)
  const waitFor = async (description, expression, attempts = 100) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    throw new Error(`#97 acceptance timed out waiting for ${description}: ${await message()}`)
  }
  const cashText = () => evaluate(`document.querySelector('.stat strong')?.textContent ?? ''`)
  /** The welfare breakdown the panel shows: part key → met. */
  const parts = () =>
    evaluate(`Object.fromEntries([...document.querySelectorAll('.welfare-parts li')].map((li) =>
      [li.dataset.part, li.classList.contains('met')]))`)
  const metAll = (keys) =>
    `(() => { const li = (k) => document.querySelector('.welfare-parts li[data-part="' + k + '"]');
      return ${JSON.stringify(keys)}.every((k) => li(k)?.classList.contains('met')) })()`
  const brush = async (value) => {
    const pressed = await evaluate(`(() => {
      const button = document.querySelector('[data-brush="${value}"]')
      if (!button) return false
      button.click()
      return true
    })()`)
    assert(pressed, `#97: brush ${value} missing`)
    await sleep(150)
  }
  const press = (point) => mouse("mousePressed", point, { button: "left", buttons: 1, clickCount: 1 })
  const release = async (point) => {
    await mouse("mouseReleased", point, { button: "left", buttons: 0, clickCount: 1 })
    await frame()
  }
  const tap = async (x, y) => {
    const point = await tile(x, y)
    await mouse("mouseMoved", point)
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
  const expectMessage = async (text) =>
    waitFor(`the message "${text}"`, `document.querySelector('.message')?.textContent.includes(${JSON.stringify(text)}) ?? false`)
  const node = (id) => evaluate(`window.__zooParkView.staticNode(${JSON.stringify(id)})`)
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
    "#97: Riverside zoo did not start",
  )
  await waitFor("the park renderer", `Boolean(window.__zooParkView?.ready && window.__zooParkView.nodeCount() > 500)`, 200)
  assert(await clickButton("Ⅱ"), "#97: pause control missing")
  await key("Home")
  await settleCamera()
  // From here on, note every sound that starts: its length, loudest sample, whether it loops, its
  // current gain and whether it was stopped (#121).
  await evaluate(`(() => {
    const started = (window.__zooSounds = [])
    const start = AudioBufferSourceNode.prototype.start
    AudioBufferSourceNode.prototype.start = function (...args) {
      const peak = this.buffer.getChannelData(0).reduce((max, sample) => Math.max(max, Math.abs(sample)), 0)
      const sound = { seconds: this.buffer.duration, peak, loop: this.loop, stopped: false, gain: () => this.output?.gain.value }
      this.sound = sound
      started.push(sound)
      return start.apply(this, args)
    }
    const connect = AudioNode.prototype.connect
    AudioNode.prototype.connect = function (...args) {
      if (this instanceof AudioBufferSourceNode) this.output = args[0]
      return connect.apply(this, args)
    }
    const stop = AudioScheduledSourceNode.prototype.stop
    AudioScheduledSourceNode.prototype.stop = function (...args) {
      if (this.sound) this.sound.stopped = true
      return stop.apply(this, args)
    }
  })()`)

  // Inspect the capybara habitat through its fence-side corner tile.
  assert(await clickButton("Inspect"), "#97: inspect tool missing")
  await tap(8, 9)
  await waitFor("habitat #1's inspector", `document.querySelector('.window-title span')?.textContent === 'Habitat #1'`)
  await waitFor("the habitat design panel", `Boolean(document.querySelector('.habitat-design'))`)
  const before = await parts()
  for (const key of ["shelter", "enrichment", "shallow_water", "deep_water"]) {
    assert(before[key] === false, `#97: a plain grass habitat already meets ${key}`, before)
  }

  // --- Build a suitable habitat -------------------------------------------------------------
  assert(await clickButton("Design terrain"), "#97: design terrain control missing")
  await waitFor("the brushes", `Boolean(document.querySelector('.design-brushes'))`)
  await brush("surface:shallow_water")
  await drag([4, 5], [5, 5])
  await expectMessage("Paint 2 tiles shallow water")
  await brush("surface:deep_water")
  await tap(8, 5)
  await expectMessage("Paint 1 tile deep water")
  await brush("object:basic_shelter")
  await tap(8, 7)
  await expectMessage("Place Basic shelter at 8,7")
  await brush("object:play_boulder")
  await tap(4, 7)
  await expectMessage("Place Play boulder at 4,7")
  // A numeric height: one step raises the tile without cutting it off.
  assert(
    await evaluate(`(() => {
      const input = document.querySelector('input[aria-label="Tile height"]')
      if (!input) return false
      input.focus()
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set
      setter.call(input, '1')
      input.dispatchEvent(new Event('input', { bubbles: true }))
      return true
    })()`),
    "#97: tile height input missing",
  )
  await sleep(150)
  await tap(6, 6)
  await expectMessage("Set 1 tile to height 1")
  await waitFor("every capybara layout requirement met", metAll(LAYOUT_PARTS))

  // The scene shows exactly zoo-core's layout: sunken water, a raised tile, both furnishings.
  await waitFor("the raised tile in the scene", `(window.__zooParkView.staticNode("tile:6:6")?.geometry.size[1] ?? 0) > 0.1`)
  const pool = await node("tile:4:5")
  const deep = await node("tile:8:5")
  const grass = await node("tile:5:7")
  const raised = await node("tile:6:6")
  assert(pool && deep && grass && raised, "#97: habitat tiles missing from the scene")
  assert(pool.geometry.size[1] < grass.geometry.size[1], "#97: shallow water is not sunken", { pool, grass })
  assert(deep.geometry.size[1] < pool.geometry.size[1], "#97: deep water is not deeper", { deep, pool })
  assert(raised.geometry.size[1] > grass.geometry.size[1], "#97: the raised tile is flat", { raised, grass })
  assert(pool.color !== grass.color, "#97: water has the grass colour", { pool, grass })
  const objects = await evaluate(`[...document.querySelectorAll('.habitat-objects li')].map((li) => li.textContent)`)
  assert(objects.length === 2, "#97: the furnishing list does not show both objects", objects)
  const boulderId = Number(objects.find((text) => text.startsWith("Play boulder")).match(/#(\d+)/)[1])
  const shelterId = Number(objects.find((text) => text.startsWith("Basic shelter")).match(/#(\d+)/)[1])
  await waitFor("the shelter in the scene", `window.__zooParkView.staticNodeCount("habitat:1:object:${shelterId}:piece/shelter") > 0`)
  await waitFor("the play boulder in the scene", `window.__zooParkView.staticNodeCount("habitat:1:object:${boulderId}:piece/play-boulder") > 0`)
  await screenshot("test-results/habitat-design-desktop.png")

  // --- A bad edit is refused whole -----------------------------------------------------------
  const cashBefore = await cashText()
  await brush("surface:deep_water")
  const gate = await tile(6, 9)
  await mouse("mouseMoved", gate)
  await frame()
  await waitFor("the refused preview", `document.querySelector('.design-brushes .zone-warning')?.textContent.includes('dry land') ?? false`)
  await tap(6, 9)
  await expectMessage("The service gate must open onto dry land")
  assert((await cashText()) === cashBefore, "#97: a refused edit spent money", { cashBefore, after: await cashText() })
  assert(await evaluate(metAll(LAYOUT_PARTS)), "#97: a refused edit changed the layout", await parts())
  assert((await node("tile:6:9")).geometry.size[1] === grass.geometry.size[1], "#97: the gate tile changed in the scene")

  // --- An unsuitable edit, then recovery -----------------------------------------------------
  assert(await clickButton(`Remove Play boulder #${boulderId}`), "#97: remove control missing")
  await expectMessage(`Play boulder #${boulderId} removed`)
  await waitFor("enrichment to become unmet", `document.querySelector('.welfare-parts li[data-part="enrichment"]')?.classList.contains('unmet') ?? false`)
  await waitFor("the removed boulder to leave the scene", `window.__zooParkView.staticNodeCount("habitat:1:object:${boulderId}:") === 0`)
  await brush("object:play_boulder")
  await tap(4, 7)
  await expectMessage("Place Play boulder at 4,7")
  await waitFor("the recovered habitat", metAll(LAYOUT_PARTS))
  await screenshot("test-results/habitat-design-recovered.png")

  // --- Sounds (#121) -------------------------------------------------------------------------
  // Building, the refusal and the removal played the pinned zoo-sounds clips, never the
  // generated fallback tones. A clip is recognised by its length.
  const sounds = () => evaluate(`(async () => {
    window.__zooClips ??= (await Promise.all(['zoo-sounds', 'zoo-ambience'].map(async (release) => {
      const { manifest } = await (await fetch(release + '/sounds.json')).json()
      return Promise.all(manifest.clips.map(async (clip) => {
        const wav = new DataView(await (await fetch(release + '/' + clip.source.url)).arrayBuffer())
        return {
          seconds: (wav.byteLength - 44) / wav.getUint32(28, true),
          cues: manifest.cues.filter((cue) => cue.clips.includes(clip.id)).map((cue) => cue.kind),
        }
      }))
    }))).flat()
    return window.__zooSounds.map((sound) => ({
      ...sound,
      gain: sound.gain(),
      cues: window.__zooClips.filter((clip) => Math.abs(clip.seconds - sound.seconds) < 0.0005).flatMap((clip) => clip.cues),
    }))
  })()`)
  const heard = await sounds()
  for (const kind of ["build.placed", "build.removed", "ui.denied"]) {
    assert(heard.some((sound) => sound.cues.includes(kind)), `#121: no ${kind} clip played`, heard)
  }
  assert(heard.every((sound) => sound.cues.length > 0 && sound.peak > 0.1), "#121: a sound was silent or not a recorded clip", heard)

  // --- Textured ground (#205) ----------------------------------------------------------------
  // Grass, sand and bare earth wear the pinned asset-tooling materials exactly where zoo-core's
  // cells say so: painting two grass tiles sand moves two faces from one material to the other.
  const terrain = () => evaluate("window.__zooParkView.terrain()")
  const planted = await terrain()
  for (const material of ["grass", "sand", "dirt"]) {
    assert(planted?.[material].textured, `#205: the ${material} ground has no texture`, planted)
  }
  assert(planted.sand.quads === 0 && planted.dirt.quads > 0, "#205: unexpected ground before painting sand", planted)
  await brush("surface:sand")
  await drag([6, 7], [7, 7])
  await expectMessage("Paint 2 tiles sand")
  await waitFor("two sand tiles", "window.__zooParkView.terrain().sand.quads === 2")
  const sanded = await terrain()
  assert(sanded.grass.quads === planted.grass.quads - 2, "#205: sand did not replace grass", { planted, sanded })

  // --- Phone: a touch tap paints one tile ----------------------------------------------------
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true })
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })
  await sleep(600)
  await key("Home")
  await settleCamera()
  await brush("surface:sand")
  const sand = await tile(5, 8)
  const onCanvas = await evaluate(`document.elementFromPoint(${sand.x}, ${sand.y})?.tagName === 'CANVAS'`)
  assert(sand.visible && onCanvas, "#97: the phone tile is not on the park canvas", { sand, hit: await evaluate(`(() => { const e = document.elementFromPoint(${sand.x}, ${sand.y}); return e ? e.tagName + "." + e.className + " < " + (e.closest("[class]")?.parentElement?.className ?? "") : null })()`) })
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: sand.x, y: sand.y, id: 0 }] })
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] })
  await frame()
  await expectMessage("Paint 1 tile sand")
  await screenshot("test-results/habitat-design-phone.png")
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })

  // The finished ground up close, without the design tool or the selection tint (#205).
  assert(await clickButton("Inspect"), "#205: inspect tool missing")
  await evaluate("document.querySelector('.window-title button')?.click()")
  // With nothing inspected, the Park manager panel credits the ground materials and the sounds.
  await waitFor("the ground material and sound credits", `(() => {
    const credits = document.querySelector('.scenery-credits')?.textContent ?? ''
    return ['procedural-materials', 'procedural.ground.grass', 'procedural.ground.sand', 'procedural.ground.dirt', 'zoo-sounds', 'build.placed.1', 'Kenney', 'zoo-ambience', 'music.kalimba.1', 'extenz']
      .every((text) => credits.includes(text))
  })()`)
  await key("Home")
  await settleCamera()
  await mouse("mouseWheel", await tile(8, 7), { deltaX: 0, deltaY: -900 })
  await settleCamera()
  await screenshot("test-results/habitat-design-terrain.png")

  // --- Ambience and music loops (#121) --------------------------------------------------------
  // The paused park has been silent but for its music. Time running again brings back the birds
  // and the water, which is quieter from the whole-park view than up close.
  const playing = async () => (await sounds()).filter((sound) => sound.loop && !sound.stopped)
  const bed = async (kind) => (await playing()).find((sound) => sound.cues.includes(kind))
  const beds = async () => (await playing()).filter((sound) => sound.cues[0].startsWith("ambience."))
  assert((await beds()).length === 0, "#121: an ambience bed played in a paused park", await beds())
  assert(await clickButton("1×"), "#121: resume control missing")
  await sleep(1500)
  for (const kind of ["ambience.birdsong", "ambience.pond"]) {
    assert(await bed(kind), `#121: no ${kind} loop in the running park`, await sounds())
  }
  const close = (await bed("ambience.pond")).gain
  await key("Home")
  await settleCamera()
  await sleep(300)
  const far = (await bed("ambience.pond")).gain
  assert(far > 0 && far < close * 0.8, "#121: the pond is not quieter from far away", { close, far })
  assert(await clickButton("Ⅱ"), "#121: pause control missing")
  await sleep(500)
  assert((await beds()).length === 0, "#121: an ambience bed kept playing in a paused park", await beds())

  console.log(
    "Habitat design acceptance passed: built a suitable capybara habitat (wading water, deep pool, raised tile, shelter, play boulder) with every requirement met and matching scene tiles and furnishings, saw flooding the gate refused with nothing spent, removed the boulder (enrichment unmet) and recovered, heard the recorded build, removal and refusal clips (#121), saw painted sand replace grass in the textured, credited ground (#205), painted sand by touch on a phone, and heard birdsong and a distance-faded pond while time ran (#121).",
  )
}
