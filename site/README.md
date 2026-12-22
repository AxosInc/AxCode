# axcode-site

The public site for the axcode desktop app, plus the feature-request board and its admin panel.
Vite builds four static pages; a small Bun server in `server/` serves `dist/` and the `/api` the
board and admin panel run on.

```powershell
cd site
bun install
bun run dev            # Vite on http://localhost:4400, proxies /api to :8787
bun run server:dev     # API + dist on http://0.0.0.0:8787 (run in a second terminal)
bun run build          # dist/
bun run server         # production: serves dist/ and /api on PORT (default 8787)
bun run test:server    # backend test suite
bun run admin:create   # create an admin user
```

In development, run Vite and the backend together: Vite serves the pages on 4400 and proxies
`/api` to the backend on 8787. Both bind `0.0.0.0`, so other devices on the same Wi-Fi can open
`http://<your-lan-ip>:4400` (dev) or `http://<your-lan-ip>:8787` (production). The server prints
its reachable addresses on startup. For a production run, build first and run only `bun run server`.

## Pages

| Page | Job |
| --- | --- |
| `index.html` | Landing. The claim, the app window, three things it does, the request board, download. |
| `features.html` | The window's behaviour, the engine behind it, and the extensions the app loads. |
| `requests.html` | Feature-request board: post a request, vote, filter by status, search. |
| `admin.html` | Operator panel: signed-in admins change status, pin, edit or delete requests, view stats and the audit log. |

`admin.html` carries `noindex, nofollow` and is not linked from the main navigation; the footer has
a quiet Admin link. The board calls the same-origin API, so no page holds secrets.

## What it says

Every claim on the pages maps to behaviour that exists in the engine. The compatibility ledger
describes what the Claude Code readers actually accept, the precedence list is the registry's real
order (`builtin 0` to `project 7`), and the install plan is the shape the marketplace installer
writes. Change a claim only after the code changes.

The autoupdater is deliberately not claimed anywhere. It has not completed an end-to-end update on
a real install yet.

The footer states that axcode is an experimental fork, because it is.

The app window on the landing page is a CSS reconstruction of the real window, not a screenshot.
Its copy comes from `opencode-app/packages/app/src/runtime/i18n/en.ts` and its colours from
`opencode-app/packages/ui/src/styles/theme.css`. If either moves, move this.

## Structure

| Path | What lives there |
| --- | --- |
| `index.html`, `features.html`, `requests.html`, `admin.html` | One `h1` each, in reading order. |
| `src/main.ts` | Background brushes, hero intro, reveal sweep, nav stuck state, smooth scrolling. |
| `src/brush.ts` | Exact WebGL port of the app's `brushed-light` flow and paint shaders (`public/assets/brushed-light.png`, same file as the app). |
| `src/requests.ts`, `src/admin.ts` | Board and admin panel logic. DOM built with `createElement`/`textContent`. |
| `src/styles/tokens.css` | Colour, type and spacing tokens. |
| `src/styles/base.css`, `background.css`, `nav.css`, `landing.css`, `features.css` | Shared chrome and page styles. |
| `src/styles/requests.css`, `admin.css` | Board and admin styles, imported by their page entries. |
| `vite.config.ts` | Multi-page input for the four HTML files, port 4400, `/api` proxy. |
| `server/` | Bun backend: SQLite board, sessions, CSRF, rate limits, audit log, admin CLI. See `server/README.md`. |

## Backend

`server/` uses Bun and `node:crypto` only. Admin endpoints require a session cookie
(`axc_admin_session`, HttpOnly, SameSite=Strict) and a per-session `x-csrf-token` header on
mutations. Admins are created with `bun run admin:create <username>`; on first boot an empty
database can also be seeded from `ADMIN_USER` and `ADMIN_PASSWORD`. Data lives in `data/`
(gitignored): SQLite database plus a generated `APP_SECRET` if none is set. Full environment
variables, endpoints and deployment notes are in `server/README.md`.

## Design rules

- Tokens come from the desktop app, plus the board status colours (accent blue, plan amber, ok
  green, stop red). No hue gradients, no gradient text, no glows, no emoji.
- The site is dark-only (`color-scheme: dark`); the dark side of each `light-dark()` pair renders,
  with no theme toggle.
- Inter for body copy, JetBrains Mono for headings, labels, commands, paths and figures. Headings,
  labels and actions are lowercase; kickers carry a `//` prefix.
- Flat bordered panels at a small radius, rules between ledger rows, no floating glass cards or
  decorative shadows. The tone is a developer tool's docs, not a startup landing page.
- The background canvas is an exact port of the app's `brushed-light` renderer: the same flow and
  paint shaders, the app's texture, the `Original` palette and the app defaults (seed 7, quality
  540, 30 fps, speed/intensity/soft/detail/contrast/glow = 1/1/1/40/1/1). A 24% dark scrim over the
  canvas keeps the text readable; the renderer still paints a still frame under reduced motion.
- The admin and board pages never write user data with `innerHTML`; the server sends a strict CSP
  that disallows inline styles and scripts, so HTML uses external entries and classes only.

## Motion

- One easing family (`cubic-bezier(0.16, 1, 0.3, 1)`), animating `transform`, `opacity` and
  `clip-path` only. Nothing animates width, height, top, left or margin.
- Lenis is driven from the GSAP ticker with `gsap.ticker.lagSmoothing(0)`, and ScrollTrigger
  updates from Lenis's scroll event. Do not add a second `requestAnimationFrame` loop.
- Section reveals are a position sweep, not a trigger per element, so dragging the scrollbar or
  jumping to an anchor cannot strand a section at zero opacity.
- Reveals hide only under `@media (scripting: enabled)`, so a browser without JavaScript renders
  the whole page.
- `prefers-reduced-motion: reduce` skips Lenis and every tween, shows all content, draws the
  diagram wires and renders a still background frame.
