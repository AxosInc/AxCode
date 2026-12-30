# axstats

Live AxCode commit-activity and star-history graphs, served over HTTP and refreshed every 60 seconds.

Runs on `minecraft01` under PM2; exposed through the `axstats.hehe0399.cc` Cloudflare tunnel. Zero npm dependencies, Node 22+.

## How it works

- **Commits**: keeps a bare partial clone of `AxosInc/AxCode` in `data/axcode.git`, runs `git fetch --prune` on each tick, and counts `git log --all --date=short` per UTC day. The activity card renders the last 13 calendar weeks (Sunday-aligned, current partial week included).
- **Stars**: scrapes the public repo page for the live star count every tick, and only calls GitHub's public `/stargazers/history` endpoint when the count changes (or on first boot). The star card plots cumulative stars per day from repository creation to today.
- **Output**: writes `data/activity.svg` and `data/star-history.svg` atomically, plus `data/state.json` for star history and repo metadata.

## Endpoints

| Path | Content |
|---|---|
| `/` | Dark overview page with both graph cards and a 60s auto-refresh |
| `/activity.svg` | Commit activity heatmap (`image/svg+xml`) |
| `/star-history.svg` | Star history graph (`image/svg+xml`; `/stars.svg` aliases it) |
| `/stats.json` | Raw counts, daily commit map, star points and timestamps |
| `/health` | `{ status, repo, generatedAt, error }` |

## Environment

| Variable | Default | Purpose |
|---|---|---|
| `PORT` | `8391` | HTTP listen port |
| `HOST` | `0.0.0.0` | HTTP bind address |
| `REPO` | `AxosInc/AxCode` | GitHub `owner/name` to chart |
| `REFRESH_MS` | `60000` | Refresh interval in ms (minimum 10000) |
| `AXSTATS_DATA` | `./data` | Cache, state and bare git clone directory |
| `GITHUB_TOKEN` | unset | Optional token for higher GitHub API limits when syncing star history |

## Deploy on minecraft01

```bash
mkdir -p ~/axstats
# copy server.mjs to ~/axstats/server.mjs
cd ~/axstats
PORT=8391 pm2 start server.mjs --name axstats --time
pm2 save
curl -s http://127.0.0.1:8391/health
```

Cloudflare tunnel ingress: `axstats.hehe0399.cc` -> `http://localhost:8391`.

Useful checks:

```bash
pm2 logs axstats --lines 30 --nostream
curl -s http://127.0.0.1:8391/stats.json
```