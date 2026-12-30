# Zoo sounds

This is the CC0 sound set of [#1229](https://github.com/moritzbrantner/asset-tooling/issues/1229) for Zoo's soundscape ([zoo#121](https://github.com/moenarch-games/zoo/issues/121)). It replaces the generated tones in Zoo's cue catalog. It is built as a [sound bundle](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/sound-bundles.md), which describes the recipe, the processing and the output.

- **Build:** `bun kits/zoo-sounds.ts` writes `assets/kits/zoo-sounds`. The staging script copies the clips for the page.
- **Build:** `bun kits/zoo-sounds.ts`. The tar is about 1 MB.
- **Character:** quiet and gentle. Soft clicks and chimes for the player's actions, wood and earth thuds for construction, park birds for animals, footsteps for guests, and a bell rather than an alarm for alerts.
- **Rules:** the shared defaults with softer edges: a 2 ms fade-in, a 10 ms fade-out, and 80 ms where a clip is cut.

## Clips

The 12 cue kinds hold 20 clips. RMS is in dBFS before the cue's gain, which is in dB. Every clip peaks at about −3 dBFS. Only `alert.critical.1` reaches its cue's maximum and is cut.

| Cue kind | Clip | ms | RMS | Gain | Source (pack — file) |
| --- | --- | --- | --- | --- | --- |
| `ui.confirm` | `ui.confirm.1` | 176 | −19.7 | −8 | Interface Sounds — drop_002 |
| `ui.denied` | `ui.denied.1` | 332.5 | −12.1 | −15 | Interface Sounds — question_004 |
| `build.placed` | `build.placed.1` | 266.6 | −21.3 | −6 | Impact Sounds — impactWood_medium_000 + Impact Sounds — impactSoft_medium_000 (+45 ms) |
| `build.placed` | `build.placed.2` | 288.2 | −20.9 | −6 | Impact Sounds — impactWood_medium_001 + Impact Sounds — impactSoft_medium_001 (+45 ms) |
| `build.placed` | `build.placed.3` | 236.3 | −19.9 | −6 | Impact Sounds — impactWood_medium_003 + Impact Sounds — impactSoft_medium_002 (+45 ms) |
| `build.removed` | `build.removed.1` | 428 | −23.2 | −10 | Impact Sounds — impactPlank_medium_000 + Impact Sounds — footstep_grass_000 (+90 ms) |
| `build.removed` | `build.removed.2` | 397.2 | −24.5 | −10 | Impact Sounds — impactPlank_medium_004 + Impact Sounds — footstep_grass_002 (+90 ms) |
| `animal.activity` | `animal.activity.1` | 561.2 | −19.2 | −18 | Bird chirping sounds, 700–1300 ms |
| `animal.activity` | `animal.activity.2` | 645.3 | −19.5 | −18 | Bird chirping sounds, 1980–2650 ms |
| `animal.activity` | `animal.activity.3` | 246.4 | −15.8 | −18 | Quail Sound, 540–880 ms |
| `animal.new` | `animal.new.1` | 826.1 | −17.1 | −10 | Music Jingles — jingles_PIZZI16 + Bird chirping sounds, 700–1300 ms (+240 ms) |
| `animal.new` | `animal.new.2` | 610.7 | −16.6 | −10 | Music Jingles — jingles_PIZZI04 + Quail Sound, 540–880 ms (+280 ms) |
| `guest.arrival` | `guest.arrival.1` | 547.6 | −27.2 | −12 | Impact Sounds — footstep_concrete_000 + Impact Sounds — footstep_concrete_002 (+130 ms) + Impact Sounds — footstep_concrete_001 (+290 ms) + Impact Sounds — footstep_concrete_003 (+440 ms) |
| `guest.arrival` | `guest.arrival.2` | 579.9 | −28.3 | −12 | Impact Sounds — footstep_concrete_003 + Impact Sounds — footstep_concrete_001 (+180 ms) + Impact Sounds — footstep_concrete_000 (+310 ms) + Impact Sounds — footstep_concrete_002 (+470 ms) |
| `staff.work` | `staff.work.1` | 479 | −26.9 | −10 | RPG Audio — handleSmallLeather + RPG Audio — metalClick (+150 ms) |
| `staff.work` | `staff.work.2` | 292.8 | −22.2 | −10 | Impact Sounds — impactWood_light_000 + Impact Sounds — impactWood_light_002 (+180 ms) |
| `park.income` | `park.income.1` | 308.1 | −25.0 | −10 | RPG Audio — handleCoins2 |
| `park.milestone` | `park.milestone.1` | 908.9 | −17.1 | −9 | Music Jingles — jingles_STEEL10 |
| `alert.warning` | `alert.warning.1` | 572.9 | −23.9 | −6 | Impact Sounds — impactBell_heavy_003 |
| `alert.critical` | `alert.critical.1` | 1200 | −24.4 | −3 | Impact Sounds — impactBell_heavy_000 + Impact Sounds — impactBell_heavy_000 (+300 ms) |

The cue kinds, buses, priorities, cooldowns and voice limits are those of Zoo's `apps/web/src/zoo-audio.ts`. No cue is spatial, because Zoo doesn't place sounds yet. `animal.activity` picks its clip at random; the other cues use game-audio's round robin.

## Sources

Every source is CC0, free and needs no account. The members are stored in Git LFS under `assets/canonical/<catalog id>/`.

| Source file | Author | Licence evidence | Catalog id |
| --- | --- | --- | --- |
| Impact Sounds — footstep_concrete_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.footstep-concrete-000-ogg` |
| Impact Sounds — footstep_concrete_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.footstep-concrete-001-ogg` |
| Impact Sounds — footstep_concrete_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.footstep-concrete-002-ogg` |
| Impact Sounds — footstep_concrete_003 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.footstep-concrete-003-ogg` |
| Impact Sounds — footstep_grass_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.footstep-grass-000-ogg` |
| Impact Sounds — footstep_grass_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.footstep-grass-002-ogg` |
| Impact Sounds — impactBell_heavy_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-bell-heavy-000-ogg` |
| Impact Sounds — impactBell_heavy_003 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-bell-heavy-003-ogg` |
| Impact Sounds — impactPlank_medium_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-plank-medium-000-ogg` |
| Impact Sounds — impactPlank_medium_004 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-plank-medium-004-ogg` |
| Impact Sounds — impactSoft_medium_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-soft-medium-000-ogg` |
| Impact Sounds — impactSoft_medium_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-soft-medium-001-ogg` |
| Impact Sounds — impactSoft_medium_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-soft-medium-002-ogg` |
| Impact Sounds — impactWood_light_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-wood-light-000-ogg` |
| Impact Sounds — impactWood_light_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-wood-light-002-ogg` |
| Impact Sounds — impactWood_medium_000 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-wood-medium-000-ogg` |
| Impact Sounds — impactWood_medium_001 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-wood-medium-001-ogg` |
| Impact Sounds — impactWood_medium_003 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/impact-sounds) | `kenney.impact-sounds.impact-wood-medium-003-ogg` |
| Interface Sounds — drop_002 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/interface-sounds) | `kenney.interface-sounds.drop-002-ogg` |
| Interface Sounds — question_004 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/interface-sounds) | `kenney.interface-sounds.question-004-ogg` |
| Music Jingles — jingles_PIZZI04 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/music-jingles) | `kenney.music-jingles.jingles-pizzi04-ogg` |
| Music Jingles — jingles_PIZZI16 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/music-jingles) | `kenney.music-jingles.jingles-pizzi16-ogg` |
| Music Jingles — jingles_STEEL10 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/music-jingles) | `kenney.music-jingles.jingles-steel10-ogg` |
| RPG Audio — handleCoins2 | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/rpg-audio) | `kenney.rpg-audio.handle-coins2-ogg` |
| RPG Audio — handleSmallLeather | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/rpg-audio) | `kenney.rpg-audio.handle-small-leather-ogg` |
| RPG Audio — metalClick | Kenney (www.kenney.nl) | [CC0-1.0](https://kenney.nl/assets/rpg-audio) | `kenney.rpg-audio.metal-click-ogg` |
| Bird chirping sounds | syncopika | [CC0-1.0](https://opengameart.org/content/bird-chirping-sounds) | `opengameart.bird-chirping-wav` |
| Quail Sound (bobwhite quail) | AntumDeluge | [CC0-1.0](https://opengameart.org/content/quail-sound) | `opengameart.quail-sound-ogg` |

| Archive or file | SHA-256 |
| --- | --- |
| [Impact Sounds](https://kenney.nl/media/pages/assets/impact-sounds/87b4ddecda-1677589768/kenney_impact-sounds.zip) | `029d734af1582474edf3a694d1b0cebc97c1c152f2f39fa34d4c2bafc5de77f8` |
| [Interface Sounds](https://kenney.nl/media/pages/assets/interface-sounds/fa43c1dd4d-1677589452/kenney_interface-sounds.zip) | `f2193d072726d6758a5f7871b2dcc54dcce0d5c35c6f0a62f92549b327c81232` |
| [RPG Audio](https://kenney.nl/media/pages/assets/rpg-audio/8e99002d76-1677590336/kenney_rpg-audio.zip) | `6dbeaf8544da958d8f2adcb4a4a4b76c1ade34a05f8ab9edccd327da7375f38b` |
| [Music Jingles](https://kenney.nl/media/pages/assets/music-jingles/f37e530b9e-1677590399/kenney_music-jingles.zip) | `b729ba57959bd58793d2c5cafa348aaf2655d354f3da35ec4729e03ec77197b8` |
| [Bird chirping sounds](https://opengameart.org/sites/default/files/birdchirping071414.wav) | `bc6e28bd823b653b2abf3384d4147718603af6bcd98e26166345df71a61eeb08` |
| [Quail Sound (bobwhite quail)](https://opengameart.org/sites/default/files/quail_0.ogg) | `fcfdc2de7a929878d340efda876052fcef45d5c1d2b2373781311e3325c17b60` |

The quail recording is AntumDeluge's cleaned extract of a [Freesound recording](https://freesound.org/s/329371/) by PrincessGrace, which is also CC0. OpenGameArt's *Peacock Chirp* was not used, because it is credited to MediaCollege.com and its CC0 status couldn't be confirmed.

## Limits

- **Picked without listening.** The clips were chosen and checked by spectrogram, pitch, loudness and length, not by ear. To swap one, edit `zoo-sounds.ts` and listen to the `review/` WAVs.
- **No species voices.** Zoo plays one `animal.activity` cue for every species, so the clips are park birds that fit any habitat. Species calls would need a cue kind per species in Zoo.
- **No ambience beds.** Loopable crowd, birdsong and water beds and the music are in [`zoo-ambience`](zoo-ambience.md).
