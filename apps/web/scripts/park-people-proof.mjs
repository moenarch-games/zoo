// Browser acceptance for the park's people (assets/people/toy-people.pin.json): every guest and
// worker zoo-core has is on screen as a toy person of its kind, near its own tile; people walk
// while zoo-core has them on the way and stand and look once they watch; a tap on a figure opens
// that guest. Called by capture-park-view-proof.mjs against the production preview.

import { openFixturePark } from "./open-fixture-park.mjs"

const FIXTURE = new URL("../../../crates/zoo-core/tests/fixtures/visitor-park.json", import.meta.url)
const GAIT = /^(Walk|Jog|Run)/
/** The figures trail zoo-core by a tile or two; more would show guests in the wrong place. */
const FARTHEST = 4

export async function runParkPeopleAcceptance(context) {
  const { cdp, evaluate, assert, sleep, screenshot, clickButton, frame } = context
  await openFixturePark(context, {
    name: "park-people",
    fixture: FIXTURE,
    opened: "view.concessions.length === 4 && view.guests.length === 4",
  })
  const park = () =>
    evaluate(`(() => {
      const view = JSON.parse(window.__zooSimulation.snapshotJson())
      const depot = view.animal_care_depot
      return {
        guests: view.guests.map(({ id, x, y, state }) => ({ id, x, y, state })),
        staff: ["keepers", "janitors", "mechanics"].flatMap((role) =>
          depot[role].map(({ id, activity }) => ({ key: role.slice(0, -1) + ":" + id, activity }))),
        shown: window.__zooParkView.people().shown,
      }
    })()`)

  const opened = await park()
  for (const { key, activity } of opened.staff) {
    const figure = opened.shown[key]
    assert(figure, `${key} has no figure`)
    assert(figure.cast.startsWith(key.split(":")[0]), `${key} is drawn as ${figure.cast}`)
    assert(figure.hidden === (activity === "at_depot"), `${key} is ${activity}, hidden: ${figure.hidden}`)
  }

  // Let the park run until somebody walks and somebody has settled down to watch.
  assert(await clickButton("1×"), "speed control missing")
  let walked = false
  let watcher = null
  for (let attempt = 0; attempt < 400 && !(walked && watcher); attempt += 1) {
    await sleep(100)
    const now = await park()
    for (const guest of now.guests) {
      const figure = now.shown[`guest:${guest.id}`]
      assert(figure, `guest ${guest.id} has no figure`)
      assert(figure.cast.startsWith("visitor-"), `guest ${guest.id} is drawn as ${figure.cast}`)
      const away = Math.hypot(figure.x - guest.x - 0.5, figure.z - guest.y - 0.5)
      assert(guest.state === "arriving" || away < FARTHEST, `guest ${guest.id} is shown ${away} tiles away`)
      walked ||= GAIT.test(figure.clip) && figure.speed > 0
      if (guest.state === "viewing" && !GAIT.test(figure.clip) && figure.speed === 0) {
        watcher = guest.id
      }
    }
  }
  assert(await clickButton("Ⅱ"), "pause control missing")
  assert(walked, "nobody walked")
  assert(watcher !== null, "nobody stood and watched")
  await frame()

  const point = await evaluate(`(() => {
    const { x, z } = window.__zooParkView.people().shown["guest:${watcher}"]
    return window.__zooParkView.projectWorld([x, 0.27, z])
  })()`)
  assert(point?.visible, "the watching guest is out of view")
  for (const [type, buttons] of [["mouseMoved", 0], ["mousePressed", 1], ["mouseReleased", 0]]) {
    await cdp.send("Input.dispatchMouseEvent", {
      type,
      x: point.x,
      y: point.y,
      button: type === "mouseMoved" ? "none" : "left",
      buttons,
      clickCount: type === "mouseMoved" ? 0 : 1,
    })
  }
  await frame()
  const title = await evaluate(`document.querySelector('.side-panel .window-title span')?.textContent ?? ''`)
  assert(/^Guest #/.test(title), `a tap on a guest opened “${title}”`)
  await screenshot("test-results/park-people-desktop.png")
  console.log("park people: every guest and worker has a figure; walking, watching and picking verified")
}
