<p align="center">
  <img src="docs/assets/icon.png" alt="AxCode" width="168" />
</p>

<h1 align="center">AxCode</h1>

<p align="center">
  <strong>A desktop AI coding agent that keeps the conversation alive.</strong><br/>
  Native Rust shell (Rune) · Blood sidecar · automatic free-limit recovery
</p>

<p align="center">
  <a href="https://github.com/AxosInc/AxCode/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/AxosInc/AxCode?style=flat-square&color=6f6ff7" /></a>
  <a href="https://github.com/AxosInc/AxCode/releases/latest"><img alt="Platform" src="https://img.shields.io/badge/platform-Windows%20x64-3a9df5?style=flat-square" /></a>
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/license-MIT-22d2ee?style=flat-square" /></a>
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-4a3fc4?style=flat-square&logo=rust&logoColor=white" />
</p>

---

AxCode is a desktop coding agent built by **AxosInc**. When a free-tier model limit runs out, AxCode does not stop the session and ask you to press continue: it rotates the exit route, checks the new address on a throwaway probe session, and resumes the same conversation. Everything in this repository is made by AxosInc.

## Download

**Windows x64** - one installer, no separate sidecar download.

<p align="center">
  <a href="https://github.com/AxosInc/AxCode/releases/latest/download/AxCode-Rune-Setup.exe">
    <img alt="Download AxCode Rune Setup" src="https://img.shields.io/badge/Download-AxCode%20Rune%20Setup-6f6ff7?style=for-the-badge&logo=windows&logoColor=white" />
  </a>
</p>

| File | Size | SHA-256 | What it is |
|---|---|---|---|
| [`AxCode-Rune-Setup.exe`](https://github.com/AxosInc/AxCode/releases/latest/download/AxCode-Rune-Setup.exe) | 193.8 MB | `c1ca1b0e910ee50b8291e78c6794cf93b7ff46f397f1e2136ccb2bda0d53855b` | Windows x64 installer for the native Rune shell. Installs the app, CLI and bundled Blood sidecar together. |
| [`AxCode-Rune-Setup.exe.blockmap`](https://github.com/AxosInc/AxCode/releases/latest/download/AxCode-Rune-Setup.exe.blockmap) | 208.7 KB | - | Differential update block map referenced by `latest.yml`. |
| [`SHA256SUMS`](https://github.com/AxosInc/AxCode/releases/latest/download/SHA256SUMS) | - | - | Checksum for the setup. |
| [`latest.yml`](https://github.com/AxosInc/AxCode/releases/latest/download/latest.yml) | - | - | Update feed. Existing Electron installs see the update and install this Rune release. |

The setup installs per user to `%LOCALAPPDATA%\Programs\ai.axcode.desktop`, replacing an existing Electron install in place: shortcuts, Apps & features entry, `axcode://` protocol and the profile (`sessions`, drafts, settings, providers) carry over. Updates replace the whole install folder, including the bundled sidecar and CLI, after stopping any running app or helper processes.

Verify the download against `SHA256SUMS`. Nothing is code-signed, so the checksum is the only signature there is.

Need to build from source? See [Build from source](docs/build.md).

## Activity

<p align="center">
  <img src="https://axstats.hehe0399.cc/activity.svg" alt="AxCode development activity heatmap" width="100%" />
</p>

## Star history

<p align="center">
  <img src="https://axstats.hehe0399.cc/star-history.svg" alt="AxCode GitHub star history" width="100%" />
</p>

## What it does

| Feature | Detail |
|---|---|
| **Keeps the chat alive** | A free-tier limit rotates the exit IP, probes the new address on a disposable session, and resumes the conversation. Recovery survives a restart. |
| **Auto JB** | Load extra model instructions from a project file like `AGENTS.md`, or point a model at any file in Settings. Each jailbreak can re-read every request or stay pinned for the conversation. |
| **Plenty of routes** | WARP, Tor, Psiphon, Lantern, SOCKS, or a proxy of your own. Auto picks the first route that answers. |
| **Build, Plan, Auto** | Switch the composer between direct execution, a reviewed plan with explicit gates, and autonomous runs. |
| **Subagents** | Child sessions run in their own pane with live progress, steering and cancel. |
| **Compaction and context** | A visible compaction divider, context-limit menu and session continuity across restarts. |
| **Native Rune shell** | AxCode ships the Rust/GPU Rune desktop. The previous Electron build is preserved read-only on the `electron-archive` branch. |

## Updating from Electron

Electron builds read `latest.yml` from the latest GitHub release. That feed now points at `AxCode-Rune-Setup.exe`, so clicking install on an Electron install downloads and runs the Rune setup. The setup is silent-safe under the Electron updater (`--updated`, `/S`, `--force-run`), replaces Electron at the same install root, keeps the existing profile and providers, and starts AxCode when the install finishes.

## Security and privacy

Nothing is collected and nothing is phoned home. The app talks to the model providers you configure and, when a limit is hit, to the tunnel you picked. Credentials stay on disk in the AxCode profile (`auth.json`, `service.json`) and are never sent anywhere else.

## Documentation

- [Build from source](docs/build.md) - Rune and the Blood sidecar from one checkout.
- [Releases and update feeds](docs/releases.md) - what a release publishes, how Electron and Rune update, and the root-level files kept for existing installs.
- [Repo map](docs/repo-map.md) - every top-level path.

## Credits

AxCode is a fork that stands on two projects:

- [OpenCode](https://github.com/anomalyco/opencode) - the agent, the CLI and the editor UI AxCode is built on.
- [OpenCode-Infinite](https://gitlab.com/jekooo/opencode-infinite) - the free-limit recovery engine and the desktop shells AxCode grew out of.
- [The Storys of Jailbreaks](https://discord.gg/ojailbreaks)

OpenCode is a registered trademark of Anomaly Innovations, Inc. AxCode is an independent fork, made by AxosInc.

## License

MIT. See [LICENSE](LICENSE).
