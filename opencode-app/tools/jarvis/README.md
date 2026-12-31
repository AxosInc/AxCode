# Jarvis — local voice assistant

A small, self-contained voice assistant for this workspace:

- **Listen**: microphone speech-to-text (Windows SAPI dictation recognizer, OpenAI-compatible `/audio/transcriptions` with a recorded WAV, or lightweight local models — faster-whisper `tiny.en` and Moonshine ONNX).
- **Answer**: configurable assistant backend — local AxCode/OpenCode sidecar first, `opencode run` CLI next, any OpenAI-compatible `/chat/completions` endpoint, or an offline `echo` backend.
- **Pick a model and thinking level**: `--model provider/model#variant` / `--thinking low|medium|high`, or select from the live catalog in the HUD.
- **Speak**: text-to-speech through Windows SAPI (`System.Speech`, built into Windows 11 via Windows PowerShell), optional OpenAI-compatible `/audio/speech` and `edge-tts`, or lightweight local ONNX models (Kokoro-82M int8, Piper).
- **Local speech**: GPU/CPU friendly on-device STT/TTS installed into `<stateDir>/local/` with one command — no API key, nothing sent off the machine.
- **Remember**: persistent sessions — sidecar sessions are reused across restarts, CLI runs continue one persisted session — plus bounded local history stored as JSON in its own state directory, never in the AxCode app profile.
- **System instructions**: editable system prompt (`--system` / `JARVIS_SYSTEM_PROMPT` / HUD textarea). Sidecar sessions receive it as a durable instruction entry, OpenAI-compatible calls as a system message, CLI templates as `{system}`.
- **Exit cleanly**: `/quit`, Ctrl+C, temp files cleaned up, history saved.

It shares the repo toolchain (Bun/Node, zero npm dependencies) and lives beside `tools/parity` and `tools/blood`. The repo also has an audio pipeline in `packages/ai` (`@axcode/ai` experimental speech/transcription), a sidecar `voice` protocol group, and Windows voice-typing in `crates/infinite-core/src/dictate.rs`; Jarvis deliberately stays standalone and local at the microphone/speaker edge so it works without changing the app or its protocol.

## Requirements

- Windows 10/11 with Windows PowerShell 5.1 (`powershell.exe`), which ships `System.Speech` (SAPI voices + recognition). Windows 11 usually has an en-US voice/recognizer if the English language pack is installed.
- Bun (or Node 18+; the entry uses only built-in modules and `fetch`).
- A microphone for live listening. Text mode works with no microphone.
- Optional: an OpenAI-compatible endpoint (`JARVIS_LLM_BASE_URL` / `JARVIS_LLM_API_KEY` / `JARVIS_LLM_MODEL`), a local sidecar (`JARVIS_SIDECAR_URL` / `JARVIS_SIDECAR_PASSWORD`), or the `opencode` CLI on PATH.
- Optional local speech: a system Python 3.9+ (`python` or `py`; override with `JARVIS_PYTHON`). No NVIDIA GPU needed — CPU works; `cuda`/`directml` are selectable where an ONNX GPU runtime is installed.

## Run on Windows

From the repository root (use a dev/isolated sidecar profile; Jarvis never starts or touches the desktop app):

```powershell
cd opencode-app

# Push-to-talk loop: press Enter to talk, or type a prompt. /reset /history /quit
bun run tools/jarvis/main.mjs

# One-shot text turn, reply printed and spoken
bun run tools/jarvis/main.mjs --text "What is on my plan for today?"

# Wake-word loop ("jarvis ..." followed by the request)
bun run tools/jarvis/main.mjs --wake

# TTS smoke test: speak aloud or write a WAV
bun run tools/jarvis/main.mjs --say "Hello, I am Jarvis."
bun run tools/jarvis/main.mjs --say "Hello, I am Jarvis." --out C:\Temp\jarvis-hello.wav

# STT smoke test: one microphone utterance, or a WAV file
bun run tools/jarvis/main.mjs --listen
bun run tools/jarvis/main.mjs --transcribe C:\Temp\jarvis-hello.wav

# Show resolved config, voices/recognizers/backends, models and local provider readiness
bun run tools/jarvis/main.mjs --doctor

# Override system instructions
bun run tools/jarvis/main.mjs --system "You are Ben, terse and exact." --text "hello"

# Discover models from the configured backend (sidecar, OpenAI, or CLI)
bun run tools/jarvis/main.mjs --models

# Choose a model and thinking level
bun run tools/jarvis/main.mjs --model openai/gpt-5#high --thinking high --text "hello"
bun run tools/jarvis/main.mjs --panel --model opencode/big-pickle --thinking medium

# Text-only fallback when no microphone/speakers are available
bun run tools/jarvis/main.mjs --text "hello" --dry-run --backend echo

# Local speech models: install into <stateDir>/local (venv + model files)
bun run tools/jarvis/main.mjs --setup-local kokoro
bun run tools/jarvis/main.mjs --setup-local piper
bun run tools/jarvis/main.mjs --setup-local faster-whisper
bun run tools/jarvis/main.mjs --setup-local moonshine
bun run tools/jarvis/main.mjs --setup-local all

# Use them
bun run tools/jarvis/main.mjs --tts kokoro --say "Hello, I am Jarvis." --out C:\Temp\jarvis.wav
bun run tools/jarvis/main.mjs --stt faster-whisper --transcribe C:\Temp\jarvis.wav
bun run tools/jarvis/main.mjs --tts piper --stt moonshine --text "local pipeline check"
```

`.\run.ps1` in this folder is a convenience wrapper for the same commands.

## HUD panel

The voice stack also ships an Iron Man style local control deck:

```powershell
cd opencode-app
bun run tools/jarvis/main.mjs --panel          # http://127.0.0.1:17420/
bun run tools/jarvis/main.mjs --panel --port 17421
# or from this folder:
bun run panel
```

- Binds **127.0.0.1 only** (`JARVIS_PANEL_PORT` or `--port`, default `17420`; if the port is taken it probes upward). Live state is pushed over Server-Sent Events at `/api/events`; `/api/state` returns the same snapshot as JSON.
- **Status core (Iron Man 3D view)**: `public/ironman.js` draws a procedural arc reactor in raw WebGL with zero dependencies and zero network: a white-hot fresnel core, segmented spinning rings with per-ring tilt, orbital rings, pulsing core coils, a 760-particle field and pointer parallax. Colour, spin rate and energy envelope follow the live state — `idle` (cyan, slow), `listening` (green, ripple pulses), `thinking` (amber, fast spinner pulses), `speaking` (bright cyan, syllable-like amplitude cadence). The bottom caption shows the live output level. When WebGL is unavailable the original SVG/CSS reactor is shown instead; `prefers-reduced-motion` damps animation, parallax and spin without removing the colour state. Header badges show backend, model, last-turn latency and turn count.
- **Input controls**: PTT / wake word / text-only segmented switch; wake word and push-to-talk key fields; STT engine (auto, SAPI, OpenAI-compatible, faster-whisper, Moonshine, off), STT base URL/model and language/culture; microphone device picker populated from Windows `winmm` input devices (system default plus every enumerated device). The push-to-talk button (or the configured key outside a text field) captures one microphone utterance and runs the turn; `Esc` cancels. In text-only mode type in the composer.
- **Backend controls**: auto / sidecar / CLI / OpenAI-compatible / echo, sidecar URL, password, agent, LLM base URL and model, CLI command, argument template, agent and model. API keys stay in environment variables (`JARVIS_LLM_API_KEY`, `JARVIS_STT_API_KEY`, `JARVIS_TTS_API_KEY`) and are never written to panel settings. OpenAI-compatible local endpoints (for example Ollama/LM Studio) need no API key.
- **Sessions + system instructions**: the HUD `SESSION` readout shows the active session id/mode; `RESET HISTORY` clears local history, deletes the sidecar session, and starts a fresh one next turn. The backend card has a multiline `System instructions` field persisted as `systemPrompt` in panel settings and applied on the next turn (sidecar: `PUT /api/experimental/session/:id/instructions/entries/jarvis` with `{value}`; empty removes the entry; OpenAI: system message).
- **Model + thinking**: `MODEL` lists every chat model discovered from the active backend (`GET /api/model` + `GET /api/provider` for the sidecar, `/models` for OpenAI-compatible, `opencode models` for CLI); `THINKING` lists the selected model's declared variants (or off/low/medium/high/max as a fallback). `REFRESH MODELS` re-queries the backend (`POST /api/catalog/refresh`). The selection is applied to the sidecar session on create (`{model:{providerID,id,variant}}`) and on switch (`POST /api/session/:id/model`), passed with every prompt, sent as `reasoning_effort` to OpenAI-compatible endpoints, and passed as `--model provider/model#variant` to the CLI.
- **Voice output**: TTS engine selector (auto, SAPI, OpenAI-compatible, edge-tts, Kokoro, Piper, off), installed SAPI voice picker, rate, speak toggle (same as mute), OpenAI TTS model/voice, edge voice and local voice/device fields. `TEST VOICE` speaks a short line with the current settings.
- **Local speech panel**: `LOCAL SPEECH` shows readiness for Kokoro, Piper, faster-whisper and Moonshine (`GET /api/local`) with a `PREPARE`/`REPAIR` button per provider (`POST /api/local/prepare`) that creates the venv, installs the package and downloads only that provider's model files with live progress over SSE. Device selector: `auto` / `cpu` / `cuda` / `directml` (`ONNX_PROVIDER`).
- **Activity**: transcript feed with user/Jarvis/error/system entries, push-to-talk button, `STOP SPEAKING` (aborts the active TTS process or request), `MUTE` (speak toggle), `RESET HISTORY` (clears local history, server session and feed), `REFRESH HARDWARE` (re-enumerates devices, voices and recognizers).
- **Persistence**: every control writes `<stateDir>/panel-settings.json` (default `%LOCALAPPDATA%\axcode-jarvis`, overridable via `JARVIS_STATE_DIR` or `--state-dir`). Conversation history stays in `<stateDir>/history.json`; both use the existing config and history modules. The sidecar password is stored locally in that panel settings file so the panel can reconnect; it is redacted from every API response and never echoed back to the browser.
- **Wake listener**: with input mode set to wake, `ARM WAKE LISTENER` (or selecting wake mode) starts a server-side listening loop: each captured utterance containing the wake word (e.g. `jarvis what is on my plan`) is sent as a turn; a bare wake word listens for the next utterance. Stop it with the same button or by switching input mode. Wake listening and PTT need the panel server process alive and Windows speech components.
- **Testing hooks**: `JARVIS_PANEL_SKIP_HARDWARE=1` skips the Windows voice/device enumeration (tests use this plus `--port 0`); `--port 0` binds an ephemeral port. None of this touches the installed Electron/Rune apps.

New panel environment variables: `JARVIS_PANEL_PORT` (default `17420`), `JARVIS_PANEL_SKIP_HARDWARE` (set to `1` to skip device/voice probing).

### Backend selection and configuration

Nothing is hardcoded; all configuration is environment variables and flags. See `--help` for the full list.

| Setting | Environment | Flag | Default |
| --- | --- | --- | --- |
| Backend | `JARVIS_BACKEND` | `--backend` | `auto` |
| Sidecar URL / password | `JARVIS_SIDECAR_URL`, `JARVIS_SIDECAR_PASSWORD` | — | discovered from `JARVIS_SIDECAR_SERVICE_FILE`, `OPENCODE_DESKTOP_REUSE_SERVICE_FILE`, `AXCODE_STATE_DIR`, `~/.local/state/axcode/`, `%LOCALAPPDATA%/axcode/` |
| Sidecar agent | `JARVIS_SIDECAR_AGENT` | — | `build` |
| CLI command | `JARVIS_CLI_CMD` | — | `opencode` |
| CLI argument template | `JARVIS_CLI_ARGS` | — | `run [--agent X] [--model Y] <prompt>`; JSON array or quoted string using `{prompt}` / `{model}` |
| LLM endpoint | `JARVIS_LLM_BASE_URL`, `JARVIS_LLM_API_KEY`, `JARVIS_LLM_MODEL` | — | `https://api.openai.com/v1`, unset, `gpt-4o-mini` |
| Model reference | `JARVIS_MODEL` | `--model` | backend default |
| Thinking level | `JARVIS_THINKING` | `--thinking` | model default |
| System instructions | `JARVIS_SYSTEM_PROMPT` | `--system` | built-in concise Jarvis prompt |
| TTS provider | `JARVIS_TTS` | `--tts` | `auto` (`sapi` on Windows) |
| TTS voice / rate | `JARVIS_VOICE`, `JARVIS_TTS_RATE` | `--voice`, `--rate` | system default, `0` |
| OpenAI TTS | `JARVIS_TTS_BASE_URL`, `JARVIS_TTS_API_KEY`, `JARVIS_TTS_MODEL`, `JARVIS_TTS_VOICE` | — | LLM endpoint/key, `tts-1`, `alloy` |
| edge TTS | `JARVIS_EDGE_VOICE` | — | `en-US-AriaNeural` |
| STT provider | `JARVIS_STT` | `--stt` | `auto` (`sapi` on Windows) |
| STT language | `JARVIS_STT_CULTURE` | — | `en-US` |
| OpenAI STT | `JARVIS_STT_BASE_URL`, `JARVIS_STT_API_KEY`, `JARVIS_STT_MODEL` | — | LLM endpoint/key, `whisper-1` |
| Local venv Python | `JARVIS_PYTHON` | — | system `python` (Python 3.9+) |
| Local speech device | `JARVIS_LOCAL_DEVICE` | — | `auto` (`cpu`/`cuda`/`directml` selectable) |
| Local voice | `JARVIS_LOCAL_VOICE` | — | `af_sarah` (Kokoro); Piper defaults to `en_US-amy-medium` |
| Local STT model | `JARVIS_LOCAL_STT_MODEL` | — | `tiny.en` (faster-whisper) / `moonshine/tiny` |
| State dir | `JARVIS_STATE_DIR` | `--state-dir` | `%LOCALAPPDATA%\axcode-jarvis` (Windows) |
| History size | `JARVIS_MAX_HISTORY` | — | `20` messages |
| Backend timeout | `JARVIS_BACKEND_TIMEOUT_MS` | `--timeout-ms` | `120000` |
| Listen / record | `JARVIS_LISTEN_TIMEOUT_MS`, `JARVIS_RECORD_SECONDS` | — | `10000` ms, `6` s |
| Wake word | `JARVIS_WAKE_WORD` | — | `jarvis` |
| No speech / text only | `JARVIS_NO_SPEAK`, `JARVIS_DRY_RUN` | `--no-speak`, `--dry-run` | off |

**Auto backend order**: sidecar (if URL/service file resolves) → CLI (if the command exists on PATH) → OpenAI-compatible (if a key or custom base URL is set) → `echo` (offline deterministic, useful for smoke testing). Pick explicitly with `--backend`.

**Sidecar calls** follow `tools/parity/CONTRACT.md`: HTTP Basic `opencode:<password>`, `GET /api/model` + `GET /api/provider` for the catalog, `POST /api/session` `{ title, agent, model? }`, `GET /api/session/:id` to verify a persisted session exists, `PUT/DELETE /api/experimental/session/:id/instructions/entries/jarvis` for system instructions, `POST /api/session/:id/model` `{ model }` on selection change, `POST /api/session/:id/prompt` `{ text, model? }`, then `GET /api/session/:id/message` polled until an assistant text message (or a failed idle message) appears. The session id is persisted in `<stateDir>/sessions.json` keyed by sidecar URL and reused across process restarts; `reset` deletes the remote session and clears the stored id. Local history is still recorded in `history.json`. Sidecar discovery checks `JARVIS_SIDECAR_SERVICE_FILE`, `OPENCODE_DESKTOP_REUSE_SERVICE_FILE`, `AXCODE_STATE_DIR`, `~/.local/state/axcode/service[-prod].json` and `%LOCALAPPDATA%/axcode/service[-prod].json`; set `JARVIS_SIDECAR_DISCOVERY=0` to restrict it to the explicit URL/service file.

**CLI calls** run `opencode run --agent X --session <id> --model provider/model#variant <prompt>` in the current directory. A session id (`ses_...`) is generated and persisted in `<stateDir>/sessions.json` per CLI command/agent so turns continue the same server-side session; `reset` clears it. Supply `JARVIS_CLI_ARGS` (for example `'["run","--agent","build","--session","{session}","--model","{model}","{prompt}"]'`) to change flags; tokens are `{prompt}`, `{model}`, `{session}`, `{system}`. System instructions are only sent to the CLI when the template includes `{system}` (or through the chosen agent). `JARVIS_CLI_CMD` selects a different executable.

**Thinking levels** are normalized (`off`/`default` clear the variant) and parsed from `provider/model#variant`. Sidecar models carry their declared `variants[].id`; OpenAI-compatible endpoints accept `low`/`medium`/`high` as `reasoning_effort`.

### Microphone notes

- `--stt sapi` (default on Windows) uses `System.Speech.Recognition.SpeechRecognitionEngine` with `DictationGrammar`, choosing the recognizer matching `JARVIS_STT_CULTURE` (falls back to the system recognizer). Press Enter, speak one utterance, pause; it returns a transcript or "(no speech recognized)".
- `--stt openai` records `JARVIS_RECORD_SECONDS` of 16 kHz mono WAV over `winmm`, then posts it to `/audio/transcriptions`.
- `--stt faster-whisper` / `--stt moonshine` record the same WAV with `winmm` and transcribe locally through the venv helper.
- Speech recognition quality depends on the installed language pack. If `--doctor` shows no matching recognizer, install the Windows Speech language or use a local model or `--transcribe`/`--text`.

### TTS notes

- `--tts sapi` uses the selected SAPI voice (check `--doctor` for names). `--say ... --out file.wav` writes a WAV without playing it.
- `--tts openai` posts to `/audio/speech` with `response_format: wav` and plays the returned WAV through `SoundPlayer`.
- `--tts edge` requires the `edge-tts` CLI (set `JARVIS_EDGE_TTS` to its path); output is MP3 played through `PresentationCore` `MediaPlayer`. Optional and best-effort.
- `--tts kokoro` uses Kokoro-82M int8 ONNX (`kokoro-v1.0.int8.onnx` ~114 MB + `voices-v1.0.bin` ~28 MB) through `kokoro-onnx`; ~300 MB RAM, near real-time on CPU. `af_sarah` is the default voice; `lang` is derived from the voice prefix.
- `--tts piper` uses `piper-tts` with the default `en_US-amy-medium` voice from `hf.co/rhasspy/piper-voices` (ONNX + JSON config downloaded on setup). Fastest CPU option.

### Local speech setup

Local STT/TTS providers share one isolated Python virtual environment under `<stateDir>/local/venv` and store model files under `<stateDir>/local/models/` — nothing is installed into the system Python and models are not committed. Run `--setup-local <provider|all>` once (or press `PREPARE` in the panel). The provider status probe only reports readiness; `--doctor` and `GET /api/local` show what is installed. `auto`/`cpu` works everywhere, and `cuda`/`directml` are passed as `ONNX_PROVIDER` where an ONNX GPU runtime is installed.

- `faster-whisper` `tiny.en` int8 is downloaded to `<stateDir>/local/models/faster-whisper`. The helper decodes WAV with the standard library because faster-whisper 1.2.x passes a `metadata_errors` argument newer PyAV builds reject.
- `moonshine` uses `useful-moonshine-onnx` (`moonshine/tiny` quantized encoder/decoder ONNX). Smallest and fastest CPU recognizer.

## Files

- `main.mjs` — CLI entry, interactive push-to-talk loop, wake-word loop, doctor, models, setup-local, one-shot modes.
- `src/config.mjs` — env/flag config, local config section and sidecar service discovery.
- `src/audio.mjs` — provider wrappers; calls `src/speech.ps1` for SAPI TTS/STT, `winmm` recording, and playback; OpenAI/edge local HTTP calls.
- `src/speech.ps1` — Windows PowerShell helper. JSON on stdin, one JSON object on stdout: `voices`, `recognizers`, `tts`, `stt`, `record`, `play-wav`, `play-media`.
- `src/panel.mjs` — panel HTTP server (`Bun.serve`), settings persistence, controller, SSE stream, API routes.
- `public/index.html`, `public/panel.css`, `public/panel.js`, `public/ironman.js` — HUD interface (dark navy/cyan/amber, procedural WebGL arc reactor with SVG fallback, grid/scanlines, monospace controls, model/thinking/local speech panel, transcript).
- `src/local.mjs` — local speech paths, Python discovery, provider readiness, venv/model setup, WAV helpers for local STT/TTS.
- `src/local_tts.py`, `src/local_stt.py` — JSON-in/JSON-out helpers for Kokoro/Piper and faster-whisper/Moonshine.
- `src/backend.mjs` — sidecar, OpenAI-compatible, CLI, and echo backends; model catalog and thinking normalization.
- `src/assistant.mjs` — turn orchestration and history updates.
- `src/history.mjs` — bounded JSON conversation history.
- `test/jarvis.test.mjs`, `test/panel.test.mjs` — unit and integration tests (temp dirs and local mock servers only).
- `smoke.mjs` — standalone temp-dir smoke check (echo turn, SAPI voices/recognizers, TTS WAV, STT round-trip).
- `run.ps1` — wrapper to launch from PowerShell.

## Verify

from `opencode-app/tools/jarvis`:

```powershell
bun test
bun run smoke.mjs
```

Both use temp directories only; the mock sidecar/OpenAI servers bind loopback ephemeral ports and the tests never touch the installed AxCode/Electron app, its profile, or real sessions. History writes go to `--state-dir`/`JARVIS_STATE_DIR`. The speech smoke test generates a WAV with SAPI, verifies the RIFF/WAVE header, and (when an en-US recognizer is installed) transcribes it back.

## Known gaps

- Real microphone capture and live wake-word accuracy need physical mic hardware; CI/text mode and the WAV round-trip verify the pipeline without it.
- SAPI recognition quality is modest (desktop dictation grammar); use an OpenAI-compatible or local STT model for better accuracy.
- `edge-tts` playback through `PresentationCore` is best-effort and not exercised by the tests.
- CLI system instructions are only passed when the argument template includes `{system}`; the default `opencode run` has no system-prompt flag, so use an agent for persistent persona there.
- Instruction-entry sync is skipped automatically on sidecars that do not expose the experimental instructions route (404/405/501), so system instructions then only apply to OpenAI-compatible backends.
- Sidecar mode assumes the contract in `tools/parity/CONTRACT.md`; if a sidecar version changes message shapes, `extractMessageText` in `src/backend.mjs` is the single place to adapt.
- Local models are downloaded on demand, not bundled. This machine (no NVIDIA GPU) passed Kokoro, Piper, faster-whisper and Moonshine smoke runs on CPU; `cuda`/`directml` device selection is wired through `ONNX_PROVIDER` but untested without a GPU.
- Moonshine has `tiny`/`base` only (`base` is best-effort); recognition accuracy is below faster-whisper `small` but latency is lower.
- The 3D reactor falls back to SVG when WebGL is missing; headless screenshot verification confirms the frame renders, and the amplitude envelope is procedural (derived from state, not from the microphone/TTS waveform).
