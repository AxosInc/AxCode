# AxCode

AxCode keeps a chat working when the free-tier allowance runs out. Instead of showing a visible `continue`, it changes the exit IP, checks the new route on a disposable session, and resumes the same conversation. In the interface the app is **AxCode**.

AxCode is built and maintained by **AxosInc**. Everything in this repository is made by AxosInc.

## Downloads

Every build is a GitHub release of this repository. Open the [releases page](https://github.com/AxosInc/AxCode/releases), take the newest one, and run it.

| Platform / Asset | File | Size | SHA-256 | What it is |
|---|---|---|---|---|
| Windows x64 (Rune Setup) | [`AxCode-Rune-Setup.exe`](https://github.com/AxosInc/AxCode/releases/download/v2.0.0/AxCode-Rune-Setup.exe) | 191 MB | `2a8feb05ffefb19370f0bf2327d7976e3bb75ee01248a078d0e14963832ba582` | Windows x64 installer for the native Rune shell |
| Windows x64 (Rune Portable) | [`axcode-rune-2.63.0-win-x64.zip`](https://github.com/AxosInc/AxCode/releases/download/v2.0.0/axcode-rune-2.63.0-win-x64.zip) | 190 MB | `ad3d3da7bccbf14ca7a7e5c44ac9b86210716e16671cc379de27e21be7d9091c` | Portable Rune build (zip) |
| Blood Sidecar | [`axcode-sidecar.exe`](https://github.com/AxosInc/AxCode/releases/download/v2.0.0/axcode-sidecar.exe) | 5.9 MB | `a6881f743ef8b7dbb0982db1d00cf7f4e7e250bc189df5516af0bdcdfcd5109b` | Standalone Blood sidecar binary |
| Checksums | [`SHA256SUMS`](https://github.com/AxosInc/AxCode/releases/download/v2.0.0/SHA256SUMS) | 571 Bytes | â€” | Release checksum manifest |
Verify a download against `SHA256SUMS` before running it. Nothing is code-signed, so the checksum is the only signature there is.

## What it does

- **Keeps the chat alive.** A free-tier limit rotates the exit IP, checks the new address on a throwaway probe session, and resumes the conversation. A recovery continues across a restart.
- **Auto JB.** A model can carry extra instructions from a file. Drop one in a project and it loads like `AGENTS.md`, or point a model at any file in Settings; each jailbreak can re-read every request or stay pinned for the conversation.
- **Plenty of routes.** WARP, Tor, Psiphon, Lantern, SOCKS, or a proxy of your own, with Auto picking the first that answers.
- **Native Rune shell.** AxCode ships the Rust/GPU Rune desktop; the previous Electron build is preserved read-only on the `electron-archive` branch.

## Documentation

- [Build from source](docs/build.md) â€” Rune and the Blood sidecar from one checkout.
- [Releases and update feeds](docs/releases.md) â€” what a release publishes and why some files live at the repository root.
- [Repo map](docs/repo-map.md) â€” every top-level path.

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

- [OpenCode](https://github.com/anomalyco/opencode) â€” the agent, the CLI and the editor UI AxCode is built on.
- [OpenCode-Infinite](https://gitlab.com/jekooo/opencode-infinite) â€” the free-limit recovery engine and the desktop shells AxCode grew out of.
- [The Storys of Jailbreaks](https://discord.gg/ojailbreaks)
OpenCode is a registered trademark of Anomaly Innovations, Inc.; AxCode is an independent fork, made by AxosInc.

## License

MIT. See [LICENSE](LICENSE).