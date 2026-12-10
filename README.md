# AxCode

AxCode keeps a chat working when the free-tier allowance runs out. Instead of showing a visible `continue`, it changes the exit IP, checks the new route on a disposable session, and resumes the same conversation. In the interface the app is **AxCode**.

AxCode is built and maintained by **AxosInc**. Everything in this repository is made by AxosInc.

## Downloads

Every build is a GitHub release of this repository. Open the [releases page](https://github.com/AxosInc/AxCode/releases), take the newest one, and run it.

| Platform / Asset | File | Size | SHA-256 | What it is |
|---|---|---|---|---|
| macOS (Apple Silicon) | [`axcode-darwin-arm64`](https://github.com/AxosInc/AxCode/releases/download/v1.0.7/axcode-darwin-arm64) | 223 MB | `8f7f7cc382380e8fcd3a42509a5c05716ae3b39f550f815f7d8184cd96e9fe2a` | macOS ARM64 (`darwin-arm64`) binary |
| macOS (Intel) | [`axcode-darwin-x64`](https://github.com/AxosInc/AxCode/releases/download/v1.0.7/axcode-darwin-x64) | 224 MB | `b69a014332416fd1741d27c7451a30714002ead2796184ba5c0390531db59574` | macOS x64 (`darwin-x64`) binary |
| Windows x64 (Desktop) | [`axcode-desktop-win-x64.exe`](https://github.com/AxosInc/AxCode/releases/download/v1.0.7/axcode-desktop-win-x64.exe) | 296 MB | `9c2e7acbe94e63c52f0bca64d6f8e7c48311bd2b740ec6249c28eb258923abce` | Windows x64 desktop build |
| Windows x64 (Blockmap) | [`axcode-desktop-win-x64.exe.blockmap`](https://github.com/AxosInc/AxCode/releases/download/v1.0.7/axcode-desktop-win-x64.exe.blockmap) | 317 KB | `38a17ef399c19adca51c5b47a4438db5875f24c268ed6c13960ab74418f2ead8` | Delta update blockmap for `axcode-desktop-win-x64.exe` |
| Linux ARM64 | [`axcode-linux-arm64`](https://github.com/AxosInc/AxCode/releases/download/v1.0.7/axcode-linux-arm64) | 250 MB | `5a1e4fb4605eacacb29e1e7be8c05adb765cba004899703306d33714e3984921` | Linux ARM64 (`linux-arm64`) binary |
| Linux x64 | [`axcode-linux-x64`](https://github.com/AxosInc/AxCode/releases/download/v1.0.7/axcode-linux-x64) | 256 MB | `6cd0b12aa103ec1b87b0c4f4d25b927740ca8d2bfda6f73ab53dcbe55042bfa5` | Linux x64 (`linux-x64`) binary |
| Windows x64 | [`axcode-windows-x64.exe`](https://github.com/AxosInc/AxCode/releases/download/v1.0.7/axcode-windows-x64.exe) | 259 MB | `9ba9b8b7d2524aa55a607a46531f022d70fa09a59b401e55bc4e9b0af9801c19` | Windows x64 (`windows-x64`) executable |
| Windows launcher | [`AxCode.bat`](https://github.com/AxosInc/AxCode/releases/download/v1.0.7/AxCode.bat) | 580 KB | `dc44985ee713766325b2ed153c6dcc7431fc7d5b91e2d46fc3691ea59209cb8b` | One file, no installation, pulls the `axcode` CLI itself |
| Linux launcher | [`axcode.sh`](https://github.com/AxosInc/AxCode/releases/download/v1.0.7/axcode.sh) | 95 KB | `e3f88c66053305e054e913fdc85f778d079abe5b56795c1c9846ec4f0f09449a` | The same launcher for Linux |
| Auto-Updater Metadata | [`latest.yml`](https://github.com/AxosInc/AxCode/releases/download/v1.0.7/latest.yml) | 349 Bytes | `9c19713722d57a77c3e98bc4f8c449388921b578b5e1167389767777e2e94540` | Release metadata for automatic updates |
| Checksums | [`SHA256SUMS`](https://github.com/AxosInc/AxCode/releases/download/v1.0.7/SHA256SUMS) | � | � | Release checksum manifest |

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