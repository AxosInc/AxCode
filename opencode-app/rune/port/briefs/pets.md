# pets — the roster page

Status: ported and run. From Settings → Pets on build 21 against the local service: the roster drew
ten cards with three swatches each; a card press toggled its companion and moved the count (`2 / 6` →
`3 / 6`); a swatch press recoloured that card's drawing and left the roster alone; the store kept
`"skins":{"snowman":"midnight"}`. Six general rows and the speed dial drew; the Roaming switch wrote
`roaming: false` through to the store.

Two things the run taught, both now in the code: a card toggles on its glyph or its name, never on the
card container (Rune hands the press to the container and the swatch never sees it), and a swatch needs
`focus_default` as well as `hit()` — a bare 16 px filled element with only `hit()` draws but never
becomes a press target.

## Reference

`packages/app/src/settings/pets/` — `pets.tsx` (222 lines), `machine.ts` (39), `pets.css` (37), plus
`packages/app/src/ambience/pets/roster.ts` (the drawings the page renders) and
`packages/app/src/ambience/contract.ts` (`PET_IDS`, `PET_LIMIT {0,6}`, `PET_SPEED_LIMIT [0.25,3]`,
`DEFAULT_PETS`, `toggleChosen`). Copied to `port/oracle/pets-settings/`.

## Page, in the order it lists them

Header: `settings.tab.pets` title, `settings.pets.description` subtitle.

**General** (`settings.pets.section.general`)
1. Enabled switch — `settings.pets.enabled.title` / `.description`.
2. Count readout — `settings.pets.count.title` / `.description`, value `chosen.length / 6`.
3. Speed dial — `settings.pets.speed.title` / `.description`, range 0.25..3 step 0.25, readout `{speed}×`.
4. Roaming switch.
5. Reactions switch.
6. Muted switch.
7. Reset — `settings.pets.reset.title` / `.description`, `settings.pets.reset.action` chip writing `DEFAULT_PETS`.

**Roster** (`settings.pets.section.roster`)
- When six are chosen: `settings.pets.full` line above the grid.
- Ten cards in `PET_IDS` order: the pixel glyph drawn from `roster.ts` at 2× the pet's width, the name,
  and one swatch per skin (three each) tinted `body` with an `accent` border.
- A card click toggles the pet through `toggleChosen`; a full roster leaves the unpicked cards focusable
  but click-blocked at 0.45 opacity. A swatch click picks that skin without toggling the card.
- Hovering or focusing a card starts its `clicked` preview for `DWELL.clicked`; a 100 ms tick ages it out.

## Writes

`settings.pets.set(patch)` and `settings.pets.setSkin(id, skinId)` — both land in the `pets` section of
`settings.v3` in `opencode.global.dat`. Rune writes it with `opencode_ambience::save_pets`.

## Shape in Rune

- `crates/ambience/src/roster.rs`: `PetSkin`, `Pet`, `PETS`, `pet(id)`, `skin(id, skin_id)`,
  `cell_color(cell, skin)`, and the three state predicates, ported from `roster.ts`. The renderer and the
  page share it, the way `roster.ts` is shared in the reference.
- `features/settings/src/pages/pets.rs`: `Page::Pets`, local `PetsTuning` state seeded from
  `opencode_ambience::load_pets()`, every edit written back through `save_pets`.
- Glyph: one `Shape` per card, three rect lists (body, belly, accent) built once per skin choice.

## Deviations

- The preview tick is dropped: the page's glyphs are static `Shape` drawings and the `clicked` pose is the
  renderer's job, not the page's. The card still marks the chosen pet and still writes the skin.
