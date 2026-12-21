// #110 (110a) browser acceptance: a capybara family grows through accelerated simulation, the
// inspector explains every stage, parent, offspring and pregnancy, and birth control is one
// player choice away; desktop and phone.
//
// Called by capture-park-view-proof.mjs against the same production preview and real headless
// Chromium. The player opens the authored park (crates/zoo-core/tests/fixtures/
// family-lifecycle-park.json, written by zoo-core's own test) through the real file import at
// 23:45 on day 8: in habitat #2 capybara #7 is due at dawn with #6's baby, and in habitat #1
// three-day-old #8 is about to grow into a juvenile. The player picks the expecting mother in
// the 3D park and reads her pregnancy, runs the park at 4× through dawn, sees the baby born and
// the older baby grow, opens the newborn from its mother's offspring list, and turns on birth
// control for the habitat. Babies and juveniles are drawn as smaller adult models, labelled
// provisional. Every stage, relation and reason comes from zoo-core's snapshot.

import { readFileSync, writeFileSync } from "node:fs"

const MENU = `[aria-label="Park menu"][role="dialog"]`
const FAMILY = `.animal-card section[aria-label="Family"]`
const FIXTURE = new URL("../../../crates/zoo-core/tests/fixtures/family-lifecycle-park.json", import.meta.url)

export async function runFamilyLifecycleAcceptance(context) {
  const { cdp, evaluate, assert, sleep, screenshot, clickButton, frame } = context
  const message = () => evaluate(`document.querySelector('.message')?.textContent ?? ''`)
  const waitFor = async (description, expression, attempts = 150) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    throw new Error(`#110 acceptance timed out waiting for ${description}: ${await message()}`)
  }
  const mouse = (type, point, extra = {}) =>
    cdp.send("Input.dispatchMouseEvent", { type, x: point.x, y: point.y, button: "none", buttons: 0, ...extra })
  const snapshot = () => evaluate(`JSON.parse(window.__zooSimulation.snapshotJson())`)
  const animal = async (id) => (await snapshot()).animals.find((entry) => entry.id === id)
  const family = () =>
    evaluate(`(() => {
      const card = document.querySelector('.animal-card')
      const section = document.querySelector('${FAMILY}')
      return {
        id: Number(card?.dataset.animalId ?? 0),
        stage: section?.querySelector('[data-testid="animal-life-stage"]')?.textContent ?? '',
        provisional: Boolean(section?.querySelector('[data-testid="provisional-art"]')),
        pregnancy: section?.querySelector('[data-testid="animal-pregnancy"]')?.textContent ?? '',
        offspring: [...(section?.querySelectorAll('[data-testid="animal-offspring"] [data-relative-id]') ?? [])].map((b) => Number(b.dataset.relativeId)),
        breeding: section?.querySelector('[data-testid="animal-breeding"]')?.textContent ?? '',
        text: section?.textContent ?? '',
      }
    })()`)
  const scales = () => evaluate(`window.__zooParkView?.animals?.()?.scales ?? null`)

  // --- Open the family park through the real import ------------------------------------------
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  const name = "family-lifecycle"
  const path = `${process.cwd()}/test-results/${name}.zoo-save.json`
  writeFileSync(path, readFileSync(FIXTURE, "utf8"))
  assert(await clickButton("Park menu"), "#110: park menu control missing")
  await waitFor("the park menu", `Boolean(document.querySelector('${MENU}'))`, 30)
  await evaluate(`[...document.querySelectorAll('${MENU} button')].find((b) => b.textContent.startsWith('Load park'))?.click()`)
  await sleep(150)
  const { root } = await cdp.send("DOM.getDocument", { depth: -1 })
  const { nodeId } = await cdp.send("DOM.querySelector", { nodeId: root.nodeId, selector: 'input[type="file"]' })
  assert(nodeId, "#110: the park file input is missing")
  await cdp.send("DOM.setFileInputFiles", { nodeId, files: [path] })
  await waitFor(
    "the import",
    `[...document.querySelectorAll('.library-slots > li')].some((item) => item.dataset.slot === ${JSON.stringify(name)})`,
    60,
  )
  // Load the imported slot (confirming the discard of the open park) until the family park is the
  // one zoo-core runs: a click made while the library is still re-rendering can be lost.
  const opened = `(() => { const view = JSON.parse(window.__zooSimulation.snapshotJson() ?? 'null'); return view?.animals?.some((a) => a.id === 7 && a.family?.pregnancy) ?? false })()`
  for (let attempt = 0; attempt < 20 && !(await evaluate(opened)); attempt += 1) {
    if (!(await evaluate(`Boolean(document.querySelector('${MENU}'))`))) {
      await clickButton("Park menu")
      await sleep(150)
    }
    await evaluate(`(() => {
      const item = [...document.querySelectorAll('.library-slots > li')].find((entry) => entry.dataset.slot === ${JSON.stringify(name)})
      ;[...(item?.querySelectorAll('button') ?? [])].find((b) => b.textContent === 'Load')?.click()
    })()`)
    await sleep(200)
    await evaluate(`[...document.querySelectorAll('${MENU} button')].find((b) => b.textContent === 'Discard changes')?.click()`)
    await sleep(300)
  }
  await waitFor("the family park", opened, 50)
  await waitFor("the renderer", `Boolean(window.__zooParkView?.ready && window.__zooParkView.camera())`, 200)
  assert(await clickButton("Ⅱ"), "#110: pause control missing")
  await frame()

  // --- Before dawn: #7 is expecting, #8 is a baby drawn small ---------------------------------
  const mother = await animal(7)
  assert(mother.family.pregnancy?.father.id === 6, "#110: capybara #7 is not expecting #6's baby", mother.family)
  const older = await animal(8)
  assert(older.life_stage === "baby" && older.family.mother?.id === 5, "#110: #8 is not habitat #1's baby", older)
  const beforeScales = await scales()
  assert(beforeScales?.[8] < 1 && beforeScales?.[7] === 1, "#110: the baby is not drawn smaller than the adults", beforeScales)

  const point = await evaluate(`window.__zooParkView.animalPoint(7)`)
  assert(point?.visible, "#110: capybara #7 is not on screen", point)
  await mouse("mouseMoved", point)
  await mouse("mousePressed", point, { button: "left", buttons: 1, clickCount: 1 })
  await mouse("mouseReleased", point, { button: "left", buttons: 0, clickCount: 1 })
  await frame()
  await waitFor("#7's watch label", `Boolean(document.querySelector('[data-animal-watch="7"] [data-action="animal-details"]'))`)
  await evaluate(`document.querySelector('[data-action="animal-details"]').click()`)
  await waitFor("#7's inspector", `document.querySelector('.animal-card')?.dataset.animalId === '7'`)
  const expecting = await family()
  assert(expecting.pregnancy.includes("Expecting") && expecting.pregnancy.includes("75%"), "#110: the inspector does not show #7's pregnancy", expecting)
  assert(expecting.breeding.startsWith("Expecting"), "#110: the breeding status does not explain the pregnancy", expecting)
  assert(expecting.text.includes("Arrived grown up"), "#110: an adopted adult shows parents", expecting)
  await screenshot("test-results/family-lifecycle-expecting.png")

  // --- Accelerated: run through dawn at 4× ----------------------------------------------------
  assert(await clickButton("4×"), "#110: speed control missing")
  await waitFor(
    "the birth at dawn",
    `JSON.parse(window.__zooSimulation.snapshotJson()).animals.some((a) => a.id === 9)`,
    300,
  )
  assert(await clickButton("Ⅱ"), "#110: pause control missing")
  await frame()
  const baby = await animal(9)
  assert(
    baby.habitat_id === 2 && baby.life_stage === "baby" && baby.family.mother?.id === 7 && baby.family.father?.id === 6,
    "#110: the newborn does not belong to #7 and #6",
    baby,
  )
  assert((await animal(8)).life_stage === "juvenile", "#110: #8 did not grow into a juvenile at dawn")
  const afterScales = await scales()
  assert(
    afterScales?.[9] < afterScales?.[8] && afterScales?.[8] < 1,
    "#110: the newborn and the juvenile are not drawn at their provisional stage sizes",
    afterScales,
  )
  await waitFor("#7's offspring", `Boolean(document.querySelector('${FAMILY} [data-testid="animal-offspring"] [data-relative-id="9"]'))`)
  const resting = await family()
  assert(resting.offspring.includes(9), "#110: #7's offspring do not list the newborn", resting)
  assert(resting.breeding.startsWith("Resting after a birth"), "#110: #7 does not rest after the birth", resting)

  // --- The newborn's inspector, opened from its mother's offspring ----------------------------
  await evaluate(`document.querySelector('${FAMILY} [data-relative-id="9"]').click()`)
  await waitFor("the newborn's inspector", `document.querySelector('.animal-card')?.dataset.animalId === '9'`)
  const newborn = await family()
  assert(newborn.stage.startsWith("Baby"), "#110: the newborn's stage is not shown", newborn)
  assert(newborn.provisional, "#110: the scaled baby model is not marked provisional", newborn)
  assert(newborn.text.includes("Juvenile on day"), "#110: the newborn's next stage is not shown", newborn)
  assert(newborn.breeding === "Too young to breed", "#110: the newborn's breeding status is wrong", newborn)
  await screenshot("test-results/family-lifecycle-newborn.png")

  // --- Birth control: one choice in the inspector, through zoo-core --------------------------
  await evaluate(`document.querySelector('${FAMILY} [data-testid="birth-control-toggle"]').click()`)
  await frame()
  const habitat = (await snapshot()).habitats.find((entry) => entry.id === 2)
  assert(habitat.birth_control === true, "#110: birth control did not turn on", habitat)
  const commands = JSON.parse(await evaluate("window.__zooDiagnostics.exportText()")).session.commands
  assert(
    commands.some((entry) => entry.kind === "set_habitat_birth_control" && entry.result.ok),
    "#110: birth control did not go through zoo-core",
  )
  assert(
    (await animal(6)).family.breeding === "Birth control is on in this habitat",
    "#110: the father's status does not explain birth control",
  )

  // --- #110d: the park's life rules, one tab away, through zoo-core ---------------------------
  const WORKSPACE = `section[aria-label="Management workspace"]`
  assert(await clickButton("Management workspace"), "#110d: Manage control missing")
  await waitFor("the workspace", `Boolean(document.querySelector('${WORKSPACE}'))`, 30)
  await evaluate(`[...document.querySelectorAll('${WORKSPACE} [role="tab"]')].find((b) => b.textContent.startsWith('Life'))?.click()`)
  await waitFor("the life rules", `Boolean(document.querySelector('[data-testid="life-panel"]'))`, 30)
  const before = (await snapshot()).life
  assert(
    before.editable && before.rules.aging && before.rules.breeding && !before.rules.natural_passing,
    "#110d: an ordinary park does not start with the cozy life rules",
    before,
  )
  await evaluate(`document.querySelector('[data-testid="life-rule-natural_passing"]').click()`)
  await frame()
  assert((await snapshot()).life.rules.natural_passing === true, "#110d: natural passing did not turn on")
  await evaluate(`document.querySelector('[data-testid="life-rule-natural_passing"]').click()`)
  await frame()
  assert((await snapshot()).life.rules.natural_passing === false, "#110d: natural passing did not turn off again")
  const lifeCommands = JSON.parse(await evaluate("window.__zooDiagnostics.exportText()")).session.commands
  assert(
    lifeCommands.filter((entry) => entry.kind === "set_life_rule" && entry.result.ok).length === 2,
    "#110d: the life rule did not go through zoo-core",
  )
  await screenshot("test-results/family-lifecycle-life-rules.png")
  await clickButton("Close management workspace")

  // --- Phone: the family section fits a touch viewport ----------------------------------------
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true })
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })
  await sleep(400)
  const fits = await evaluate(`(() => {
    const section = document.querySelector('${FAMILY}')
    if (!section) return false
    const box = section.getBoundingClientRect()
    return box.width > 0 && box.right <= window.innerWidth + 1
  })()`)
  assert(fits, "#110: the family section overflows the phone viewport")
  await screenshot("test-results/family-lifecycle-phone.png")
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  console.log(
    `#110 family-lifecycle acceptance passed: capybara #7 showed a 75% pregnancy, gave birth to #9 (mother #7, father #6) at dawn under 4× simulation while #8 grew into a juvenile; both were drawn at provisional stage sizes (${afterScales[9]}, ${afterScales[8]}); birth control turned on through zoo-core; the family section fits a phone`,
  )
}
