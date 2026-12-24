// #107 browser acceptance: animals live their own routines, and a real management intervention
// changes what they do and how they fare; desktop and phone.
//
// Called by capture-park-view-proof.mjs against the same production preview and real headless
// Chromium. The player opens the authored park (crates/zoo-core/tests/fixtures/
// animal-routines-park.json, written by zoo-core's own test) through the real file import:
// three capybaras whose keeper has had no feed in the depot, so the feeding station ran empty
// and the hungry animals wait at it. The player picks a capybara in the 3D park and reads
// zoo-core's own account of what it is doing and how hungry it is, then buys feed from the
// depot alert. The keeper carries a crate to the station, the capybaras walk over and eat it,
// and the habitat's food welfare part recovers. Every activity, need and score comes from
// zoo-core's snapshot; the browser never decides behaviour.

import { readFileSync, writeFileSync } from "node:fs"

const MENU = `[aria-label="Park menu"][role="dialog"]`
const WORKSPACE = `section[aria-label="Management workspace"]`
const ACTIVITY = `.animal-card [data-testid="animal-activity"]`
const FIXTURE = new URL("../../../crates/zoo-core/tests/fixtures/animal-routines-park.json", import.meta.url)

export async function runAnimalRoutinesAcceptance(context) {
  const { cdp, evaluate, assert, sleep, screenshot, clickButton, frame } = context
  const message = () => evaluate(`document.querySelector('.message')?.textContent ?? ''`)
  const waitFor = async (description, expression, attempts = 150) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    const activity = await evaluate(`document.querySelector('${ACTIVITY}')?.textContent ?? null`)
    throw new Error(`#107 acceptance timed out waiting for ${description}: ${activity} | ${await message()}`)
  }
  const mouse = (type, point, extra = {}) =>
    cdp.send("Input.dispatchMouseEvent", { type, x: point.x, y: point.y, button: "none", buttons: 0, ...extra })
  const snapshot = () => evaluate(`JSON.parse(window.__zooSimulation.snapshotJson())`)
  /** Habitat #1 and its animals as zoo-core reports them. */
  const habitat = async () => {
    const view = await snapshot()
    const habitat = view.habitats.find((entry) => entry.id === 1)
    return {
      food: habitat.food,
      foodPart: habitat.welfare_parts.find((part) => part.key === "food"),
      status: habitat.care_status,
      animals: view.animals.filter((animal) => animal.habitat_id === 1),
      feedCrates: view.animal_care_depot.feed_crates,
    }
  }
  /** Runs the park at 4× until `expression` holds, then pauses. */
  const runUntil = async (description, expression, attempts = 900) => {
    assert(await clickButton("4×"), "#107: speed control missing")
    await waitFor(description, expression, attempts)
    assert(await clickButton("Ⅱ"), "#107: pause control missing")
    await frame()
  }

  // --- Open the hungry park through the real import -----------------------------------------
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  const name = "animal-routines"
  const path = `${process.cwd()}/test-results/${name}.zoo-save.json`
  writeFileSync(path, readFileSync(FIXTURE, "utf8"))
  assert(await clickButton("Park menu"), "#107: park menu control missing")
  await waitFor("the park menu", `Boolean(document.querySelector('${MENU}'))`, 30)
  await evaluate(`[...document.querySelectorAll('${MENU} button')].find((b) => b.textContent.startsWith('Load park'))?.click()`)
  await sleep(150)
  const { root } = await cdp.send("DOM.getDocument", { depth: -1 })
  const { nodeId } = await cdp.send("DOM.querySelector", { nodeId: root.nodeId, selector: 'input[type="file"]' })
  assert(nodeId, "#107: the park file input is missing")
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
  assert(await clickButton("Ⅱ"), "#107: pause control missing")

  // --- Hungry: the station is empty and the capybaras wait at it -----------------------------
  const before = await habitat()
  assert(before.food === 0 && before.feedCrates === 0, "#107: the park does not start with an empty station and depot", before)
  const waiting = before.animals.filter((animal) => animal.activity === "seeking_food")
  assert(waiting.length > 0, "#107: no capybara is looking for food", before.animals)
  assert(before.foodPart.score < 100 && before.foodPart.detail.includes("hungry"), "#107: hunger is not explained", before.foodPart)
  assert(before.status.includes("feeding station is empty"), "#107: the habitat status does not explain the empty station", before.status)

  const id = waiting[0].id
  const point = await evaluate(`window.__zooParkView.animalPoint(${id})`)
  assert(point?.visible, `#107: capybara #${id} is not on screen`, point)
  await mouse("mouseMoved", point)
  await mouse("mousePressed", point, { button: "left", buttons: 1, clickCount: 1 })
  await mouse("mouseReleased", point, { button: "left", buttons: 0, clickCount: 1 })
  await frame()
  // Picking watches first (#141): the watch label already names the activity.
  await waitFor(`capybara #${id}'s watch label`, `Boolean(document.querySelector('[data-animal-watch="${id}"] [data-action="animal-details"]'))`)
  const watch = await evaluate(`document.querySelector('[data-testid="watch-activity"]')?.textContent ?? ''`)
  assert(watch === "Looking for food", "#107: the watch label does not show the hungry capybara looking for food", watch)
  await evaluate(`document.querySelector('[data-action="animal-details"]').click()`)
  await waitFor(`capybara #${id}'s inspector`, `document.querySelector('.animal-card')?.dataset.animalId === '${id}'`)
  const hungry = await evaluate(`({
    activity: document.querySelector('${ACTIVITY}')?.textContent ?? '',
    needs: document.querySelector('.animal-card')?.textContent ?? '',
  })`)
  assert(hungry.activity.startsWith("Hungry:"), "#107: the inspector does not explain the hunger", hungry)
  assert(hungry.needs.includes("Hunger") && hungry.needs.includes("Feed stock"), "#107: the inspector lacks the needs", hungry)
  await screenshot("test-results/animal-routines-hungry.png")

  // --- Intervention: buy feed from the depot alert -------------------------------------------
  if (!(await evaluate(`Boolean(document.querySelector('${WORKSPACE}'))`))) {
    assert(await clickButton("Management workspace"), "#107: Manage control missing")
    await waitFor("the workspace", `Boolean(document.querySelector('${WORKSPACE}'))`, 30)
  }
  await evaluate(
    `[...document.querySelectorAll('${WORKSPACE} [role="tab"]')].find((b) => b.textContent.startsWith('Alerts'))?.click()`,
  )
  await frame()
  const bought = await evaluate(`(() => {
    const button = document.querySelector('${WORKSPACE} li[data-code="feed_depot_empty"] .alert-actions button.primary')
    if (!button) return false
    button.click()
    return true
  })()`)
  assert(bought, "#107: the empty-depot alert offers no feed to buy")
  await frame()
  assert((await habitat()).feedCrates > 0, "#107: the feed did not reach the depot")
  await evaluate(`[...document.querySelectorAll('${WORKSPACE} button')].find((b) => b.getAttribute('aria-label')?.startsWith('Close'))?.click()`)
  await frame()

  // --- Behaviour changes: the keeper delivers, the capybaras walk over and eat ---------------
  await runUntil(
    `capybara #${id} to eat`,
    `JSON.parse(window.__zooSimulation.snapshotJson()).animals.find((a) => a.id === ${id})?.activity === 'eating'`,
  )
  const eating = await evaluate(`document.querySelector('${ACTIVITY}')?.textContent ?? ''`)
  assert(eating === "Eating at the feeding station", "#107: the inspector does not show the capybara eating", eating)
  const meal = await habitat()
  assert(meal.food > 0, "#107: no food reached the feeding station", meal)
  await screenshot("test-results/animal-routines-eating.png")

  // --- Welfare recovers from real meals -------------------------------------------------------
  await runUntil(
    "the group to be fed",
    // The score is already full at hunger 40, while the last capybara is still at its meal.
    `(() => {
      const view = JSON.parse(window.__zooSimulation.snapshotJson())
      const food = view.habitats.find((h) => h.id === 1).welfare_parts.find((p) => p.key === 'food')
      return food.score === 100 && view.animals.every((a) => a.habitat_id !== 1 || a.hunger < 40)
    })()`,
    1800,
  )
  const after = await habitat()
  assert(after.foodPart.score > before.foodPart.score, "#107: the food welfare part did not recover", { before: before.foodPart, after: after.foodPart })
  assert(after.animals.every((animal) => animal.hunger < 40), "#107: a capybara is still hungry", after.animals)
  const commands = JSON.parse(await evaluate("window.__zooDiagnostics.exportText()")).session.commands
  assert(
    commands.some((entry) => entry.kind === "buy_animal_feed" && entry.result.ok),
    "#107: the feed purchase did not go through zoo-core",
  )

  // --- Phone: the inspector's activity and needs fit a touch viewport ------------------------
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true })
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })
  await sleep(400)
  const fits = await evaluate(`(() => {
    const card = document.querySelector('.animal-card')
    if (!card) return false
    const box = card.getBoundingClientRect()
    return box.width > 0 && box.right <= window.innerWidth + 1
  })()`)
  assert(fits, "#107: the animal inspector overflows the phone viewport")
  await screenshot("test-results/animal-routines-phone.png")
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  console.log(
    `#107 animal-routines acceptance passed: with the feeding station empty ${waiting.length} capybaras waited for food (food welfare ${before.foodPart.score}); after feed was bought from the depot alert the keeper delivered, capybara #${id} ate at the station and food welfare reached ${after.foodPart.score}; the inspector fits a phone`,
  )
}
