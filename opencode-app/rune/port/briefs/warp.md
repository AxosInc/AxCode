# warp — the IP rotation page, ported from `settings/warp/warp.tsx`

Oracle: `port/oracle/warp/` (`warp.tsx`, `infinite-state.ts`, `settings-dialog.tsx`, `en.ts`,
`en.warp.json`). Reference is `packages/app/src/settings/warp/warp.tsx` (302 lines) plus the
`Card` / `ToggleRow` sections of `packages/app/src/shell/settings-dialog.tsx`.

## What the reference page is

A settings page in the same shell as the other pages: nav entry `warp` with icon `server`, label
`settings.warp.title` ("IP Rotation"), header row title + `settings.warp.description`, and a
`role=tablist` with two tabs, `Basic` (default) and `Advanced`, neither persisted.

`Basic` holds, in order: the pool row, an error row when the pool did not answer, the tunnels
section, the recent-events section, a "Bottom bar" card with three toggles, and `BasicSection`
(six nested cards of connection options: exit country, speed, auto-rotate attempts, goal recovery,
recent connection changes, reset).

`Advanced` holds `WarpEngineSection` (a "WARP" card with three engine choices and one toggle),
then four cards: proxies (with a change-IP URL under it), SOCKS5 servers, used IPs, VPN locations.

Data: `pool` is a store `{state?: ExperimentalWarpStateOutput; failure?: string; busy: boolean}`.
`read()` = `GET /api/experimental/warp`; `act(input)` = `POST /api/experimental/warp/rotate`
with `{all: true}` or `{slot: id}`; `busy` is set before the call and cleared 1200 ms after a
successful one, immediately on failure. `POLL_MS = 4_000`, armed on mount, skipped when the
document is hidden, cleared on cleanup. Failure text is `errorMessage(cause, "")` — the decoded
`data.message` if present, else the thrown message, else empty.

## What Rune already has

- `crates/infinite-core/src/engine/warp_pool.rs` — `state(base, pass)`, `rotate(base, pass, request)`,
  `configure(base, pass, enabled)` against `/api/experimental/warp[/rotate|/configure]`, JSON out of
  `body["data"]` when present. The Infinite window reads and rotates through these.
- `features/infinite/src/pool.rs` — a slot/exit/event panel inside the Infinite window, private to
  that crate, polling the same endpoints every 4 s while WARP+builtin is shown.
- No settings page reads a sidecar endpoint; `SettingsRequest` goes through `Server`
  (`crates/opencode-kit/src/client.rs`), which carries the same base and password.

## Decision for this port

The bench lands as its own settings page, `Page::Warp`, one row in the server group after Auto JB.
It reads and rotates through the server client — `srv.get("/api/experimental/warp")` and
`srv.write("POST", "/api/experimental/warp/rotate", Some(body))` — so `features/settings` gains no
new dependency and `SettingsHost` needs no sidecar credentials.

Ported now, in the reference's order, as the page body (the reference gets there through its Basic tab):

| row | control | source | write |
| --- | --- | --- | --- |
| Pool | status text + "Rotate everything" | `state.enabled`, `slots.length`, `standing`, `warm`, `distinct` | `{all: true}` |
| The pool did not answer (only when `failure`) | failure text + "Refresh" | `failure` | re-read |
| Tunnels (only when slots) | one row per slot + "Rotate" | `slots[]` | `{slot: id}` |
| Recent events (only when events) | one row per event | `events[]` reversed, 40 max | none |
| Bottom bar | three toggles | `advancedMode`, `verboseStatus`, `dictation.on` | see below |

Advanced tab: the engine choice, the reinforced-WARP toggle, proxies, change-IP URL, SOCKS5, used
IPs, VPN locations. All seven are the same `platform.infinite` read-modify-write calls the Infinite
window already makes, over the store `features/infinite` owns.

## Where this port deviates, and why

1. **Bottom bar card and every connection-option card stay in the Infinite window.** In the
   reference these write through `platform.infinite`, which is one store. In Rune that store belongs
   to `features/infinite` (`actions.rs`, `look_actions.rs`, `look.rs`), and a feature may not
   depend on a feature. Reaching it from `features/settings` would need six new `SettingsHost`
   methods, each a second writer to a pref the Infinite window already writes — two UIs for one
   value, which is what the repo's one-writer rule exists to prevent. The bench, which has no other
   home in the reference, is what lands here. Ledger row names the split.
2. **The page has no tabs until the advanced tab has content.** A tablist whose second tab is empty
   is worse than none. The reference's `Advanced` content is exactly the option cards in (1), so the
   page ships with a single body, laid out in the reference's order: pool, failure, tunnels, events.
3. **`busy` is cleared by the reply, not by a 1200 ms timer.** The reference's delay exists so the
   button does not flicker back before the pool echoes the new state; Rune repaints from the reply
   that carries the new state, so the timer would only add a stuck-looking button. A failed rotate
   clears `busy` in the same reply.
4. **The pool is re-read on every poll tick, not only on mount.** Same 4 s cadence and the same
   visibility rule, expressed as Rune's `tx.wake_after`, and only while the page is shown and no
   request is in flight.
5. **Advanced-only fields the reference reads and Rune never draws** (`slot.socks`, `slot.http`,
   `distinctWarm`, `state.active`) are still decoded, so a later row can use them without touching
   the parser.

## Strings

`settings.warp.*` copied byte for byte from `packages/app/src/runtime/i18n/en.ts` (39 keys, see
`port/oracle/warp/en.warp.json`) into `crates/opencode-i18n/locales/official/en.json`. The page uses
`title`, `description`, `state.title`, `state.description`, `state.on`, `state.busy`, `state.off`,
`loading`, `rotateAll`, `rotate`, `refresh`, `error.title`, `slots.title`, `slots.description`,
`slots.exit`, `slots.agent`, `slots.attempt`, `slots.noExit`, `free`, `events.title`,
`events.description`. `tabs.basic`/`tabs.advanced` are not used while the page has one body, and the
`bar.*` and `proxy`/`socks`/`used`/`vpn` keys are not used because those cards stay in the Infinite
window. All 39 are copied anyway so the next row that needs them finds them verbatim.

## States

- loading: `settings.warp.loading` ("Reading the pool…") while no pool has arrived yet.
- error: the `settings.warp.error.title` row with the message and Refresh; the last good pool stays on
  screen under it, as in the reference (it keeps `pool.state` and only sets `failure`).
- busy: both rotate controls disabled; the pool status line is not touched.
- disabled: a slot's Rotate is disabled while busy or when `state.enabled` is false.
- empty: no slots hides the Tunnels section; no events hides the Recent events section; a missing
  `assigned` shows `settings.warp.free` ("warm"); a missing `v4`/`v6`/`endpoint` shows "—".

## Verification

Ran on 12 December 2026 against a local `opencode-cli serve` (1.0.14, port 4097), launched as
`opencode-desktop.exe --server http://127.0.0.1:4097` with `OPENCODE_SERVER_PASSWORD` set:

- Settings → IP Rotation renders the pool row, `On · 12 tunnels · 5 of 6 warm, 1 address(es)`,
  and the Rotate everything button.
- Rotate everything posted and the pool rebuilt to 12 slots with 5 warm; the status line and the
  Tunnels list followed on the next poll.
- One slot's Rotate posted as well; the events list shows `manual — rebuild slot 0` followed by
  `ready — slot 0 … in 1156ms (shared exit)`, and a failed handshake reads
  `slot 5: No handshake within 10s: 162.159.193.1:2408 never answered the WireGuard handshake`.
- The 4 s poll kept the page current with no request in flight.

The page gate needs a reachable server: with `--server` and no `OPENCODE_SERVER_PASSWORD` the
health probe gets 401 and the page shows the server-unavailable panel instead of its body.
