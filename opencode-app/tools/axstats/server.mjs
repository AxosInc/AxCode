#!/usr/bin/env node
// axstats - live AxCode commit-activity and star-history graphs.
// Node 22+, no dependencies. Polls GitHub on a timer, renders two SVGs and an overview page.

import http from "node:http";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { mkdir, readFile, writeFile, rename, stat, rm } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const execFileAsync = promisify(execFile);
const __dirname = path.dirname(fileURLToPath(import.meta.url));

const PORT = Number(process.env.PORT ?? 8391);
const HOST = process.env.HOST ?? "0.0.0.0";
const REPO = process.env.REPO ?? "AxosInc/AxCode";
const [OWNER, NAME] = REPO.split("/");
const REFRESH_MS = Math.max(10_000, Number(process.env.REFRESH_MS ?? 60_000));
const DATA_DIR = process.env.AXSTATS_DATA ?? path.join(__dirname, "data");
const REPO_DIR = path.join(DATA_DIR, "axcode.git");
const STATE_FILE = path.join(DATA_DIR, "state.json");
const SVG_ACTIVITY = path.join(DATA_DIR, "activity.svg");
const SVG_STARS = path.join(DATA_DIR, "star-history.svg");
const GITHUB_TOKEN = process.env.GITHUB_TOKEN ?? "";

const MS_DAY = 86_400_000;
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

const state = {
  starDays: [],
  starHistoryLoaded: false,
  repoCreatedAt: null,
  generatedAt: null,
  lastStarSyncAttempt: 0,
};

let commitCounts = new Map();
let activitySvg = "";
let starsSvg = "";
let stats = null;
let refreshing = false;
let lastError = null;
let lastSummary = "";

function log(...args) {
  console.log(new Date().toISOString(), ...args);
}

function esc(value) {
  return String(value).replace(/[&<>"']/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch]));
}

function r2(n) {
  return Math.round(n * 100) / 100;
}

function utcDate(now = new Date()) {
  return new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate()));
}

function parseDay(day) {
  return new Date(`${day}T00:00:00Z`);
}

function fmtDay(date) {
  return date.toISOString().slice(0, 10);
}

function addDays(date, n) {
  return new Date(date.getTime() + n * MS_DAY);
}

function isDay(value) {
  return typeof value === "string" && /^\d{4}-\d{2}-\d{2}$/.test(value) && Number.isFinite(parseDay(value).getTime());
}

function shortDay(day) {
  const d = parseDay(day);
  return `${MONTHS[d.getUTCMonth()]} ${d.getUTCDate()}`;
}

function monthRangeLabel(start, end) {
  const sm = MONTHS[start.getUTCMonth()];
  const em = MONTHS[end.getUTCMonth()];
  const sy = start.getUTCFullYear();
  const ey = end.getUTCFullYear();
  if (sy === ey && sm === em) return `${sm} ${sy}`;
  if (sy === ey) return `${sm}\u2013${em} ${sy}`;
  return `${sm} ${sy} \u2013 ${em} ${ey}`;
}

function starPeriodLabel(firstDay, lastDay) {
  const a = parseDay(firstDay);
  const b = parseDay(lastDay);
  if (a.getUTCFullYear() === b.getUTCFullYear() && a.getUTCMonth() === b.getUTCMonth()) {
    return `${MONTHS[a.getUTCMonth()]} ${a.getUTCFullYear()}`;
  }
  if (a.getUTCFullYear() === b.getUTCFullYear()) {
    return `${MONTHS[a.getUTCMonth()]}\u2013${MONTHS[b.getUTCMonth()]} ${a.getUTCFullYear()}`;
  }
  return `${MONTHS[a.getUTCMonth()]} ${a.getUTCFullYear()} \u2013 ${MONTHS[b.getUTCMonth()]} ${b.getUTCFullYear()}`;
}

function activityColor(commits) {
  if (commits <= 0) return "#171f2d";
  if (commits <= 2) return "#4a3fc4";
  if (commits <= 5) return "#4b65ea";
  if (commits <= 10) return "#3a9df5";
  return "#22d2ee";
}

function buildActivity(counts, now) {
  const today = utcDate(now);
  const start = addDays(today, -(today.getUTCDay() + 84));
  const days = Math.round((today - start) / MS_DAY) + 1;

  const monthLabels = [];
  let prevMonth = -1;
  const maxCol = Math.floor((days - 1) / 7);
  for (let col = 0; col <= maxCol; col++) {
    const weekStart = addDays(start, col * 7);
    const month = weekStart.getUTCMonth();
    if (month !== prevMonth) {
      monthLabels.push(`<text x="${64 + col * 40}" y="124" fill="#76839b" font-size="15" font-family="Inter, Segoe UI, sans-serif">${MONTHS[month]}</text>`);
      prevMonth = month;
    }
  }

  const rects = [];
  const daily = {};
  let total = 0;
  let activeDays = 0;
  let peak = 0;
  let peakDate = null;

  for (let i = 0; i < days; i++) {
    const date = addDays(start, i);
    const key = fmtDay(date);
    const commits = counts.get(key) ?? 0;
    daily[key] = commits;
    total += commits;
    if (commits > 0) activeDays += 1;
    if (commits > peak) {
      peak = commits;
      peakDate = key;
    }
    const col = Math.floor(i / 7);
    const row = i % 7;
    const noun = commits === 1 ? "commit" : "commits";
    rects.push(
      `<rect x="${64 + col * 40}" y="${138 + row * 40}" width="34" height="34" rx="7" fill="${activityColor(commits)}"><title>${key}: ${commits} ${noun}</title></rect>`,
    );
  }

  const subtitle = `Daily commits \u00b7 ${monthRangeLabel(start, today)} \u00b7 generated ${fmtDay(today)}`;
  const peakNoun = peak === 1 ? "commit" : "commits";

  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="1120" height="480" viewBox="0 0 1120 480" role="img" aria-label="AxCode development activity heatmap">
<defs>
  <linearGradient id="panel" x1="0" y1="0" x2="1120" y2="480" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="#0d1320"/><stop offset="1" stop-color="#090d15"/>
  </linearGradient>
</defs>
<rect x="1" y="1" width="1118" height="478" rx="26" fill="url(#panel)" stroke="#1b2434"/>
<text x="64" y="62" fill="#f3f6fb" font-size="28" font-weight="700" font-family="Inter, Segoe UI, sans-serif">AxCode activity</text>
<text x="64" y="90" fill="#76839b" font-size="15" font-family="Inter, Segoe UI, sans-serif">${subtitle}</text>
${monthLabels.join("")}
${rects.join("")}
<g font-family="Inter, Segoe UI, sans-serif">
  <text x="668" y="146" fill="#76839b" font-size="13" letter-spacing="2">TOTAL COMMITS</text>
  <text x="668" y="200" fill="#f3f6fb" font-size="48" font-weight="700">${total}</text>
  <text x="668" y="260" fill="#76839b" font-size="13" letter-spacing="2">ACTIVE DAYS</text>
  <text x="668" y="292" fill="#8fe6ff" font-size="26" font-weight="600">${activeDays}</text>
  <text x="820" y="260" fill="#76839b" font-size="13" letter-spacing="2">PEAK DAY</text>
  <text x="820" y="292" fill="#c39bff" font-size="26" font-weight="600">${peak} ${peakNoun}</text>
</g>
<g font-family="Inter, Segoe UI, sans-serif">
  <text x="64" y="444" fill="#76839b" font-size="13">Less</text>
  <rect x="106" y="428" width="22" height="22" rx="5" fill="#171f2d"/><rect x="136" y="428" width="22" height="22" rx="5" fill="#4a3fc4"/><rect x="166" y="428" width="22" height="22" rx="5" fill="#4b65ea"/><rect x="196" y="428" width="22" height="22" rx="5" fill="#3a9df5"/><rect x="226" y="428" width="22" height="22" rx="5" fill="#22d2ee"/>
  <text x="262" y="444" fill="#76839b" font-size="13">More</text>
  <text x="1056" y="444" text-anchor="end" fill="#536079" font-size="13">${esc(OWNER)} / ${esc(NAME)}</text>
</g>
</svg>
`;

  return {
    svg,
    data: {
      windowStart: fmtDay(start),
      windowEnd: fmtDay(today),
      totalCommits: total,
      activeDays,
      peakDay: peakDate ? { date: peakDate, commits: peak } : null,
      daily,
    },
  };
}

function starAxis(total) {
  const steps = [1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000];
  let step = steps.find((s) => total / s <= 4) ?? 1000;
  while (total / step > 4) step *= 10;
  const maxY = Math.max(step, Math.ceil((total * 1.05) / step) * step);
  return { step, maxY };
}

function buildStars(starDays, repoCreatedAt, now) {
  const today = utcDate(now);
  const todayKey = fmtDay(today);

  const groups = new Map();
  for (const day of starDays) {
    if (!day || !isDay(day.date)) continue;
    const count = Number(day.count);
    if (!Number.isFinite(count) || count <= 0) continue;
    groups.set(day.date, (groups.get(day.date) ?? 0) + count);
  }
  const groupKeys = [...groups.keys()].sort();
  const total = groupKeys.reduce((sum, key) => sum + groups.get(key), 0);

  const W = 1120;
  const H = 480;
  const plotX = 64;
  const plotY = 148;
  const plotW = 690;
  const plotH = 222;

  const createdKey = typeof repoCreatedAt === "string" ? repoCreatedAt.slice(0, 10) : null;
  let startKey = isDay(createdKey) ? createdKey : (groupKeys[0] ?? todayKey);
  if (groupKeys[0] && groupKeys[0] < startKey) startKey = groupKeys[0];
  let endKey = todayKey;
  if (groupKeys.length && groupKeys[groupKeys.length - 1] > endKey) endKey = groupKeys[groupKeys.length - 1];
  if (endKey <= startKey) endKey = fmtDay(addDays(parseDay(startKey), 1));

  const startD = parseDay(startKey);
  const endD = parseDay(endKey);
  const spanMs = Math.max(MS_DAY, endD - startD);
  const x = (day) => r2(plotX + ((parseDay(day) - startD) / spanMs) * plotW);

  const { step, maxY } = starAxis(total);
  const y = (value) => r2(plotY + plotH - (value / maxY) * plotH);

  let count = 0;
  let line = `M ${x(startKey)} ${y(0)}`;
  const dots = [];
  for (const key of groupKeys) {
    const n = groups.get(key);
    const xd = x(key);
    line += ` L ${xd} ${y(count)} L ${xd} ${y(count + n)}`;
    count += n;
    const noun = n === 1 ? "star" : "stars";
    dots.push(`<circle cx="${xd}" cy="${y(count)}" r="7" fill="#0d1320" stroke="#8fe6ff" stroke-width="3"><title>${esc(key)}: ${n} ${noun}</title></circle>`);
  }
  line += ` L ${x(endKey)} ${y(total)}`;
  const fill = `${line} L ${x(endKey)} ${y(0)} L ${x(startKey)} ${y(0)} Z`;

  const gridParts = [];
  for (let v = 0; v <= maxY; v += step) {
    gridParts.push(
      `<line x1="${plotX}" y1="${y(v)}" x2="${plotX + plotW}" y2="${y(v)}" stroke="#1b2434" stroke-width="1"/><text x="${plotX - 14}" y="${r2(y(v) + 5)}" text-anchor="end" fill="#536079" font-size="14" font-family="Inter, Segoe UI, sans-serif">${v}</text>`,
    );
  }

  const candidates = [...new Set([startKey, ...groupKeys, endKey])].sort();
  let labelKeys;
  if (candidates.length <= 6) {
    labelKeys = candidates;
  } else {
    const picked = new Set();
    for (let i = 0; i < 6; i++) {
      picked.add(candidates[Math.round((i * (candidates.length - 1)) / 5)]);
    }
    labelKeys = [...picked].sort();
  }
  const xLabels = labelKeys
    .map(
      (key) =>
        `<text x="${x(key)}" y="${plotY + plotH + 28}" text-anchor="middle" fill="#76839b" font-size="14" font-family="Inter, Segoe UI, sans-serif">${shortDay(key)}</text>`,
    )
    .join("");

  const firstKey = groupKeys[0] ?? null;
  const latestKey = groupKeys[groupKeys.length - 1] ?? null;
  const firstLabel = firstKey ? shortDay(firstKey) : "\u2014";
  const latestLabel = latestKey ? shortDay(latestKey) : "\u2014";
  const starredDays = groupKeys.length;
  const periodLabel = firstKey ? starPeriodLabel(firstKey, latestKey) : starPeriodLabel(startKey, endKey);
  const statX = plotX + plotW + 92;
  const subtitle = `GitHub stargazers \u00b7 ${periodLabel} \u00b7 generated ${todayKey}`;

  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" role="img" aria-label="AxCode GitHub star history">
<defs>
  <linearGradient id="panel" x1="0" y1="0" x2="${W}" y2="${H}" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="#0d1320"/><stop offset="1" stop-color="#090d15"/>
  </linearGradient>
  <linearGradient id="line" x1="${plotX}" y1="0" x2="${plotX + plotW}" y2="0" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="#a56bff"/><stop offset="0.55" stop-color="#4b8bf5"/><stop offset="1" stop-color="#22d2ee"/>
  </linearGradient>
  <linearGradient id="area" x1="0" y1="${plotY}" x2="0" y2="${plotY + plotH}" gradientUnits="userSpaceOnUse">
    <stop offset="0" stop-color="#4b8bf5" stop-opacity="0.24"/><stop offset="1" stop-color="#4b8bf5" stop-opacity="0.02"/>
  </linearGradient>
</defs>
<rect x="1" y="1" width="${W - 2}" height="${H - 2}" rx="26" fill="url(#panel)" stroke="#1b2434"/>
<text x="${plotX}" y="62" fill="#f3f6fb" font-size="28" font-weight="700" font-family="Inter, Segoe UI, sans-serif">AxCode stars</text>
<text x="${plotX}" y="90" fill="#76839b" font-size="15" font-family="Inter, Segoe UI, sans-serif">${subtitle}</text>
${gridParts.join("")}
<path d="${fill}" fill="url(#area)"/>
<path d="${line}" fill="none" stroke="url(#line)" stroke-width="4" stroke-linejoin="round" stroke-linecap="round"/>
${dots.join("")}
${xLabels}
<g font-family="Inter, Segoe UI, sans-serif">
  <text x="${statX}" y="${plotY + 8}" fill="#76839b" font-size="13" letter-spacing="2">TOTAL STARS</text>
  <text x="${statX}" y="${plotY + 62}" fill="#f3f6fb" font-size="48" font-weight="700">${total}</text>
  <text x="${statX}" y="${plotY + 118}" fill="#76839b" font-size="13" letter-spacing="2">FIRST STAR</text>
  <text x="${statX}" y="${plotY + 150}" fill="#c39bff" font-size="26" font-weight="600">${firstLabel}</text>
  <text x="${statX + 152}" y="${plotY + 118}" fill="#76839b" font-size="13" letter-spacing="2">LATEST STAR</text>
  <text x="${statX + 152}" y="${plotY + 150}" fill="#8fe6ff" font-size="26" font-weight="600">${latestLabel}</text>
  <text x="${statX}" y="${plotY + 200}" fill="#76839b" font-size="13" letter-spacing="2">STARRED DAYS</text>
  <text x="${statX + 152}" y="${plotY + 200}" fill="#76839b" font-size="13" letter-spacing="2">GROWTH</text>
  <text x="${statX}" y="${plotY + 228}" fill="#4b8bf5" font-size="24" font-weight="600">${starredDays}</text>
  <text x="${statX + 152}" y="${plotY + 228}" fill="#22d2ee" font-size="24" font-weight="600">+${total}</text>
</g>
<g font-family="Inter, Segoe UI, sans-serif">
  <line x1="${plotX}" y1="${H - 40}" x2="${plotX + 34}" y2="${H - 40}" stroke="url(#line)" stroke-width="4" stroke-linecap="round"/>
  <text x="${plotX + 44}" y="${H - 35}" fill="#76839b" font-size="13">Cumulative stars</text>
  <circle cx="${plotX + 186}" cy="${H - 40}" r="6" fill="#0d1320" stroke="#8fe6ff" stroke-width="3"/>
  <text x="${plotX + 200}" y="${H - 35}" fill="#76839b" font-size="13">Star added</text>
  <text x="${W - plotX}" y="${H - 35}" text-anchor="end" fill="#536079" font-size="13">${esc(OWNER)} / ${esc(NAME)}</text>
</g>
</svg>
`;

  return {
    svg,
    data: {
      total,
      firstStar: firstKey,
      latestStar: latestKey,
      starredDays,
      repoCreatedAt: repoCreatedAt ?? null,
      windowStart: startKey,
      windowEnd: endKey,
      points: groupKeys.map((date) => ({ date, count: groups.get(date) })),
    },
  };
}

async function writeAtomic(file, content) {
  const tmp = `${file}.tmp-${process.pid}`;
  await writeFile(tmp, content, "utf8");
  await rename(tmp, file);
}

async function loadState() {
  try {
    const raw = JSON.parse(await readFile(STATE_FILE, "utf8"));
    if (Array.isArray(raw.starDays)) {
      state.starDays = raw.starDays
        .filter((d) => d && isDay(d.date) && Number.isFinite(Number(d.count)) && Number(d.count) > 0)
        .map((d) => ({ date: d.date, count: Number(d.count) }))
        .sort((a, b) => a.date.localeCompare(b.date));
    }
    if (typeof raw.starHistoryLoaded === "boolean") state.starHistoryLoaded = raw.starHistoryLoaded;
    if (typeof raw.repoCreatedAt === "string") state.repoCreatedAt = raw.repoCreatedAt;
    if (typeof raw.generatedAt === "string") state.generatedAt = raw.generatedAt;
    if (typeof raw.lastStarSyncAttempt === "number") state.lastStarSyncAttempt = raw.lastStarSyncAttempt;
  } catch (err) {
    if (err?.code !== "ENOENT") log("state load failed:", err?.message ?? err);
  }
}

async function loadCachedSvgs() {
  try {
    activitySvg = await readFile(SVG_ACTIVITY, "utf8");
  } catch {}
  try {
    starsSvg = await readFile(SVG_STARS, "utf8");
  } catch {}
}

async function saveState() {
  await writeAtomic(
    STATE_FILE,
    JSON.stringify(
      {
        repo: REPO,
        starDays: state.starDays,
        starHistoryLoaded: state.starHistoryLoaded,
        repoCreatedAt: state.repoCreatedAt,
        generatedAt: state.generatedAt,
        lastStarSyncAttempt: state.lastStarSyncAttempt,
      },
      null,
      2,
    ),
  );
}

function gitEnv() {
  return {
    ...process.env,
    GIT_TERMINAL_PROMPT: "0",
    GIT_ASKPASS: "echo",
    GCM_INTERACTIVE: "never",
  };
}

async function ensureRepo() {
  try {
    await stat(path.join(REPO_DIR, "HEAD"));
    return;
  } catch {}
  await rm(REPO_DIR, { recursive: true, force: true });
  log(`cloning ${OWNER}/${NAME} into ${REPO_DIR}`);
  await execFileAsync(
    "git",
    ["clone", "--bare", "--filter=blob:none", `https://github.com/${OWNER}/${NAME}.git`, REPO_DIR],
    { timeout: 300_000, maxBuffer: 16 * 1024 * 1024, env: gitEnv() },
  );
  log("clone complete");
}

async function refreshGit() {
  try {
    await ensureRepo();
  } catch (err) {
    log("git clone failed:", err?.message ?? err);
    return;
  }
  try {
    await execFileAsync(
      "git",
      ["-C", REPO_DIR, "fetch", "--prune", "--filter=blob:none", "origin", "+refs/heads/*:refs/heads/*"],
      { timeout: 90_000, maxBuffer: 16 * 1024 * 1024, env: gitEnv() },
    );
  } catch (err) {
    log("git fetch failed:", err?.message ?? err);
  }
  try {
    const { stdout } = await execFileAsync("git", ["-C", REPO_DIR, "log", "--all", "--date=short", "--format=%ad"], {
      timeout: 60_000,
      maxBuffer: 128 * 1024 * 1024,
      env: gitEnv(),
    });
    const counts = new Map();
    for (const line of stdout.split("\n")) {
      const day = line.trim();
      if (day) counts.set(day, (counts.get(day) ?? 0) + 1);
    }
    if (counts.size > 0) commitCounts = counts;
  } catch (err) {
    log("git log failed:", err?.message ?? err);
  }
}

function githubHeaders(accept) {
  const headers = {
    "User-Agent": "axstats/1.0",
    Accept: accept,
    "X-GitHub-Api-Version": "2022-11-28",
  };
  if (GITHUB_TOKEN) headers.Authorization = `Bearer ${GITHUB_TOKEN}`;
  return headers;
}

async function fetchRepoPageInfo() {
  const res = await fetch(`https://github.com/${OWNER}/${NAME}`, {
    headers: { "User-Agent": "axstats/1.0", Accept: "text/html" },
    signal: AbortSignal.timeout(20_000),
  });
  if (!res.ok) throw new Error(`github html ${res.status}`);
  const html = await res.text();
  let count = null;
  const countPatterns = [
    /"stargazerCount"\s*:\s*(\d+)/,
    /id="repo-stars-counter-star"[^>]*title="([\d,]+)"/,
    /aria-label="([\d,]+) users? starred this repository"/,
  ];
  for (const re of countPatterns) {
    const m = html.match(re);
    if (m) {
      const n = Number(m[1].replace(/,/g, ""));
      if (Number.isFinite(n)) {
        count = n;
        break;
      }
    }
  }
  if (count === null) {
    const tag = html.match(/<[^>]*id="repo-stars-counter-star"[^>]*>/)?.[0];
    const title = tag?.match(/title="([\d,]+)"/)?.[1];
    if (title) count = Number(title.replace(/,/g, ""));
  }
  if (count === null) throw new Error("star count not found in html");
  const createdMatch = html.match(/"createdAt"\s*:\s*"(\d{4}-\d{2}-\d{2}T[^"]+)"/);
  return { count, createdAt: createdMatch ? createdMatch[1] : null };
}

async function fetchStarHistory() {
  const byDate = new Map();
  let page = 1;
  for (let guard = 0; guard < 100; guard++) {
    const url = `https://api.github.com/repos/${OWNER}/${NAME}/stargazers/history?per_page=30&page=${page}`;
    const res = await fetch(url, {
      headers: githubHeaders("application/vnd.github+json"),
      signal: AbortSignal.timeout(20_000),
    });
    if (!res.ok) {
      const err = new Error(`star history ${res.status}`);
      err.status = res.status;
      throw err;
    }
    const weeks = await res.json();
    if (!Array.isArray(weeks) || weeks.length === 0) break;
    for (const week of weeks) {
      const weekSec = Number(week?.week);
      if (!Number.isFinite(weekSec) || !Array.isArray(week?.days) || week.days.length !== 7) continue;
      for (let i = 0; i < 7; i++) {
        const count = Number(week.days[i]);
        if (!Number.isFinite(count) || count <= 0) continue;
        const date = fmtDay(new Date(weekSec * 1000 + i * MS_DAY));
        byDate.set(date, (byDate.get(date) ?? 0) + count);
      }
    }
    const link = res.headers.get("link") ?? "";
    if (!/rel="next"/.test(link)) break;
    page += 1;
  }
  const days = [...byDate.entries()]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([date, count]) => ({ date, count }));
  return { days, total: days.reduce((sum, d) => sum + d.count, 0) };
}

async function syncStars() {
  const now = Date.now();
  let info = null;
  try {
    info = await fetchRepoPageInfo();
  } catch (err) {
    log("repo page scrape failed:", err?.message ?? err);
  }
  if (info?.createdAt) state.repoCreatedAt = info.createdAt;
  const known = state.starDays.reduce((sum, d) => sum + d.count, 0);
  const wantSync = !state.starHistoryLoaded || (info && info.count !== known);
  if (!wantSync) return;
  const lastAttempt = Number(state.lastStarSyncAttempt ?? 0);
  const retryMs = state.starHistoryLoaded ? 120_000 : 60_000;
  if (lastAttempt && now - lastAttempt < retryMs) return;
  state.lastStarSyncAttempt = now;
  try {
    const history = await fetchStarHistory();
    state.starDays = history.days;
    state.starHistoryLoaded = true;
    log(`star history synced: ${history.total} stars across ${history.days.length} days (page count ${info?.count ?? "?"})`);
  } catch (err) {
    log("star history sync failed:", err?.message ?? err);
    if (err?.status === 403 || err?.status === 429) state.lastStarSyncAttempt = now + 240_000;
  }
}

async function refresh() {
  if (refreshing) return;
  refreshing = true;
  try {
    await refreshGit();
    await syncStars();
    const now = new Date();
    const activity = buildActivity(commitCounts, now);
    const stars = buildStars(state.starDays, state.repoCreatedAt, now);
    activitySvg = activity.svg;
    starsSvg = stars.svg;
    stats = {
      repo: REPO,
      generatedAt: now.toISOString(),
      refreshSeconds: Math.round(REFRESH_MS / 1000),
      activity: activity.data,
      stars: stars.data,
    };
    state.generatedAt = stats.generatedAt;
    await writeAtomic(SVG_ACTIVITY, activitySvg);
    await writeAtomic(SVG_STARS, starsSvg);
    await saveState();
    lastError = null;
    const summary = `commits=${activity.data.totalCommits} activeDays=${activity.data.activeDays} stars=${stars.data.total}`;
    if (summary !== lastSummary) {
      lastSummary = summary;
      log(`refreshed: ${summary}`);
    }
  } catch (err) {
    lastError = err;
    log("refresh failed:", err?.stack ?? err);
  } finally {
    refreshing = false;
  }
}

function renderOverviewHtml() {
  const updated = state.generatedAt ? state.generatedAt.replace("T", " ").replace(/\.\d+Z$/, " UTC") : "warming up";
  const repoLabel = `${esc(OWNER)}/${esc(NAME)}`;
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="refresh" content="60">
<title>AxCode stats</title>
<style>
  :root { color-scheme: dark; --bg:#070a11; --panel:#0d1320; --line:#1b2434; --text:#f3f6fb; --muted:#76839b; --faint:#536079; --blue:#4b8bf5; --cyan:#22d2ee; }
  * { box-sizing: border-box; }
  html, body { margin: 0; background: var(--bg); color: var(--text); }
  body { font-family: Inter, "Segoe UI", system-ui, -apple-system, sans-serif; min-height: 100vh; background: radial-gradient(1100px 520px at 50% -8%, rgba(75,139,245,.15), transparent 62%), var(--bg); }
  main { width: 100%; max-width: 1160px; margin: 0 auto; padding: 36px 20px 56px; }
  .hero { display: flex; align-items: flex-end; justify-content: space-between; gap: 16px; flex-wrap: wrap; margin-bottom: 26px; padding: 0 2px; }
  .eyebrow { display: inline-flex; align-items: center; gap: 8px; font-size: 12px; letter-spacing: .14em; text-transform: uppercase; color: var(--muted); margin-bottom: 10px; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--cyan); box-shadow: 0 0 12px rgba(34,210,238,.85); }
  h1 { margin: 0; font-size: clamp(28px, 4vw, 40px); letter-spacing: -.02em; line-height: 1.05; font-weight: 700; }
  .sub { margin: 10px 0 0; color: var(--muted); font-size: 14px; }
  .repo { display: inline-flex; align-items: center; gap: 8px; padding: 9px 14px; border: 1px solid var(--line); border-radius: 999px; background: var(--panel); color: var(--text); font-size: 13px; text-decoration: none; }
  .repo b { color: #8fe6ff; font-weight: 600; }
  .cards { display: grid; gap: 22px; }
  .card { margin: 0; }
  .card img { display: block; width: 100%; height: auto; border-radius: 26px; }
  .meta { display: flex; justify-content: space-between; gap: 16px; flex-wrap: wrap; margin-top: 24px; padding: 14px 2px 0; border-top: 1px solid rgba(27,36,52,.8); color: var(--faint); font-size: 13px; }
  .meta a { color: var(--muted); text-decoration: none; }
  .meta a:hover { color: var(--text); }
  .links { display: flex; gap: 16px; flex-wrap: wrap; }
</style>
</head>
<body>
<main>
  <header class="hero">
    <div>
      <div class="eyebrow"><span class="dot"></span>Live &middot; refreshed every 60s</div>
      <h1>AxCode stats</h1>
      <p class="sub">Commit activity and GitHub stars for ${repoLabel}, regenerated on minecraft01.</p>
    </div>
    <a class="repo" href="https://github.com/${OWNER}/${NAME}"><b>${repoLabel}</b><span>&#8599;</span></a>
  </header>
  <section class="cards">
    <figure class="card"><img src="/activity.svg" alt="AxCode development activity heatmap" width="1120" height="480"></figure>
    <figure class="card"><img src="/star-history.svg" alt="AxCode GitHub star history" width="1120" height="480"></figure>
  </section>
  <footer class="meta">
    <div class="links">
      <a href="/activity.svg">activity.svg</a>
      <a href="/star-history.svg">star-history.svg</a>
      <a href="/stats.json">stats.json</a>
      <a href="/health">health</a>
    </div>
    <div>Updated ${updated}</div>
  </footer>
</main>
</body>
</html>
`;
}

function send(req, res, status, type, body, extra = {}) {
  const buf = Buffer.from(body, "utf8");
  res.writeHead(status, {
    "Content-Type": type,
    "Content-Length": buf.length,
    "Access-Control-Allow-Origin": "*",
    "X-Content-Type-Options": "nosniff",
    ...extra,
  });
  res.end(req.method === "HEAD" ? undefined : buf);
}

const server = http.createServer((req, res) => {
  try {
    const url = new URL(req.url ?? "/", "http://localhost");
    const p = url.pathname;
    if (req.method !== "GET" && req.method !== "HEAD") {
      send(req, res, 405, "text/plain; charset=utf-8", "method not allowed", { Allow: "GET, HEAD" });
      return;
    }
    if (p === "/health") {
      send(
        req,
        res,
        200,
        "application/json; charset=utf-8",
        JSON.stringify({
          status: lastError ? "degraded" : "ok",
          repo: REPO,
          generatedAt: state.generatedAt,
          error: lastError ? String(lastError.message ?? lastError) : null,
        }),
        { "Cache-Control": "no-store" },
      );
      return;
    }
    if (p === "/activity.svg") {
      if (!activitySvg) {
        send(req, res, 503, "text/plain; charset=utf-8", "warming up", { "Cache-Control": "no-store" });
        return;
      }
      send(req, res, 200, "image/svg+xml; charset=utf-8", activitySvg, {
        "Cache-Control": "public, max-age=30, stale-while-revalidate=60",
      });
      return;
    }
    if (p === "/star-history.svg" || p === "/stars.svg") {
      if (!starsSvg) {
        send(req, res, 503, "text/plain; charset=utf-8", "warming up", { "Cache-Control": "no-store" });
        return;
      }
      send(req, res, 200, "image/svg+xml; charset=utf-8", starsSvg, {
        "Cache-Control": "public, max-age=30, stale-while-revalidate=60",
      });
      return;
    }
    if (p === "/stats.json") {
      if (!stats) {
        send(req, res, 503, "application/json; charset=utf-8", JSON.stringify({ status: "warming up" }), {
          "Cache-Control": "no-store",
        });
        return;
      }
      send(req, res, 200, "application/json; charset=utf-8", JSON.stringify(stats, null, 2), {
        "Cache-Control": "public, max-age=30",
      });
      return;
    }
    if (p === "/" || p === "/index.html") {
      send(req, res, 200, "text/html; charset=utf-8", renderOverviewHtml(), { "Cache-Control": "no-cache" });
      return;
    }
    if (p === "/favicon.ico") {
      send(req, res, 204, "image/x-icon", "");
      return;
    }
    send(req, res, 404, "text/plain; charset=utf-8", "not found");
  } catch (err) {
    log("http error:", err?.stack ?? err);
    send(req, res, 500, "text/plain; charset=utf-8", "internal error");
  }
});

async function main() {
  await mkdir(DATA_DIR, { recursive: true });
  await loadState();
  await loadCachedSvgs();
  server.listen(PORT, HOST, () => {
    log(`axstats listening on http://${HOST}:${PORT} (repo ${REPO}, refresh ${REFRESH_MS} ms)`);
  });
  void refresh();
  const timer = setInterval(() => void refresh(), REFRESH_MS);
  const shutdown = (signal) => {
    log(`received ${signal}, shutting down`);
    clearInterval(timer);
    server.close(() => process.exit(0));
    setTimeout(() => process.exit(0), 3000).unref();
  };
  process.on("SIGINT", () => shutdown("SIGINT"));
  process.on("SIGTERM", () => shutdown("SIGTERM"));
}

process.on("unhandledRejection", (err) => {
  log("unhandled rejection:", err?.stack ?? err);
});

main().catch((err) => {
  log("fatal:", err?.stack ?? err);
  process.exit(1);
});