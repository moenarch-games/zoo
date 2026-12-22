# First-minute living-habitat acceptance — #140

Authority: issue #140, the product experience in [`docs/zoo-product-experience.md`](../zoo-product-experience.md), and the watch/follow interaction of #141. The journey lives in `apps/web/scripts/living-habitat-proof.mjs`. It runs inside the existing Chromium/CDP browser dogfood (`capture-park-view-proof.mjs`) against the production build, so it shares that harness, its real input and the Verify workflow. There is no second harness, no mocked WASM and no script-issued simulation command.

## Run it

```sh
make web
cd apps/web
bun run preview -- --host 127.0.0.1 --port 4173 &
ZOO_PROOF=living-habitat bun scripts/capture-park-view-proof.mjs   # this journey alone
bun scripts/capture-park-view-proof.mjs                            # the whole dogfood, as CI runs it
```

The expectations are read from `crates/zoo-core/scenarios/living-starter.json`, the authored Riverside zoo, and never from the page.

## Automated functional assertions

Desktop (1440 × 900) with the mouse and keyboard:

1. **Opening.** New park → Riverside zoo starts the authored scenario (its id and seed in zoo-core's snapshot). The untouched camera opens on the scenario's opening focus, which is also its first objective. The compact objective checklist lists the scenario's objectives with zoo-core's next objective. Every animal is one of the scenario's stocked individuals, with a stable ID, a name and an activity. The exhibits are rendered. The animals are the pinned `zoo-animals` characters; the journey fails on the fallback figures. Animals and arriving guests are on the uncovered canvas in the opening frame.
2. **Guests view.** While the park runs, a guest reaches zoo-core's `viewing` state at an exhibit.
3. **Watch an individual.** A real click on one animal that stands clear of the others (a walking one when possible) watches it. The compact label shows zoo-core's name and activity, no inspector opens, and the camera settles close on it.
4. **Camera only.** A full orbit keeps following, and the authoritative save document is unchanged.
5. **Real activity.** Unpaused, the same individual's zoo-core activity changes while the camera follows it. Paused again, the label shows that individual's current activity and the camera is still on it.
6. **Release and navigate.** Escape ends follow. A drag pans, the wheel zooms, and Home returns to the whole park.

Phone (390 × 844, touch): the same opening checks, then a tap watches a clear animal, the touch-sized stop control ends follow, and the park is unchanged.

## Evidence

- Frames: `living-opening-desktop.png`, `living-watch-desktop.png`, `living-opening-phone.png`, `living-watch-phone.png`, and `living-failure.png` when the journey fails.
- `living-habitat-report.json` contains the scenario identity, the git revision, the preview URL, timed steps, every automated assertion with its result, the observed guest viewers, the watched animal's activities and presented clip, and the frames.

Verify uploads all of these with the visual proof artifact.

## Owner visual signoff

Automation checks function, not taste. The report's `ownerVisualSignoff.status` is always `pending`. Only the owner, looking at the frames, judges whether:

- the opening reads as a miniature living zoo rather than a placeholder or an asset viewer;
- the animals read as recognizable, appealing cartoon characters;
- the exhibits read as themed habitats with guests around them;
- the watched animal is easy to recognize and its label does not cover it.

A green run is functional acceptance only. It is not a visual approval and not the #142 Pages product gate.
