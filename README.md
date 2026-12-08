# AxCode

AxCode keeps a chat working when the free-tier allowance runs out. Instead of showing a visible `continue`, it changes the exit IP, checks the new route on a disposable session, and resumes the same conversation. In the interface the app is **AxCode**.

AxCode is built and maintained by **AxosInc**. Everything in this repository is made by AxosInc.

## Downloads

Every build is a GitHub release of this repository. Open the [releases page](https://github.com/i-love-mods-and-codesss/AxCode/releases), take the newest one, and run it.

| Platform | File | What it is |
|---|---|---|
| Windows 10/11 x64 | `AxCode-Setup-<version>.exe` | One-click installer, per user, updates itself |
| Linux x64 | `AxCode-<version>.AppImage` | Portable, `chmod +x` and run |
| Windows (terminal) | `AxCode.bat` | One file, no installation, pulls the `axcode` CLI itself |
| Linux (terminal) | `axcode.sh` | The same launcher for Linux |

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
