# Zoo ambience

Looping ambience beds and background music for Zoo ([#1292](https://github.com/moritzbrantner/asset-tooling/issues/1292), [zoo#121](https://github.com/moenarch-games/zoo/issues/121)), from CC0 recordings. They play under the one-shots of [`zoo-sounds`](zoo-sounds.md). It is built as a [sound bundle](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/sound-bundles.md) of looping cues.

- **Build:** `bun kits/zoo-ambience.ts` writes `assets/kits/zoo-ambience`. The staging script copies the clips for the page.
- **Build:** `bun kits/zoo-ambience.ts`.
- **Playback:** game-audio `b16dc0e` or later, the first with looping cues and the ambience and music buses. Start a cue with `trigger`, and end it with `stop_key`: it fades out over 1.5 s (beds) or 2 s (music).

## Loops

Each cue has one clip, and game-audio repeats the whole clip, so the loop frames are the first frame and the end. RMS is in dBFS before the cue's gain, which is in dB. Every clip peaks at about −3 dBFS.

| Cue kind | Bus | Seconds | Loop frames | Crossfade | RMS | Gain | Sounds like | Source |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `ambience.visitors` | ambience | 22.0 | 0–485,097 | 1 s | −18.6 | −21 | distant voices and children at a zoo | Zoo with lots of people, 23–47 s + Zoo exterior with many children, 6–30 s (×1/2) |
| `ambience.birdsong` | ambience | 29.5 | 0–650,476 | 1 s | −25.3 | −15 | songbirds over a light breeze in the trees | Ambient Bird Sounds + Autumn Forest, 45–75.7 s (×1/3) |
| `ambience.pond` | ambience | 16.0 | 0–352,803 | 1 s | −21.3 | −19 | small waterfall into a pond | Zoo pond, 4–22 s |
| `music.kalimba` | music | 46.8 | 0–1,032,587 | 6 ms | −21.1 | −13 | light, playful kalimba | Short kalimba loop, whole |
| `music.guitar` | music | 64.0 | 0–1,410,911 | 6 ms | −18.8 | −15 | slow, warm guitar | A Small Fire Will Do, whole |

- **Seamless.** The audio after a loop's end is faded out over its start, so the last frame runs on into the first as it does in the recording. The cuts are at rising zero crossings. See [Looping cues](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/sound-bundles.md#looping-cues). The descriptor records the loop frames, the cut and the crossfade of each clip.
- **Music timing.** Both tracks were published as loops. The crossfade uses up their last few milliseconds, so a repeat comes 8 ms (kalimba) or 13 ms (guitar) early.
- **Mix.** With their gains, the beds sit near −40 dBFS RMS and the music near −34, under the `zoo-sounds` cues. The visitors bed layers two crowds so no conversation stands out.

## Format and size budget

The clips are mono PCM-16 WAV at 22.05 kHz.

- **Mono.** game-audio's loops play stereo too, but stereo doubles the size. Longer loops were worth more than width here, because a short loop is heard repeating.
- **22.05 kHz.** At least 99% of every loop's energy is below 9.2 kHz, and this rate keeps everything up to 11 kHz.
- **WAV.** The [`audio-wav-v1`](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/asset-bundles.md#audio-wav-profile) package holds only WAV, and a WAV loop is exact to the frame, with no encoder padding at the seam.

| Part | Budget | Now |
| --- | --- | --- |
| A bed | 1.4 MB | 0.71–1.30 MB |
| A music loop | 3 MB | 2.07 and 2.82 MB |
| The packed tar | 8 MB | 7.89 MB |

The hydrated test fails over budget. The bundle is nearly full: a new loop needs a compressed audio package or has to replace one.

## Sources

Every source is CC0 and free, and none needs an account. They are stored in Git LFS under `assets/canonical/<catalog id>/`.

| Source file | Author | Licence evidence | Catalog id |
| --- | --- | --- | --- |
| Zoo with lots of people | Garuda1982 | [CC0-1.0](https://freesound.org/people/Garuda1982/sounds/573241/) | `freesound.573241-ogg` |
| Zoo exterior with many children, Albuquerque BioPark | drewhalasz | [CC0-1.0](https://freesound.org/people/drewhalasz/sounds/434313/) | `freesound.434313-ogg` |
| Zoo pond with a small waterfall and flamingos | ValentinPetiteau | [CC0-1.0](https://freesound.org/people/ValentinPetiteau/sounds/563545/) | `freesound.563545-ogg` |
| Ambient Bird Sounds | isaiah658 | [CC0-1.0](https://opengameart.org/content/ambient-bird-sounds) | `opengameart.ambient-bird-sounds-ogg` |
| AustralWaves — Autumn Forest, Morasko | yorgen | [CC0-1.0](https://opengameart.org/content/cc0-nature-rain-water-ambiences-11-long-field-recordings-%C2%B7-52-min) | `opengameart.australwaves-ambience.08-autumn-forest-morasko-mp3` |
| Short kalimba loop | extenz | [CC0-1.0](https://opengameart.org/content/short-kalimba-loop) | `opengameart.short-kalimba-loop-ogg` |
| A Small Fire Will Do (Calming Loop) | Cal McEachern (Trex0n) | [CC0-1.0](https://opengameart.org/content/a-small-fire-will-do-calming-loop) | `opengameart.a-small-fire-will-do-wav` |

| Archive or file | SHA-256 |
| --- | --- |
| [Zoo with lots of people](https://cdn.freesound.org/previews/573/573241_2061858-hq.ogg) | `76ba8c123201f407268035485205ae47538e50b72764c71106d038e9bb0ed3cb` |
| [Zoo exterior with many children, Albuquerque BioPark](https://cdn.freesound.org/previews/434/434313_138-hq.ogg) | `6ec827d49cdf54fc8db4160dc84abf34d59704418c2b61664b844a9d22a17f26` |
| [Zoo pond with a small waterfall and flamingos](https://cdn.freesound.org/previews/563/563545_10443988-hq.ogg) | `819c5020133670891fa73db776e2e13497229a7f032e6336db566cb9390e4abe` |
| [Ambient Bird Sounds](https://opengameart.org/sites/default/files/birds-isaiah658.ogg) | `359e4e3f9da9d75aac64cede511c7e3ef8b461f9d9f8c230f8f80e44c4b3e35f` |
| [CC0 Nature, Rain & Water Ambiences (AustralWaves)](https://opengameart.org/sites/default/files/australwaves_cc0_ambience_pack.zip) | `0c68fff106689aa62317f1428361564ebc54b32284d07465e76947d5c8a9985d` |
| [Short kalimba loop](https://opengameart.org/sites/default/files/Kalimba.ogg) | `aecf078cbbdbb5d0a069c6ca7242557aedae26c3f4e2cf9e48ff089d1c442a92` |
| [A Small Fire Will Do (Calming Loop)](https://opengameart.org/sites/default/files/a_small_fire_will_do.wav) | `1cb42057e724224d6047f651b95598f5c094caaaba47f6430dd5d540c09c4414` |

**Freesound.** Kenney has no ambience, and OpenGameArt's only CC0 crowd is a shouting one, so the two crowds and the pond come from Freesound. Its originals need an account, so these are the site's public high-quality previews, which don't, and which have the recording's own CC0 licence.

## Limits

- **Picked without listening.** The loops were chosen and checked by spectrogram, level and the samples at the loop point, not by ear. Speech recognition found no intelligible speech in the beds. To swap one, edit `zoo-ambience.ts` and listen to the `review/` WAVs.
- **No evening bed.** The birds are daytime birds. Zoo would need a cricket bed for the night.
