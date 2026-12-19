# Site server

Bun backend for the marketing site, the public feature-request board, and the admin panel.
No runtime dependencies beyond Bun itself (`Bun.serve`, `bun:sqlite`, `node:crypto`).

```
server/
  index.ts       entry point, signal handling
  app.ts         createServer(options) -> { server, db, port, stop }, routing
  config.ts      env parsing, data dir, APP_SECRET persistence
  db.ts          schema, migrations, row -> JSON mapping
  security.ts    HMAC, cookies, CSP/security headers, rate limiter, login guard
  http.ts        JSON helpers, body parsing, origin checks
  validate.ts    request field and query parameter validation
  auth.ts        password hashing, admins, sessions
  board.ts       feature request queries, votes, audit log, stats
  static.ts      production static file serving from dist/
  admin-cli.ts   admin bootstrap CLI
  server.test.ts bun:test suite
```

## Running

```powershell
cd D:\apps\Jewish-Code\site
bun run server            # production: serves dist/ + /api on PORT
bun run server:dev        # same, with --watch
bun run build             # vite build -> dist/
bun run test:server       # bun test server
```

In development, run Vite (`bun run dev`) and proxy `/api` to `http://127.0.0.1:8787`. Vite binds
`0.0.0.0` too, so phones and other machines on the same network can open `http://<your-lan-ip>:4400`.
The production server prints every reachable URL on startup.

## Environment variables

| Variable | Default | Meaning |
| --- | --- | --- |
| `DATABASE_PATH` | `<site>/data/site.sqlite3` | SQLite file. Parent directory is created. |
| `STATIC_DIR` | `<site>/dist` | Static root for production. Missing files return a clean 404 page. |
| `PORT` | `8787` | Listen port. |
| `HOST` | `0.0.0.0` | Listen address. `0.0.0.0` serves every IPv4 interface (LAN and loopback); set `127.0.0.1` to keep it local-only. |
| `APP_SECRET` | generated | 32+ chars, used for voter cookie HMAC and IP hashing. Generated once into `data/secret` (mode 600) when absent. Keep it stable across restarts. |
| `TRUST_PROXY` | `0` | `1` = read `X-Forwarded-For` and `X-Forwarded-Proto` from a trusted reverse proxy. |
| `COOKIE_SECURE` | `0` | `1` = force the `Secure` cookie flag and HSTS even without TLS detection. |
| `ADMIN_USER` / `ADMIN_PASSWORD` | unset | Bootstrap only: on startup, if the admins table is empty, create this admin. No default credentials are shipped. |
| `ADMIN_PASSWORD` | unset | Password source for `admin-cli.ts create-admin` (skips the interactive prompt). |

## Admin bootstrap

```powershell
# interactive: prompts twice, input is hidden
bun run server/admin-cli.ts create-admin ops.admin

# non-interactive
$env:ADMIN_PASSWORD = "at-least-12-characters"
bun run server/admin-cli.ts create-admin ops.admin

bun run server/admin-cli.ts list-admins
bun run server/admin-cli.ts --help
```

Username: 3-32 chars of `a-z0-9_.-` (stored lowercase). Password: 12+ chars.
Duplicates are refused. Every admin creation is written to the audit log.

One-time container bootstrap, then remove the variables:

```powershell
$env:ADMIN_USER = "ops.admin"
$env:ADMIN_PASSWORD = "at-least-12-characters"
bun run server/index.ts
```

## API

All JSON, camelCase, same origin, no CORS headers. Errors are `{ error, code }`.
`/api/*` responses are `Cache-Control: no-store`.

| Method | Path | Notes |
| --- | --- | --- |
| GET | `/api/health` | `{ ok: true }` |
| GET | `/api/requests` | `status=all\|open\|planned\|in_progress\|shipped\|declined`, `sort=top\|new`, `q`, `limit=1..100` (default 50), `offset`. Returns `{ items, total, counts }`. Pinned first. |
| POST | `/api/requests` | `{ title, body, author?, website? }` -> 201 `{ request }`. Honeypot `website` -> 400 `rejected`. |
| PUT | `/api/requests/:id/vote` | Idempotent. Issues the signed voter cookie when missing. |
| DELETE | `/api/requests/:id/vote` | Removes the caller's vote. |
| GET | `/api/auth/session` | `{ authenticated, admin?, csrfToken? }` |
| POST | `/api/auth/login` | `{ username, password }` -> `{ admin, csrfToken }` + session cookie. |
| POST | `/api/auth/logout` | Auth + CSRF. 204, revokes the session. |
| GET | `/api/admin/requests` | Auth. All statuses, `status`, `q`. |
| PATCH | `/api/admin/requests/:id` | Auth + CSRF. `status`, `pinned`, `title`, `body`, `author`. |
| DELETE | `/api/admin/requests/:id` | Auth + CSRF. 204. |
| GET | `/api/admin/audit` | Auth. `limit=1..200` (default 100), newest first. |
| GET | `/api/admin/stats` | Auth. `{ requests, votes, admins, lastLoginAt }` |

`status=in_progress` is the wire value for the "in progress" column.

### Auth and CSRF

Session cookie `axc_admin_session`: HttpOnly, SameSite=Strict, Path=/, Max-Age 43200, Secure on HTTPS.
The database stores only the SHA-256 of the token; every login rotates it. Idle timeout 30 minutes
(sliding), absolute lifetime 12 hours. Logout revokes the row.

Every authenticated mutation needs the session's `csrfToken` in `x-csrf-token`, an `Origin` header
matching the request host and protocol when present, and `Sec-Fetch-Site` of `same-origin` or `none`.

Public mutations (`POST /api/requests`, votes, login, logout) are checked the same way for origin.

### Rate limits

Per hashed client IP, token bucket: general 120/min, login 10/15min, submissions 5/hour, votes 60/min.
Over-limit responses are 429 with `Retry-After`. Login also locks per (IP, username) for 15 minutes
after 5 failures within 15 minutes, returning 429 with code `locked` and `retryAfterSeconds`.

## Deployment behind TLS

Terminate TLS at a reverse proxy (Caddy, nginx, Cloudflare Tunnel) and forward to the Bun process on
loopback:

```
site.example.com {
  reverse_proxy 127.0.0.1:8787
}
```

Then run with:

```powershell
$env:TRUST_PROXY = "1"
$env:HOST = "127.0.0.1"
bun run server
```

`TRUST_PROXY=1` makes the server honour `X-Forwarded-Proto` for the `Secure` cookie flag and HSTS, and
`X-Forwarded-For` for rate limiting and lockouts. Only enable it when the proxy overwrites those headers;
otherwise a client can spoof them. Without a proxy, set `COOKIE_SECURE=1` when serving HTTPS directly.

Security headers (CSP without `unsafe-inline`, HSTS on HTTPS, nosniff, DENY framing, referrer and
permissions policies, COOP/CORP) are applied to every API and static response. Frontend code must stay
CSP-clean: no inline `<style>`, no inline event handlers, no `eval`.

## Backups

The database is a single SQLite file in WAL mode. Back it up online with:

```powershell
bun -e "import { Database } from 'bun:sqlite'; const db = new Database(process.env.DATABASE_PATH ?? 'data/site.sqlite3'); db.exec(`VACUUM INTO 'backup-site.sqlite3'`); db.close()"
```

`VACUUM INTO` produces a consistent snapshot while the server is running. Copying `site.sqlite3` alone is
not safe while `-wal` and `-shm` are present; copy all three or use the snapshot. Also keep
`data/secret` with the snapshot: without it, existing voter cookies stop verifying (votes stay, voters get
a fresh identity) and stored IP hashes cannot be recomputed. Restore by stopping the server, replacing the
files, and starting it again.

## Tests

```powershell
bun test server
```

The suite starts ephemeral servers on random ports with temporary databases; nothing is spawned and no
network port is fixed. It covers validation, honeypot, rate limiting, voting, cookie flags, security
headers, static caching and traversal, login, lockout, CSRF, origin checks, admin CRUD, audit entries,
stats, and logout revocation.
