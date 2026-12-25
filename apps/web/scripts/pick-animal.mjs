// Picks an animal in the 3D park at the place where it is drawn. Shared by the browser proofs.

/**
 * Waits until animal `id` stands still on screen, then clicks it.
 *
 * `animalPoint` answers from the last drawn frame, but the park view resolves a click against
 * the frame drawn when the click arrives. Right after a park is loaded or paused a newer frame
 * is still due: it brings the new park, its camera and the animals' paused places, and software
 * rendering can take several hundred milliseconds to draw it. A point read before that frame
 * and clicked after it lands on the ground. The park must be paused: a walking animal never
 * stands still.
 */
export async function pickDrawnAnimal({ evaluate, assert, mouse }, issue, id) {
  // The view draws in requestAnimationFrame, so a point that is the same over three callbacks
  // after the first two was read from a frame drawn after this call.
  const { first, point, frames } = await evaluate(`new Promise((resolve) => {
    const read = () => window.__zooParkView?.animalPoint(${id}) ?? null
    const first = read()
    let last = null
    let same = 0
    let frames = 0
    const check = () => {
      frames += 1
      const point = read()
      const still = point && last && Math.hypot(point.x - last.x, point.y - last.y) < 0.5
      same = frames > 2 && still ? same + 1 : 0
      last = point
      if (same >= 3 || frames >= 120) resolve({ first, point: same >= 3 ? point : null, frames })
      else requestAnimationFrame(check)
    }
    requestAnimationFrame(check)
  })`)
  assert(point, `${issue}: animal #${id} does not come to rest on screen`, { first, frames })
  assert(point.visible, `${issue}: animal #${id} is not on screen`, point)
  const moved = first ? `${Math.hypot(point.x - first.x, point.y - first.y).toFixed(1)} px` : "from nowhere"
  console.log(`${issue} animal #${id} was drawn at rest after ${frames} frames; it moved ${moved} since the first read`)
  await mouse("mouseMoved", point)
  await mouse("mousePressed", point, { button: "left", buttons: 1, clickCount: 1 })
  await mouse("mouseReleased", point, { button: "left", buttons: 0, clickCount: 1 })
}
