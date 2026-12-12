# Ambience settings page

Surface: `packages/app/src/settings/ambience/ambience.tsx` (554 lines, plus `ambience.css`).
Target: `features/settings/src/pages/ambience.rs` on top of `crates/ambience`, which already holds the
contract, the scene document and the store.

## What the page shows

Five sections, in this order:

1. **Ambience** — `Visual ambience` switch (`Ambience::enabled`) and `Calm / Focus Mode` switch
   (`Ambience::calm`).
2. **Presets** — five chips, one per `PresetId`; the selected one is the stored `Ambience::preset`.
   A press writes the whole tuning (`apply_preset`).
3. **Particles** — seven mode chips (`PARTICLE_MODES`), then the dials `size` (0.5–6, 0.1),
   `density` (0–12, 0.2), `speed` (4–640, 2), `wind` (-320–320, 4), `buildup` (0–14, 1),
   `band` (60–380, 5), `gust` (0–200, 4), `cursor` (0–240, 4); the `Cursor force` chips
   (repel / attract); then the `Collapse on focus` and `Lightning` switches.
4. **Effects** — `Keystroke ripples`, `Generation glow`, `Completion bursts` switches; the
   dials `glass` (0–1, 0.05), `blur` (0–40, 1), `accent` (0–1, 0.05); `Reset effects` and
   `Reset weather`, both a single chip that writes the defaults.
5. **Scene** — the `Edit scene` switch, the scene preset chips, one row per layer (title `Layer`,
   description `Layer <id>`, an opacity dial and Remove), one row per prop (title `Prop`,
   description `Prop <id>`, Remove), the snap chips (`SNAP` 4/8/16/32), the five HUD chips,
   the chips `Add starfield`, `Add colour wash`, `Add prop`, `Clear scene`, then
   `Export JSON`, `Import JSON`, `Reset scene`.

The dials are the range input and its readout in the reference; in Rune they are a slider row with
the value printed at the rounded hundredth, the same shape the Infinite window's pool bench uses.

## Data path

`opencode_ambience::load()` on page entry, every edit applied to the in-memory copy and written with
`opencode_ambience::save(&ambience)`. The store is `settings.v3` → `ambience` in
`opencode.global.dat`, the same section Desktop writes, so a profile crosses both ways.

Scene edits go through `scene::add_layer`, `add_prop`, `remove_layer`, `remove_prop`,
`update_layer`, and are stored with `Ambience::set_scene`. The page's add chips come from
`store::stars_layer`, `wash_layer`, `glyph_prop`.

Export writes the `export_scene` text through the settings host's file dialog path if one exists;
otherwise it copies the text to the clipboard and says so. Import reads a JSON file chosen through the
same host. Both are in the page's own state as `importing` / `failed`.

Scene presets are not in `crates/ambience` yet; the page ships the two the reference offers
(`SCENE_PRESETS` in `scene/scene.tsx`: midnight, frost) as a small local table built from the same
`Layer`/`Prop` shapes, so the scene section is complete without touching the crate.

## Writes

Only the ambience section of `settings.v3`. No server traffic, no jobs: the page is pure local state,
so `SettingsJob` is not involved and the page never touches `SettingsHost::spawn_job`.

## Deviations

- The reference's file input becomes the host's file picker; where the host has none, export copies
  and import reads a path typed into the page. Recorded here rather than invented silently.
- The reference's live preview is the ambience renderer, which is the next surface. This page is the
  bench; nothing here draws weather.

## States

- disabled: `Visual ambience` off leaves every other control editable (the reference does the same).
- calm: a badge in the reference header; the switch is the whole surface here.
- empty scene: no layer rows, no prop rows, and `Clear scene` does nothing.
- import failed: `That file is not a scene document. Your current scene is unchanged.` under the
  scene chips.

## Strings

`settings.tab.ambience`, `settings.ambience.*` for everything above (description, section titles,
every title/description/action, the preset names, the mode names, the cursor modes, the HUD names,
the scene chips and the two import lines). They come from `packages/app/src/runtime/i18n/en.ts`
verbatim; `settings.ambience.calm.badge`, `schema` and the reference's toast lines are not used
because there is no header badge or toast in this build.

## Verification

`cargo check -p opencode-feature-settings`, then the release-thin build, then the app: Settings →
Ambience renders all five sections; pressing a preset moves the dials and the selected chip; a dial
writes and survives a reopen; `Reset effects` restores glass/blur/accent; `Add starfield` adds a
layer row whose Remove drops it; `Export JSON` produces a scene document.
