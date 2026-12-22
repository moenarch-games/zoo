// #114 browser acceptance: in the optional "Neglected corner zoo" challenge the player makes a
// research choice, completes it through play and uses the capability it unlocks.
//
// Called by capture-park-view-proof.mjs against the same production preview and real headless
// Chromium. The player:
//   1. starts the recovery challenge from the park menu's New park picker; the education sign is
//      not in the build tools, and Manage › Research lists three branches with available first
//      projects and a locked follow-up that names its prerequisite;
//   2. chooses Visitor education over the other first projects; it is paid once and shows as
//      researching, and the others say that a project is running;
//   3. runs the park at 4× until zoo-core completes the project;
//   4. builds an education sign, now in the build tools, beside the path by real canvas picking.
// An ordinary starting park shows no Research tab at all.

import { startPickedScenario } from "./park-library-proof.mjs"

const MENU = `[aria-label="Park menu"][role="dialog"]`
const WORKSPACE = `section[aria-label="Management workspace"]`
const PANEL = `${WORKSPACE} .research-panel`
const SIGN = { x: 11, y: 7 }

export async function runResearchAcceptance(context) {
  const { cdp, evaluate, assert, sleep, screenshot, clickButton, frame, tile, mouse, key } = context
  const waitFor = async (description, expression, attempts = 150) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    const state = await evaluate(`({
      message: document.querySelector('.message')?.textContent ?? null,
      panel: document.querySelector('${PANEL}')?.textContent ?? null,
    })`)
    throw new Error(`#114 acceptance timed out waiting for ${description}: ${JSON.stringify(state)}`)
  }
  const message = () => evaluate(`document.querySelector('.message')?.textContent ?? ''`)
  const openTab = async (name) => {
    if (!(await evaluate(`Boolean(document.querySelector('${WORKSPACE}'))`))) {
      assert(await clickButton("Management workspace"), "#114: Manage control missing")
      await waitFor("the workspace", `Boolean(document.querySelector('${WORKSPACE}'))`, 30)
    }
    const found = await evaluate(`(() => {
      const tab = [...document.querySelectorAll('${WORKSPACE} [role="tab"]')].find((b) => b.textContent.startsWith(${JSON.stringify(name)}))
      tab?.click()
      return Boolean(tab)
    })()`)
    await frame()
    return found
  }
  const closeWorkspace = async () => {
    await evaluate(`document.querySelector('${WORKSPACE} .window-title button')?.click()`)
    await frame()
  }
  const startFromMenu = async (id) => {
    assert(await clickButton("Park menu"), "#114: park menu control missing")
    await waitFor("the park menu", `Boolean(document.querySelector('${MENU}'))`, 30)
    await evaluate(`[...document.querySelectorAll('${MENU} button')].find((b) => b.textContent === 'New park')?.click()`)
    await sleep(100)
    assert(await startPickedScenario(context, id), `#114: could not pick ${id}`)
    await sleep(150)
    await evaluate(`[...document.querySelectorAll('${MENU} button')].find((b) => b.textContent === 'Discard changes')?.click()`)
    await waitFor(`${id} renderer`, `Boolean(window.__zooParkView?.ready && window.__zooParkView.camera())`, 200)
  }
  const projects = () =>
    evaluate(`Object.fromEntries([...document.querySelectorAll('${PANEL} .research-row')].map((row) => [row.dataset.project, {
      status: row.dataset.status,
      reason: row.querySelector('.research-reason')?.textContent ?? null,
    }]))`)
  const signTool = () =>
    evaluate(`[...document.querySelectorAll('button')].some((b) => (b.getAttribute('aria-label') ?? b.textContent ?? '').includes('Education sign ·'))`)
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

  // An ordinary park has no research.
  await startFromMenu("first-zoo")
  assert(await clickButton("Ⅱ"), "#114: pause control missing")
  assert(!(await openTab("Research")), "#114: an ordinary park shows a Research tab")
  await closeWorkspace()

  // --- 1. The challenge starts with locked content and a research tree --------------------------
  await startFromMenu("recovery")
  assert(await clickButton("Ⅱ"), "#114: pause control missing")
  assert(!(await signTool()), "#114: the education sign is buildable before research")
  assert(await openTab("Research"), "#114: the challenge has no Research tab")
  await waitFor("the research panel", `Boolean(document.querySelector('${PANEL}'))`, 30)
  const start = await projects()
  for (const first of ["savanna-husbandry", "visitor-education", "water-engineering"]) {
    assert(start[first]?.status === "available", `#114: ${first} is not available`, start)
  }
  assert(
    start["tall-browsers"]?.status === "locked" && start["tall-browsers"].reason === "Needs Savanna husbandry",
    "#114: the follow-up does not say what it needs",
    start,
  )
  await screenshot("test-results/research-start-desktop.png")

  // --- 2. Choose Visitor education ----------------------------------------------------------------
  const commandsBefore = await evaluate(`JSON.parse(window.__zooDiagnostics.exportText()).session.commands.length`)
  assert(
    await evaluate(`(() => {
      const row = document.querySelector('${PANEL} .research-row[data-project="visitor-education"]')
      const button = [...(row?.querySelectorAll('button') ?? [])].find((b) => b.textContent.startsWith('Research for'))
      if (!button || button.disabled) return false
      button.click()
      return true
    })()`),
    "#114: Visitor education cannot be chosen",
  )
  await waitFor("the running project", `document.querySelector('${PANEL}')?.dataset.active === 'visitor-education'`, 30)
  assert(/Researching Visitor education/.test(await message()), "#114: starting research was not confirmed", await message())
  const chosen = await projects()
  assert(chosen["visitor-education"].status === "researching", "#114: the choice is not researching", chosen)
  assert(
    /being researched/.test(chosen["savanna-husbandry"].reason ?? ""),
    "#114: the other projects do not say one is running",
    chosen,
  )
  const session = JSON.parse(await evaluate(`window.__zooDiagnostics.exportText()`)).session
  const command = session.commands.at(-1)
  assert(
    session.commands.length === commandsBefore + 1 && command.kind === "start_research" && command.result.ok,
    "#114: the choice was not one recorded zoo-core command",
    command,
  )

  // --- 3. Play until zoo-core completes it --------------------------------------------------------
  await closeWorkspace()
  assert(await clickButton("4×"), "#114: 4× speed control missing")
  await openTab("Research")
  await waitFor(
    "the completed project",
    `document.querySelector('${PANEL} .research-row[data-project="visitor-education"]')?.dataset.status === 'completed'`,
    900,
  )
  assert(await clickButton("Ⅱ"), "#114: pause control missing")
  await screenshot("test-results/research-complete-desktop.png")
  await closeWorkspace()

  // --- 4. Use the capability: build an education sign -------------------------------------------
  assert(await signTool(), "#114: the education sign is not buildable after research")
  assert(await clickButton("Education sign ·"), "#114: the sign tool is missing")
  await key("Home")
  await settleCamera()
  const point = await tile(SIGN.x, SIGN.y)
  assert(point.visible, "#114: the sign plot is off screen", point)
  await mouse("mouseMoved", point)
  await mouse("mousePressed", point, { button: "left", buttons: 1, clickCount: 1 })
  await mouse("mouseReleased", point, { button: "left", buttons: 0, clickCount: 1 })
  await frame()
  assert(/Education sign #\d+ built/.test(await message()), "#114: the sign was not built", await message())
  await key("Escape")
  await screenshot("test-results/research-sign-desktop.png")
  console.log(
    "#114 research acceptance passed: an ordinary park had no research; in the recovery challenge Visitor education was chosen over two other first projects, completed through play at 4×, and the unlocked education sign was built by canvas picking",
  )
}
