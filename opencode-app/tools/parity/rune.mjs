import { spawnSync } from "node:child_process"
import { existsSync, mkdirSync, writeFileSync } from "node:fs"
import path from "node:path"
import { newTempRoot } from "./electron.mjs"

const ROOT = path.resolve(import.meta.dir, "../..")
const RUNE_DIR = path.join(ROOT, "rune")
const DEFAULT_FIXTURE = path.join(RUNE_DIR, "apps/desktop/assets/fixture.json")

const TARGET_DIRS = [
  process.env.CARGO_TARGET_DIR,
  "C:/Temp/oc-rs-t",
  path.join(RUNE_DIR, "target"),
].filter(Boolean)

export const RUNE_CANDIDATES = [
  process.env.AXCODE_RUNE_BIN,
  ...TARGET_DIRS.flatMap((dir) => [
    path.join(dir, "dev-fast/opencode-desktop.exe"),
    path.join(dir, "debug/opencode-desktop.exe"),
    path.join(dir, "release/opencode-desktop.exe"),
  ]),
].filter(Boolean)

export function resolveRuneBinary() {
  const found = RUNE_CANDIDATES.find((candidate) => existsSync(candidate))
  if (!found) throw new Error("Rune binary not found. Tried: " + RUNE_CANDIDATES.join(", ") + ". Build with: cargo build --profile dev-fast -p opencode-desktop --no-default-features --features knobs")
  return found
}

export function newRuneRoot() {
  const root = newTempRoot("axcode-rune-")
  for (const dir of ["home", "appdata", "localappdata", "xdg-data", "xdg-config", "xdg-cache", "xdg-state"]) {
    mkdirSync(path.join(root, dir), { recursive: true })
  }
  return root
}

function runeEnv(root) {
  const env = { ...process.env }
  delete env.AXCODE_DEV_PROFILE
  delete env.AXCODE_DEV_PROFILE_DIR
  env.HOME = path.join(root, "home")
  env.USERPROFILE = path.join(root, "home")
  env.APPDATA = path.join(root, "appdata")
  env.LOCALAPPDATA = path.join(root, "localappdata")
  env.XDG_DATA_HOME = path.join(root, "xdg-data")
  env.XDG_CONFIG_HOME = path.join(root, "xdg-config")
  env.XDG_CACHE_HOME = path.join(root, "xdg-cache")
  env.XDG_STATE_HOME = path.join(root, "xdg-state")
  return env
}

export function runRune(options) {
  const binary = options.binary ?? resolveRuneBinary()
  const root = options.root ?? newRuneRoot()
  const args = options.args ?? []
  const logFile = options.logFile
  const result = spawnSync(binary, args, {
    cwd: options.cwd ?? RUNE_DIR,
    env: { ...runeEnv(root), ...(options.env ?? {}) },
    encoding: "utf8",
    timeout: options.timeoutMs ?? 120000,
    maxBuffer: 32 * 1024 * 1024,
  })
  const record = {
    binary,
    root,
    args,
    status: result.status,
    signal: result.signal ?? null,
    error: result.error ? String(result.error.message ?? result.error) : null,
    stdout: result.stdout ?? "",
    stderr: result.stderr ?? "",
  }
  if (logFile) {
    writeFileSync(logFile, JSON.stringify(record, null, 2) + "\n--- stdout ---\n" + record.stdout + "\n--- stderr ---\n" + record.stderr)
  }
  return record
}

export function snapRune(options) {
  const out = options.out
  mkdirSync(path.dirname(out), { recursive: true })
  const args = [
    "--fixture", options.fixture ?? DEFAULT_FIXTURE,
    "--size", options.size ?? "1440x900",
    "--scale", String(options.scale ?? 1),
    "--theme", options.theme ?? "light",
    "--language", options.language ?? "en",
    "--at", String(options.at ?? 1.5),
  ]
  if (options.playground) args.push("--playground", options.playground)
  else args.push("--scene", options.scene ?? "session")
  if (options.variant) args.push("--variant", options.variant)
  if (options.script) args.push("--script", options.script)
  if (options.pointer) args.push("--pointer")
  if (options.wholeWindow) args.push("--whole-window")
  args.push("--snap", out)
  if (options.tree) args.push("--tree", options.tree)
  return runRune({ ...options, args })
}

const GOLDEN_FIXTURE = path.join(RUNE_DIR, "apps/desktop/assets/golden.json")
const golden = (spec) => ({ fixture: GOLDEN_FIXTURE, ...spec })

export const RUNE_SCREENS = {
  // Golden screenshots are seeded from the Electron parity fixture.
  "new-session": golden({ scene: "draft", at: 1.5 }),
  "session": golden({ scene: "session", at: 1.5 }),
  "settings-general": golden({ scene: "settings-golden", at: 1.5 }),
  "plan-card": golden({ scene: "plan-card", at: 1.6 }),
  "subagent-pane": golden({ scene: "subagent-pane", at: 1.5 }),
  "context-limit-menu": golden({ scene: "context-limit-menu", at: 1.6, script: path.join(import.meta.dir, "scripts/context-limit-menu.json") }),
  "context-panel": golden({ scene: "context-panel", at: 1.5 }),
  "compaction-divider": golden({ scene: "compaction-divider", at: 1.5 }),
}
