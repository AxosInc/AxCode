# axcode-site

The landing page for AxCode. Standalone, static, no framework — Vite builds one HTML file plus a
stylesheet and a script.

```bash
cd site
bun install
bun run dev      # http://localhost:4400
bun run build    # dist/
bun run preview
```

## What it says

Every claim on the page maps to behaviour that exists in the engine. The compatibility ledger
describes what the Claude Code readers actually accept, the precedence list is the registry's real
order (`builtin 0` to `project 7`), and the install plan is the shape the marketplace installer
writes. Change a claim only after the code changes.

The footnotes are honest on purpose. The footer states that AxCode is an experimental fork, because
it is.

## Structure

| Path | What lives there |
| --- | --- |
| `index.html` | All the markup, in reading order. One `h1`. |
| `src/main.ts` | Scroll motion, the reveal sweep, smooth scrolling, copy buttons. |
| `src/styles/tokens.css` | Colour, type and spacing tokens, taken from the app's palette. |
| `src/styles/*.css` | One file per section, imported by `styles/index.css`. |
| `public/robots.txt` | Served at `/robots.txt`. |

## Design rules

- Tokens come from the desktop app: `#f8f8f8` and `#101010` backgrounds, the ink ramp, and one
  blue (`#0b3ee0` light, `#86a9ff` dark) used for selection and the caret only.
- No hue gradients, no gradient text, no glows, no coloured shadows, no emoji. Depth is a hairline
  and one surface step.
- Every colour is a `light-dark()` pair, so the page follows the system scheme with no toggle.
- Inter for reading, JetBrains Mono for labels, commands, paths and figures. Two weights each.
- Square-ish corners only. Controls 5px, cards 8px, panels 12px.
- Copy carries no colons and no rhetorical questions. The one place a period appears mid-sentence is
  a real sentence.

## Motion

- One easing family (`cubic-bezier(0.16, 1, 0.3, 1)`), animating `transform`, `opacity` and
  `clip-path` only. Nothing animates width, height, top, left or margin.
- Lenis is driven from the GSAP ticker with `gsap.ticker.lagSmoothing(0)`, and ScrollTrigger
  updates from Lenis's scroll event. Do not add a second `requestAnimationFrame` loop.
- Section reveals are a position sweep, not a trigger per element, so dragging the scrollbar or
  jumping to an anchor cannot strand a section at zero opacity.
- `prefers-reduced-motion: reduce` skips Lenis, skips every tween, and the stylesheet shows all
  content and draws the diagram wires.

Lighthouse on the production build: 100 accessibility, 100 best practices, 100 SEO.
