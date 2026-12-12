# Animated backgrounds — native pass or a second Chromium surface

Status: decision, taken before any code.

## What the reference is

`packages/app/src/shell/background-animation.ts` (257 lines) is the settings model and the mount:
one `<canvas>` pinned `position: fixed; inset: 0; z-index: -1`, a `requestAnimationFrame` loop, and
`localStorage` key `opencode.infinite.background.animation` under 15 fields (`mode`, `preset`,
`colors[5]`, `cycle`, `seed`, `resolution`, `quality`, `fps`, `speed`, `intensity`, `soft`, `detail`,
`contrast`, `glow`, `paused`).

`packages/app/src/shell/background-renderer.ts` (15 KB) is WebGL 1: a full-screen quad, a `FLOW` pass that
samples `assets/backgrounds/brushed-light.png` through a Catmull-Rom cell grid into a small colour
texture, and a `PAINT` pass that maps that texture through the five stops with contrast.

`packages/app/src/shell/light-modes.ts` (38 KB) is the Light collection: a palette and one GLSL fragment
**body** per mode, wrapped by the same head and tail. The body computes colour from `time`, the stops and
the five knobs; the wrapper contributes the stops, `contrast`, `glow`, `time` and `resolution`.

`packages/app/src/settings/background/background.tsx` (18 KB) is the page: mode picker, preset list,
five colour rows, the dials, the resolution/quality/fps selectors, pause, and a live preview canvas of
its own that reads the draft settings while the applied wall keeps its own.

## What Rune has

`rune::el::shader` — `ElementShader::new(ShaderSpec)`, a WGSL source and entry point, `ShaderUniforms`
with `MAX_SHADER_UNIFORM_FLOATS = 64`, `.uniform_f32 / vec2 / vec4 / color / bytes`, the `live_*`
variants for values that move, and `.clock(true)` for a time uniform. That is a per-element fragment
pass with a real clock: the same shape the reference's canvas has, one layer down, with no canvas and no
web view.

## Decision

**Native pass. No Chromium surface for the wall.**

- The wall is a single `el()` pinned to the window at the back, `.shader(ElementShader::new(spec).clock(true).uniform_*…)`.
  Its colour stops go in as `live_color` so a settings change paints without a view pass, exactly the way
  the reference's `read()` is sampled per frame.
- The settings model becomes `crates/ambience/src/wall.rs`: the 15 fields, `presets` (Original, Sunset,
  Aurora, Ocean, Mono, Ember), `with_stop`, `palette_for`, `mode_name`, the resolution/quality/fps
  tables, and `load`/`save` on the same store the ambience section uses.
- The page becomes `features/settings/src/pages/background.rs` with its own preview element beside the
  dials, reading the draft, wrapping the same shader the wall uses.
- **The shaders are transcribed, not embedded.** GLSL and WGSL disagree on almost everything in the body:
  `vec2`/`vec4` become `vec2f`/`vec4f`, `texture2D` becomes `textureSample`, `gl_FragCoord` becomes a
  varying built from `position`, and Rune's uniforms are a flat 64-float block rather than named samplers.
  The 38 KB of Light bodies therefore lands **one mode per commit**, each with its own WGSL file under
  `crates/ambience/src/wall/`, and each verified by looking at the running wall.
- `brushed-light` is the exception: it needs a sampler for `brushed-light.png`, and Rune's element shader
  uniform block carries floats, not textures. The flow body is rewritten to generate its own field
  (value noise + a cell grid) instead of sampling the PNG, which is what the PNG was for. Recorded as a
  deviation in the wall's brief.

## Cost, stated plainly

The native pass keeps the wall in the same window as everything else, costs one full-screen fragment
pass, and never has a web view to boot, focus or tear down. The price is that every Light mode is a
transcription with its own verification run instead of a copy. That is the same trade already accepted
for the ambience renderer, and it is why this row comes after pets rather than before.
