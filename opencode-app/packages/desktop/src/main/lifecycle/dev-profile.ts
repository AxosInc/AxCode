import { mkdirSync } from "node:fs"
import { homedir } from "node:os"
import path from "node:path"

export interface Profile {
  readonly root: string
  readonly data: string
  readonly config: string
  readonly cache: string
  readonly state: string
  readonly local: string
  readonly userData: string
  readonly sessionData: string
  readonly documents: string
  readonly downloads: string
}

const FLAG = "--dev-profile"
const DEFAULT_DIR = ".axcode-dev"
const FALSEY = new Set(["", "0", "false", "no", "off"])

/**
 * A dev profile is on when the launch asks for it by flag or env. It gets its own tree for every
 * directory the app writes to, so testing never reads or writes the installed app's database,
 * settings, logs, drafts, locks, service registration or proxy engine state.
 */
export function devProfileEnabled(env: NodeJS.ProcessEnv = process.env) {
  return !FALSEY.has((env.AXCODE_DEV_PROFILE ?? "").trim().toLowerCase())
}

/** Root for the dev profile, or undefined when this launch is a normal profile. */
export function devProfileRoot(
  argv: readonly string[] = process.argv,
  env: NodeJS.ProcessEnv = process.env,
  home: string = homedir(),
) {
  const flag = argv.find((arg) => arg === FLAG || arg.startsWith(FLAG + "="))
  if (flag === undefined && !devProfileEnabled(env)) return undefined

  const flagDir = flag?.startsWith(FLAG + "=") ? flag.slice(FLAG.length + 1).trim() : undefined
  const override = flagDir || env.AXCODE_DEV_PROFILE_DIR?.trim()
  return override ? path.resolve(override) : path.join(home, DEFAULT_DIR)
}

export function createProfile(root: string): Profile {
  const profile = {
    root,
    data: path.join(root, "data"),
    config: path.join(root, "config"),
    cache: path.join(root, "cache"),
    state: path.join(root, "state"),
    local: path.join(root, "local"),
    userData: path.join(root, "desktop"),
    sessionData: path.join(root, "desktop", "session"),
    documents: path.join(root, "documents"),
    downloads: path.join(root, "downloads"),
  }

  for (const dir of [
    profile.root,
    profile.data,
    profile.config,
    profile.cache,
    profile.state,
    profile.local,
    profile.userData,
    profile.sessionData,
    profile.documents,
    profile.downloads,
  ])
    mkdirSync(dir, { recursive: true })

  return profile
}

/**
 * Points every path resolver at the dev tree before the first module that caches them loads:
 * TypeScript core reads XDG_* at import, the native addon reads OPENCODE_USER_DATA and
 * LOCALAPPDATA/XDG_STATE_HOME, and the Electron shell reads app.getPath("userData"). Inherited
 * overrides that would route around the profile are cleared.
 */
export function applyDevProfile(profile: Profile, env: NodeJS.ProcessEnv = process.env, platform: NodeJS.Platform = process.platform) {
  env.XDG_DATA_HOME = profile.data
  env.XDG_CONFIG_HOME = profile.config
  env.XDG_CACHE_HOME = profile.cache
  env.XDG_STATE_HOME = profile.state
  if (platform === "win32") env.LOCALAPPDATA = profile.local

  for (const name of [
    "OPENCODE_DB",
    "OPENCODE_CONFIG",
    "OPENCODE_CONFIG_DIR",
    "OPENCODE_CONFIG_CONTENT",
    "OPENCODE_DESKTOP_TEST_ROOT",
    "OPENCODE_DESKTOP_USER_DATA",
    "OPENCODE_DESKTOP_REUSE_SERVICE_FILE",
    "OPENCODE_DESKTOP_REUSE_SERVER",
  ])
    delete env[name]

  env.OPENCODE_USER_DATA = profile.userData
  env.AXCODE_DEV_PROFILE = "1"
  env.AXCODE_DEV_PROFILE_DIR = profile.root
}

export function isDevProfile(env: NodeJS.ProcessEnv = process.env) {
  return env.AXCODE_DEV_PROFILE === "1"
}
