# axcode-site

The marketing site for the AxCode desktop app. Standalone, static, no framework — Vite builds two
HTML files plus one stylesheet and one script.

```bash
cd site
bun install
bun run dev      # http://localhost:4400
bun run build    # dist/
bun run preview
```

## Two pages

| Page | Job |
| --- | --- |
| `index.html` | Landing. One claim, the window, three things it does, download. |
| `features.html` | The detail that does not belong on the landing page: the window's behaviour, the engine behind it, and what the app loads. |

Both frame the **desktop app**, not the CLI. There is no install command and no terminal-first
pitch; the download strip links to the GitHub release page for Windows, macOS (Apple silicon and
Intel) and Linux.

## What it says

Every claim on the pages maps to behaviour that exists in the engine. The compatibility ledger
describes what the Claude Code readers actually accept, the precedence list is the registry's real
order (`builtin 0` to `project 7`), and the install plan is the shape the marketplace installer
writes. Change a claim only after the code changes.

The autoupdater is deliberately not claimed anywhere. It has not completed an end-to-end update on
a real install yet.

The footer states that AxCode is an experimental fork, because it is.

The app window on the landing page is a CSS reconstruction of the real window, not a screenshot.
Its copy comes from `opencode-app/packages/app/src/runtime/i18n/en.ts` and its colours from
`opencode-app/packages/ui/src/styles/theme.css`. If either moves, move this.

## Structure

| Path | What lives there |
| --- | --- |
| `index.html` | The landing page, in reading order. One `h1`. |
| `features.html` | The features page, in reading order. One `h1`. |
| `src/main.ts` | Scroll motion, the reveal sweep, smooth scrolling, the nav stuck state. |
| `src/styles/tokens.css` | Colour, type and spacing tokens, taken from the app's palette. |
| `src/styles/*.css` | One file per section, imported by `styles/index.css`. |
| `vite.config.ts` | Multi-page input for the two HTML files, port 4400. |
| `public/robots.txt` | Served at `/robots.txt`. |

## Design rules

- Tokens come from the desktop app: `#f8f8f8` and `#101010` backgrounds, the ink ramp, and one
  blue (`#0b3ee0` light, `#86a9ff` dark) used for selection and the caret only.
- No hue gradients, no gradient text, no glows, no coloured shadows, no emoji. Depth is a hairline,
  one surface step and one soft offset shadow on the window.
- Every colour is a `light-dark()` pair, so the page follows the system scheme with no toggle.
- Inter for reading, JetBrains Mono for labels, commands, paths and figures. Two weights each.
- Square-ish corners only. Controls 5px, cards 8px, panels 12px.
- Lists of things are ledgers with rules between rows, not grids of cards.
- Copy carries no colons and no rhetorical questions.

## Motion

- One easing family (`cubic-bezier(0.16, 1, 0.3, 1)`), animating `transform`, `opacity` and
  `clip-path` only. Nothing animates width, height, top, left or margin.
- Lenis is driven from the GSAP ticker with `gsap.ticker.lagSmoothing(0)`, and ScrollTrigger
  updates from Lenis's scroll event. Do not add a second `requestAnimationFrame` loop.
- Section reveals are a position sweep, not a trigger per element, so dragging the scrollbar or
  jumping to an anchor cannot strand a section at zero opacity.
- Reveals hide only under `@media (scripting: enabled)`, so a browser without JavaScript renders
  the whole page.
- `prefers-reduced-motion: reduce` skips Lenis, skips every tween, and the stylesheet shows all
  content and draws the diagram wires.

Lighthouse on the production build: 100 accessibility, 100 best practices, 100 SEO, both pages.
