// Opens a save fixture written by zoo-core's own tests through the real file import, and leaves it
// paused at 1440×900 with the park view ready. Shared by the browser proofs.

import { readFileSync, writeFileSync } from "node:fs"

const MENU = `[aria-label="Park menu"][role="dialog"]`

/**
 * @param context the proof context of capture-park-view-proof.mjs
 * @param options `name` of the library slot, `fixture` URL of the save, and `opened`, a page
 *   expression over the zoo-core snapshot `view` that is true once this park is the running one
 */
export async function openFixturePark(context, { name, fixture, opened }) {
  const { cdp, evaluate, assert, sleep, clickButton, frame } = context
  const waitFor = async (description, expression, attempts) => {
    for (let attempt = 0; attempt < attempts; attempt += 1) {
      if (await evaluate(expression)) return
      await sleep(100)
    }
    throw new Error(`${name}: timed out waiting for ${description}`)
  }
  await cdp.send("Emulation.clearDeviceMetricsOverride")
  await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: false })
  const path = `${process.cwd()}/test-results/${name}.zoo-save.json`
  writeFileSync(path, readFileSync(fixture, "utf8"))
  assert(await clickButton("Park menu"), `${name}: park menu control missing`)
  await waitFor("the park menu", `Boolean(document.querySelector('${MENU}'))`, 30)
  await evaluate(`[...document.querySelectorAll('${MENU} button')].find((b) => b.textContent.startsWith('Load park'))?.click()`)
  await sleep(150)
  const { root } = await cdp.send("DOM.getDocument", { depth: -1 })
  const { nodeId } = await cdp.send("DOM.querySelector", { nodeId: root.nodeId, selector: 'input[type="file"]' })
  assert(nodeId, `${name}: the park file input is missing`)
  await cdp.send("DOM.setFileInputFiles", { nodeId, files: [path] })
  await waitFor(
    "the import",
    `[...document.querySelectorAll('.library-slots > li')].some((item) => item.dataset.slot === ${JSON.stringify(name)})`,
    60,
  )
  // Load the imported slot (confirming the discard of the open park) until it is the park
  // zoo-core runs: a click made while the library is still re-rendering can be lost.
  const running = `(() => { const view = JSON.parse(window.__zooSimulation.snapshotJson() ?? 'null'); return view ? Boolean(${opened}) : false })()`
  for (let attempt = 0; attempt < 20 && !(await evaluate(running)); attempt += 1) {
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
  await waitFor("the park to run", running, 50)
  await waitFor("the renderer", `Boolean(window.__zooParkView?.ready && window.__zooParkView.camera())`, 200)
  assert(await clickButton("Ⅱ"), `${name}: pause control missing`)
  await frame()
}
