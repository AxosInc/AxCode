# AxCode

AxCode keeps a chat working when the free-tier allowance runs out. Instead of showing a visible `continue`, it changes the exit IP, checks the new route on a disposable session, and resumes the same conversation. In the interface the app is **AxCode**.

AxCode is built and maintained by **AxosInc**. Everything in this repository is made by AxosInc.

## Downloads

Every build is a GitHub release of this repository. Open the [releases page](https://github.com/AxosInc/AxCode/releases), take the newest one, and run it.

| Platform / Asset | File | Size | SHA-256 | What it is |
|---|---|---|---|---|
| macOS (Apple Silicon) | [`axcode-darwin-arm64`](https://github.com/AxosInc/AxCode/releases/download/v1.0.5/axcode-darwin-arm64) | 223 MB | `627f16d9fa1528146b2c37ab437d1fa665666e0dbbba87571b584af20844f7a4` | macOS ARM64 (`darwin-arm64`) binary |
| macOS (Intel) | [`axcode-darwin-x64`](https://github.com/AxosInc/AxCode/releases/download/v1.0.5/axcode-darwin-x64) | 224 MB | `a4c5c67ce80669b5e43d3e822682c391378607323cbeae73d1fc626bb8c47be6` | macOS x64 (`darwin-x64`) binary |
| Windows x64 (Desktop) | [`axcode-desktop-win-x64.exe`](https://github.com/AxosInc/AxCode/releases/download/v1.0.5/axcode-desktop-win-x64.exe) | 296 MB | `8cef36fcab2db2db3a8ce66d6f72fe32b5c61325788c584b8aaf8cc8776b31cc` | Windows x64 desktop build |
| Windows x64 (Blockmap) | [`axcode-desktop-win-x64.exe.blockmap`](https://github.com/AxosInc/AxCode/releases/download/v1.0.5/axcode-desktop-win-x64.exe.blockmap) | 318 KB | `94dfe6b0cd4014aa006b08353d85f6a9b82afd43453c1f732a6fe70bc6f8898f` | Delta update blockmap for `axcode-desktop-win-x64.exe` |
| Linux ARM64 | [`axcode-linux-arm64`](https://github.com/AxosInc/AxCode/releases/download/v1.0.5/axcode-linux-arm64) | 250 MB | `00a3ad1c0507f39613e77af35f36c75248344cb1cc80ede9029802bb0c38328a` | Linux ARM64 (`linux-arm64`) binary |
| Linux x64 | [`axcode-linux-x64`](https://github.com/AxosInc/AxCode/releases/download/v1.0.5/axcode-linux-x64) | 256 MB | `cea92cc708ed348b4a0acc92eab7a49040077717e2dd5f17049a788772e0a6d7` | Linux x64 (`linux-x64`) binary |
| Windows x64 | [`axcode-windows-x64.exe`](https://github.com/AxosInc/AxCode/releases/download/v1.0.5/axcode-windows-x64.exe) | 259 MB | `19c5990a03b25c56b779e771fd306e24b54d7c7c8644ad8d08a8bb19d58a98af` | Windows x64 (`windows-x64`) executable |
| Windows launcher | [`AxCode.bat`](https://github.com/AxosInc/AxCode/releases/download/v1.0.5/AxCode.bat) | 580 KB | `dc44985ee713766325b2ed153c6dcc7431fc7d5b91e2d46fc3691ea59209cb8b` | One file, no installation, pulls the `axcode` CLI itself |
| Linux launcher | [`axcode.sh`](https://github.com/AxosInc/AxCode/releases/download/v1.0.5/axcode.sh) | 95 KB | `e3f88c66053305e054e913fdc85f778d079abe5b56795c1c9846ec4f0f09449a` | The same launcher for Linux |
| Auto-Updater Metadata | [`latest.yml`](https://github.com/AxosInc/AxCode/releases/download/v1.0.5/latest.yml) | 349 Bytes | `1ebf2598e50db0ca2b74455db92f52104dba7e086283fe3d2b955fbe35cd87ad` | Release metadata for automatic updates |
| Checksums | [`SHA256SUMS`](https://github.com/AxosInc/AxCode/releases/download/v1.0.5/SHA256SUMS) | — | — | Release checksum manifest |

Verify a download against `SHA256SUMS` before running it. Nothing is code-signed, so the checksum is the only signature there is.

## What it does

- **Keeps the chat alive.** A free-tier limit rotates the exit IP, checks the new address on a throwaway probe session, and resumes the conversation. A recovery continues across a restart.
- **Auto JB.** A model can carry extra instructions from a file. Drop one in a project and it loads like `AGENTS.md`, or point a model at any file in Settings; each jailbreak can re-read every request or stay pinned for the conversation.
- **Plenty of routes.** WARP, Tor, Psiphon, Lantern, SOCKS, or a proxy of your own, with Auto picking the first that answers.
- **Two shells.** The Electron desktop and the native Rune shell share the same engine and the same recovery behaviour.

## Quick start

| I want… | Do this |
|---|---|
| The desktop app | run `AxCode-Setup-<version>.exe` |
| A single file in a terminal | run `AxCode.bat` on Windows or `axcode.sh` on Linux |
| To continue a chat after a free-tier limit | turn **Auto** on in the bottom bar |

## Documentation

- [Build from source](docs/build.md) — both versions, from one checkout.
- [Releases and update feeds](docs/releases.md) — what a release publishes and why some files live at the repository root.
- [Repo map](docs/repo-map.md) — every top-level path.

## Security and privacy

Nothing is collected and nothing is phoned home. The app talks to the model providers you configure and, when a limit is hit, to the tunnel you picked. Credentials stay on disk in the AxCode profile (`auth.json`, `service.json`) and are never sent anywhere else.

## Credits

AxCode is a fork that stands on two projects:

- [OpenCode](https://github.com/anomalyco/opencode) — the agent, the CLI and the editor UI AxCode is built on.
- [OpenCode-Infinite](https://gitlab.com/jekooo/opencode-infinite) — the free-limit recovery engine and the desktop shells AxCode grew out of.

OpenCode is a registered trademark of Anomaly Innovations, Inc.; AxCode is an independent fork, made by AxosInc.

## License

MIT. See [LICENSE](LICENSE).
