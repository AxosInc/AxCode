# Claude Code — Terminal UI and Configuration Surface

Area: terminal UX + configuration. Source of truth: `D:\apps\Jewish-Code\features\claude-code-main` (1906 files, ~30 MB) — the exported/decompiled Claude Code build (React + a bundled Ink fork at `src/ink/`, Zod v4 for settings).
All paths below are relative to that root. Line numbers are the line where the definition/handler starts in the exported source.

AxCode target paths use the real package layout at `D:\apps\Jewish-Code\opencode-app\packages\` (`app/src/{composer,session,settings,shell,usage,home,providers,tips,voice,workspaces,new-session,servers,runtime}`, `desktop`, `tui`, `ui`, `session-ui`, `theme`, `core`, `cli`, `server`). Where the equivalent is a new surface rather than an existing one, that is said explicitly.

---

## 1. Startup flow: onboarding, auth, trust, first run

### 1.1 Onboarding wizard (first run)
**Name:** `Onboarding` — stateful multi-step wizard, renders the logo banner above the current step.
**Purpose:** sequences preflight → theme → (API-key approval) → OAuth → security notes → terminal setup on first launch.
**Source:** `src/components/Onboarding.tsx:32` (`StepId` union at :24, step assembly at :142-215, `WelcomeV2` header at :239).
**Trigger:** automatic when `hasCompletedOnboarding` is unset/false in the global config (`src/utils/config.ts:198`); also the internal-only `/onboarding` command (`src/commands/onboarding/index.ts`, gated in `src/commands.ts:238`).
**Notes:** steps are conditional — preflight and OAuth only when `isAnthropicAuthEnabled()`; API-key step only when `ANTHROPIC_API_KEY` is set and `getCustomApiKeyStatus() === 'new'`; terminal-setup step only when `shouldOfferTerminalSetup()`. Esc skips a step; Ctrl+C twice exits (`useExitOnCtrlCDWithKeybindings`).
**AxCode:** `packages/app/src/new-session` + `packages/app/src/home` (first-run route); engine-side flag in `packages/core` config store.

### 1.2 Preflight check step
**Name:** `PreflightStep`
**Purpose:** verifies install/network sanity before the theme step; blocking with progress UI.
**Source:** `src/utils/preflightChecks.tsx:1`; used at `src/components/Onboarding.tsx:126`.
**Trigger:** first auto step when Anthropic auth is enabled.
**AxCode:** `packages/app/src/runtime` startup guard.

### 1.3 API-key approval prompt
**Name:** `ApproveApiKey`
**Purpose:** asks the user to approve an `ANTHROPIC_API_KEY` found in the environment; approving skips the OAuth step.
**Source:** `src/components/ApproveApiKey.tsx`, invoked `src/components/Onboarding.tsx:145`; status via `getCustomApiKeyStatus` / `normalizeApiKeyForConfig` (`src/utils/config.ts`); responses persisted in `customApiKeyResponses.{approved,rejected}` (`src/utils/config.ts:220`).
**Trigger:** automatic during onboarding when the env key is unrecognised.
**AxCode:** `packages/app/src/providers` (key approval dialog).

### 1.4 OAuth login flow
**Name:** `ConsoleOAuthFlow`
**Purpose:** browser-based OAuth: prints URL, optional manual code paste, spinner while polling, success/error states.
**Source:** `src/components/ConsoleOAuthFlow.tsx:1` (80 KB), mounted from `src/components/Onboarding.tsx:163` and from `/login` (`src/commands/login/index.ts`).
**Trigger:** onboarding step `oauth`, `/login`, or any auth-required action.
**Related:** login method forced by `forceLoginMethod` (`src/utils/settings/types.ts:624`), org by `forceLoginOrgUUID` (`:630`); CLI handler `src/cli/handlers/auth.ts:1`.
**AxCode:** `packages/app/src/providers` + `packages/server` auth callback route.

### 1.5 Security notes step
**Name:** security step inside `Onboarding`
**Purpose:** two ordered notes ("Claude can make mistakes", prompt-injection warning), Enter to continue.
**Source:** `src/components/Onboarding.tsx:92-121`.
**Trigger:** always shown (last-but-one step).
**AxCode:** `packages/app/src/new-session` consent screen.

### 1.6 Terminal setup offer (onboarding variant)
**Name:** "Use Claude Code's terminal setup?" select
**Purpose:** offers Shift+Enter newline binding (Option+Enter + visual bell on Apple Terminal) through `setupTerminal`.
**Source:** `src/components/Onboarding.tsx:167-215`; `shouldOfferTerminalSetup` / `setupTerminal` in `src/commands/terminalSetup/terminalSetup.tsx` (78 KB).
**Trigger:** onboarding when the terminal is supported and setup not yet installed.
**AxCode:** no terminal-keybinding equivalent in Electron — nearest is `packages/app/src/settings` keyboard section.

### 1.7 Workspace trust dialog
**Name:** `TrustDialog`
**Purpose:** "Do you trust the files in this folder?" gate before tools may touch the workspace.
**Source:** `src/components/TrustDialog/TrustDialog.tsx:1` (32 KB), helpers `src/components/TrustDialog/utils.ts:1`; acceptance persisted as `hasTrustDialogAccepted` per project (`src/utils/config.ts:111`).
**Trigger:** automatic on entering an untrusted cwd; re-prompt after trust reset.
**AxCode:** `packages/app/src/workspaces` (folder trust gate) — new surface for Electron.

### 1.8 Project onboarding hints
**Name:** `ProjectConfig.hasCompletedProjectOnboarding` / `projectOnboardingSeenCount`
**Purpose:** tracks whether the per-project hint (e.g. "run /init") has been shown.
**Source:** `src/utils/config.ts:113-114`; state machine `src/projectOnboardingState.ts:1`.
**Trigger:** implicit, on session start in a new project.
**AxCode:** `packages/core` per-workspace metadata.

### 1.9 Welcome banner / logo
**Name:** `WelcomeV2`, `LogoV2`, `CondensedLogo`
**Purpose:** animated welcome panel: model, cwd, tips, "what's new", release-notes link; condensed variant on narrow terminals.
**Source:** `src/components/LogoV2/WelcomeV2.tsx:1` (57 KB), `src/components/LogoV2/LogoV2.tsx:1` (75 KB), `src/components/LogoV2/CondensedLogo.tsx:1`, helpers `src/utils/logoV2Utils.ts:1`.
**Trigger:** every session start / onboarding header.
**AxCode:** `packages/app/src/home` welcome panel.

### 1.10 Early input buffering
**Name:** early input
**Purpose:** keystrokes typed while the REPL mounts are not lost.
**Source:** `src/utils/earlyInput.ts:1`.
**Trigger:** implicit.
**AxCode:** `packages/tui` input buffer.

### 1.11 Doctor / health screen
**Name:** `/doctor` (`Doctor.tsx`)
**Purpose:** full-screen diagnoser: install method, versions, config validity, MCP, permissions, network.
**Source:** `src/screens/Doctor.tsx:1` (73 KB), command `src/commands/doctor/index.ts`; data `src/utils/doctorDiagnostic.ts:1`, `src/utils/doctorContextWarnings.ts:1`.
**Trigger:** `/doctor`.
**AxCode:** `packages/app/src/settings` diagnostics tab.

---

## 2. Prompt input

Main file: `src/components/PromptInput/PromptInput.tsx` (~355 KB). One input box: mode characters, paste, mentions, completion, history, vim, stash, queue.

### 2.1 Multiline editing
**Name:** `TextInput` / `VimTextInput` with newline insertion
**Purpose:** soft-wrapped multi-line buffer; Enter submits, newline inserted only via a binding.
**Source:** element chosen at `src/components/PromptInput/PromptInput.tsx:2243`; `chat:newline` handler `PromptInput.tsx:1313` (`handleNewline`); Chat bindings `src/keybindings/defaultBindings.ts` (`enter: 'chat:submit'`).
**Trigger:** `chat:newline` (Shift+Enter / Option+Enter, installed by `/terminal-setup`); Enter submits.
**AxCode:** `packages/app/src/composer` textarea.

### 2.2 History navigation with cursor-first fallthrough
**Name:** `handleHistoryUp` / `handleHistoryDown`
**Purpose:** Up moves the cursor first inside a multiline buffer, then walks history at the top line; Down mirrors it and then enters footer pills.
**Source:** `PromptInput.tsx:924`, `:944`; wiring note `:1656-1659`; history store `src/history.ts:1`; mode-aware retrieval `src/components/PromptInput/inputModes.ts:15`.
**Trigger:** Up/Down in chat.
**AxCode:** `packages/app/src/composer` history hook.

### 2.3 History search (Ctrl+R)
**Name:** `HistorySearchInput`
**Purpose:** incremental reverse search over past prompts with accept/execute/cancel.
**Source:** `src/components/PromptInput/HistorySearchInput.tsx:1`; bindings `src/keybindings/defaultBindings.ts` (`Global: ctrl+r -> history:search`, plus the HistorySearch block).
**Trigger:** `Ctrl+R`, then type; Enter runs, Esc/Tab accepts, Ctrl+C cancels.
**AxCode:** `packages/app/src/composer` search overlay.

### 2.4 Paste handling — text, large-paste folding
**Name:** `onTextPaste` / `maybeTruncateInput`
**Purpose:** strips ANSI, normalises line endings/tabs; pastes over 10,000 chars fold into a `[Pasted text #N +M lines]` chip backed by a `PastedContent` record; a pasted `!cmd` into an empty box enters bash mode.
**Source:** `src/components/PromptInput/PromptInput.tsx:1201`; thresholds `src/components/PromptInput/inputPaste.ts:4-5` (`TRUNCATION_THRESHOLD = 10000`, `PREVIEW_LENGTH = 1000`), truncation `inputPaste.ts:26`, `maybeTruncateInput` `inputPaste.ts:71`; content model `PastedContent` `src/utils/config.ts:54`; `getPastedTextRefNumLines` `src/history.ts`.
**Trigger:** terminal paste into the input.
**AxCode:** `packages/app/src/composer` paste handler + attachment chip.

### 2.5 Paste handling — images
**Name:** `onImagePaste` / `chat:imagePaste`
**Purpose:** reads an image from the clipboard (or a dragged file path), stores it to disk, inserts an `[Image #N]` chip, prunes orphaned images.
**Source:** `PromptInput.tsx:1151` (`onImagePaste`), `:1620` (`handleImagePaste`), orphan pruning `:1185-1197`; clipboard `src/utils/imagePaste.ts:1` (14 KB), resize/validate `src/utils/imageResizer.ts:1`, `src/utils/imageValidation.ts:1`; store `src/utils/imageStore.ts:1`; screenshot `src/utils/screenshotClipboard.ts:1`.
**Trigger:** `Ctrl+V` (Alt+V on Windows — `IMAGE_PASTE_KEY`, `src/keybindings/defaultBindings.ts:17`), or drag-drop.
**AxCode:** `packages/app/src/composer` image attachment path.

### 2.6 Attachment strip navigation
**Name:** `Attachments` keybinding context
**Purpose:** arrow-key navigation across attached images, backspace to remove.
**Source:** `src/keybindings/defaultBindings.ts` (Attachments block); chip cursor logic `PromptInput.tsx:581-610`.
**Trigger:** when attachments exist.
**AxCode:** `packages/app/src/composer` attachment row.

### 2.7 `@` file mentions
**Name:** @-mention file picker
**Purpose:** typing `@` opens fuzzy file completion; selection inserts a path reference; the IDE can push an at-mention into the box.
**Source:** `onIdeAtMentioned` `PromptInput.tsx:1283` (inserts path + optional line range); `fileSuggestion` setting `src/utils/settings/types.ts:311`; `respectGitignore` `:318`; suggestions engine `src/utils/suggestions/`; file index `src/native-ts/file-index/`.
**Trigger:** type `@`, fuzzy-match, Tab/Enter accepts (Autocomplete context).
**AxCode:** `packages/app/src/composer` mention picker (files from `packages/core` index).

### 2.8 `!` bash mode
**Name:** input mode character `!`
**Purpose:** input prefixed with `!` runs as a shell command instead of going to the model.
**Source:** `src/components/PromptInput/inputModes.ts:5` (`prependModeCharacterToInput`), `:15` (`getModeFromInput`), `:24` (`getValueFromInput`), `:31` (`isInputModeCharacter`); paste detection `PromptInput.tsx:1206-1208`; indicator `src/components/PromptInput/PromptInputModeIndicator.tsx:1`; shell choice `defaultShell` (`src/utils/settings/types.ts:464`); execution `src/utils/promptShellExecution.ts:1`; transcript rendering `src/components/messages/UserBashInputMessage.tsx:1`.
**Trigger:** type `!` then a command, Enter.
**AxCode:** `packages/app/src/composer` + `packages/app/src/shell`.

### 2.9 `/` slash command completion
**Name:** slash menu + footer suggestions
**Purpose:** typing `/` at a command position opens a filtered command menu with descriptions.
**Source:** `PromptInput.tsx:526-527` (`findSlashCommandPositions`); `src/components/PromptInput/PromptInputFooterSuggestions.tsx:1` (34 KB); parsing `src/utils/slashCommandParsing.ts:1`; registry `src/commands.ts:1`.
**Trigger:** `/` at start or after whitespace; Up/Down + Tab/Enter.
**AxCode:** `packages/app/src/composer` command palette.

### 2.10 `#` memory
**Name:** memory capture
**Purpose:** memory is command/tool-driven; there is no bare `#` keystroke handler in the prompt (grep for `#`/`hash` in `PromptInput.tsx` returns nothing).
**Source:** `/memory` command `src/commands/memory/index.ts`; memory UI `src/components/memory/`; store `src/memdir/`, `src/utils/memory/`; counter `memoryUsageCount` (`src/utils/config.ts:282`); `autoMemoryEnabled` / `autoMemoryDirectory` (`src/utils/settings/types.ts:938`, `:946`).
**Trigger:** `/memory` and the memory tool.
**AxCode:** `packages/app/src/settings` memory panel; engine `packages/core`.

### 2.11 Stash
**Name:** `chat:stash`, `PromptInputStashNotice`
**Purpose:** parks the current draft (text + cursor + attachments) and restores it later; hints when the box is cleared progressively.
**Source:** `handleStash` `PromptInput.tsx:1357` (push/pop `:1359-1370`); `src/components/PromptInput/PromptInputStashNotice.tsx:1`; flag `hasUsedStash` `src/utils/config.ts:241`; binding `ctrl+s: chat:stash`.
**Trigger:** `Ctrl+S`.
**AxCode:** `packages/app/src/composer` draft store.

### 2.12 Command queue
**Name:** `PromptInputQueuedCommands`, `useCommandQueue`
**Purpose:** Enter while a turn runs queues the prompt; Up/ESC pulls queued text back for editing.
**Source:** hook `PromptInput.tsx:302`; edit-pop `:1257` (`popAllCommandsFromQueue`); UI `src/components/PromptInput/PromptInputQueuedCommands.tsx:1` (19 KB); `src/utils/messageQueueManager.ts:1`; counters `promptQueueUseCount` / `queuedCommandUpHintCount` (`src/utils/config.ts:353`, `:243`).
**Trigger:** submit while busy; Up / ESC to edit.
**AxCode:** `packages/app/src/session` queue (engine queues in `packages/core`).

### 2.13 Vim mode
**Name:** `VimTextInput`, `src/vim/*`
**Purpose:** modal editor: normal/insert/visual, motions, operators, text objects, undo.
**Source:** select `PromptInput.tsx:2243`; engine `src/vim/motions.ts:1`, `src/vim/operators.ts:1` (16 KB), `src/vim/textObjects.ts:1`, `src/vim/transitions.ts:1`, `src/vim/types.ts:1`; toggle `/vim` (`src/commands/vim/vim.ts:1`); persisted `editorMode: 'normal'|'vim'` (`src/utils/config.ts:231`, default at `:596`, values `src/utils/configConstants.ts:12`).
**Trigger:** `/vim`; mode shown in the indicator.
**AxCode:** `packages/app/src/composer` (vim layer), `packages/tui` for terminal parity.

### 2.14 External editor handoff
**Name:** `chat:externalEditor`
**Purpose:** opens the buffer in `$EDITOR`, expands paste chips before editing, re-folds after; readline-native `Ctrl+X Ctrl+E` plus `Ctrl+G`.
**Source:** `PromptInput.tsx:1325-1326` (`editPromptInEditor`); `src/utils/promptEditor.ts:1`; bindings `ctrl+g`, `ctrl+x ctrl+e`.
**Trigger:** `Ctrl+G` / `Ctrl+X Ctrl+E`.
**AxCode:** `packages/app/src/composer` open-external-editor action.

### 2.15 Undo
**Name:** `chat:undo`
**Purpose:** buffer undo; two bindings for legacy vs Kitty-protocol terminals.
**Source:** `ctrl+_` and `ctrl+shift+-` in `src/keybindings/defaultBindings.ts`.
**Trigger:** `Ctrl+_`, `Ctrl+Shift+-`.
**AxCode:** native undo in `packages/app/src/composer`.

### 2.16 Input mode indicator
**Name:** `PromptInputModeIndicator`
**Purpose:** shows current mode (normal / vim / bash / plan / auto), model, shortcut hints.
**Source:** `src/components/PromptInput/PromptInputModeIndicator.tsx:1` (11 KB); footer `src/components/PromptInput/PromptInputFooterLeftSide.tsx:1` (87 KB).
**Trigger:** always visible.
**AxCode:** `packages/app/src/composer` footer.

### 2.17 Input help menu
**Name:** `PromptInputHelpMenu`
**Purpose:** help overlay listing shortcuts/modes for the current context.
**Source:** `src/components/PromptInput/PromptInputHelpMenu.tsx:1` (32 KB); Help context (`escape: help:dismiss`).
**Trigger:** help key in chat (`?`), or `/help` for the full screen (`src/components/HelpV2/HelpV2.tsx:1`, 21 KB; command `src/commands/help/index.ts`).
**AxCode:** `packages/app/src/composer` shortcut sheet + `packages/app/src/settings` help page.

### 2.18 Shimmer / placeholder / fast-mode hint
**Name:** `ShimmeredInput`, `usePromptInputPlaceholder`, `useShowFastIconHint`
**Purpose:** animated placeholder, shimmer while suggestions load, transient fast-mode icon.
**Source:** `src/components/PromptInput/ShimmeredInput.tsx:1`, `usePromptInputPlaceholder.ts:1`, `useShowFastIconHint.ts:1`.
**Trigger:** idle input.
**AxCode:** `packages/app/src/composer` placeholder styling.

### 2.19 Voice input
**Name:** `voice:pushToTalk`, `VoiceIndicator`
**Purpose:** hold Space to dictate; indicator shows state; language from `language` setting.
**Source:** `space: voice:pushToTalk` (VOICE_MODE) `src/keybindings/defaultBindings.ts`; UI `src/components/PromptInput/VoiceIndicator.tsx:1`; engine `src/voice/`; `voiceEnabled` setting; `/voice`.
**Trigger:** hold Space (`/voice` toggles).
**AxCode:** `packages/app/src/voice`.

---

## 3. Transcript rendering

### 3.0 REPL shell
**Name:** `REPL` screen
**Purpose:** owns the whole interactive surface: transcript list, input mount, spinner, footer pills (tasks/teams/diff/loop), dialogs, mode cycling, and the queued-command prompt. It is the file that decides which overlay is on top.
**Source:** `src/screens/REPL.tsx:1` (896 KB); launcher `src/replLauncher.tsx:1`; app root `src/ink/components/App.tsx:1` (98 KB); interaction helpers `src/interactiveHelpers.tsx:1` (57 KB); dialog launchers `src/dialogLaunchers.tsx:1` (23 KB).
**Trigger:** every interactive session.
**AxCode:** `packages/app/src/session` route + `packages/tui` root.

### 3.1 Message layout and dispatch
**Name:** message component registry
**Purpose:** one component per message kind; the transcript is a typed message list rendered through this set.
**Source:** `src/components/messages/` (38 files): `UserPromptMessage.tsx:1`, `AssistantTextMessage.tsx:1` (30 KB), `SystemTextMessage.tsx:1` (79 KB), `UserToolResultMessage.tsx:1`.
**Trigger:** every turn.
**AxCode:** `packages/app/src/session` message list (`packages/session-ui`).

### 3.2 Tool-call display
**Name:** `AssistantToolUseMessage`
**Purpose:** icon, tool name, one-line summary, expand/collapse of parameters and result.
**Source:** `src/components/messages/AssistantToolUseMessage.tsx:1` (45 KB); results `UserToolResultMessage.tsx:1`; grouping `GroupedToolUseContent.tsx:1`; read/search collapsing `CollapsedReadSearchContent.tsx:1` (78 KB) with logic `src/utils/collapseReadSearch.ts:1` (37 KB).
**Trigger:** each tool use.
**AxCode:** `packages/app/src/session` tool card.

### 3.3 Diffs
**Name:** `StructuredDiff` / `colorDiff` / diff dialog
**Purpose:** coloured unified diffs for edits, plus a multi-file review dialog.
**Source:** `src/components/StructuredDiff/Fallback.tsx:1`, `colorDiff.ts:1`, `src/native-ts/color-diff/`; dialog `src/components/diff/DiffDialog.tsx:1` (43 KB), `DiffFileList.tsx:1`, `DiffDetailView.tsx:1`; per-tool diffs `FileWriteToolDiff.tsx`, `NotebookEditToolDiff.tsx`; `/diff`; `DiffDialog` context.
**Trigger:** any file edit; `/diff`.
**AxCode:** `packages/app/src/session` diff viewer.

### 3.4 Markdown + ANSI rendering
**Name:** `Ansi` component, markdown renderer
**Purpose:** markdown to terminal ANSI, OSC 8 hyperlinks.
**Source:** `src/ink/Ansi.tsx:1` (33 KB), `src/utils/markdown.ts:1`, `src/ink/supports-hyperlinks.ts:1`, `src/ink/components/Link.tsx:1`, `src/utils/markdownConfigLoader.ts:1`.
**Trigger:** any assistant text.
**AxCode:** `packages/app/src/session` markdown renderer.

### 3.5 Syntax highlighting
**Name:** `HighlightedCode`, `cliHighlight`
**Purpose:** highlighted code fences and diffs; disable via config.
**Source:** `src/components/HighlightedCode/`, `src/utils/cliHighlight.ts:1`; switch `syntaxHighlightingDisabled` (`types.ts:686`); toggle `ctrl+t` in ThemePicker context.
**Trigger:** `syntaxHighlightingDisabled: true`; Ctrl+T in the theme picker.
**AxCode:** `packages/app/src/session` code block.

### 3.6 Thinking blocks
**Name:** `AssistantThinkingMessage`, `AssistantRedactedThinkingMessage`
**Purpose:** collapsible thinking, redacted placeholder, optional summaries.
**Source:** `src/components/messages/AssistantThinkingMessage.tsx:1`, `AssistantRedactedThinkingMessage.tsx:1`, `HighlightedThinkingText.tsx:1`; `meta+t: chat:thinkingToggle`; `alwaysThinkingEnabled` (`types.ts:696`), `showThinkingSummaries` (`:956`); `src/utils/thinking.ts:1`.
**Trigger:** Ctrl+O view; Meta+T toggles.
**AxCode:** `packages/app/src/session` reasoning block.

### 3.7 Transcript full view / collapsible output
**Name:** `app:toggleTranscript`
**Purpose:** switches to a scrollable full transcript; Ctrl+E toggles "show all"; q/Esc exits.
**Source:** `ctrl+o: app:toggleTranscript` and the Transcript context (`ctrl+e`, `q`, `escape`, `ctrl+c`) in `src/keybindings/defaultBindings.ts`.
**Trigger:** `Ctrl+O`.
**AxCode:** `packages/app/src/session` show-all toggle.

### 3.8 Spinner and stalled detection
**Name:** `SpinnerAnimationRow`, `SpinnerGlyph`, `useStalledAnimation`
**Purpose:** animated spinner with verb, elapsed time, tokens, current tool; stalled state; teammate spinner tree.
**Source:** `src/components/Spinner/SpinnerAnimationRow.tsx:1` (43 KB), `SpinnerGlyph.tsx:1`, `useStalledAnimation.ts:1`, `useShimmerAnimation.ts:1`, `FlashingChar.tsx:1`, `TeammateSpinnerTree.tsx:1`; verbs/tips `spinnerVerbs`, `spinnerTipsEnabled`, `spinnerTipsOverride` (`types.ts:664-685`); tips corpus `src/services/tips/`.
**Trigger:** while a turn runs.
**AxCode:** `packages/app/src/session` activity indicator.

### 3.9 Todo list display
**Name:** todo panel
**Purpose:** renders the model's todo list, collapsed/expanded, hidden when empty.
**Source:** `ctrl+t: app:toggleTodos` (Global); `todoFeatureEnabled`, `showExpandedTodos` (`src/utils/config.ts:368-369`, defaults `:607-608`); tool `src/tools/TodoWriteTool/`, utils `src/utils/todo/`.
**Trigger:** `Ctrl+T`.
**AxCode:** `packages/app/src/session` plan/todo panel.

### 3.10 Turn duration
**Name:** "Cooked for 1m 6s" line
**Purpose:** elapsed time under a turn.
**Source:** `showTurnDuration` (`src/utils/config.ts:235`, default `true` at `:600`).
**Trigger:** every completed turn.
**AxCode:** `packages/app/src/session` turn footer.

### 3.11 System / error / rate-limit messages
**Name:** `AttachmentMessage`, `SystemTextMessage`, `SystemAPIErrorMessage`, `RateLimitMessage`, `ShutdownMessage`
**Purpose:** inline rendering of attachments, system notices, API errors, rate-limit banners, shutdown notices.
**Source:** `src/components/messages/AttachmentMessage.tsx:1` (71 KB), `SystemTextMessage.tsx:1`, `SystemAPIErrorMessage.tsx:1`, `RateLimitMessage.tsx:1` (17 KB), `ShutdownMessage.tsx:1`.
**Trigger:** respective events.
**AxCode:** `packages/app/src/session` notice components.

### 3.12 Scroll, selection, copy
**Name:** `ScrollBox`, `selection`
**Purpose:** page/line scrolling, mouse selection, copy on mouse-up.
**Source:** `src/ink/components/ScrollBox.tsx:1` (31 KB), `src/ink/selection.ts:1` (34 KB); Scroll bindings (`pageup/pagedown/wheelup/wheeldown/ctrl+home/ctrl+end/ctrl+shift+c`); `copyOnSelect` (`src/utils/config.ts:465`), `copyFullResponse` (`:462`).
**Trigger:** PgUp/PgDn, wheel, `Ctrl+Shift+C`.
**AxCode:** native scrolling in the renderer.

---

## 4. Interactive prompts, permissions, plan approval

### 4.1 Permission prompt shell
**Name:** `PermissionRequest` / `PermissionPrompt`
**Purpose:** framed dialog: tool title, params preview, options (allow once / allow always / deny / edit rules), explanation toggle.
**Source:** `src/components/permissions/PermissionRequest.tsx:1` (34 KB), `PermissionPrompt.tsx:1` (37 KB), `PermissionDialog.tsx:1`, `PermissionRequestTitle.tsx:1`; hook `usePermissionHandler.ts:1`; shared options `permissionOptions.tsx:1`.
**Trigger:** any tool call denied by policy but allowed to ask.
**AxCode:** `packages/app/src/session` permission modal.

### 4.2 Tool-specific permission renderers
**Name:** per-tool request components
**Purpose:** specialised previews: bash command + parsed sub-commands, file edit/write diff, notebook edit, web fetch, MCP tool, skill, computer use, PowerShell, sed.
**Source:** `BashPermissionRequest.tsx:1` (76 KB), `FileEditPermissionRequest.tsx:1`, `FileWritePermissionRequest.tsx:1`, `NotebookEditPermissionRequest.tsx:1`, `WebFetchPermissionRequest.tsx:1`, `SkillPermissionRequest.tsx:1`, `ComputerUseApproval.tsx:1` (45 KB), `PowerShellPermissionRequest.tsx:1`, `SedEditPermissionRequest.tsx:1`, `FilesystemPermissionRequest.tsx:1`, `SandboxPermissionRequest.tsx:1` (all under `src/components/permissions/`).
**Trigger:** the matching tool.
**AxCode:** `packages/app/src/session` permission variants.

### 4.3 Plan mode approval
**Name:** `ExitPlanModePermissionRequest`, `EnterPlanModePermissionRequest`, `PlanApprovalMessage`
**Purpose:** presents the written plan; approve (optionally clearing context), reject, or edit.
**Source:** `src/components/permissions/ExitPlanModePermissionRequest.tsx:1` (122 KB), `EnterPlanModePermissionRequest.tsx:1`, `PlanApprovalMessage.tsx:1` (25 KB), `RejectedPlanMessage.tsx:1`; `showClearContextOnPlanAccept` (`types.ts:735`); `/plan`; plan files `src/utils/plans.ts:1`, `plansDirectory` (`:824`).
**Trigger:** model exits plan mode; `/plan`.
**AxCode:** `packages/app/src/session` plan approval sheet.

### 4.4 Question / choice UI
**Name:** `AskUserQuestionPermissionRequest` + QuestionView family
**Purpose:** multi-question wizard with previews, navigation bar, submit screen.
**Source:** `src/components/permissions/AskUserQuestionPermissionRequest.tsx:1` (82 KB), `QuestionView.tsx:1` (59 KB), `PreviewQuestionView.tsx:1`, `QuestionNavigationBar.tsx:1`, `SubmitQuestionsView.tsx:1`, `use-multiple-choice-state.ts:1`; tool `src/tools/AskUserQuestionTool/`.
**Trigger:** the AskUserQuestion tool call.
**AxCode:** `packages/app/src/session` question card.

### 4.5 Confirmation key contract
**Name:** `Confirmation` context
**Purpose:** uniform keys across dialogs: y/n, Enter/Esc, arrows, Tab, Space, Shift+Tab to cycle mode, Ctrl+E explanation, Ctrl+D debug.
**Source:** `src/keybindings/defaultBindings.ts` (Confirmation block); `useExitOnCtrlCDWithKeybindings` for double-press exit.
**Trigger:** any dialog.
**AxCode:** `packages/ui` dialog keymap.

### 4.6 Permission rule editor
**Name:** `/permissions` tabs
**Purpose:** add/remove allow-deny-ask rules, workspace directories, view recent denials.
**Source:** `AddPermissionRules.tsx:1`, `PermissionRuleList.tsx:1` (119 KB), `PermissionRuleInput.tsx:1`, `AddWorkspaceDirectory.tsx:1`, `RecentDenialsTab.tsx:1`, `WorkspaceTab.tsx:1` (all under `src/components/permissions/`); command `src/commands/permissions/index.ts`.
**Trigger:** `/permissions`.
**AxCode:** `packages/app/src/settings` permissions tab.

### 4.7 Dangerous-mode / auto-mode opt-in
**Name:** bypass/auto permission acceptance dialogs
**Purpose:** one-time acknowledgement before bypass/auto modes; remembered.
**Source:** `skipDangerousModePermissionPrompt` (`types.ts:962`), `bypassPermissionsModeAccepted` (`src/utils/config.ts:232`), `skipAutoPermissionPrompt` (types.ts, TRANSCRIPT_CLASSIFIER block); `/sandbox-toggle`; mode cycling via `chat:cycleMode` (Shift+Tab).
**Trigger:** enabling the mode.
**AxCode:** `packages/app/src/settings` safety section.

### 4.8 Shared picker primitives
**Name:** `Select`, `FuzzyPicker`, `TreeSelect`, `Tabs`
**Purpose:** list navigation used by /model, /resume, theme picker, MCP, plugins.
**Source:** `src/components/CustomSelect/select.tsx`, `src/components/design-system/FuzzyPicker.tsx:1` (41 KB), `src/components/ui/TreeSelect.tsx:1`, `src/components/design-system/Tabs.tsx:1`; `Select` context.
**Trigger:** any picker.
**AxCode:** `packages/ui` list primitives.

---

## 5. Status line, terminal title, notifications, sound

### 5.1 Status line
**Name:** `statusLine` + `/statusline`
**Purpose:** user-supplied command whose stdout is the persistent status line; `/statusline` launches a setup agent that writes the setting (default prompt: "Configure my statusLine from my shell PS1 configuration").
**Source:** setting `src/utils/settings/types.ts:550` (`{ type: 'command', command: string, padding?: number }`); command `src/commands/statusline.tsx:5` (allowed tools `Read(~/**)`, `Edit(~/.claude/settings.json)`, `disableNonInteractive: true`); renderer `src/components/StatusLine.tsx:1`; executed through the hook runner `src/utils/hooks.ts:1` (statusLine appears there, which is why `disableAllHooks` also kills the status line — `types.ts:459`); state exposed via `src/state/AppStateStore.ts:1`.
**Trigger:** `/statusline [prompt]`; rendered every frame.
**AxCode:** `packages/app/src/session` status bar / `packages/desktop` window chrome.

### 5.2 Terminal title
**Name:** `use-terminal-title`
**Purpose:** writes the session topic to the terminal title; `/rename` can own it.
**Source:** `src/ink/hooks/use-terminal-title.ts:1`; `terminalTitleFromRename` (`types.ts:690`); tab status `showStatusInTerminalTab` (`src/utils/config.ts:389`, OSC 21337) and progress `terminalProgressBarEnabled` (`:384`, OSC 9;4) with `src/ink/hooks/use-tab-status.ts:1`; `src/utils/sessionTitle.ts:1`.
**Trigger:** automatic; `/rename`.
**AxCode:** `packages/desktop` window title.

### 5.3 Notification channels
**Name:** `preferredNotifChannel`
**Purpose:** how "done"/"needs input" is signalled: auto, iTerm2, iTerm2+bell, terminal bell, kitty, ghostty, disabled.
**Source:** values `src/utils/configConstants.ts:4`; type `src/utils/config.ts:159`, default `'auto'` at `:591`; senders `src/ink/useTerminalNotification.ts:1`, `src/hooks/notifs/` (16 hooks incl. `useRateLimitWarningNotification.tsx:1`, `useStartupNotification.ts:1`).
**Trigger:** `/config`; automatic on completion.
**AxCode:** `packages/desktop` OS notifications + `packages/app/src/settings`.

### 5.4 Push-style notification toggles
**Name:** `taskCompleteNotifEnabled`, `inputNeededNotifEnabled`, `agentPushNotifEnabled`, `messageIdleNotifThresholdMs`
**Purpose:** per-event opt-ins (default off) and the idle threshold deciding when a completion notice is stale.
**Source:** `src/utils/config.ts:392-394`, `:375` (default `60000` at `:613`).
**Trigger:** `/config`.
**AxCode:** `packages/app/src/settings` notifications section.

### 5.5 Sound / bell
**Name:** bell as a channel
**Purpose:** audible feedback is a channel choice (`terminal_bell`, `iterm2_with_bell`), not a separate setting; no sound-file player.
**Source:** `src/utils/configConstants.ts:4-13`; terminal writes `src/ink/termio/esc.ts:1`.
**Trigger:** chosen channel.
**AxCode:** `packages/desktop` optional chime; not present today.

---

## 6. Settings — `.claude/settings.json` (SettingsSchema)

File: `src/utils/settings/types.ts` — one Zod object with `.passthrough()` (unknown keys preserved, invalid values not fatal; compatibility contract documented at :195-240). Load/merge `src/utils/settings/settings.ts:1` (32 KB); enterprise MDM layer `src/utils/settings/mdm/settings.ts:1`.

| Key | Type | Default | What it changes | Source |
|---|---|---|---|---|
| `$schema` | literal URL | — | editor validation pointer | types.ts:255 |
| `apiKeyHelper` | string | — | script that prints auth values | types.ts:262 |
| `awsCredentialExport` | string | — | script exporting AWS creds | types.ts:266 |
| `awsAuthRefresh` | string | — | AWS auth refresh script | types.ts:270 |
| `gcpAuthRefresh` | string | — | GCP auth refresh command | types.ts:274 |
| `xaaIdp` | object | — | XAA IdP (issuer, clientId, callbackPort) | types.ts:~285 (env-gated) |
| `fileSuggestion` | `{type:'command',command}` | — | custom `@` file suggestion source | types.ts:311 |
| `respectGitignore` | boolean | true | file picker honours .gitignore | types.ts:318 |
| `cleanupPeriodDays` | int >= 0 | 30 | transcript retention; 0 disables persistence | types.ts:325 |
| `env` | record<string,string> | — | env vars for sessions | types.ts:333 |
| `attribution.commit` | string | standard text | commit trailer; "" hides | types.ts:337 |
| `attribution.pr` | string | standard text | PR attribution; "" hides | types.ts:348 |
| `includeCoAuthoredBy` | boolean | true | deprecated attribution switch | types.ts:359 |
| `includeGitInstructions` | boolean | true | inject commit/PR workflow prompt | types.ts:366 |
| `permissions.allow` | rule[] | — | allowed operations | types.ts:43 |
| `permissions.deny` | rule[] | — | denied operations | types.ts:47 |
| `permissions.ask` | rule[] | — | always prompt | types.ts:53 |
| `permissions.defaultMode` | enum | — | default permission mode | types.ts:61 |
| `permissions.disableBypassPermissionsMode` | `'disable'` | — | block bypass mode | types.ts:69 |
| `permissions.additionalDirectories` | string[] | — | extra writable dirs | types.ts:82 |
| `model` | string | — | override default model | types.ts:375 |
| `availableModels` | string[] | all | enterprise model allowlist | types.ts:380 |
| `modelOverrides` | record | — | model ID to provider ID (e.g. Bedrock ARN) | types.ts:391 |
| `enableAllProjectMcpServers` | boolean | — | auto-approve project MCP servers | types.ts:400 |
| `enabledMcpjsonServers` | string[] | — | approved servers from .mcp.json | types.ts:407 |
| `disabledMcpjsonServers` | string[] | — | rejected servers | types.ts:413 |
| `allowedMcpServers` | entry[] | all | enterprise allowlist | types.ts:419 |
| `deniedMcpServers` | entry[] | none | enterprise denylist, wins over allow | types.ts:428 |
| `hooks` | HooksSchema | — | lifecycle hook commands | types.ts:435 |
| `worktree.symlinkDirectories` | string[] | none | symlinked dirs in worktrees | types.ts:438 |
| `worktree.sparsePaths` | string[] | none | sparse-checkout paths | types.ts:447 |
| `disableAllHooks` | boolean | false | kills hooks AND statusLine | types.ts:459 |
| `defaultShell` | `'bash'` \| `'powershell'` | `'bash'` | shell behind input-box `!` | types.ts:464 |
| `allowManagedHooksOnly` | boolean | — | managed-only hooks | types.ts:472 |
| `allowedHttpHookUrls` | string[] | all | HTTP hook URL allowlist | types.ts:480 |
| `httpHookAllowedEnvVars` | string[] | — | env vars HTTP hooks may interpolate | types.ts:~497 |
| `allowManagedPermissionRulesOnly` | boolean | — | managed-only permission rules | types.ts:~508 |
| `allowManagedMcpServersOnly` | boolean | — | managed-only MCP allowlist | types.ts:~519 |
| `strictPluginOnlyCustomization` | bool \| surface[] | — | block non-plugin skills/agents/hooks/mcp | types.ts:518 |
| `statusLine` | `{type:'command',command,padding?}` | — | custom status line | types.ts:550 |
| `enabledPlugins` | record | — | plugin-id@marketplace to bool/constraint | types.ts:559 |
| `extraKnownMarketplaces` | record | — | repo-level marketplace sources | types.ts:588 |
| `strictKnownMarketplaces` | source[] | — | enterprise marketplace allowlist | types.ts:~605 |
| `blockedMarketplaces` | source[] | — | enterprise marketplace blocklist | types.ts:~615 |
| `forceLoginMethod` | `'claudeai'` \| `'console'` | — | pin login method | types.ts:624 |
| `forceLoginOrgUUID` | string | — | pin OAuth org | types.ts:630 |
| `otelHeadersHelper` | string | — | OTel header script | types.ts:635 |
| `outputStyle` | string | default | response style | types.ts:639 |
| `language` | string | — | response + dictation language | types.ts:643 |
| `skipWebFetchPreflight` | boolean | — | skip WebFetch blocklist check | types.ts:651 |
| `sandbox` | SandboxSettings | — | sandbox policy | types.ts:655 |
| `feedbackSurveyRate` | 0..1 | — | survey probability | types.ts:656 |
| `spinnerTipsEnabled` | boolean | true | tips in spinner | types.ts:664 |
| `spinnerVerbs` | `{mode,verbs}` | defaults | append/replace spinner verbs | types.ts:668 |
| `spinnerTipsOverride` | `{excludeDefault,tips}` | — | custom tips | types.ts:677 |
| `syntaxHighlightingDisabled` | boolean | false | disable diff/code highlighting | types.ts:686 |
| `terminalTitleFromRename` | boolean | true | `/rename` owns the tab title | types.ts:690 |
| `alwaysThinkingEnabled` | boolean | true | enable thinking when supported | types.ts:696 |
| `effortLevel` | low/medium/high/max(ant) | — | persisted effort | types.ts:703 |
| `advisorModel` | string | — | server-side advisor model | types.ts:712 |
| `fastMode` | boolean | false | fast mode on/off | types.ts:716 |
| `fastModePerSessionOptIn` | boolean | false | do not persist fast mode | types.ts:722 |
| `promptSuggestionEnabled` | boolean | true | inline prompt suggestions | types.ts:728 |
| `showClearContextOnPlanAccept` | boolean | false | "clear context" in plan approval | types.ts:735 |
| `agent` | string | — | main-thread agent profile | types.ts:741 |
| `companyAnnouncements` | string[] | — | startup announcement (random pick) | types.ts:748 |
| `pluginConfigs` | record | — | per-plugin MCP/option values | types.ts:754 |
| `remote.defaultEnvironmentId` | string | — | default remote env | types.ts:795 |
| `autoUpdatesChannel` | `'latest'` \| `'stable'` | — | release channel | types.ts:804 |
| `minimumVersion` | string | — | prevent downgrade | types.ts:818 |
| `plansDirectory` | string | `~/.claude/plans/` | plan file location | types.ts:824 |
| `channelsEnabled` | boolean | false | allow MCP channel push | types.ts:896 |
| `allowedChannelPlugins` | `{marketplace,plugin}[]` | Anthropic ledger | org channel allowlist | types.ts:~908 |
| `prefersReducedMotion` | boolean | — | reduce/disable shimmer, flash | types.ts:932 |
| `autoMemoryEnabled` | boolean | — | read/write auto-memory | types.ts:938 |
| `autoMemoryDirectory` | string | `~/.claude/projects/<cwd>/memory/` | custom memory path | types.ts:~946 |
| `autoDreamEnabled` | boolean | — | background memory consolidation | types.ts:~950 |
| `showThinkingSummaries` | boolean | false | thinking summaries in Ctrl+O | types.ts:956 |
| `skipDangerousModePermissionPrompt` | boolean | — | bypass dialog already accepted | types.ts:962 |
| `autoMode.{allow,soft_deny,environment}` | string[] | — | auto-mode classifier prompt parts | types.ts:~975 (feature) |
| `sshConfigs` | `{id,name,sshHost,sshPort?,sshIdentityFile?,startDirectory?}[]` | — | remote SSH targets | types.ts:~1010 |
| `claudeMdExcludes` | string[] | — | globs of CLAUDE.md to skip | types.ts:1053 |
| `pluginTrustMessage` | string | — | extra text in plugin trust warning | types.ts:~1062 |

Notes: several keys are env/feature gated at schema build time (`USER_TYPE === 'ant'`, `feature('KAIROS')`, `TRANSCRIPT_CLASSIFIER`, `VOICE_MODE`, `LODESTONE`), so they validate only when the flag is on; `.catch(undefined)` on `effortLevel` and `strictPluginOnlyCustomization` drops a bad value without nulling the file.
**AxCode:** `packages/core` settings schema (single source), `packages/app/src/settings` for UI.

---

## 7. Settings — global config (`~/.claude.json`)

File: `src/utils/config.ts`. `GlobalConfig` at :183; defaults `createDefaultGlobalConfig()` at :585; per-project `ProjectConfig` at :76 with `DEFAULT_PROJECT_CONFIG` at :138. Writes are atomic with a lockfile, a 60 s backup cadence, 5 rotating backups under `~/.claude/backups/`, mode 0600, plus an auth-loss guard that refuses a write when the re-read state lost credentials (:1163 onward).

| Key | Type | Default | What it changes | Source |
|---|---|---|---|---|
| `theme` | ThemeSetting | `'dark'` | active colour theme | config.ts:197, default :591 |
| `editorMode` | `'normal'` \| `'vim'` | `'normal'` | input editing mode | config.ts:231, :596 |
| `verbose` | boolean | false | verbose transcript/logging | :219, :593 |
| `preferredNotifChannel` | enum | `'auto'` | notification channel | :214, :591 |
| `customNotifyCommand` | string | — | deprecated; use Notification hook | :218 |
| `autoCompactEnabled` | boolean | true | auto-compact on context pressure | :234, :597 |
| `showTurnDuration` | boolean | true | "Cooked for 1m 6s" | :235, :600 |
| `todoFeatureEnabled` | boolean | true | todo panel | :368, :607 |
| `showExpandedTodos` | boolean | false | todos expanded when empty | :369, :608 |
| `showSpinnerTree` | boolean | false | teammate spinner tree vs pills | :370 |
| `messageIdleNotifThresholdMs` | number | 60000 | idle time before completion notice | :375, :613 |
| `fileCheckpointingEnabled` | boolean | true | rewind checkpoints | :381, :615 |
| `terminalProgressBarEnabled` | boolean | true | OSC 9;4 progress bar | :384, :616 |
| `showStatusInTerminalTab` | boolean | — | OSC 21337 tab dot/status | :389 |
| `taskCompleteNotifEnabled` | boolean | false | push on task complete | :392 |
| `inputNeededNotifEnabled` | boolean | false | push when input needed | :393 |
| `agentPushNotifEnabled` | boolean | false | push for agents | :394 |
| `diffTool` | `'terminal'` \| `'auto'` | `'auto'` | where diffs open | :244, :604 |
| `respectGitignore` | boolean | true | file picker filter | :459, :622 |
| `copyFullResponse` | boolean | false | `/copy` full vs picker | :462, :623 |
| `copyOnSelect` | boolean | true (undefined) | auto-copy on mouse-up | :465 |
| `hasCompletedOnboarding` | boolean | — | first-run gate | :198 |
| `lastOnboardingVersion` | string | — | onboarding reset tracking | :200 |
| `lastReleaseNotesSeen` | string | — | release-notes gating | :202 |
| `numStartups` | number | 0 | startup counter | :189 |
| `companionMuted` | boolean | — | mute buddy commentary | :271 |
| `transcriptShareDismissed` | boolean | — | "don't ask again" for sharing | :279 |
| `hasUsedStash` | boolean | — | Ctrl+S stash used | :241 |
| `hasUsedBackgroundTask` | boolean | — | Ctrl+B backgrounding used | :242 |
| `bypassPermissionsModeAccepted` | boolean | — | bypass dialog accepted | :232 |
| `hasAcknowledgedCostThreshold` | boolean | — | cost warning acknowledged | :225 |

Per-project UX keys: `hasTrustDialogAccepted` (:111), `hasCompletedProjectOnboarding` (:113), `projectOnboardingSeenCount` (:114), `allowedTools` (:77), `mcpServers` (:79), `lastSessionId` (:94), `lastCost` / `lastDuration` / `lastTotal*` rollups (:83-92), `exampleFiles` (:107).
**AxCode:** `packages/core` persisted prefs (global + per-workspace), read by `packages/app/src/settings`.

---

## 8. Themes, `/theme`, `/config`, `/statusline`, `/output-style`, `/vim`, `/terminal-setup`, `/color`

### 8.1 Themes
**Name:** `Theme` object + `THEME_NAMES` / `THEME_SETTINGS`
**Purpose:** named palettes of semantic slots (text, dim, border, diff add/remove, syntax colours), with ANSI and daltonised variants; `auto` follows the system.
**Source:** `src/utils/theme.ts:4` (Theme type), `:91` (`THEME_NAMES` = `dark`, `light`, `light-daltonized`, `dark-daltonized`, `light-ansi`, `dark-ansi`), `:103` (`THEME_SETTINGS = ['auto', ...THEME_NAMES]`), palettes at :115 light, :197 light-ANSI, :278 dark-ANSI, :359 light-daltonized, :440 dark, :521 dark-daltonized; system detection `src/utils/systemTheme.ts:1`; provider `src/components/design-system/ThemeProvider.tsx:1`.
**Trigger:** `/theme`, `/config`, onboarding theme step.
**AxCode:** `packages/theme` + `packages/app/src/settings`.

### 8.2 `/theme`
**Name:** `ThemePicker`
**Purpose:** live-preview theme list plus a syntax-highlighting toggle (Ctrl+T); writes `theme`.
**Source:** `src/commands/theme/theme.tsx:1`, picker `src/components/ThemePicker.tsx`; `ThemePicker` bindings.
**Trigger:** `/theme`.
**AxCode:** `packages/app/src/settings` appearance tab.

### 8.3 `/config`
**Name:** `Config` screen
**Purpose:** master settings UI: searchable list of every exposed toggle (theme, model, notifications, editor mode, verbose, auto-compact, diff tool and the rest) plus a usage tab.
**Source:** `src/components/Settings/Config.tsx:1` (271 KB), `Settings.tsx:1`, `Status.tsx:1`, `Usage.tsx:1` (40 KB); command `src/commands/config/config.tsx:1`; actions `src/utils/settings/applySettingsChange.ts:1`, change detection `src/utils/settings/changeDetector.ts:1`; Settings bindings (`/` search, `space` toggle, `enter` close, `r` retry, `esc` dismiss).
**Trigger:** `/config`.
**AxCode:** `packages/app/src/settings` main screen.

### 8.4 `/output-style`
**Name:** output styles
**Purpose:** selects the response style applied to the system prompt; stored as `outputStyle`.
**Source:** `src/commands/output-style/output-style.tsx:1` (now deprecated in favour of `/config`); definitions `src/outputStyles/`.
**Trigger:** `/output-style` or the `/config` row.
**AxCode:** `packages/app/src/settings` response-style row.

### 8.5 `/vim`
**Name:** editor mode toggle
**Purpose:** flips `editorMode` between normal and vim, remounting the input as `VimTextInput`.
**Source:** `src/commands/vim/vim.ts:1`; consumer `PromptInput.tsx:2243`.
**Trigger:** `/vim`.
**AxCode:** `packages/app/src/settings` editor section.

### 8.6 `/terminal-setup`
**Name:** terminal integration installer
**Purpose:** installs Shift+Enter (or Option+Enter on Apple Terminal) keybindings, patches iTerm2 / Apple Terminal / VSCode profiles, backs up preferences, sets the visual bell.
**Source:** `src/commands/terminalSetup/terminalSetup.tsx:1` (78 KB), `src/commands/terminalSetup/index.ts:1`; backups `src/utils/iTermBackup.ts:1`, `src/utils/appleTerminalBackup.ts:1`; state flags `iterm2KeyBindingInstalled`, `shiftEnterKeyBindingInstalled`, `optionAsMetaKeyInstalled` (`src/utils/config.ts:230-254`).
**Trigger:** `/terminal-setup`, or the onboarding step.
**AxCode:** not applicable to Electron; nearest is `packages/desktop` shortcut registration.

### 8.7 `/color`
**Name:** prompt bar colour
**Purpose:** sets the accent colour of the input border for the session.
**Source:** `src/commands/color/index.ts` ("Set the prompt bar color for this session").
**Trigger:** `/color`.
**AxCode:** `packages/app/src/settings` accent colour.

### 8.8 Colour internals
**Name:** SGR parsing and colour support
**Purpose:** parses SGR, downgrades colour by capability, bidi-safe layout.
**Source:** `src/ink/termio/sgr.ts:1`, `src/ink/colorize.ts:1`, `src/ink/styles.ts:1`, `src/ink/bidi.ts:1`, `src/ink/terminal-querier.ts:1`.
**Trigger:** implicit.
**AxCode:** CSS colour tokens in `packages/theme`.

---

## 9. Sessions: resume, continue, clear, compact, on-disk format

### 9.1 Session files
**Name:** transcript persistence
**Purpose:** each session is an append-only JSONL file `<sessionId>.jsonl` (mode 0600). Agent transcripts are separate `agent-<agentId>.jsonl` files with `.meta.json` sidecars; a 50 MB size assumption is documented for callers because a session file can grow to multiple GB.
**Source:** path builders `src/utils/sessionStorage.ts:204` (session), `:224` (by id), `:257` (agent), `:261` (agent sidecar), `:227` (50 MB note); appends `:636`/`:641` (`fsAppendFile(..., { mode: 0o600 })`); JSONL parse `src/utils/json.ts` (`parseJSONL`, imported `:80`); portable variant `src/utils/sessionStoragePortable.ts:1`; listing `src/utils/listSessionsImpl.ts:1`; restore `src/utils/sessionRestore.ts:1`; recovery `src/utils/conversationRecovery.ts:1`; retention `src/utils/cleanup.ts:1` with `cleanupPeriodDays` (`types.ts:325`).
**Trigger:** every turn (write); `/resume` (read).
**AxCode:** `packages/core` session store (SQLite via `effect-drizzle-sqlite`), read by `packages/app/src/session`.

### 9.2 `/resume` and `--continue`
**Name:** `ResumeConversation` screen
**Purpose:** session picker with search, first-message preview, relative timestamps, branch markers; resumes by id.
**Source:** `src/screens/ResumeConversation.tsx:1` (60 KB), command `src/commands/resume/resume.tsx:1` (37 KB); CLI flags `src/entrypoints/cli.tsx:1`; cross-project `src/utils/crossProjectResume.ts:1`.
**Trigger:** `/resume`, `claude --resume`, `claude --continue`.
**AxCode:** `packages/app/src/session` session list.

### 9.3 `/clear`
**Name:** clear conversation
**Purpose:** drops the message list and frees context.
**Source:** `src/commands/clear/index.ts`; history reset `src/history.ts:1`.
**Trigger:** `/clear`.
**AxCode:** `packages/app/src/session` new-session action.

### 9.4 `/compact`
**Name:** compaction
**Purpose:** summarises the conversation, keeps the summary in context, accepts extra instructions; automatic variant gated by `autoCompactEnabled`.
**Source:** `src/commands/compact/index.ts`, summariser `src/services/compact/`; `autoCompactEnabled` (`src/utils/config.ts:234`); boundary marker `src/components/messages/CompactBoundaryMessage.tsx:1`.
**Trigger:** `/compact [instructions]`; automatic at context pressure.
**AxCode:** `packages/core` compaction, surfaced in `packages/app/src/session`.

### 9.5 Rewind / checkpoints
**Name:** `/rewind` + `MessageSelector`
**Purpose:** pick an earlier user message and restore files + conversation to it.
**Source:** `src/commands/rewind/index.ts`; MessageSelector bindings (`enter: messageSelector:select`); checkpoints `src/utils/fileHistory.ts:1` (35 KB); `fileCheckpointingEnabled` (`src/utils/config.ts:381`).
**Trigger:** `/rewind`, or Left-arrow on empty input.
**AxCode:** `packages/app/src/session` timeline.

### 9.6 Session shaping commands
**Name:** `/branch`, `/rename`, `/tag`, `/export`, `/copy`
**Purpose:** branch at a point, rename the topic (optionally the terminal title), tag for search, export to file/clipboard, copy last response.
**Source:** `src/commands/branch/index.ts`, `src/commands/rename/index.ts`, `src/commands/tag/index.ts`, `src/commands/export/index.ts` + `src/utils/exportRenderer.tsx:1`, `src/commands/copy/index.ts`; titles `src/utils/sessionTitle.ts:1`; `terminalTitleFromRename` (`types.ts:690`).
**Trigger:** the slash commands.
**AxCode:** `packages/app/src/session` header actions.

### 9.7 Concurrent sessions
**Name:** concurrent session registry
**Purpose:** detects other instances on the same project; warns on conflicting writes/config lock contention.
**Source:** `src/utils/concurrentSessions.ts:1`, `src/utils/lockfile.ts:1`, contention logging `src/utils/config.ts:1183`.
**Trigger:** automatic.
**AxCode:** `packages/core` session registry.

---

## 10. Cost, usage, rate limits

### 10.1 `/cost`
**Name:** session cost summary
**Purpose:** total cost, duration, token split, per-model usage.
**Source:** `src/commands/cost/cost.ts:1`, `src/commands/cost/index.ts:1`; tracker `src/cost-tracker.ts:1`, pricing `src/utils/modelCost.ts:1`; rollups `lastCost`, `lastTotalInputTokens`, `lastModelUsage` (`src/utils/config.ts:83-105`); `hasAcknowledgedCostThreshold` (:225).
**Trigger:** `/cost`.
**AxCode:** `packages/app/src/usage`.

### 10.2 `/usage`
**Name:** plan usage view
**Purpose:** plan limits, reset windows, error/retry state.
**Source:** `src/commands/usage/usage.tsx:1`, `src/components/Settings/Usage.tsx:1` (40 KB), `src/commands/extra-usage/index.ts`, `src/utils/extraUsage.ts:1`.
**Trigger:** `/usage`, `/extra-usage`.
**AxCode:** `packages/app/src/usage`.

### 10.3 Rate limits
**Name:** banner + options
**Purpose:** inline warning as limits approach, blocking banner with wait/switch/upgrade options, auto-resume after reset.
**Source:** `src/components/messages/RateLimitMessage.tsx:1` (17 KB), `src/hooks/notifs/useRateLimitWarningNotification.tsx:1`, `src/commands/rate-limit-options/index.ts`; policy `src/services/policyLimits/`.
**Trigger:** 429 / usage-cap response.
**AxCode:** `packages/app/src/usage` + `packages/core` limit handling.

### 10.4 Context visualisation
**Name:** `/context`
**Purpose:** coloured grid of context occupancy by category.
**Source:** `src/commands/context/index.ts`, `src/utils/analyzeContext.ts:1` (43 KB), `src/utils/contextAnalysis.ts:1`.
**Trigger:** `/context`.
**AxCode:** `packages/app/src/usage` context panel.

---

## 11. Errors, retries, network failures

### 11.1 API error surfacing
**Name:** `SystemAPIErrorMessage`
**Purpose:** renders API failures in-transcript with type and retry hint instead of crashing the REPL.
**Source:** `src/components/messages/SystemAPIErrorMessage.tsx:1` (12 KB); classification `src/utils/errors.ts:1`; aborts `src/utils/abortController.ts:1`.
**Trigger:** failed request.
**AxCode:** `packages/app/src/session` error card.

### 11.2 Retry loop
**Name:** `withRetry`
**Purpose:** exponential backoff with jitter on 429/5xx/network errors, respects retry-after, surfaces attempts; long-stall handling keeps retrying with a 5-minute cap and periodic keep-alive.
**Source:** `src/services/api/withRetry.ts:1` (`PERSISTENT_MAX_BACKOFF_MS = 5 * 60 * 1000` at `:96`, options at `:128`); call sites `src/services/api/claude.ts:544` (`maxRetries: 3`), `:566` (`maxRetries: 2` for API-key verification), `:843`/`:1778` (`maxRetries: 0` where a manual loop owns retries); `src/query.ts:1` (68 KB); `src/utils/timeouts.ts:1`; retry-aware accounting `lastAPIDurationWithoutRetries` (`src/utils/config.ts:81`).
**Secondary:** file downloads/uploads use their own `retryWithBackoff` (`src/services/api/filesApi.ts:97`).
**Trigger:** automatic.
**AxCode:** `packages/core` provider retry.

### 11.3 Network preflight
**Name:** preflight network checks
**Purpose:** connectivity and proxy detection before the first request.
**Source:** `src/utils/preflightChecks.tsx:1`, `src/utils/proxy.ts:1`, `src/utils/caCerts.ts:1`.
**Trigger:** startup.
**AxCode:** `packages/app/src/runtime` probe.

### 11.4 Settings validation errors
**Name:** settings error surfacing
**Purpose:** invalid settings produce a dismissible warning, not a hard failure; `/doctor` explains them.
**Source:** `src/hooks/notifs/useSettingsErrors.tsx:1`, `src/utils/settings/allErrors.ts:1`, `src/utils/settings/validation.ts:1`, `src/utils/settings/validationTips.ts:1`.
**Trigger:** bad `settings.json`.
**AxCode:** `packages/app/src/settings` inline validation.

### 11.5 Render error boundary
**Name:** `ErrorOverview`
**Purpose:** in-terminal stack/error overlay instead of a raw crash.
**Source:** `src/ink/components/ErrorOverview.tsx:1` (15 KB).
**Trigger:** uncaught render error.
**AxCode:** renderer error boundary in `packages/app`.

---

## 12. Accessibility and reduced motion

| Feature | What it does | Source | Trigger |
|---|---|---|---|
| `prefersReducedMotion` | disables spinner shimmer and flash effects | `src/utils/settings/types.ts:932` | settings.json key |
| Reduced-motion consumers | shimmer/flash gates | `src/components/Spinner/useShimmerAnimation.ts:1`, `FlashingChar.tsx:1`, `GlimmerMessage.tsx:1` | automatic |
| Daltonised themes | colour-blind-safe palettes | `src/utils/theme.ts:359`, `:521` | `/theme` |
| Bidi / RTL text | correct mixed-direction layout | `src/ink/bidi.ts:1` | automatic |
| Plain output path | non-interactive static render for scripts/screen readers | `src/utils/staticRender.tsx:1`, `src/cli/print.ts:1` | non-interactive flags |
| Visual bell | terminal setup can enable it | `src/commands/terminalSetup/terminalSetup.tsx` | `/terminal-setup` |
| Keyboard-only operation | every action has a binding | `src/keybindings/defaultBindings.ts` | — |
| `CLAUDE_CODE_ACCESSIBILITY` env | hides the inverted-block cursor and suppresses cursor animation so the caret does not fight a screen reader | `src/components/TextInput.tsx` (`accessibilityEnabled`, `canShowCursor`), `src/hooks/useTextInput.ts:397` | env var |
| Alternate screen toggle | full-screen vs inline rendering | `src/ink/components/AlternateScreen.tsx:1` | automatic |

**AxCode:** `packages/app` should map `prefersReducedMotion` onto `prefers-reduced-motion`; `packages/theme` owns palettes.

---

## 13. Keybindings

Config: `keybindings.json`, validated by `src/keybindings/schema.ts:1` (`bindings: [{context, bindings: {key: action | "command:name" | null}}]`), loaded `src/keybindings/loadUserBindings.ts:1`, resolved `src/keybindings/resolver.ts:1`, matched `src/keybindings/match.ts:1`, parsed `src/keybindings/parser.ts:1`, validated `src/keybindings/validate.ts:1`. `ctrl+c` and `ctrl+d` cannot be rebound (`src/keybindings/reservedShortcuts.ts:1`). `/keybindings` opens or creates the file (`src/commands/keybindings/index.ts`).

Contexts: `Global, Chat, Autocomplete, Confirmation, Help, Transcript, HistorySearch, Task, ThemePicker, Settings, Tabs, Attachments, Footer, MessageSelector, DiffDialog, ModelPicker, Select, Plugin` (`src/keybindings/schema.ts:12`).

Defaults (`src/keybindings/defaultBindings.ts`):

| Key | Action | Context | What it does |
|---|---|---|---|
| `Ctrl+C` | `app:interrupt` | Global | interrupt; double-press exits |
| `Ctrl+D` | `app:exit` | Global | exit; double-press |
| `Ctrl+L` | `app:redraw` | Global | redraw screen |
| `Ctrl+T` | `app:toggleTodos` | Global | todo panel |
| `Ctrl+O` | `app:toggleTranscript` | Global | transcript view |
| `Ctrl+Shift+O` | `app:toggleTeammatePreview` | Global | teammate preview |
| `Ctrl+R` | `history:search` | Global | reverse history search |
| `Ctrl+Shift+F` / `Cmd+Shift+F` | `app:globalSearch` | Global | global search (QUICK_SEARCH) |
| `Ctrl+Shift+P` / `Cmd+Shift+P` | `app:quickOpen` | Global | quick open |
| `Meta+J` | `app:toggleTerminal` | Global | terminal panel (TERMINAL_PANEL) |
| `Esc` | `chat:cancel` | Chat | cancel turn |
| `Ctrl+X Ctrl+K` | `chat:killAgents` | Chat | kill running agents |
| `Shift+Tab` (`Meta+M` on old Windows) | `chat:cycleMode` | Chat | cycle permission mode |
| `Meta+P` | `chat:modelPicker` | Chat | model picker |
| `Meta+O` | `chat:fastMode` | Chat | toggle fast mode |
| `Meta+T` | `chat:thinkingToggle` | Chat | toggle thinking |
| `Enter` | `chat:submit` | Chat | submit |
| `Up` / `Down` | `history:previous` / `history:next` | Chat | history |
| `Ctrl+_` , `Ctrl+Shift+-` | `chat:undo` | Chat | undo edit |
| `Ctrl+G`, `Ctrl+X Ctrl+E` | `chat:externalEditor` | Chat | open `$EDITOR` |
| `Ctrl+S` | `chat:stash` | Chat | stash draft |
| `Ctrl+V` / `Alt+V` (Windows) | `chat:imagePaste` | Chat | paste image |
| `Shift+Up` | `chat:messageActions` | Chat | message actions |
| `Space` | `voice:pushToTalk` | Chat | hold to talk (VOICE_MODE) |
| `Tab` / `Esc` / `Up` / `Down` | `autocomplete:accept/dismiss/previous/next` | Autocomplete | menu |
| `y`, `n`, `Enter`, `Esc` | `confirm:yes` / `confirm:no` | Confirmation | dialogs |
| `Up/Down`, `Tab`, `Space`, `Shift+Tab` | `confirm:previous/next/nextField/toggle/cycleMode` | Confirmation | dialog nav |
| `Ctrl+E` | `confirm:toggleExplanation` | Confirmation | permission explanation |
| `Ctrl+D` | `permission:toggleDebug` | Confirmation | permission debug |
| `Tab` / `Shift+Tab` / left / right | `tabs:next` / `tabs:previous` | Tabs | tab cycling |
| `Ctrl+E` | `transcript:toggleShowAll` | Transcript | expand all |
| `q`, `Esc`, `Ctrl+C` | `transcript:exit` | Transcript | close |
| `Ctrl+R`, `Esc`/`Tab`, `Ctrl+C`, `Enter` | `historySearch:next/accept/cancel/execute` | HistorySearch | search controls |
| `Ctrl+B` | `task:background` | Task | background a foreground task |
| `Ctrl+T` | `theme:toggleSyntaxHighlighting` | ThemePicker | syntax colours |
| `Esc` | `help:dismiss` | Help | close help |
| left/right/Backspace/Delete/Down/Esc | `attachments:*` | Attachments | image chips |
| Up/Down/left/right/Enter/Esc (+Ctrl+P/N) | `footer:*` | Footer | pill navigation |
| `j`/`k`/Up/Down, `Enter` | `messageSelector:*` | MessageSelector | rewind picker |
| `Esc`, left/right, Up/Down, `Enter` | `diff:*` | DiffDialog | diff navigation |
| left / right | `modelPicker:decreaseEffort` / `increaseEffort` | ModelPicker | effort (ant) |
| Up/Down/j/k/Ctrl+N/Ctrl+P/Enter/Esc | `select:*` | Select | list navigation |
| `Space`, `i` | `plugin:toggle` / `plugin:install` | Plugin | plugin dialog |
| `PgUp/PgDn`, wheel, `Ctrl+Home/End`, `Ctrl+Shift+C` | `scroll:*`, `selection:copy` | Scroll | scrolling/copy |
| `/`, `Space`, `Enter`, `r`, `Esc` | `settings:search/select/close/retry` | Settings | config panel |

**AxCode:** `packages/app` (DOM keymap in `packages/ui`) plus `packages/tui` for terminal parity; a shared action-name registry in `packages/core` keeps both identical.

---

## 14. Not present

- **Mouse-driven tab strip / window chrome controls** inside the TUI — only OSC tab-status reporting (`showStatusInTerminalTab`) and scroll/selection input.
- **A standalone `#` memory keystroke handler in the prompt** — memory is `/memory` plus tools and auto-memory settings; no `#` shortcut in `PromptInput.tsx`.
- **A sound-file / chime system** — audible feedback is only terminal-bell channels; no audio assets.
- **Per-message font size or density controls** — theme only.
- **A GUI form for every settings key** — `/config` exposes a curated subset; the rest are JSON-only.
- **A Windows terminal integration installer** — `/terminal-setup` targets iTerm2 / Apple Terminal / VSCode; Windows gets only the `meta+m` mode-cycle fallback and `alt+v` paste (`src/keybindings/defaultBindings.ts:15-33`).
- **Explicit screen-reader mode / ARIA** — nothing beyond the plain print path and bidi handling.
- **A status-line API beyond a shell command** — `statusLine` is `{type:'command'}` only.
- **A `prefers-reduced-motion` media query** — the TUI reads a config key, not the OS preference.

---

### Coverage note

Sections 1-14 are written from direct reads of the files cited. Cited with a line number = read at that line. Cited by file only = opened/observed, internals not line-mapped: `PromptInputFooterLeftSide.tsx` (87 KB), `ExitPlanModePermissionRequest.tsx` (122 KB), `Config.tsx` (271 KB), `REPL.tsx` (896 KB), `AssistantToolUseMessage.tsx` (45 KB). `sessionStorage.ts` is now line-mapped for paths/append mode only.

Stopped here: budget. Remaining work if this is resumed — line-map the five files above; enumerate the 16 `src/hooks/notifs/*` hooks one by one; enumerate every row the `/config` panel actually exposes (that list lives in `Config.tsx` and is the best proxy for what users can change without editing JSON).