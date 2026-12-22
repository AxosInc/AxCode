# AxCode

AxCode keeps a chat working when the free-tier allowance runs out. Instead of showing a visible `continue`, it changes the exit IP, checks the new route on a disposable session, and resumes the same conversation. In the interface the app is **AxCode**.

AxCode is built and maintained by **AxosInc**. Everything in this repository is made by AxosInc.

## Downloads

Every build is a GitHub release of this repository. Open the [releases page](https://github.com/AxosInc/AxCode/releases), take the newest one, and run it.

| Platform / Asset | File | Size | SHA-256 | What it is |
|---|---|---|---|---|
| Windows x64 (Desktop) | [`axcode-desktop-win-x64.exe`](https://github.com/AxosInc/AxCode/releases/download/v1.0.16/axcode-desktop-win-x64.exe) | 297 MB | `f086d757772ff3ff18af6a86cf511d585d683223b1a534112adf31f2e2c878d7` | Windows x64 desktop installer |
| Windows x64 (Blockmap) | [`axcode-desktop-win-x64.exe.blockmap`](https://github.com/AxosInc/AxCode/releases/download/v1.0.16/axcode-desktop-win-x64.exe.blockmap) | 320 KB | `08c3e528599d8f8bcf5cae22cdb8a9c80542fd42ce23fb7b18ed1c673915666b` | Delta update blockmap for the installer |
| Auto-Updater Metadata | [`latest.yml`](https://github.com/AxosInc/AxCode/releases/download/v1.0.16/latest.yml) | 350 Bytes | `951d05cb928c04b4a515530f22985cab2a0e69e5ab0dd571199a89e9ef82b8b8` | Release metadata for automatic updates |
| Checksums | [`SHA256SUMS`](https://github.com/AxosInc/AxCode/releases/download/v1.0.16/SHA256SUMS) | 275 Bytes | `049fe0d6582cc44dcdaf77d5a12ac8a7846068dac67c02c9a3b1b3b0314e98f2` | Release checksum manifest |
Verify a download against `SHA256SUMS` before running it. Nothing is code-signed, so the checksum is the only signature there is.

## What it does

- **Keeps the chat alive.** A free-tier limit rotates the exit IP, checks the new address on a throwaway probe session, and resumes the conversation. A recovery continues across a restart.
- **Auto JB.** A model can carry extra instructions from a file. Drop one in a project and it loads like `AGENTS.md`, or point a model at any file in Settings; each jailbreak can re-read every request or stay pinned for the conversation.
- **Plenty of routes.** WARP, Tor, Psiphon, Lantern, SOCKS, or a proxy of your own, with Auto picking the first that answers.
- **Two shells.** The Electron desktop and the native Rune shell share the same engine and the same recovery behaviour.

## Documentation

- [Build from source](docs/build.md) — both versions, from one checkout.
- [Releases and update feeds](docs/releases.md) — what a release publishes and why some files live at the repository root.
- [Repo map](docs/repo-map.md) — every top-level path.

## Star History

<a href="https://www.star-history.com/?repos=axosinc%2Faxcode&type=date&legend=top-left">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=axosinc/axcode&type=date&theme=dark&legend=top-left" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=axosinc/axcode&type=date&legend=top-left" />
   <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=axosinc/axcode&type=date&legend=top-left" />
 </picture>
</a>


## Security and privacy

Nothing is collected and nothing is phoned home. The app talks to the model providers you configure and, when a limit is hit, to the tunnel you picked. Credentials stay on disk in the AxCode profile (`auth.json`, `service.json`) and are never sent anywhere else.

## Credits

AxCode is a fork that stands on two projects:

- [OpenCode](https://github.com/anomalyco/opencode) — the agent, the CLI and the editor UI AxCode is built on.
- [OpenCode-Infinite](https://gitlab.com/jekooo/opencode-infinite) — the free-limit recovery engine and the desktop shells AxCode grew out of.
- [The Storys of Jailbreaks](https://discord.gg/ojailbreaks)
OpenCode is a registered trademark of Anomaly Innovations, Inc.; AxCode is an independent fork, made by AxosInc.

## License

MIT. See [LICENSE](LICENSE).