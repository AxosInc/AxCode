# pets renderer — the companions on the rail

Status: ported and run. On the composer rail above the prompt bar the chosen companions draw
at their skins, walk and rest, answer a press with a bubble (`i needed that.`), answer a double press
with a trick (`not again!`), and a drag carries one and throws it. The layer is the window wide and
anchored on the composer's own top edge; it hides while Settings is open.

## Reference

`packages/app/src/ambience/pets/` — `pets.tsx` (452 lines: the layer, the button per companion, the speech
bubble, the sparks, the four-item action ring), `machine.ts` (per-pet behaviour and the group pass),
`roster.ts` (the drawings), `pets.css` (the keyframes). Copied to `port/oracle/pets-renderer/`.

## Shape in Rune

- `crates/ambience/src/pets.rs` — `machine.ts` as pure functions: `Critter`, `Phase`, `Options`,
  `Event`, `transition`, `step`, `meet`, `create`, `rail`, `lift`, `dwell`, and the constants
  (`MAX_LIFT 130`, `GRAVITY 1100`, `MAX_DRIFT 1.1`, `MAX_THROW 900`, `RAIL_MARGIN 0.04`). The machine
  never draws its own randomness: `step` takes one `roll` per companion.
- `crates/ambience/src/roster.rs` — the ten drawings, their three colourways each, `pet`, `skin`,
  `cell_color`, and the three pose predicates. Shared by the settings page and this renderer, the way
  `roster.ts` is shared in the reference.
- `features/pets/src/draw.rs` — the grid as one compound `Shape` (a `rect` per cell) plus the face:
  round eyes, slits while resting, tall eyes while distressed, smaller eyes and a mouth while cheerful.
- `features/pets/src/say.rs` — the line rings (`HELLO`, `PETTED`, `TRICK`, `THROWN`, `LANDED`,
  `IDLE`), picked by the interaction counter, up for `SAY_SECONDS`.
- `features/pets/src/lib.rs` — the slot, a 60 Hz `poll` that steps the machine and writes one
  `Live<[f32;2]>` offset per companion, and `view` which mounts the layer at the composer's rim.
- `apps/desktop/src/surfaces/pets.rs` — `PETS` slot, `PetsHost for App`, the feature registration with
  `INGEST_LOCAL` schedule, and `layer` which reads `cx.window_layout("composer")`.
- Mounted as the last root child of `shell/view/mod.rs::app`, after the ambience effects layer.

## Interaction

- Click pets a companion (`Event::Pet` → `clicked`, 1.1 s) and puts a petted line up.
- Double click does a trick (`Event::Trick` → `celebrate`, 1.6 s).
- Drag picks it up: `Down` → `grab`, `Move` → `carry` with the rail position from the pointer and the
  lift from `-dy`, `Up` → `throw` with the flick folded into `vx`/`vy`. Gravity and the landing hop are
  the machine's.
- A running turn puts every companion into `working`; the end of the turn drops them back to `idle`.
- Calm Mode keeps them on the rim and stops the motion, which is what `.ambience-pets-calm` does.

## Deviations

- The face is drawn into the companion's shape instead of being a CSS overlay, because a Rune element has
  no pseudo-elements. Same position (42% down), same three expressions.
- `facing` is carried in the machine but not drawn: a Rune `Shape` has no horizontal mirror and the
  reference only uses it to flip the sprite. Noted here rather than faked.
- The four trick keyframes (spin, flip, wiggle, leap) collapse to one leap with a sideways wobble picked by
  the counter, because `Live` animates position and opacity, not rotation or scale.
- No sparks on a click, and no four-item action ring on right click: the ring's actions are pet, trick,
  mute and open settings, and the first two are already on the click and the double click. The ring is a
  context menu, so it belongs with the shell's menus, not with the layer.
- No sound: `muted` is read but the app has no pet audio to gate.
