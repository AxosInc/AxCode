# Releases and update feeds

Every user-facing build is a GitHub release of this repository. A release publishes four assets:

| Asset | Purpose |
|---|---|
| `AxCode-Rune-Setup.exe` | Windows x64 installer. Embeds the Rune app, the bundled CLI and the Blood sidecar (`axcode-sidecar.exe`) in one payload. |
| `AxCode-Rune-Setup.exe.blockmap` | Differential update block map for the setup, served next to it as `<setup-url>.blockmap` and read by electron-updater. |
| `SHA256SUMS` | SHA-256 of the setup. |
| `latest.yml` | electron-updater feed used by existing Electron installs to discover and install this Rune release. |

The standalone sidecar and portable zip are no longer published. The setup stages everything into the install folder, so a setup or in-app update refreshes the app, CLI and sidecar together.

## `latest.yml` - Electron -> Rune handoff

Electron builds read `<feed>/latest.yml` from:

```
https://github.com/AxosInc/AxCode/releases/latest/download
```

The asset is a standard electron-updater manifest (`version`, `files` with `url`, `sha512`, `size`, plus `path`, `sha512`, `releaseDate`). Its `url` is `AxCode-Rune-Setup.exe`, paired with the release asset `AxCode-Rune-Setup.exe.blockmap` for differential downloads. Pressing update in an Electron install downloads the Rune setup and runs it with electron-updater's arguments:

```
--updated /NCRC [ /S ] [ --force-run ]
```

The Rune setup accepts those: `/S` makes it silent, `--updated` installs silently and launches Rune afterwards so the Electron handoff ends with Rune open, `--force-run` launches after a silent install, and unknown flags are ignored. The installed Electron app is left in place; Rune installs to its own folder and becomes the app the user runs.

`version` in `latest.yml` is the release version (`2.0.1` for release `v2.0.1`, `2.0.0` for `v2.0.0`). It stays above every released Electron version (`1.0.18` and earlier) so the update is offered.

## Install and update behavior

- Default install folder: `%LOCALAPPDATA%\Programs\OpenCode Rune`, with receipt `install.json`.
- Before replacing files, both the setup and the Rune updater stop processes running from the install folder, plus helper images (`opencode-cli.exe`, `axcode-sidecar.exe`, `axcode-cli.exe`, `opencode-desktop-thin.exe`) running from the app-data folders where the staged CLI lives.
- The update swaps the whole install folder, then registers shortcuts, Apps & features entry and URL scheme. A stale sidecar or CLI cannot survive an update.
- Nothing is code-signed; the updater trusts the archive by its SHA-256 from the HTTPS feed.

## Root-level files kept for existing installs

- `latest.yml` at the repository root mirrors the release feed for tools that read `raw/main/latest.yml`.
- `latest-rune.yml` is the legacy Rune manifest (GitLab generic registry targets). Left in place for existing readers; the GitHub setup is the current distribution channel.
- `themes/themes.txt` and `langs/*.json` are downloaded by the terminal launchers from `raw/main`.
- `AxCode.bat` and `axcode.sh` are the published launchers; `.bat` updates itself from the release permalink.
- `SHA256SUMS` at the root mirrors the release checksum for the current setup.

## Versioning

- The Rune desktop follows its own app version (`2.63.1` for `v2.0.1`); the release tag is `v2.0.1`.
- The Electron desktop has its own line (`1.0.18` was the last Electron release), preserved read-only on `electron-archive`.
- `latest.yml` reports the release version (`2.0.1` for `v2.0.1`), so Electron's updater sees a newer build and installs the Rune setup. The Rune app itself still reports its own version (`2.63.1`).
