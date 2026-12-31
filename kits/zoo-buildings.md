# Zoo buildings

Zoo's entrance, stalls, staff buildings, plants, litter, repair signs and habitat furniture, for [Zoo](https://github.com/moenarch-games/zoo) to use in place of the boxes it drew in code: the kit `zoo-buildings`. The pieces are one family with the [toy zoo scenery](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/zoo-scenery.md): the recipe [`zoo_buildings.py`](recipes/zoo_buildings.py) declares [`zoo_scenery.py`](recipes/zoo_scenery.py) as its Python input and uses its shapes, materials and palette. They are original work, without imported meshes or textures.


```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/zoo-buildings.ts
```

- **Package:** self-contained GLBs in the `static-glb-png-v1` profile, for 3d-lab's `three-d-renderer/static-glb`. The tar is about 570 kB.
- **Files:** `zoo-buildings.tar`, `zoo-buildings.descriptor.json` (triangles, sizes and each piece's own facts), `lineage.json` and `export.ref.json`. A Zoo pin names a piece `<kind>-<variant>`.
- **Frame:** metres, one Zoo tile is 1 m, +Y up, front +Z, the origin at the middle of the footprint on the ground.
- **Scale:** made for people 0.51 m tall ([toy people](https://github.com/moenarch-games/kit-characters/blob/main/kits/toy-people.md) at 0.32). Doors are 0.51 m or higher, counters 0.37 to 0.39 m, the bench's seat 0.14 m.

## Pieces

| Key / variant | What | Triangles | W × D × H (m) |
| --- | --- | --- | --- |
| `gate.mesh` / `entrance` | two towers and the ZOO board with a giraffe over it, readable from both sides; guests walk through along Z | 1852 | 2.04 × 0.55 × 2.10 |
| `booth.mesh` / `ticket` | ticket booth with a golden ticket on its roof | 346 | 0.76 × 0.73 × 1.12 |
| `depot.mesh` / `care` | the animal-care barn with a paw over its door | 676 | 0.98 × 0.89 × 1.30 |
| `crate.mesh` / `feed` | one crate of feed, to stack beside the depot | 180 | 0.16 × 0.12 × 0.12 |
| `stall.mesh` / `food` | snack stall: an open hatch, room for a seller inside, a burger on the roof | 1436 | 0.86 × 0.81 × 1.25 |
| `stall.mesh` / `drink` | lemonade stand: a round counter, room for a seller in the middle, a cup on its parasol | 1196 | 0.98 × 0.98 × 1.56 |
| `toilets.mesh` / `park` | two doors with a figure over each | 656 | 0.94 × 0.76 × 1.16 |
| `board.mesh` / `closed` | a no-entry plank to hang over a counter or a door that is closed; it hangs about `piece.hangs` | 88 | 0.40 × 0.05 × 0.17 |
| `plant.mesh` / `water` | water tank and pump | 1100 | 0.84 × 0.72 × 1.00 |
| `plant.mesh` / `climate` | climate cabinet with a fan | 918 | 0.84 × 0.76 × 0.71 |
| `sign.mesh` / `repair` | folding caution sign and a cone, for the ground in front of something broken | 482 | 0.45 × 0.18 × 0.33 |
| `marker.mesh` / `waiting` | a round spanner badge to float over something broken: nobody comes yet | 352 | 0.40 × 0.09 × 0.40 |
| `marker.mesh` / `assigned` | the same when a mechanic is on the way | 352 | 0.40 × 0.09 × 0.40 |
| `litter.mesh` / `peel` | banana peel and a paper ball | 205 | 0.29 × 0.23 × 0.09 |
| `litter.mesh` / `cup` | cup, straw and napkin | 135 | 0.22 × 0.23 × 0.08 |
| `litter.mesh` / `can` | can and crisp packet | 157 | 0.24 × 0.18 × 0.07 |
| `shelter.mesh` / `basic` | thatched shelter, open to the front | 390 | 0.88 × 0.74 × 0.85 |
| `shelter.mesh` / `large` | the same, larger | 390 | 1.01 × 1.02 × 1.13 |
| `play.mesh` / `logs` | logs to climb | 594 | 0.75 × 0.53 × 0.27 |
| `play.mesh` / `boulder` | boulder and a ball | 398 | 0.84 × 0.63 × 0.39 |
| `trough.mesh` / `full` | water trough | 112 | 0.54 × 0.23 × 0.14 |
| `trough.mesh` / `low` | the same with little, murky water | 112 | 0.54 × 0.23 × 0.14 |
| `bench.mesh` / `family` | park bench at the size of Zoo's people | 228 | 0.70 × 0.25 × 0.29 |

Every piece keeps to its tile, but for the gate: its towers stand on the edges of the neighbouring tiles, and people pass 0.98 m wide between them (`piece.opening`). The towers fill the edge from 0.49 to 0.99 m beside the opening, so a park wall ends one tile corner earlier.

A piece shows no state of its own. The game picks `trough/low` or `trough/full` and `marker/waiting` or `marker/assigned`, hangs `board/closed`, and may darken a piece's colours while it is out of order. `piece.seller` of a stall is where a seller stands, `piece.lamp` of a plant is a free place for a status lamp (x, height, depth towards the front).

## Change it

A piece is a function in `zoo_buildings.py` and an entry of `BUILDERS`, and of `ZOO_BUILDINGS` in [`kits/zoo-buildings.ts`](zoo-buildings.ts). `test/zoo-buildings.test.ts` checks that a piece stands on the ground, fits its tile and the people, stays light and builds to the same bytes twice.
