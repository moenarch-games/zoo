# Zoo HUD skin

Icons, frames and colours for Zoo's HUD ([#1296](https://github.com/moritzbrantner/asset-tooling/issues/1296)), for [zoo#198](https://github.com/moenarch-games/zoo/issues/198) and [zoo#222](https://github.com/moenarch-games/zoo/issues/222): 59 icons, 7 frames and a set of colour tokens. The style is A, painted toy, which the owner picked on 2026-12-24 from the [candidates](../review/zoo-hud-icon-styles/README.md).

- **Files:** the icons are the SVGs in `assets/icons/zoo-hud/`, which the page uses as they are, so nothing is built. The frames in its folder `frames/` are drawn and not used yet.
- **Build:** `bun scripts/build-icon-kit.ts --set assets/icon-sets/zoo-hud --frames assets/frame-sets/zoo-hud --out target/kits/zoo-hud`. It needs no Blender, FFmpeg or GPU.
- **Files:** those of every [icon kit](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/icon-kits.md#output) and [frame kit](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/frame-kits.md#output). A web client should fetch the SVGs, PNGs or one atlas. The tar also holds every sprite's raw pixels and is about 15 MB.
- **Provenance:** original vector artwork. No third-party artwork was used or traced.


This is the published game at 390 × 844. On the right, a script swapped in the icons and frames for the top bar and toolbar. Zoo itself doesn't use the skin yet.

## Icons


The part of an id after the dot is Zoo's own key, so a client can build the id: `facility.${offer.key}`, `object.${object.key}`, `surface.${surface.key}`, `decoration.${piece.key}`, `species.${offer.asset_ref}`, `alert.${alert.severity}`, and `tool.${tool}` for the `Tool` values that aren't facilities. Four ids are not `Tool` values: `tool.height` is the habitat brush's height mode, `tool.plan` the plan toggle, and `tool.undo` and `tool.redo` the history buttons. The keys are those of Zoo's `content/catalog.json` and `game-types.ts` on 2026-12-24.

Each icon has its own outline, so none depends on colour alone. The three alert levels are an octagon, a triangle and a speech bubble.

| Id | Label | Group |
| --- | --- | --- |
| `tool.select` | Inspect | Build tools |
| `tool.path` | Path | Build tools |
| `tool.habitat` | Draw habitat | Build tools |
| `tool.gate` | Service gate | Build tools |
| `tool.reshape` | Reshape fence | Build tools |
| `tool.zone` | Zones | Build tools |
| `tool.land` | Land | Build tools |
| `tool.decorate` | Decorate | Build tools |
| `tool.terrain` | Terrain | Build tools |
| `tool.height` | Height | Build tools |
| `tool.plan` | Plan | Build tools |
| `tool.bulldoze` | Demolish | Build tools |
| `tool.undo` | Undo | Build tools |
| `tool.redo` | Redo | Build tools |
| `facility.food` | Food stand | Facilities |
| `facility.drink` | Drink stand | Facilities |
| `facility.toilet` | Toilets | Facilities |
| `facility.bench` | Bench | Facilities |
| `facility.bin` | Litter bin | Facilities |
| `facility.water_pump` | Water pump | Facilities |
| `facility.climate_plant` | Climate plant | Facilities |
| `facility.sign` | Education sign | Facilities |
| `object.basic_shelter` | Basic shelter | Habitat objects and surfaces |
| `object.large_shelter` | Large shelter | Habitat objects and surfaces |
| `object.log_pile` | Log pile | Habitat objects and surfaces |
| `object.play_boulder` | Play boulder | Habitat objects and surfaces |
| `surface.grass` | Grass | Habitat objects and surfaces |
| `surface.sand` | Sand | Habitat objects and surfaces |
| `surface.shallow_water` | Shallow water | Habitat objects and surfaces |
| `surface.deep_water` | Deep water | Habitat objects and surfaces |
| `decoration.tree_round` | Round tree | Decorations |
| `decoration.tree_pine` | Pine tree | Decorations |
| `decoration.tree_acacia` | Acacia tree | Decorations |
| `decoration.bush_round` | Berry bush | Decorations |
| `decoration.grass_tuft` | Grass tuft | Decorations |
| `decoration.rock_round` | Rock | Decorations |
| `decoration.rock_boulder` | Boulder | Decorations |
| `decoration.entrance_arch` | Entrance arch | Decorations |
| `decoration.plaza_wall` | Plaza wall | Decorations |
| `decoration.plaza_corner` | Plaza corner | Decorations |
| `decoration.ticket_front` | Ticket front | Decorations |
| `decoration.kiosk_front` | Kiosk front | Decorations |
| `decoration.topiary_tub` | Topiary tub | Decorations |
| `decoration.flower_trough` | Flower trough | Decorations |
| `decoration.signpost` | Signpost | Decorations |
| `species.capybara` | Capybara | Animals |
| `species.flamingo` | Flamingo | Animals |
| `species.zebra` | Zebra | Animals |
| `species.giraffe` | Giraffe | Animals |
| `species.elephant` | Elephant | Animals |
| `species.penguin` | Penguin | Animals |
| `species.tiger` | Tiger | Animals |
| `stat.cash` | Cash | Top bar and alerts |
| `stat.guests` | Guests | Top bar and alerts |
| `stat.rating` | Rating | Top bar and alerts |
| `stat.day` | Day | Top bar and alerts |
| `alert.critical` | Critical | Top bar and alerts |
| `alert.warning` | Warning | Top bar and alerts |
| `alert.notice` | Notice | Top bar and alerts |

Not in the set: the entrance and the animal-care depot, which the toolbar doesn't offer, and the top bar's buttons (sound, menu, speed, overlays).

## Frames


| Frame | Use |
| --- | --- |
| `panel` | Windows, cards and drawers: a wooden frame with leaves on two corners around cream paper |
| `bar` | Top bar and toolbar: a thin wooden frame around dark green |
| `button`, `button-selected`, `button-pressed` | Buttons. Dim a disabled button and brighten a hovered one with CSS. |
| `tab`, `tab-selected` | Tabs inside a panel. The selected one has no bottom line and has the panel's paper colour, so it joins the content below. |

[Using a frame](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/frame-kits.md#using-a-frame) has the CSS. A tool button with a 32 px icon and a label needs about 56 px of height in its frame. Zoo's phone buttons are 48 px today.

## Colour tokens

`zoo-hud.tokens.json` names the colours as `@moritzbrantner/ui` theme tokens. They come from Zoo's present HUD, with some values darkened so text stays readable. The `--sidebar-*` tokens are the dark green bars. Every text colour has a contrast of at least 4.5:1 on its own background, and the status and severity colours have it on `--card` and `--background` too, except `--warning`, which is a fill for dark text. There is one scheme, with no dark variant.

In a phone-width mock with tabs, a panel and all the toolbar's tools:


## Changing the skin

Edit an SVG in `assets/icons/zoo-hud/`, or add one with a line in its `icon-set.json`, or in `frames/frame-set.json` for a frame. `HudIcon.tsx` shows an icon by its id.
