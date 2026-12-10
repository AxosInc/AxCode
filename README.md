> [!WARNING]
>
> **IM AM RN WORKING ON FIXING MANY THINGS AS THE OPENCODE API HAS CHANGED ITS RESPONSES SO MANY THINGS ARE BROKEN**
> **This build is unfinished, buggy, and does not work correctly.**
>
> AxCode is an experimental, heavily modified fork of OpenCode, published as-is while it is still being
> built. Known problems at the time of writing: the builtin WARP tunnel pool can hand out dead tunnels
> and stall model requests, switching the connection back to **None** can leave the status bar stuck,
> subagents can sit on "working" without producing output, and the auto-updater feed has never
> completed an end-to-end update on a real install.
>
> Expect incomplete features, broken behaviour, half-finished UI, and data or settings that change
> between builds. Do not use it for anything you depend on. No support is offered and no warranty is
> given; install it only if you are willing to debug it. Upstream OpenCode is at
> <https://github.com/anomalyco/opencode> and is the maintained project.

# AxCode

AxCode keeps a chat working when the free-tier allowance runs out. Instead of showing a visible `continue`, it changes the exit IP, checks the new route on a disposable session, and resumes the same conversation. In the interface the app is **AxCode**.

AxCode is built and maintained by **AxosInc**. Everything in this repository is made by AxosInc.

## Downloads

Every build is a GitHub release of this repository. Open the [releases page](https://github.com/AxosInc/AxCode/releases), take the newest one, and run it.

| Platform / Asset | File | Size | SHA-256 | What it is |
|---|---|---|---|---|
| macOS (Apple Silicon) | [`axcode-darwin-arm64`](https://github.com/AxosInc/AxCode/releases/download/v1.0.8/axcode-darwin-arm64) | 223 MB | `f54342c66f0ddfa6ee60813eb70af081bf15ed7a96f892bc7d3af98c2767d79d` | macOS ARM64 (`darwin-arm64`) binary |
| macOS (Intel) | [`axcode-darwin-x64`](https://github.com/AxosInc/AxCode/releases/download/v1.0.8/axcode-darwin-x64) | 224 MB | `44091fb45699f53b0442db0c9dc25bc1ce2264b9b2868f661ffe96af001639f3` | macOS x64 (`darwin-x64`) binary |
| Windows x64 (Desktop) | [`axcode-desktop-win-x64.exe`](https://github.com/AxosInc/AxCode/releases/download/v1.0.8/axcode-desktop-win-x64.exe) | 296 MB | `6c7e14c8563bd28a2af770ee7d658282a9591507abc24b795388094e1dba97c6` | Windows x64 desktop build |
| Windows x64 (Blockmap) | [`axcode-desktop-win-x64.exe.blockmap`](https://github.com/AxosInc/AxCode/releases/download/v1.0.8/axcode-desktop-win-x64.exe.blockmap) | 318 KB | `37869cb707a1fe7fa6d0599091d4104c7e20eecd7a8210337a4ff99c7417d09a` | Delta update blockmap for `axcode-desktop-win-x64.exe` |
| Linux ARM64 | [`axcode-linux-arm64`](https://github.com/AxosInc/AxCode/releases/download/v1.0.8/axcode-linux-arm64) | 250 MB | `ca3bc95aa3659b3912812716adc93f6d7bf51ea2565bcd48adbe6692198010b2` | Linux ARM64 (`linux-arm64`) binary |
| Linux x64 | [`axcode-linux-x64`](https://github.com/AxosInc/AxCode/releases/download/v1.0.8/axcode-linux-x64) | 256 MB | `2af38c4b999e30c6b6dc2a54db6e8ae994a9069df9641925f63f282d1b8c9ec2` | Linux x64 (`linux-x64`) binary |
| Windows x64 | [`axcode-windows-x64.exe`](https://github.com/AxosInc/AxCode/releases/download/v1.0.8/axcode-windows-x64.exe) | 259 MB | `88efe4c6cc12fddb894f23af167ca24a25ab873499d8c9988a50b4a3cf1fc4f9` | Windows x64 (`windows-x64`) executable |
| Windows launcher | [`AxCode.bat`](https://github.com/AxosInc/AxCode/releases/download/v1.0.8/AxCode.bat) | 580 KB | `dc44985ee713766325b2ed153c6dcc7431fc7d5b91e2d46fc3691ea59209cb8b` | One file, no installation, pulls the `axcode` CLI itself |
| Linux launcher | [`axcode.sh`](https://github.com/AxosInc/AxCode/releases/download/v1.0.8/axcode.sh) | 95 KB | `e3f88c66053305e054e913fdc85f778d079abe5b56795c1c9846ec4f0f09449a` | The same launcher for Linux |
| Auto-Updater Metadata | [`latest.yml`](https://github.com/AxosInc/AxCode/releases/download/v1.0.8/latest.yml) | 349 Bytes | `b2bd7e5df9f3696a04c9f92b17b33606919e67205bfb9fa2f93b6a75451e30dd` | Release metadata for automatic updates |
| Checksums | [`SHA256SUMS`](https://github.com/AxosInc/AxCode/releases/download/v1.0.8/SHA256SUMS) | — | — | Release checksum manifest |

Verify a download against `SHA256SUMS` before running it. Nothing is code-signed, so the checksum is the only signature there is.

## What it does

- **Keeps the chat alive.** A free-tier limit rotates the exit IP, checks the new address on a throwaway probe session, and resumes the conversation. A recovery continues across a restart.
- **Auto JB.** A model can carry extra instructions from a file. Drop one in a project and it loads like `AGENTS.md`, or point a model at any file in Settings; each jailbreak can re-read every request or stay pinned for the conversation.
- **Plenty of routes.** WARP, Tor, Psiphon, Lantern, SOCKS, or a proxy of your own, with Auto picking the first that answers.
- **Two shells.** The Electron desktop and the native Rune shell share the same engine and the same recovery behaviour.

## Quick start

| I wantâ€¦ | Do this |
|---|---|
| The desktop app | run `AxCode-Setup-<version>.exe` |
| A single file in a terminal | run `AxCode.bat` on Windows or `axcode.sh` on Linux |
| To continue a chat after a free-tier limit | turn **Auto** on in the bottom bar |

## Documentation

- [Build from source](docs/build.md) â€” both versions, from one checkout.
- [Releases and update feeds](docs/releases.md) â€” what a release publishes and why some files live at the repository root.
- [Repo map](docs/repo-map.md) â€” every top-level path.

## Security and privacy

Nothing is collected and nothing is phoned home. The app talks to the model providers you configure and, when a limit is hit, to the tunnel you picked. Credentials stay on disk in the AxCode profile (`auth.json`, `service.json`) and are never sent anywhere else.

## Credits

AxCode is a fork that stands on two projects:

- [OpenCode](https://github.com/anomalyco/opencode) â€” the agent, the CLI and the editor UI AxCode is built on.
- [OpenCode-Infinite](https://gitlab.com/jekooo/opencode-infinite) â€” the free-limit recovery engine and the desktop shells AxCode grew out of.

OpenCode is a registered trademark of Anomaly Innovations, Inc.; AxCode is an independent fork, made by AxosInc.

## License

MIT. See [LICENSE](LICENSE).
