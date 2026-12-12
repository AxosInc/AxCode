# scene — layers, props and HUD

Status: recording. The document and the editor were already in the port; this surface adds the renderer that
paints them behind the window.

## Reference

`packages/app/src/ambience/scene/layers.ts` (8.3 KB) — the document: a stack of layers, the decorative props, the
HUD widget names and the snap grid, with every mutator returning a new document.
`packages/app/src/ambience/scene/scene.tsx` (8.3 KB) — `SceneBackground`: the painted layers with a pointer
parallax, the props over them, the HUD row on top, and the two preset documents.
`packages/app/src/ambience/scene/scene.css` (3.9 KB) — the fills, the star field, the prop glyph and handle, the HUD
chips.
`packages/app/src/ambience/contract.ts` (11 KB) — the kinds, the limits and the widget names.
Copied whole to `port/oracle/scene/`.

## What Rune has

`crates/ambience/src/scene.rs` — `Layer`, `Prop`, `SceneDoc`, `normalize`, `add_*`, `remove_*`, `update_*`,
`move_layer`, `snap_position`, `export_scene`/`import_scene`, `painted`, and `hud_widgets`. The document is stored as
the exported JSON under the ambience section, so a scene written by Desktop opens as itself.

`crates/ambience/src/contract.rs` — the layer kinds, the prop kinds, the snap steps, the opacity and depth limits, and
the five HUD widgets.

`features/settings/src/pages/ambience.rs` — the editor: the edit switch, the Midnight and Frost presets, one row per
layer with its opacity and a remove button, one row per prop, the add-stars / add-wash / add-prop / clear chips, the
snap chips, the HUD chips, export and import.

`features/ambience/src/scene.rs` — the renderer, new here: painted layers back to front at their own opacity, blur and
parallax depth; the gradient layers as a vertical ramp through their stops; the particle layers as a generated star
sheet; the scene layers through the wall's first shader body; the props as their glyph; the HUD as chips in the
bottom corner.

`apps/desktop/src/surfaces/scene.rs` — reads the stored scene, feeds the renderer the window size, the two theme
colours and the pointer shift, and reports whether anything is painted so the shell lets it show through.

## The run

A Midnight-shaped document — the sky gradient, a star layer at depth 0.6, a snowflake prop at 0.22 / 0.30, and the
cost and tokens widgets — written into the ambience section and launched:

- The sky ramp painted behind the window, the star sheet over it, and the window stepped out of the way: the sidebar
  and the root row went transparent while the settings panel kept its tint, so the title and rows stayed legible.
- The snowflake landed at 22 % across and 30 % down.
- The HUD drew two chips in the bottom-left corner, "Cost —" and "Tokens —".
- **The parallax moved.** Two pointer positions, 1 500 px apart, differed in 472 sampled star pixels while the
  depth-0 sky stayed put.
- **Clearing the document gave the background back.** An empty scene on the next launch painted no scene layer at all
  and the wall behind it showed through, window still stepped aside.

The document the profile already held — one particle layer at depth 0.3 — is what the app opens on.

## Deviations from the reference, recorded

- **No pointer drag on the props.** The reference drags, resizes and snaps them while the scene editor is on; Rune's
  editor adds props at the centre and edits the document. The positions it stores are honoured.
- **Rotation is stored, not drawn.** Rune has no element rotation.
- **Image, GIF and video layers paint their gradient, if they have one.** Rune's editor only authors gradient and
  particle layers, so nothing it writes needs a media source; a hand-imported document with one keeps its place and
  opacity but draws no picture.
- **The HUD reads "—".** Cost and token readouts come from the app in the reference; Rune's renderer has no live
  figure yet, so each widget draws its label and the reference's own empty marker.
