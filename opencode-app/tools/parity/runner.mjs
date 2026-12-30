import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs"
import path from "node:path"
import { captureElectron, ELECTRON_SCREENS } from "./capture.mjs"
import { diffPngFiles } from "./diff.mjs"
import { resolveRuneBinary, snapRune, RUNE_SCREENS, newRuneRoot } from "./rune.mjs"

const ROOT = path.resolve(import.meta.dir, "../..")
const GOLDENS_DIR = path.join(ROOT, "tools/parity/goldens/electron-v1")
const REPORTS_DIR = path.join(ROOT, "tools/parity/reports")

function parseArgs(argv) {
  const args = { target: "both", screens: ELECTRON_SCREENS, out: null, updateGoldens: false, threshold: 8, strict: false }
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]
    if (arg === "--target") args.target = argv[++i]
    else if (arg === "--screens") {
      const names = argv[++i].split(",").map((s) => s.trim()).filter(Boolean)
      args.screens = names[0] === "all" ? ELECTRON_SCREENS : names
    } else if (arg === "--out") args.out = path.resolve(argv[++i])
    else if (arg === "--threshold") args.threshold = Number(argv[++i])
    else if (arg === "--update-goldens") args.updateGoldens = true
    else if (arg === "--strict") args.strict = true
    else throw new Error("unknown argument: " + arg)
  }
  return args
}

function summarizeDiff(report) {
  return {
    status: report.differingPixels === 0 && report.sizeMatches ? "pass" : "diff",
    differingPixels: report.differingPixels,
    diffPercent: report.diffPercent,
    maxChannelDelta: report.maxChannelDelta,
    bbox: report.bbox,
    expectedSize: report.expectedSize,
    actualSize: report.actualSize,
  }
}

async function main() {
  const args = parseArgs(process.argv.slice(2))
  if (args.updateGoldens) {
    const manifest = await captureElectron({ outDir: GOLDENS_DIR, screens: args.screens, manifestName: "electron-v1" })
    console.log("updated goldens:", manifest.screens.length, "screens in", GOLDENS_DIR)
    return 0
  }

  const stamp = new Date().toISOString().replaceAll(":", "-").replaceAll(".", "-")
  const outDir = args.out ?? path.join(REPORTS_DIR, stamp)
  mkdirSync(outDir, { recursive: true })

  const report = {
    generatedAt: new Date().toISOString(),
    target: args.target,
    threshold: args.threshold,
    goldens: GOLDENS_DIR,
    screens: args.screens,
    electron: { captured: [], drift: [] },
    rune: [],
    summary: {},
  }

  if (args.target === "electron" || args.target === "both") {
    const electronDir = path.join(outDir, "electron")
    mkdirSync(electronDir, { recursive: true })
    const manifest = await captureElectron({ outDir: electronDir, screens: args.screens, manifestName: "electron-run" })
    report.electron.captured = manifest.screens.map((s) => s.name)
    for (const screen of args.screens) {
      const golden = path.join(GOLDENS_DIR, screen + ".png")
      const actual = path.join(electronDir, screen + ".png")
      if (!existsSync(golden)) {
        report.electron.drift.push({ screen, status: "no-golden", golden })
        continue
      }
      if (!existsSync(actual)) {
        report.electron.drift.push({ screen, status: "missing-capture" })
        continue
      }
      const diffFile = path.join(outDir, "diffs", "electron-vs-golden-" + screen + ".png")
      mkdirSync(path.dirname(diffFile), { recursive: true })
      const result = diffPngFiles(golden, actual, diffFile, { threshold: args.threshold })
      report.electron.drift.push({ screen, diff: diffFile, ...summarizeDiff(result) })
      console.log("electron drift", screen, result.diffPercent + "%", result.differingPixels, "px")
    }
  }

  if (args.target === "rune" || args.target === "both") {
    const runeDir = path.join(outDir, "rune")
    mkdirSync(runeDir, { recursive: true })
    let runeBinary = null
    let runeError = null
    try { runeBinary = resolveRuneBinary() } catch (error) { runeError = String(error.message ?? error) }
    const root = newRuneRoot()
    try {
    for (const screen of args.screens) {
      const spec = RUNE_SCREENS[screen]
      if (!spec || spec.pending) {
        report.rune.push({ screen, status: "missing-rune-screen", reason: spec?.pending ?? "no Rune mapping" })
        console.log("rune missing screen", screen)
        continue
      }
      if (!runeBinary) {
        report.rune.push({ screen, status: "rune-unavailable", error: runeError })
        continue
      }
      const png = path.join(runeDir, screen + ".png")
      const tree = path.join(runeDir, screen + ".tree.json")
      const logFile = path.join(runeDir, screen + ".log.json")
      const record = snapRune({
        binary: runeBinary,
        root,
        out: png,
        tree,
        logFile,
        fixture: spec.fixture,
        scene: spec.scene,
        playground: spec.playground,
        variant: spec.variant,
        at: spec.at,
        theme: "light",
        language: "en",
        size: "1440x900",
        scale: 1,
        script: spec.script,
        wholeWindow: spec.wholeWindow,
      })
      if (!existsSync(png)) {
        report.rune.push({ screen, status: "render-failed", exitStatus: record.status, error: record.error, stderr: record.stderr.slice(-1500), log: logFile })
        console.log("rune render failed", screen, record.status)
        continue
      }
      const golden = path.join(GOLDENS_DIR, screen + ".png")
      if (!existsSync(golden)) {
        report.rune.push({ screen, status: "no-golden", png, tree, log: logFile, note: spec.note })
        continue
      }
      const diffFile = path.join(outDir, "diffs", "rune-vs-electron-" + screen + ".png")
      mkdirSync(path.dirname(diffFile), { recursive: true })
      const result = diffPngFiles(golden, png, diffFile, { threshold: args.threshold })
      const summary = summarizeDiff(result)
      report.rune.push({ screen, status: summary.status === "pass" ? "pass" : "diff", png, tree, log: logFile, diff: diffFile, note: spec.note, ...summary })
      console.log("rune diff", screen, result.diffPercent + "%", result.differingPixels, "px")
    }
    } finally {
      try { rmSync(root, { recursive: true, force: true }) } catch {}
    }
  }

  const electronDiffs = report.electron.drift.filter((item) => item.status !== "pass")
  const runeCompared = report.rune.filter((item) => item.status === "compared" || item.status === "pass" || item.status === "diff")
  const runePending = report.rune.filter((item) => !runeCompared.includes(item))
  report.summary = {
    electronScreens: report.electron.drift.length,
    electronDrift: electronDiffs.length,
    runeCompared: runeCompared.length,
    runePending: runePending.length,
    runePass: runeCompared.filter((item) => item.status === "pass").length,
    runeRenderFailures: report.rune.filter((item) => item.status === "render-failed" || item.status === "rune-unavailable").length,
  }

  writeFileSync(path.join(outDir, "report.json"), JSON.stringify(report, null, 2))
  const lines = [
    "# Parity report",
    "",
    "- Generated: " + report.generatedAt,
    "- Target: " + report.target,
    "- Threshold: " + report.threshold + " (max per-channel delta)",
    "- Summary: " + JSON.stringify(report.summary),
    "",
    "## Electron vs goldens",
    "",
    "| Screen | Status | Diff % | Differing px | Max delta |",
    "| --- | --- | --- | --- | --- |",
    ...report.electron.drift.map((item) =>
      "| " + item.screen + " | " + item.status + " | " + (item.diffPercent ?? "") + " | " + (item.differingPixels ?? "") + " | " + (item.maxChannelDelta ?? "") + " |"
    ),
    "",
    "## Rune vs Electron goldens",
    "",
    "| Screen | Status | Diff % | Differing px | Note |",
    "| --- | --- | --- | --- | --- |",
    ...report.rune.map((item) =>
      "| " + item.screen + " | " + item.status + " | " + (item.diffPercent ?? "") + " | " + (item.differingPixels ?? "") + " | " + (item.note ?? item.reason ?? "") + " |"
    ),
    "",
  ]
  writeFileSync(path.join(outDir, "report.md"), lines.join("\n"))
  console.log("report written:", path.join(outDir, "report.json"))
  console.log("summary:", JSON.stringify(report.summary))

  if (args.strict) {
    if (electronDiffs.length > 0) return 1
    if (runePending.length > 0) return 1
  }
  return 0
}

main().then((code) => { if (code) process.exitCode = code }).catch((error) => { console.error(error); process.exitCode = 1 })
