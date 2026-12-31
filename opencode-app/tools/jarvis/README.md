# Jarvis — local voice assistant

A small, self-contained voice assistant for this workspace:

- **Listen**: microphone speech-to-text (Windows SAPI dictation recognizer, or optional OpenAI-compatible \`/audio/transcriptions\` with a recorded WAV).
- **Answer**: configurable assistant backend — local AxCode/OpenCode sidecar first, \`opencode run\` CLI next, any OpenAI-compatible \`/chat/completions\` endpoint, or an offline \`echo\` backend.
- **Speak**: text-to-speech through Windows SAPI (\`System.Speech\`, built into Windows 11 via Windows PowerShell), or optional OpenAI-compatible \`/audio/speech\` and \`edge-tts\`.
- **Remember**: bounded conversation history stored as JSON in its own state directory, never in the AxCode app profile.
- **Exit cleanly**: \`/quit\`, Ctrl+C, temp files cleaned up, history saved.

It shares the repo toolchain (Bun/Node, zero npm dependencies) and lives beside \`tools/parity\` and \`tools/blood\`. The repo also has an audio pipeline in \`packages/ai\` (\`@axcode/ai\` experimental speech/transcription), a sidecar \`voice\` protocol group, and Windows voice-typing in \`crates/infinite-core/src/dictate.rs\`; Jarvis deliberately stays standalone and local at the microphone/speaker edge so it works without changing the app or its protocol.

## Requirements

- Windows 10/11 with Windows PowerShell 5.1 (\`powershell.exe\`), which ships \`System.Speech\` (SAPI voices + recognition). Windows 11 usually has an en-US voice/recognizer if the English language pack is installed.
- Bun (or Node 18+; the entry uses only built-in modules and \`fetch\`).
- A microphone for live listening. Text mode works with no microphone.
- Optional: an OpenAI-compatible endpoint (\`JARVIS_LLM_BASE_URL\` / \`JARVIS_LLM_API_KEY\` / \`JARVIS_LLM_MODEL\`), a local sidecar (\`JARVIS_SIDECAR_URL\` / \`JARVIS_SIDECAR_PASSWORD\`), or the \`opencode\` CLI on PATH.

## Run on Windows

From the repository root (use a dev/isolated sidecar profile; Jarvis never starts or touches the desktop app):

\`\`\`powershell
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

# Show resolved config and available voices/recognizers/backends
bun run tools/jarvis/main.mjs --doctor

# Text-only fallback when no microphone/speakers are available
bun run tools/jarvis/main.mjs --text "hello" --dry-run --backend echo
\`\`\`

\`.\run.ps1\` in this folder is a convenience wrapper for the same commands.

## HUD panel

The voice stack also ships an Iron Man style local control deck:

\`\`\`powershell
cd opencode-app
bun run tools/jarvis/main.mjs --panel          # http://127.0.0.1:17420/
bun run tools/jarvis/main.mjs --panel --port 17421
# or from this folder:
bun run panel
\`\`\`

- Binds **127.0.0.1 only** (\`JARVIS_PANEL_PORT\` or \`--port\`, default \`17420\`; if the port is taken it probes upward). Live state is pushed over Server-Sent Events at \`/api/events\`; \`/api/state\` returns the same snapshot as JSON.
- **Status core**: animated arc-reactor rings and cyan/amber orb the colour and speed follow the state — \`idle\` (cyan), \`listening\` (green), \`thinking\` (amber), \`speaking\` (blue). Ring and pulse animation is disabled under \`prefers-reduced-motion\`. Header badges show backend, last-turn latency and turn count.
- **Input controls**: PTT / wake word / text-only segmented switch; wake word and push-to-talk key fields; STT engine (auto, SAPI, OpenAI-compatible, off), STT base URL/model and language/culture; microphone device picker populated from Windows \`winmm\` input devices (system default plus every enumerated device). The push-to-talk button (or the configured key outside a text field) captures one microphone utterance and runs the turn; \`Esc\` cancels. In text-only mode type in the composer.
- **Backend controls**: auto / sidecar / CLI / OpenAI-compatible / echo, sidecar URL, password, agent, LLM base URL and model, CLI command, argument template, agent and model. API keys stay in environment variables (\`JARVIS_LLM_API_KEY\`, \`JARVIS_STT_API_KEY\`, \`JARVIS_TTS_API_KEY\`) and are never written to panel settings.
- **Voice output**: TTS engine selector (auto, SAPI, OpenAI-compatible, edge-tts, off), installed SAPI voice picker, rate, speak toggle (same as mute), OpenAI TTS model/voice and edge voice. \`TEST VOICE\` speaks a short line with the current settings.
- **Activity**: transcript feed with user/Jarvis/error/system entries, push-to-talk button, \`STOP SPEAKING\` (aborts the active TTS process or request), \`MUTE\` (speak toggle), \`RESET HISTORY\` (clears local history, server session and feed), \`REFRESH HARDWARE\` (re-enumerates devices, voices and recognizers).
- **Persistence**: every control writes \`<stateDir>/panel-settings.json\` (default \`%LOCALAPPDATA%\\axcode-jarvis\`, overridable via \`JARVIS_STATE_DIR\` or \`--state-dir\`). Conversation history stays in \`<stateDir>/history.json\`; both use the existing config and history modules. The sidecar password is stored locally in that panel settings file so the panel can reconnect; it is redacted from every API response and never echoed back to the browser.
- **Wake listener**: with input mode set to wake, \`ARM WAKE LISTENER\` (or selecting wake mode) starts a server-side listening loop: each captured utterance containing the wake word (e.g. \`jarvis what is on my plan\`) is sent as a turn; a bare wake word listens for the next utterance. Stop it with the same button or by switching input mode. Wake listening and PTT need the panel server process alive and Windows speech components.
- **Testing hooks**: \`JARVIS_PANEL_SKIP_HARDWARE=1\` skips the Windows voice/device enumeration (tests use this plus \`--port 0\`); \`--port 0\` binds an ephemeral port. None of this touches the installed Electron/Rune apps.

New panel environment variables: \`JARVIS_PANEL_PORT\` (default \`17420\`), \`JARVIS_PANEL_SKIP_HARDWARE\` (set to \`1\` to skip device/voice probing).

### Backend selection and configuration

Nothing is hardcoded; all configuration is environment variables and flags. See \`--help\` for the full list.

| Setting | Environment | Flag | Default |
| --- | --- | --- | --- |
| Backend | \`JARVIS_BACKEND\` | \`--backend\` | \`auto\` |
| Sidecar URL / password | \`JARVIS_SIDECAR_URL\`, \`JARVIS_SIDECAR_PASSWORD\` | — | discovered from \`JARVIS_SIDECAR_SERVICE_FILE\` or \`$AXCODE_DEV_PROFILE_DIR/state/axcode/service-prod.json\` |
| Sidecar agent | \`JARVIS_SIDECAR_AGENT\` | — | \`build\` |
| CLI command | \`JARVIS_CLI_CMD\` | — | \`opencode\` |
| CLI argument template | \`JARVIS_CLI_ARGS\` | — | \`run [--agent X] [--model Y] <prompt>\`; JSON array or quoted string using \`{prompt}\` |
| LLM endpoint | \`JARVIS_LLM_BASE_URL\`, \`JARVIS_LLM_API_KEY\`, \`JARVIS_LLM_MODEL\` | — | \`https://api.openai.com/v1\`, unset, \`gpt-4o-mini\` |
| TTS provider | \`JARVIS_TTS\` | \`--tts\` | \`auto\` (\`sapi\` on Windows) |
| TTS voice / rate | \`JARVIS_VOICE\`, \`JARVIS_TTS_RATE\` | \`--voice\`, \`--rate\` | system default, \`0\` |
| OpenAI TTS | \`JARVIS_TTS_BASE_URL\`, \`JARVIS_TTS_API_KEY\`, \`JARVIS_TTS_MODEL\`, \`JARVIS_TTS_VOICE\` | — | LLM endpoint/key, \`tts-1\`, \`alloy\` |
| edge TTS | \`JARVIS_EDGE_VOICE\` | — | \`en-US-AriaNeural\` |
| STT provider | \`JARVIS_STT\` | \`--stt\` | \`auto\` (\`sapi\` on Windows) |
| STT language | \`JARVIS_STT_CULTURE\` | — | \`en-US\` |
| OpenAI STT | \`JARVIS_STT_BASE_URL\`, \`JARVIS_STT_API_KEY\`, \`JARVIS_STT_MODEL\` | — | LLM endpoint/key, \`whisper-1\` |
| State dir | \`JARVIS_STATE_DIR\` | \`--state-dir\` | \`%LOCALAPPDATA%\axcode-jarvis\` (Windows) |
| History size | \`JARVIS_MAX_HISTORY\` | — | \`20\` messages |
| Backend timeout | \`JARVIS_BACKEND_TIMEOUT_MS\` | \`--timeout-ms\` | \`120000\` |
| Listen / record | \`JARVIS_LISTEN_TIMEOUT_MS\`, \`JARVIS_RECORD_SECONDS\` | — | \`10000\` ms, \`6\` s |
| Wake word | \`JARVIS_WAKE_WORD\` | — | \`jarvis\` |
| No speech / text only | \`JARVIS_NO_SPEAK\`, \`JARVIS_DRY_RUN\` | \`--no-speak\`, \`--dry-run\` | off |

**Auto backend order**: sidecar (if URL/service file resolves) → CLI (if the command exists on PATH) → OpenAI-compatible (if a key or custom base URL is set) → \`echo\` (offline deterministic, useful for smoke testing). Pick explicitly with \`--backend\`.

**Sidecar calls** follow \`tools/parity/CONTRACT.md\`: HTTP Basic \`opencode:<password>\`, \`POST /api/session\` \`{ title, agent }\`, \`POST /api/session/:id/prompt\` \`{ text }\`, then \`GET /api/session/:id/message\` polled until an assistant text message (or a failed idle message) appears. The session lives on the sidecar; local history is still recorded in \`history.json\`.

**CLI calls** run \`opencode run <prompt>\` in the current directory. Supply \`JARVIS_CLI_ARGS\` (for example \`'["run","--agent","build","{prompt}"]'\`) to change flags, or \`JARVIS_CLI_CMD\` to use a different executable. CLI mode is single-shot per turn unless the CLI itself keeps session state.

### Microphone notes

- \`--stt sapi\` (default on Windows) uses \`System.Speech.Recognition.SpeechRecognitionEngine\` with \`DictationGrammar\`, choosing the recognizer matching \`JARVIS_STT_CULTURE\` (falls back to the system recognizer). Press Enter, speak one utterance, pause; it returns a transcript or "(no speech recognized)".
- \`--stt openai\` records \`JARVIS_RECORD_SECONDS\` of 16 kHz mono WAV over \`winmm\`, then posts it to \`/audio/transcriptions\`.
- Speech recognition quality depends on the installed language pack. If \`--doctor\` shows no matching recognizer, install the Windows Speech language or use \`--transcribe\`/\`--text\`.

### TTS notes

- \`--tts sapi\` uses the selected SAPI voice (check \`--doctor\` for names). \`--say ... --out file.wav\` writes a WAV without playing it.
- \`--tts openai\` posts to \`/audio/speech\` with \`response_format: wav\` and plays the returned WAV through \`SoundPlayer\`.
- \`--tts edge\` requires the \`edge-tts\` CLI (set \`JARVIS_EDGE_TTS\` to its path); output is MP3 played through \`PresentationCore\` \`MediaPlayer\`. Optional and best-effort.

## Files

- \`main.mjs\` — CLI entry, interactive push-to-talk loop, wake-word loop, doctor, one-shot modes.
- \`src/config.mjs\` — env/flag config and sidecar service discovery.
- \`src/audio.mjs\` — provider wrappers; calls \`src/speech.ps1\` for SAPI TTS/STT, \`winmm\` recording, and playback; OpenAI/edge HTTP calls.
- \`src/speech.ps1\` — Windows PowerShell helper. JSON on stdin, one JSON object on stdout: \`voices\`, \`recognizers\`, \`tts\`, \`stt\`, \`record\`, \`play-wav\`, \`play-media\`.
- \`src/panel.mjs\` — panel HTTP server (\`Bun.serve\`), settings persistence, controller, SSE stream, API routes.
- \`public/index.html\`, \`public/panel.css\`, \`public/panel.js\` — HUD interface (dark navy/cyan/amber, arc-reactor core, grid/scanlines, monospace controls, transcript).
- \`src/backend.mjs\` — sidecar, OpenAI-compatible, CLI, and echo backends.
- \`src/assistant.mjs\` — turn orchestration and history updates.
- \`src/history.mjs\` — bounded JSON conversation history.
- \`test/jarvis.test.mjs\`, \`test/panel.test.mjs\` — unit and integration tests (temp dirs and local mock servers only).
- \`smoke.mjs\` — standalone temp-dir smoke check (echo turn, SAPI voices/recognizers, TTS WAV, STT round-trip).
- \`run.ps1\` — wrapper to launch from PowerShell.

## Verify

from \`opencode-app/tools/jarvis\`:

\`\`\`powershell
bun test
bun run smoke.mjs
\`\`\`

Both use temp directories only; the mock sidecar/OpenAI servers bind loopback ephemeral ports and the tests never touch the installed AxCode/Electron app, its profile, or real sessions. History writes go to \`--state-dir\`/\`JARVIS_STATE_DIR\`. The speech smoke test generates a WAV with SAPI, verifies the RIFF/WAVE header, and (when an en-US recognizer is installed) transcribes it back.

## Known gaps

- Real microphone capture and live wake-word accuracy need physical mic hardware; CI/text mode and the WAV round-trip verify the pipeline without it.
- SAPI recognition quality is modest (desktop dictation grammar); use an OpenAI-compatible STT endpoint for better accuracy.
- \`edge-tts\` playback through \`PresentationCore\` is best-effort and not exercised by the tests.
- CLI mode does not maintain a server-side session by itself (one prompt per invocation).
- Sidecar mode assumes the contract in \`tools/parity/CONTRACT.md\`; if a sidecar version changes message shapes, \`extractMessageText\` in \`src/backend.mjs\` is the single place to adapt.
