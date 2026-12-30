# Blood sidecar vendor notes

Blood is the target runtime for the AxCode sidecar. Source is vendored locally only; nothing is committed or published from `vendor/`.

## Pin

- Repo: `https://github.com/anomalyco/blood`
- Tag: `v0.0.26` (commit `5e39bf1df33b6f948a10ad29dc8060682bf0233d`)
- Checkout: `vendor/blood` (ignored by `.gitignore`, LF endings, shallow clone at the tag)
- Compiler archive: `https://github.com/anomalyco/blood/releases/download/v0.0.26/blood-0.0.26-windows-x86_64.zip` (127,526,587 bytes), extracted to `vendor/blood-compiler/extracted` (ignored)

Clone:

```powershell
git clone --depth 1 --branch v0.0.26 https://github.com/anomalyco/blood.git vendor/blood
```

## Toolchain on this machine

- `blood 0.0.26 (#2be6ca2d, store vintage #33f2e756)` from the Windows release archive.
- LLVM 22.1.6 via `scoop install llvm` at `C:\Users\Matti\scoop\apps\llvm\current\bin` (`clang.exe`, `lld-link.exe`).
- Visual Studio 2022 Community MSVC 14.40 and Windows SDK are present for headers/libs.

Environment for every build:

```powershell
$llvm = 'C:\Users\Matti\scoop\apps\llvm\current\bin'
$env:Path = "$llvm;" + $env:Path
$env:BLOOD_CC = "$llvm\clang.exe"
$blood = 'vendor\blood-compiler\extracted\bin\blood.exe'
$env:BLOOD_STD_STORE = 'vendor\blood-compiler\extracted\share\blood\std-store'
```

## Smoke test (passed)

```powershell
$t = 'C:\Users\Matti\AppData\Local\Temp\axcode\blood-hello'
& $blood new hello
Set-Location $t\hello
& $blood test
& $blood build hello.main -o hello.exe
.\hello.exe
```

Observed output:

```text
ok listed=0 picked=1 executed=1 passed=1 failed=0 skipped=0 refused=0
ok: built hello.main -> hello.exe
hello from hello
```

`hello.exe` is 110,080 bytes.

## Building the sidecar (step 6)

Blood apps are `blood build <entry> -o <exe>`; packages are declared in `package.blood` (`blood pkg add` / `blood pkg lock`) with `deps` and `grants`. Useful packages already present in the vendored tree:

- `pkg/http`: HTTP/1.1 + HTTP/2 server/client, routing, forms, cookies, HTML, SSE. TLS and crypto are pre-alpha and unaudited; binding loopback over plain HTTP matches the TS sidecar (local password auth), so keep it loopback-only.
- `pkg/bsqlite`: SQLite bindings.
- `pkg/jsonrpc`, `pkg/mcp`: framing/session helpers if needed.
- `pkg/crypto`, `pkg/tls`: available but unaudited; avoid exposing beyond loopback.

Build command once the sidecar source exists: `blood build blood.sidecar.main -o dist/blood/axcode-sidecar.exe` with the environment above.

## Gaps and constraints

- Blood is pre-alpha: no backward compatibility before 1.0, ownership checker has known gaps, crypto/TLS unaudited. Windows x86-64 is experimental upstream (compiler/CLI verified here; desktop UI and full test suites last passed on an earlier compiler).
- The release compiler is a binary archive, not built from the vendored source. Building compiler from source needs a Blood seed compiler (macOS/Linux/WSL2) to emit LLVM IR plus `bootstrap.ps1` on Windows; not attempted.
- No Blood sidecar binary exists yet; step 6 creates it. Existing TS sidecar stays the default until conformance passes.
- GNU Windows Rust target for Rune lacks libghostty-vt; Rune was built with the MSVC toolchain instead (see `tools/parity/README.md`).
- `scoop update` reported local bucket dirt and skipped updating buckets; the `llvm` manifest fetched and installed cleanly regardless.
