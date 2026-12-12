# ambience-renderer — the weather above the composer and the tactile layer on it

Status: ported. Ran against a local service: storm mode over the composer, rings at the caret on
keystrokes, the pile collapsing on focus, and both the band and the rings gone under Calm Mode.

## What the reference does

`packages/app/src/ambience/`

- `particles.tsx` — a band `weather.band` points tall anchored to the top edge of the composer.
  `particleCount = area / 1000 * density` grains, each a radial-gradient sprite for snow/stars or a
  linear-gradient streak for rain/drizzle/storm. Falling modes wrap from the bottom edge to a random
  x at the top; starry modes (stars, mixed, fog) sit in the atmosphere and twinkle. Sway is a sine
  on the grain's own phase. Wind is `tuning.wind + field.gust`. `cursorForce` pushes or pulls each
  grain inside `tuning.cursor` points of the caret with a squared falloff. The pile on the rim is a
  wavy polygon whose height is `field.pile`, drawn at `buildup` height and offset by the difference.
  Lightning is a full-band flash at `field.flash`.
- `weather.ts` — pure `Field { pile, gust, flash, collapse }` and `step()`: pile moves toward
  `buildup` at `accumulation`, shrinks `COLLAPSE_RATE = 3` times faster, a collapse empties it for
  `COLLAPSE_SECONDS = 0.45`; gust is kicked by keystrokes at `gust * 0.25` per key and decays at 4/s;
  a strike needs `lightning`, a generation running longer than `LIGHTNING_AFTER = 4` s, and a roll
  under `0.04 * dt * 60`; flash decays at 3/s. Focusing the composer or typing collapses the pile
  when `collapseOnFocus` is set.
- `effects.tsx` + `effects.css` — a ring at the caret per keystroke (18px, scale 0.35 to 1.9,
  620ms), a slow accent ring while a generation runs (2.6s ease, opacity
  `0.25 + accent * 0.55`), a burst on completion (700ms, ring grows from 3px to 14px spread), and a
  glass tint of `accentColor * glass * 0.12` with `blur` points of backdrop blur.

## What this port does

`crates/ambience/src/weather.rs` is `weather.ts` with the randomness lifted into
`FrameInput::roll`: same constants, same order, pure functions.

`features/ambience/`

- `rng.rs` — xorshift32, seeded in the slot, so a frame is reproducible and no `rand` dependency
  enters the tree.
- `grain.rs` — `Grain { x, y, vx, vy, radius, alpha, phase }`, seeded to
  `min(particle_count(density, width, band, PARTICLE_CAP = 520), …)`, stepped with sway, wind,
  `cursor_force` and the bottom wrap.
- `effects.rs` — `Effects { ripples, burst, glow: Live<f32>, rev }`; `step()` ages ripples, fires the
  burst on the falling edge of `busy`, and pulses the working ring through a `Live<f32>` so a long
  turn costs no view pass. `overlay()` draws the glass tint, the working ring, the burst and the
  rings, all in window points.
- `band.rs` — the band: one radial-gradient sprite per grain positioned by a `Live<[f32; 2]>` offset,
  rain as a linear-gradient streak, stars with a `Live<f32>` twinkle opacity, fog as a full-band
  wash, the pile as a 48-segment `Shape` polygon at the bottom edge driven by one `Live<[f32; 2]>`,
  and the flash as a full-band overlay driven by one `Live<f32>`.
- `lib.rs` — `Weather` slot, `poll` (60Hz, re-reads the stored tuning once a second, steps physics,
  drives the live offsets, asks the next frame) and `view`/`effects_layer`.

`apps/desktop/src/surfaces/ambience.rs` registers the slot and the schedule, owns the `AmbienceHost`
impl, mounts the band above the composer in `shell/view/composer.rs::composer_dock`, and mounts the
tactile layer at the root of `shell/view/mod.rs::app` so rings are not clipped by the dock.

Geometry comes from the shell, not from a second layout: the root pass reads
`cx.window_layout("composer")` and `cx.caret("composer")` into a thread-local that the frame loop
and the overlay both read.

## Deviations

- Ripples fade in place rather than scaling from 0.35 to 1.9: Rune's `Live` animates position,
  opacity, colour and shader parameters, not size, and re-running the root view for 620ms per key
  is more expensive than the ring is worth. Diameter is fixed at the 1.9 scale end.
- `blur` has no port. Rune has no backdrop filter; the glass dial still tints (`glass * accent *
  0.12`) and the blur value is stored and clamped but not drawn.
- The band is drawn as a sibling above the composer under the dock's padding, not as an absolutely
  positioned overlay on the timeline: same 140-point band, same anchor, no scroll coupling.
- The pile is one `Shape` polygon with a fixed 48-segment crest, not a per-grain accumulation.
- No cursor force from the pointer inside the composer: the caret is the only attractor the
  reference uses and `cursor_force` takes it. Pointer-following is not in the reference either.
- The working ring was not seen live: the local service left the turn at "Waiting to send…", so no
  generation was ever running. It shares the layer and the live-opacity path the keystroke rings
  and the band's flash use, both of which were seen.
