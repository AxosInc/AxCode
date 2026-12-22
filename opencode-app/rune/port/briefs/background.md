# background — the animated wall

Status: ported. Ran against the live service: the page draws the preview, Apply commits the wall, a
preset recolours it, Pause freezes it, and Picture turns it off and the window goes back to opaque.

## Reference

`packages/app/src/settings/background/background.tsx` (18 KB) — the page.
`packages/app/src/shell/background-animation.ts` (8.4 KB) — the settings model and the mount.
`packages/app/src/shell/background-renderer.ts` (15 KB) — WebGL 1: the `FLOW` pass over the picture and the
`PAINT` pass through the five stops, then `LIGHT_HEAD`/`LIGHT_TAIL` around one body per Light mode.
`packages/app/src/shell/light-modes.ts` (38 KB) — 53 modes in 6 groups, each with a palette and four knobs `z`.
Copied whole to `port/oracle/background/`.

## What Rune has

`crates/ambience/src/wall/mod.rs` — the 15 fields, the six presets, the 53 modes with their groups, palettes and
`z` knobs, the resolution/quality/rate tables, and `load_wall`/`save_wall` on `settings.v3` under `wall`.

`crates/ambience/src/wall/shaders.rs` — one WGSL prelude (`whash`, `wn`, `wstop`, `wramp`), the 12 distinct bodies
transcribed, and the tail that maps the result through the five stops over the darkest one. The 53 modes share
those 12 bodies: each group's modes differ by palette and `z`, as the reference has them. `brushed-light` maps to
the first body, so the built-in flow draws instead of nothing.

`crates/ambience/src/wall/mod.rs`'s `Wall` order matches the reference's `BackgroundSettings`, so a profile written
by Desktop opens with its own mode, colours, speed and pause.

`features/wall/` — the slot, `poll` (re-read the store on a half-second beat, advance the clock while unpaused,
cycle the presets every twelve seconds when asked), and `layer`, one full-window `ElementShader` at `.clock(true)`.

`apps/desktop/src/surfaces/wall.rs` — `WallHost for App`, `WallFeature`, and `translucent`.

`features/settings/src/pages/background.rs` — the page: kind chips, the live preview in the same shader, the mode
picker, the presets and five hex stop fields, the flow dials, seed and shuffle, pause, and the render selectors.

## The run

- The page opens on the profile's own wall — `brushed-light` with the Ember stops — and the wall is already painting
  behind the settings window.
- **Picture or video** with Apply takes the layer down: the window goes opaque at once, the kind chips move to
  Picture, the preview disappears and the panel says where the picture controls live. **Animations** with Apply brings
  the shader back on `brushed-light`.
- **Pause** with Apply is a real freeze: two shots two seconds apart differed in 0 of 5 300 sampled wall pixels.
- **Flow dials reach the pass.** With Pause on, raising Streaks from 0 to 2 in the profile and relaunching changed 10 776 of 12 000 sampled wall
  pixels; Shuffle (seed 332 → 757) together with Speed 1.0 → 1.3 changed 11 423. The seed rides the noise field,
  Streaks its amplitude, Softness its frequency, Detail its grain, Contrast and Bottom glow the ramp.
- **Preset cycling with the switch off holds.** Thirty-six seconds after launch the store still read
  `preset: "Ember", cycle: false` — nothing advanced.
- **Preset cycling with the switch on advances** and the page follows: the picker moved Original → Ember → the pale
  aurora preset while the wall and preview tracked it.
- 70 `settings.background.*` keys plus `settings.tab.background` in `en.json`; the rail entry sits between Ambience and
  Pets; the search table carries four new rows and the page's keywords.

## Deviations from the reference, recorded

- **No canvas and no web view.** The wall is a fragment pass over one element, so there is nothing to boot, focus
  or tear down, and no second Chromium surface.
- **`brushed-light` draws the first shader body, driven by the flow knobs.** The reference's flow pass samples
  `brushed-light.png` through a Catmull-Rom cell grid into a colour texture; Rune's element-shader uniform block
  carries floats, not samplers, so the body generates its own field. Streaks scale its noise, Softness its
  frequency, Detail its grain, Contrast and Bottom glow the ramp, and the seed shifts the whole field by a fixed
  vector, so Shuffle visibly redraws the wall. The other eleven bodies take the seed shift too.
- **Resolution, flow quality and frame cap are stored and shown but do not change the pass.** The element shader
  renders at the window's own size and Rune has no downscale for an element pass. The mode, palette, speed, pause
  and the clock all take effect.
- **The time is the wall's own.** The shader reads `t` from the eighth uniform rather than `u_rune.time`, so Pause
  is a real freeze and Speed scales the advance instead of jumping the phase. The page's preview sets the flag that
  follows `u_rune.time` instead, so it keeps moving while the wall is held.
- **The window has to step out of the way.** With the wall on, the shell's own fills give way: the window row is
  transparent, the panel surface keeps a 55 % tint of the theme so text stays legible, and
  `infinite::window_pal` fades the palette by the Appearance opacity as it does for a picture background.
- **The mode picker is flat.** Rune's Select has no groups, so each label carries its group
  (`Sculpted light · Pewter Orbits`).
- **Stop colours are six-digit hex fields, not colour wells.** Editing one switches the preset to `Custom`.
- **Picture or video is a pointer.** The picture itself, its fit, blur and opacity are the Appearance page's own
  controls; the Background page says so instead of duplicating them.
- **The page follows the store, the draft wins while it exists.** `draft` reads the store when nothing is
  pending, so a preset the cycler advanced — or a wall written by another window — lands on an open page without a
  reload. The first frame after a cold start can beat the settings store opening; that read is repeated every frame,
  so it corrects itself.
- **The dial's fill is floored at 2 px.** At the bottom of a range the fill child had no width at all; it now keeps a
  sliver so the row always paints something under the thumb.
- **Preset cycling does not ease.** It jumps at the twelve-second mark; the label's "easing across in eight" is
  the reference's CSS cross-fade, which an element pass has no second layer for yet.
