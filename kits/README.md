# The models

What Zoo shows from Blender is made here, and only Zoo uses it.

| Kit | What it is | Built by |
| --- | --- | --- |
| [`zoo-animals`](zoo-animals.md) | the animals as rigid characters with their movements | `zoo-animals.ts` |
| [`zoo-buildings`](zoo-buildings.md) | entrance, stalls, staff buildings, plants, litter, habitat furniture | `zoo-buildings.ts` |
| [`zoo-effects`](zoo-effects.md) | flipbooks of dust, leaves and splashes | `zoo-effects.ts` |
| [`zoo-sounds`](zoo-sounds.md) | the sounds of tools, birds and alerts | `zoo-sounds.ts` |
| [`zoo-ambience`](zoo-ambience.md) | the looping beds and the music | `zoo-ambience.ts` |

The recipes are in `recipes/`, the finished models in `../assets/kits/<name>`. Nobody needs Blender to build or play the game.

## Changing a model

[asset-tooling](https://github.com/moritzbrantner/asset-tooling) is the tool: a checkout beside this repository, with `bun install` done, Blender (`mise run setup:blender` there) and KTX-Software's `ktx`.

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/zoo-buildings.ts
```

That builds in `target/kits/zoo-buildings`, checks what the kit may cost, and writes `assets/kits/zoo-buildings`. Commit the recipe and the models together. Files there are named by their contents, so a changed piece adds only itself. Do not commit pictures of the models.

`ASSET_TOOLING_BLENDER=<blender> bun test --timeout 120000 kits/test/<name>.test.ts` builds a kit and checks it. CI does not run it.

`zoo-effects`, `zoo-sounds` and `zoo-ambience` need no Blender. The sounds are made from CC0 recordings in asset-tooling's catalogue (`git lfs install --local`, then `git lfs pull` there). The HUD's icons are SVG files in `assets/icons/zoo-hud` and need no build ([how they are drawn](zoo-hud.md)).

What the page takes of a kit is listed in `assets/<folder>/<kit>.kit.json`; `bun run assets` in `apps/web/` stages it.

`zoo_scenery.py` is a copy of the recipe of the scenery kit. The scenery, the guests and staff, the animals' gaits and the ground materials are not here: other games use them too, or are meant to, so they are releases. `assets/kits/<release>.pin.json` names the build of each that Zoo uses, and `scripts/fetch-kits.sh` downloads it into `target/kits/`; `bun run assets` runs that first.
