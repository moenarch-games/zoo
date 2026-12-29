# Park content catalog

`crates/zoo-core/content/catalog.json` is the canonical content source. It carries no version number: the strict typed definition is its schema and the session `content_digest` its identity ([merge-safe format identities](../decisions/merge-safe-format-identities.md)).
Rust validates it for native and WASM parks. Vite serves and bundles this same
source at `content/catalog.json`; the browser fetches it and calls
`ZooGame.from_content_json` before creating a live park. A failed load displays
its validation error and creates no fallback park. `content_json` exports the
owned, validated definitions. Reset retains that park's catalog.

Species keys and facility keys are content identities, separate from runtime
entity IDs and localized labels. Species purchase, appeal, social and space rules
and stand construction and reference sale prices (a new stand's starting price and
what guests judge its price against, #106) are consumed from the immutable per-park
bundle, as are each species' per-animal and each stand's hourly upkeep. The
`balance` section holds the park-wide numbers: the starting admission price (the
player sets it in play, #106), path and habitat
construction, habitat care actions, feed batches, maintenance repairs, staff hire
costs and hourly wages, and per-habitat upkeep. Every money
field is validated with its field path (for example
`balance/staff/keeper/hourly_wage_cents`). Content of another shape (such as an
older catalog embedded in a save) fails with the offending field path; save
migrations rewrite embedded catalogs when the shape changes (schema 6 adds fences,
schema 8 drops the catalog's old version number, schema 9 adds habitat
environment prices, furnishings and species requirements), and saves keep the
catalog they were made with.

Mixed-species habitats (#108) are opt-in content. `species_compatibility` lists authored
pairs: two distinct known species keys, a `compatible` verdict and the player-facing
`reason` (unique per unordered pair). A pair without an entry is unsupported, so a habitat
keeps one species unless a profile pairs every two of its residents as compatible. The
built-in catalog pairs giraffes with zebras and refuses elephants with zebras; these are
simplified game profiles, not veterinary guidance. Save schema 17 gives older embedded
catalogs the built-in pairs whose species they define.

Every species declares a `behavior` profile (#107): `wander`, `rest`, `enrichment` and
`social` choice weights (each `0..=10`, wander or rest non-zero), a `social_spacing` of
`1..=3` tiles and `hunger_per_hour`/`thirst_per_hour` gains on the 0–100 need scale
(multiples of 4 in `4..=40`). They shape each animal's autonomous routine; the built-in
values are authored game simplifications (capybaras laze and play, flamingos keep on the
move together and ignore enrichment, elephants eat and drink most). Save schema 25 gives older
embedded catalogs and owned resident copies the built-in profile of each species key.

Every species also declares a `lifecycle` (#110), in in-game days, each `1..=365`:
`baby_days` and `juvenile_days` before an animal is an adult, `adult_days` before it is a
senior, `gestation_days` a female carries a baby and `rest_days` she rests after a birth. They
are explicit game-design parameters, not biological claims (built-in: capybara 3/5/40/4/6,
flamingo 2/4/40/3/6, zebra 3/6/45/5/8, giraffe 4/7/50/6/10, elephant 5/9/60/8/12, penguin
2/4/35/3/5, tiger 3/7/55/5/12). Save schema 26 gives older embedded catalogs and owned resident copies the
built-in lifecycle of each species key.

Food and drink stands (#102) each declare a `stand` service model, which no other facility
may have: `service_minutes` one vendor needs per sale (`1..=10`), the `queue_capacity` of
guests who may wait at the counter (`1..=12`), `max_vendors` windows (`1..=4`), the
`stock_capacity` of portions a full stand holds (`1..=200`) and the `stock_unit_cost_cents`
one delivered portion costs. `balance/staff/vendor/hourly_wage_cents` is what each posted
vendor costs per hour; vendors are posted at a stand rather than hired, so they have no hire
cost. Save schema 13 gives older embedded catalogs, and every built stand's definition, the
built-in model of its service and the vendor wage.

Guest-comfort facilities (#101) use the services `toilet`, `bench` and `bin` (looks
`toilet_block`, `bench` and `litter_bin`, which the park view composes itself like the
stands). Every facility declares a `capacity`: toilet cubicles or bench seats a guest can
hold at once, or the litter a bin takes before a janitor must empty it, `1..=32`; stands
and the fixed landmarks declare 0. Comfort facilities are free to use (`price_cents` 0)
and pay their `hourly_upkeep_cents` like stands. Save schema 12 adds `capacity: 0` to older
embedded catalogs and gives them the built-in toilets, bench and bin.

`fences` (#95) lists the fence types a habitat can be enclosed with: key, label,
`material` (`wood` or `steel`, the supported looks), `height_cm` (1..=1000), and
per-segment build price and hourly upkeep. The first entry is the default for
every new habitat; the built-in catalog ships a 120 cm wooden rail and a 250 cm
steel mesh. Each species declares `minimum_fence_height_cm`; a habitat whose
fence is lower cannot adopt it, and the minimum must not exceed the tallest fence
type. A habitat owns a copy of its fence type, like its species definition.
Rebuilding a whole fence as another type charges that type's full per-segment
price, refunds nothing and is one undoable construction transaction; it cannot
drop below the resident species' minimum.

Decorations (#100) are optional content: `decorations` lists purely decorative
scenery a player may place, each with a stable lowercase key, a label, a `theme`,
the asset-tooling `zoo-scenery` piece it draws as (`asset`), a build price and
`functional: "none"`, the only accepted role. A decoration never satisfies or
blocks a welfare, guest, staff or routing rule. Decorations stand beside paths;
only a piece with `spans_path: true`, the entrance arch, is open to walk through
and may also stand over a path or a service gate's access tile (#252). The
built-in catalog ships two themes at small prices (one to ten dollars):
`natural_savanna` with seven pieces and `visitor_plaza` with eight (arch, plaza
wall and corner, ticket and kiosk fronts, topiary tub, flower trough, signpost).
A catalog without `decorations` offers none. The plaza's bench, bin and education
sign are `facilities`, because guests use them; a decoration may not name their
models. Save schema 33 adds the plaza pieces to older embedded catalogs that
offer decorations.

Habitat design (#97) is content too. `balance/habitat_environment` prices one
tile painted grass, sand, shallow water or deep water and one elevation step
raised or lowered. `habitat_objects` lists the one-tile shelters and enrichment
items a habitat can be furnished with: key, label, `role` (`shelter` or
`enrichment`), build price and how many animals one serves (1..=12); at least one
of each role must exist, and the first shelter is what *Add basic shelter* places.
Each species declares a `habitat` block: its preferred land `ground_cover` with
the share of usable land it should cover, the shallow and deep water tiles it
needs, and whether every animal needs a place in a shelter and a share of
enrichment. These are authored game simplifications, not veterinary claims.
Presentation references resolve against `assets/3d/catalog.json` and the existing
stand presentation profiles; a species' `asset_ref` must name a piece of the pinned
asset-tooling `zoo-animals` release (`assets/animals/zoo-animals.pin.json`), which the
park view stages and draws (#112). Adding a species therefore adds its piece to the pin
(#138 added the tiger). Fixed entrance and care-depot entries describe
the existing fixed facilities; they are not constructable concession services.
Unlock references currently support the existing available state only.

Malformed field types retain their typed Serde field paths via the
`serde_path_to_error` adapter; the existing typed definitions remain the sole
schema authority. Document bytes are bounded before parsing, with no parallel
raw catalog tree.

Supported loading budgets are 256 KiB per document, 128 entries in each group,
and 256 UTF-8 bytes per text field. Keys use lowercase ASCII letters, digits and
underscores. Unknown fields, duplicate IDs, unsupported versions/services,
dangling references and footprints other than the existing 1x1 fail closed.
These are implementation support bounds, not new gameplay balance decisions.

Cents fit the exact JavaScript integer domain (9007199254740991). Each economic
transaction checks cash and ledger additions before committing. Daily aggregate
income/expenses each fit half that domain so two-day profit differences remain
exact too. Failed construction/adoption transactions preserve cash and ledger;
failed sale/admission arithmetic does not award service or admission. Hourly
upkeep commits its four categories atomically. Stand lifetime revenue and sales
counts are checked before a sale. No counters wrap or saturate financial credits.
Species rule products use the existing park tile count and twelve-animal habitat
capacity to bound a conservative whole-park appeal sum in u32. Ordinary accepted
numeric rules and public command/tick outcomes remain unchanged.

This prerequisite does not implement scenario selection, persistence, recurring
care rules, unlock progression or the living-habitat product experience.
