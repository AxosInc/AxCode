# Rune parity audit: pending AxCode features

Source of truth: Electron goldens in C:/Users/Matti/AppData/Local/Temp/axcode/parity-rune-all/ (report.json shows 4 missing Rune screens plus compaction-divider mapped to "session") and the Electron sources cited below. Read-only audit; only this file was written.

## Summary (priority)

| # | Screen | Priority | Rune state |
|---|--------|----------|------------|
| 1 | compaction-divider | P0 | renderer exists (session-view/compaction.rs); fixture+mapping missing |
| 2 | context-panel | P0 | plugin renders panel; only scene+mapping missing |
| 3 | context-limit-menu | P1 | indicator exists; limit override + right-click menu missing |
| 4 | subagent-pane | P1 | inline chips/capsule exist; dedicated side pane + setting missing |
| 5 | plan-card | P1 (largest) | plan state/gate/mode switch absent |

## Registration notes (all screens)

- Full-window scenes (preferred for pixel parity): register "name" to "fn(&mut App)" in rune_register::register!(SCENE_LIST: Scene = [...]) in rune/apps/desktop/src/stories/scenes.rs; add the name to ORDER. CLI: --scene <name>.
- Story playground: --playground "<Group>/<Name>" --variant "<Variant>" (path must contain "/"), registered with rune_register!(STORY_LIST ...) and stories::Story. Playground renders the story stage, not the full shell; use a scene when the golden is a full window.
- Map the screen in tools/parity/rune.mjs RUNE_SCREENS: replace the "pending" entry with { scene: "<name>" } or { playground: "<Group>/<Name>", variant: "<Variant>" }. snapRune() passes --scene unless playground is set.
- Update the mapping table in tools/parity/README.md after each mapping.
- Rune fixture: rune/apps/desktop/assets/fixture.json has 20 sessions, no compaction message; open session is ses_fx0001...

## 1. compaction-divider - P0

Electron (golden: "Long session compaction" session; divider between assistant reply and next user message "Continue from where the summary left off."):
- Quiet auto-compaction row: full content width, row height 16px (h-4), gap 12px, two flex-1 1px lines (v2-border-border-muted), centered label:
  - "Compacting" while running, "Compacted" once done; 13px / weight 440 / lh 16 / tracking -0.04px, color text-faint.
- Clicking the label toggles the summary. Source: packages/session-ui/src/timeline-next/compaction.tsx (CompactionMessage, QuietCompaction); packages/session-ui/src/components/session-compaction.css.

Rune has:
- rune/crates/session-view/src/compaction.rs: quiet(), pieces(), quiet_view(), divider(), divider_of(), quiet_line(), press(); 1px grow lines, 12px gap, label faint, expandable summary + usage.
- Story rune/apps/desktop/src/stories/timeline/compaction.rs with variants incl. "Done".
- i18n keys ui.messagePart.compaction.done / .running already in place.

Gap:
- fixture.json has no Message::Compaction; RUNE_SCREENS maps compaction-divider to scene "session".
- Verify vertical gap/metrics (DIVIDER_GAP knob) and line colors against the 16px golden row.

Fix:
- Add a scene "compaction-divider" in stories/scenes.rs: open_scene(s); s.finish_stream(); push Message::Compaction { id: "msg_goldencompaction...", status: Completed, reason: Auto, summary, tokens } between the last assistant message and a trailing user message; set session title "Long session compaction".
- Or map { playground: "Timeline/Compaction", variant: "Done" } if full-shell diff not required.
- RUNE_SCREENS["compaction-divider"] = { scene: "compaction-divider" }.

## 2. context-panel - P0

Electron (golden: session split, right side panel "Context"):
- Tab strip: ring icon + "Context" label + close x, plus "+" button.
- Content padding pl 24 / pr 32 / pt 16 / pb 40, gap 40.
- Stats in 2-column grid, gap 16, each row label 12px text-weak + value 12px medium text-strong: Session, Messages, Provider, Model, Context Limit, Total Tokens, Usage, Input Tokens, Output Tokens, Reasoning Tokens, Cache Tokens (read/write), User Messages, Assistant Messages, Total Cost, Session Created, Last Activity.
- "Raw messages" header + "Export session" ghost button (download icon); accordion rows "user - msg_golden0100001" + timestamp, same for assistant.
- Source: packages/gui-plugins/src/context/tab.tsx, renderer.tsx (panel id "main", side region, first/fallback), indicator.tsx.

Rune has:
- Full plugin: rune/plugins/context/{init.js,indicator.js,tab.js,json.js,locales/en.json}.
- init.js registers ctx.AddPanel({ id: "main", first: true, fallback: true, launcher: false, render: tab.panel, label: indicator.label }); panel key = panel_key("context","main") = "context:main" (rune/features/panels/src/tabs.rs).
- tab.js already renders the same stats grid, Raw messages accordion and Export session.

Gap:
- No scene opens the tab; RUNE_SCREENS pending.
- Note: golden context-panel shows no subagent pane (side panel open suppresses it; see screen.tsx:250).

Fix:
- New scene "context-panel" in stories/scenes.rs: let id via open_scene(s); s.finish_stream(); s.open_side_tab_for_session(&id, "context:main", Some(crate::panels::SessionPane::Side), false, false); (rune/features/panels/src/state/actions.rs:251; used in stories/prototypes/timeline_real.rs:366). Add to ORDER/SCENE_LIST.
- RUNE_SCREENS["context-panel"] = { scene: "context-panel" }.

## 3. context-limit-menu - P1

Electron (golden: popover below header context indicator "82k"):
- Width 200px, radius ~6px, surface bg, shadow; group label "Context limit" (small muted); radio items: Default (check, selected), 200K, 1M, Custom.
- Right-click on the header usage indicator opens it (withLimitMenu + Menu.Context in packages/gui-plugins/src/context/indicator.tsx). Custom opens ContextLimitDialog.
- Values 200000 / 1000000 / null; stored via desktop.contextLimit() / desktop.setContextLimit(limit) (packages/gui-plugins/src/context/renderer.tsx; packages/desktop/src/main/ipc-handlers/infinite.ts; packages/desktop/src/shared/ipc-rpc/infinite.ts); persisted to data dir context-limit.json.

Rune has:
- rune/plugins/context/indicator.js: header button (ring, tokens, cost) and narrow indicator.menu (tokens/cost/usage%/View context usage).
- Limit read from env.Models.Get(provider, model).contextLimit only; no override, no right-click menu, no limit items.
- Plugin SDK: UiFrame supports onContextMenu (crates/opencode-plugin-spec/src/generated/nodes.rs:418-425); UiBox does not. Host has AddPopover.

Gap:
- Limit override service missing; right-click ContextMenu missing; no scene opening it.

Fix:
1. Host service: add Models.GetContextLimit / SetContextLimit(limit) (plugin_host/services + opencode-plugin-spec contract), persisting the override (data dir json), and apply it at rune/apps/desktop/src/plugin_host/services/session_peer.rs:513 (contextLimit) so indicator.usage and tab.js:185 see it.
2. indicator.js: wrap the header trigger in ui.frame({ onContextMenu }) -> Popover with "Context limit" group + radio items Default / 200K / 1M / Custom calling SetContextLimit; reflect current value.
3. Scene "context-limit-menu": open session, open the popover state for capture; RUNE_SCREENS["context-limit-menu"] = { scene: "context-limit-menu" }.

## 4. subagent-pane - P1

Electron (golden: standalone right pane, plus appears in plan-card.png and context-limit-menu.png):
- Aside: width 272px, full height, radius 10px, 0.5px border-base, bg-base, raised shadow, overflow hidden.
- Header: h 36px, px 12, border-bottom muted, title "Subagents" 13px/500, count "3" 12px faint right.
- List: padding 4, gap 1. Rows: 14x14 glyph (6px faint dot idle, spinner running), label 13px/16 truncate, meta 12px/16 faint (agent capitalized muted + "Idle"/"Running"); cancel close IconButton while running. Empty state "No subagents yet" 12px faint, padding 12.
- Golden rows: "Compare plan card styles" Reviewer Idle; "Map sidecar route surface" General Idle; "Audit composer mode switch" Explore Idle.
- Shown when settings.general.subagentSidebar === "pane" and no side panel open; chat gives up width (data-pane-row / data-subagent-pane).
- Source: packages/app/src/session/composer/subagent-pane.tsx + .css; screen.tsx:249-258, 515, 555-563.

Rune has:
- Timeline/Subagent story; inline subagent chips (rune/apps/desktop/src/session/timeline/subagents.rs, opencode_feature_subagents, session-view activity); capsule above composer (crate::subagents::capsule). No dedicated side pane, no subagentSidebar setting.

Fix:
- New rune/apps/desktop/src/shell/view/subagents_pane.rs: 272px aside per tokens; source rows from s.sessions where parent == current id (+ running set); click opens child session; cancel via existing subagent cancel.
- Insert in shell/view/session.rs layout beside timeline+composer when pane setting is on and side panel closed.
- Add setting settings.general.subagent_sidebar (inline/pane, default inline) in rune/apps/desktop/src/dialogs/settings general rows; mirror Electron label keys.
- Scene "subagent-pane": seed 3 idle child sessions (stories/scenes.rs busy-subagents pattern creates ses_busy_sub_* children; use Idle), titles above; enable pane setting; RUNE_SCREENS["subagent-pane"] = { scene: "subagent-pane" }.

## 5. plan-card - P1 (largest)

Electron (golden: full shell with Subagents pane; transcript user bubble "Add a dark mode toggle to the settings page, and keep the plan read-only until I approve it."; assistant "I mapped the change into five ordered steps. Nothing is edited until you approve the plan."; "Used 1 Tool"; metadata "Build - Big Pickle - 50s"):
- Phase badge above card: 6px accent dot + "Auto - Planning" 12px/500 text-muted (phaseLabel when mode auto and phase not approved/building/done).
- PlanGate card above composer: radius 12, border-base, bg-base, shadow, full content width (~720px).
  - Header px 12 py 8 border-bottom muted: "Plan ready for approval" 13px/500 left, "5 steps" 12px/16 faint right.
  - Body max-h-64 overflow-y auto px 12 py 8; each step: status glyph w-3 faint (done check, in_progress half, skipped dash, blocked !, pending circle), title button font-medium (hover underline), " - detail" text-muted, "(note)" 12px italic faint; hover/focus row actions gap 0.5 opacity 60->100: up, down, edit, remove (size-5 muted; up disabled first, down disabled last, remove disabled when steps<=1, danger on hover remove).
  - Add-step row border-top px 12 py 8: input placeholder "New step title" + ghost button "Add step".
  - Footer border-top px 12 py 8 justify-end gap 8: ghost "Request changes" + dark submit "Approve plan". Request changes expands textarea placeholder "What should change before building?" with Cancel + "Send changes".
- Source: packages/app/src/session/composer/plan-gate.tsx; packages/app/src/session/plan-mode.ts (readMode, readPlanState, approveTransition, changesTransition, editTransition, modeTransition, phaseLabel, APPROVE_PROMPT); region.tsx:730-765; @axcode/schema/plan (Plan.State { phase, steps[{id,title,detail?,note?,status}], feedback?, updatedAt }, Plan.Mode build/plan/auto; Plan.ModeKey / Plan.MetadataKey); i18n plan.gate.*, plan.phase.planning/building, composer.mode.plan, settings.general.row.defaultMode.
- Composer golden: model "Big Pickle Free", "Compact session", send button; mode switch is part of the composer/status chrome.

Rune has:
- Nothing for plan: no plan state decoding, no gate, no Build/Plan/Auto mode switch. Composer (rune/apps/desktop/src/shell/view/composer.rs, crates/session-view/src/composer/*) has model picker, Compact session, agent picker only. Rune infinite bottom bar exists in rune/features/infinite/src/view/chrome.rs.

Fix:
1. rune/apps/desktop/src/session/plan.rs: decode plan state/mode from session metadata (plan.state, plan.mode); transitions approve / request-changes / edit (add/rename/note/move/remove); phaseLabel; APPROVE_PROMPT constant.
2. View rune/apps/desktop/src/shell/view/plan_gate.rs (card + phase badge) rendered above composer in shell/view/session.rs composer dock; status glyphs as text glyphs like Electron.
3. Composer mode switch (Build/Plan/Auto) in composer bottom row (crates/session-view/src/composer/*) + default mode setting; handle plan_update tool result updating metadata.
4. i18n keys into rune/crates/opencode-i18n/locales/rune/en.json (check existing plan keys first).
5. Scene "plan-card": seed open session metadata plan awaiting-approval with the 5 golden steps and transcript user/assistant/"Used 1 Tool" + child sessions for subagent pane; RUNE_SCREENS["plan-card"] = { scene: "plan-card" }.

## Suggested order

1. compaction-divider scene + mapping (P0)
2. context-panel scene + mapping (P0)
3. context-limit-menu (P1)
4. subagent-pane + setting (P1)
5. plan-card: plan model, gate, mode switch, scene (P1)
6. README mapping table update
