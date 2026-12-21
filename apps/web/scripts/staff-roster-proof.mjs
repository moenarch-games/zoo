// #105 browser acceptance: a mixed-role team (keeper, two janitors, mechanic) is managed from
// the staff roster; inadequate janitor shift coverage builds a visible cleanup backlog, a shift
// change from the roster clears it, and a second janitor's shift is changed by touch on a phone.
//
// Called by capture-park-view-proof.mjs against the same production preview and real headless
// Chromium. The player opens the authored park (crates/zoo-core/tests/fixtures/
// staff-roster-park.json, written by zoo-core's own test) through the real file import: the
// lived-in starter park in mid-morning with both janitors on a 22:00–06:00 night shift and
// eight pieces of litter left along the public path by a busy opening hour. The
// roster's shift coverage (rendered from zoo-core's snapshot) shows no janitor on duty while
// cleanup work waits. The player opens janitor #2 in the roster, moves it to a day shift, and
// over an equal stretch of park time the open cleanup work falls. Every count comes from zoo-core.

import { readFileSync, writeFileSync } from "node:fs"

const MENU = `[aria-label="Park menu"][role="dialog"]`
const WORKSPACE = `section[aria-label="Management workspace"]`
const ROSTER = `${WORKSPACE} section[aria-label="Staff roster"]`
const JANITORS = `${ROSTER} .staff-coverage-row[data-role="janitor"]`
const FIXTURE = new URL("../../../crates/zoo-core/tests/fixtures/staff-roster-park.json", import.meta.url)
/** Park minutes each comparison window lasts. */
const WINDOW = 120

export async function runStaffRosterAcceptance(context) {
  const { cdp, evaluate, assert, sleep, screenshot, clickButton, frame } = context
  const waitFor = async (description, expression, attempts = 150) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    const state = await evaluate(`({
      message: document.querySelector('.message')?.textContent ?? null,
      coverage: document.querySelector('${JANITORS}')?.textContent ?? null,
    })`)
    throw new Error(`#105 acceptance timed out waiting for ${description}: ${JSON.stringify(state)}`)
  }
  const tick = () => evaluate(`JSON.parse(window.__zooDiagnostics.exportText()).session.clock.tick`)
  const janitors = (name) => evaluate(`Number(document.querySelector('${JANITORS}')?.dataset.${name} ?? NaN)`)
  const message = () => evaluate(`document.querySelector('.message')?.textContent ?? ''`)

  const openStaffTab = async () => {
    if (!(await evaluate(`Boolean(document.querySelector('${WORKSPACE}'))`))) {
      assert(await clickButton("Management workspace"), "#105: Manage control missing")
      await waitFor("the workspace", `Boolean(document.querySelector('${WORKSPACE}'))`, 30)
    }
    await evaluate(
      `[...document.querySelectorAll('${WORKSPACE} [role="tab"]')].find((b) => b.textContent.startsWith('Staff'))?.click()`,
    )
    await frame()
    await waitFor("the janitor coverage", `Boolean(document.querySelector('${JANITORS}'))`, 30)
  }

  /** Runs the park at 4× for `minutes` park minutes. */
  const run = async (minutes) => {
    const start = await tick()
    assert(await clickButton("4×"), "#105: speed control missing")
    await waitFor(
      `${minutes} park minutes`,
      `JSON.parse(window.__zooDiagnostics.exportText()).session.clock.tick >= ${start + minutes}`,
      1800,
    )
    assert(await clickButton("Ⅱ"), "#105: pause control missing")
    await frame()
    return (await tick()) - start
  }

  /** Opens a worker in the roster editor and sets its shift with the editor's own selects. */
  const setShift = async (label, start, end) => {
    assert(await clickButton(`Manage ${label}`), `#105: no Manage control for ${label}`)
    await frame()
    const changed = await evaluate(`(() => {
      const editor = document.querySelector('${ROSTER} .staff-editor[aria-label="${label} shift"]')
      if (!editor) return false
      const setter = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set
      const [from, to] = editor.querySelectorAll('select')
      setter.call(from, '${start}')
      from.dispatchEvent(new Event('change', { bubbles: true }))
      setter.call(to, '${end}')
      to.dispatchEvent(new Event('change', { bubbles: true }))
      return true
    })()`)
    assert(changed, `#105: the shift editor for ${label} is missing`)
    await frame()
    assert(await clickButton("Set shift"), `#105: Set shift is not available for ${label}`)
    await waitFor(`${label}'s new shift`, `(document.querySelector('.message')?.textContent ?? '').includes('${label} now works')`, 30)
  }

  // --- Open the park through the real import ----------------------------------------------
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  const name = "staff-roster"
  const path = `${process.cwd()}/test-results/${name}.zoo-save.json`
  writeFileSync(path, readFileSync(FIXTURE, "utf8"))
  assert(await clickButton("Park menu"), "#105: park menu control missing")
  await waitFor("the park menu", `Boolean(document.querySelector('${MENU}'))`, 30)
  await evaluate(`[...document.querySelectorAll('${MENU} button')].find((b) => b.textContent.startsWith('Load park'))?.click()`)
  await sleep(150)
  const { root } = await cdp.send("DOM.getDocument", { depth: -1 })
  const { nodeId } = await cdp.send("DOM.querySelector", { nodeId: root.nodeId, selector: 'input[type="file"]' })
  assert(nodeId, "#105: the park file input is missing")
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
  assert(await clickButton("Ⅱ"), "#105: pause control missing")

  // --- Inadequate coverage: no janitor is on duty and cleanup work piles up ---------------
  await openStaffTab()
  const roles = await evaluate(
    `[...document.querySelectorAll('${WORKSPACE} table[aria-label="Staff"] tbody tr')].map((row) => row.textContent)`,
  )
  for (const role of ["Keeper #1", "Janitor #2", "Mechanic #3", "Janitor #4"]) {
    assert(roles.some((row) => row.startsWith(role)), `#105: the roster does not list ${role}`, roles)
  }
  assert((await janitors("onDuty")) === 0, "#105: a janitor is already on duty")
  const shortStart = await janitors("openWork")
  const shortElapsed = await run(WINDOW)
  await openStaffTab()
  const shortEnd = await janitors("openWork")
  assert(shortEnd >= shortStart && shortEnd > 0, "#105: no cleanup backlog built up without janitors on duty", { shortStart, shortEnd })
  const warning = await evaluate(`document.querySelector('${JANITORS} .staff-coverage-warning')?.textContent ?? ''`)
  assert(warning.startsWith("No janitor is on duty"), "#105: the coverage gap is not explained", warning)
  await screenshot("test-results/staff-shortage-desktop.png")

  // --- Correct it: janitor #2 moves to a day shift from the roster ------------------------
  await setShift("Janitor #2", 0, 1440)
  await openStaffTab()
  assert((await janitors("onDuty")) === 1, "#105: janitor #2 is not on duty after the shift change")
  const fixedElapsed = await run(WINDOW)
  await openStaffTab()
  const fixedEnd = await janitors("openWork")
  assert(fixedEnd < shortEnd, "#105: the day shift did not reduce the cleanup backlog", { shortEnd, fixedEnd })
  await screenshot("test-results/staff-recovered-desktop.png")

  // --- Phone: the roster and its editor work by touch -------------------------------------
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true })
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })
  await sleep(400)
  await openStaffTab()
  assert(await clickButton("Janitors ·"), "#105: the janitor role filter is missing")
  await frame()
  const filtered = await evaluate(
    `[...document.querySelectorAll('${WORKSPACE} table[aria-label="Staff"] tbody tr')].map((row) => row.textContent)`,
  )
  assert(filtered.length === 2 && filtered.every((row) => row.startsWith("Janitor")), "#105: the role filter shows other roles", filtered)
  await setShift("Janitor #4", 360, 1320)
  await openStaffTab()
  const fits = await evaluate(`(() => {
    const box = document.querySelector('${ROSTER} .staff-editor')?.getBoundingClientRect()
    return Boolean(box) && box.width > 0 && box.right <= window.innerWidth + 1
  })()`)
  assert(fits, "#105: the staff editor overflows the phone viewport")
  await screenshot("test-results/staff-phone.png")
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  console.log(
    `#105 staff-roster acceptance passed: with both janitors on nights ${shortEnd} cleanup jobs were open after ${shortElapsed} park minutes; after moving janitor #2 to a day shift ${fixedEnd} remained after ${fixedElapsed}; ${await message()}`,
  )
}
