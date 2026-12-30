# Rune vs Electron parity audit: new-session and session screens

Scope: read-only visual delta list for home/new-session (draft) and session timeline screens.
Reference: tools/parity/goldens/electron-v1/{new-session,session}.png (1440x900, light, en).
Rune captures: rune draft/session via dev-fast binary (C:/Temp/oc-rs-t/dev-fast/opencode-desktop.exe).
Paths: R = rune/apps/desktop/src (Rune); E = packages/app/src (Electron reference).
Status: audit only. No source files edited.

## First, fix the comparison inputs (blocks a true diff)

[P0] harness mapping -- tools/parity/rune.mjs RUNE_SCREENS maps "new-session" to scene "home"
  (session list). Rune has a real draft scene: R stories/scenes.rs -> "draft" -> open_draft_tab()
  / R shell/view/draft.rs. Electron new-session.png is the draft page. Until this maps to "draft",
  every new-session pixel diff is invalid.

[P0] fixture data mismatch -- E fixtures live in tools/parity/fixtures.mjs; R in
  rune/apps/desktop/assets/fixture.json. Electron golden shows:
    project "Default Project"; model "Big Pickle" (opencode/big-pickle) + "Free" badge;
    one "Session" tab; "Long session compaction" session containing a Compaction message;
    user messages "Walk the whole repository..." and "Continue from where the summary left off.";
    assistant meta "Build . Big Pickle . 50s".
  Rune fixture shows: lumen/harbor projects; model "anthropic / Claude Opus 5.5";
  8 session tabs + Session tab; no Compaction message; "Fix flaky reconnect in the event stream".
  Align R assets/fixture.json to the Electron fixture (or make fixtures.mjs seed both) before
  chasing pixel diffs. Several deltas below are fixture-only, not component gaps.

[P0] infinite UI suppressed in fixture captures -- E new-session + session goldens show BOTH:
  (a) header stats "Total 0 . IP 0" before the context ring/cost, and
  (b) bottom infinite bar y859-900: [Auto|None|Advanced] [Status] [Change IP] [Auto-rotate] ...
      "Auto . WARP . Working" with green dot.
  Rune HAS both wired: R shell/view/header.rs:130 (surfaces::infinite::header_tokens) and
  R shell/view/mod.rs:309 (surfaces::infinite::bottom_bar), but both are gated on
  !crate::headless() && s.fixture_run.stage.is_none(), so the snap/fixture run hides them.
  Verify whether the real run draws them; if yes, allow them under fixture/snap (or seed
  InfiniteState token_stats) so goldens compare like-for-like.

## P0 component gaps

[P0] session right pane (Subagents) -- Electron: right column 272px wide (x~1160..1432 on a
  1440 canvas), white, radius 10, 0.5px border #e7e7e7, raised shadow; content panel ends x~1150.
  Header h36, "Subagents" 13px/500 left, panel icon + count ("0") right, 0.5px muted divider;
  body empty state "No subagents yet" 12px faint at padding 12. Source:
  E session/composer/subagent-pane.tsx + subagent-pane.css (width:272px, radius 10,
  border 0.5px var(--v2-border-border-base), header 36px, title 13/16/500, empty 12/16 faint).
  Rune shows NO right pane: panel fills 8..1432 (1424 wide), timeline column x372..1068.
  Change: new R session/subagent_pane.rs (or composer pane) rendering the same 272px column;
  reserve side slot in R shell/view/header.rs:130-135 (header-side-slot already exists, w 0/36);
  shrink content panel by 272+gap; also inline "N subagents" chip in R session/timeline/subagents.rs
  is not a substitute. Setting to toggle pane/inline missing from R settings.

[P0] session header stats line -- Electron header row right: "Total 0 . IP 0  [ring] 44k . $0.01
  [panel icon]". Rune header right shows only "[ring] 65k . $2.15" + 2 icons because header_tokens
  is hidden (see gate above). When shown, R header.rs:59-61 already reads
  infinite().token_stats (all_time.total, ip_tokens.total, current_ip), format matching
  "Total {n} . IP {n}" per E session/header/infinite-tokens.tsx:97. Just needs to render in fixture.

## P1 gaps (visible on both screens)

[P1] draft wordmark -- Electron: "AXCODE" glyphs, bbox x570..859 y252..311 (290x60), opacity 0.16,
  max-w 320, mounted in E new-session/view.tsx + wordmark.tsx (W=180 viewBox, H=42,
  wordmark-glyphs.ts). Rune: "OPENCODE" glyphs, bbox x447..992 y263..361 (546x98), ~1.7x too big
  and wrong brand. Change R shell/view/draft.rs:19 call into crate::egg::view::wordmark, and the
  egg wordmark glyph set/size to AXCODE at the Electron proportions.

[P1] composer surface -- Electron draft/session composer: fill #f6f8fe (light blue tint), 1px
  border #dee4fd, radius 10, raised shadow, rect x280..1159 (880) y356..443 (draft).
  Rune: fill #ffffff, border #eeeeee, radius 10, rect x280..1159 y395..483 (draft).
  Change R shell/view/composer.rs fill/border tokens (composer_fill / surfaces::infinite
  composer overrides) to the tinted pair, and restore the raised shadow.

[P1] draft vertical rhythm -- Electron wordmark bottom 311 -> composer top 356 (gap 45).
  Rune wordmark bottom 361 -> composer top 395 (gap 34); composer sits 39px lower.
  R draft.rs:12 uses same formula (0.25375*h - 48) but the oversized wordmark box (103.4h)
  pushes content down. Fixing the wordmark scale plus R draft.rs:15-20 spacing should align.

[P1] session composer toolbar -- Electron session: [+] [pencil|search|lightning segmented group]
  [Big Pickle] [Free] [v]  [Compact session]  [send]. Draft: [+] [Build v] [model] [v] [send]
  (no Compact session, no microphone, no variant).
  Rune session: [+] [Build v] [anthropic / Claude Opus 5.5 v] [Compact session] [High v] [mic]
  [send]. Delta:
    - missing 3-segment mode group (pencil/search/lightning icons) in session composer;
    - "High v" reasoning variant shown in session, Electron golden does not show it;
    - microphone shown, Electron session golden has none;
    - model chip label "provider / Model" vs just model name + [Free] badge.
  Source: R shell/view/composer.rs:368-411 (variant/effort trigger), :405-413 (quick compact,
  mic), :476-533 (quick_compact_button). Add mode segment group, gate variant click to
  non-default, hide mic unless dictation available, format label as model name.

[P1] "Free" badge + model chip label -- Electron model chip: "Big Pickle" + bordered "Free"
  small pill (gray text/border ~#a5a7ad) + chevron. Rune chip has no Free badge in fixture
  (R composer.rs seed() at :568-593 only exercises a free seed story, production chip path does
  not render a free pill; check session_view::composer model trigger for badge support).
  Add Free badge when model is free; render model name only.

[P1] compaction divider -- Electron session timeline: centered "Compacted" 13px with thin
  horizontal rules either side, y~267..279, x543..612. Rune timeline has no "Compacted" row;
  R session/timeline/agent_rows has compaction event marks only in a story
  (event_marks_stories.rs:163 "switch-compaction-separators") and no centered labeled divider.
  Add Compaction message row: full-width rule + "Compacted" label.

[P1] assistant meta row -- Electron: copy icon + "Build . Big Pickle . 50s" at x234 y232..244
  (mode . model . duration). Rune: copy icon only, no mode/model/duration row
  (capture r-s-meta shows only the message text). Add meta row to assistant rows in
  R session/timeline (agent rows / message header).

[P1] settings General subagent sidebar option -- Electron: Settings > General has
  "Subagent sidebar" Inline/Pane selector (E settings/general/general.tsx:282-301,
  data-action="settings-subagent-sidebar"; E session/screen.tsx:250 shows pane when setting
  is "pane" + desktop + side hidden). Rune settings (R dialogs/settings/*.rs) has no subagent
  sidebar key (grep found none). Add setting + wire pane visibility.

## P2 polish / chrome

[P2] page + panel colors -- Electron page bg #fbfbfb, panel border row #ebebeb (y44), panel
  white #ffffff; Rune page bg #fafafa, border #eaeaea (y44). One-token difference in R palette
  (shell/view palette "page"/"border").

[P2] titlebar nav buttons -- Electron new-session top-left: hamburger, hex-logo button,
  monitor/window icon, search, clock, then active "Session" tab, then +. Rune top-left:
  hamburger, monitor, search, clock (no hex logo), then 8 fixture tabs, Session tab, +, then
  drawn window controls (min/max/close x1300..1430). The extra tabs are fixture data; the
  hex logo is a real missing nav button in R shell/view/titlebar.rs; window controls are drawn
  in Rune captures and absent from Electron goldens (likely native frame). Confirm intent
  before adding/removing controls.

[P2] provider tip footer (draft) -- Electron: centered "Connect to 75+ providers to use other
  models, including Claude, GPT, Gemini, etc >" at y818..830, gray 12px.
  Rune: R shell/view/home/tip.rs has new_session() fed from draft.rs:36, but visible() requires
  any_connection(s) == Some(false) && not dismissed; hidden with the fixture connection.
  Ensure tip shows in the fixture (or match Electron condition) and verify bottom y.

[P2] draft location row -- Electron y460..475 (x294..1147): project icon + "Default Project" |
  branch selector + path. Rune y499..515: "L lumen v | No branch (dot)" left, path right.
  Structure matches; only the 39px vertical offset and colors need checking after the
  wordmark/composer fix (R shell/view/draft_location.rs).

[P2] egg/pet sprites in draft -- Rune draft capture shows pet sprites near the wordmark
  (egg-near x909 y242, size 112; egg-grip x944). Electron golden new-session shows no pet.
  Either fixture/roster differs or Electron hides pets when none owned; align fixture or gate.

[P2] user message bubble color -- Electron #f3f3f3 vs Rune #f2f2f2, both radius 10,
  right-aligned, 570.5 wide. One shade off in R palette.

[P2] session timeline width with pane -- Electron content column ~x233..927 inside the
  1150px left area. Rune without pane centers 696px column at x372..1068 inside 1424.
  After the 272px pane lands, retune R session/timeline column max-width/inset.

## What already matches

- Window frame: 1440x900, 44px titlebar band, white main panel starting y45, panel radius ~10.
- Draft layout: 880px centered composer, same placeholder text, same send button position
  (bottom-right of composer, gray rounded square with up arrow).
- Composer controls (draft): + button, "Build v" mode trigger, model dropdown chevron, send.
- Session composer: "Compact session" label + glyph, same order before send.
- Session header left: project icon + project / title breadcrumb + "..."; right: context ring
  "NNk" + "$N.NN" cost.
- Timeline basics: right-aligned light-gray rounded user bubbles, left-aligned assistant text,
  copy icon on assistant rows.
- Provider tip component exists in Rune (shell/view/home/tip.rs), wired to draft.
- Infinite surfaces exist in Rune (header_tokens, bottom_bar) - only gated out of captures.
- Subagent timeline data + inline "2 subagents" chip exist (busy-subagents scene).

## Suggested implementation order (files)

1. Comparison inputs: tools/parity/rune.mjs (new-session -> "draft"), assets/fixture.json,
   fixtures.mjs parity; unhide infinite for fixture runs (R shell/view/header.rs:130,
   R shell/view/mod.rs:309). Re-capture both sides; re-baseline diff.
2. Wordmark + draft spacing: R egg wordmark glyphs/size, R shell/view/draft.rs:12-24,
   R shell/view/draft_location.rs; palette page/border tokens.
3. Composer surface + toolbar: R shell/view/composer.rs (fill/border/shadow, session mode
   segment group, variant/mic gating, model label + Free badge, quick compact).
4. Session header + subagent pane: R shell/view/header.rs (stats line, side slot),
   new session/subagent_pane.rs (+ css parity), R dialogs/settings General subagent option,
   E reference session/composer/subagent-pane.tsx/.css, session/screen.tsx.
5. Timeline: R session/timeline compaction divider ("Compacted"), assistant meta row
   (Build . model . duration), bubble color.
6. Titlebar chrome: R shell/view/titlebar.rs (hex logo button; window-control decision);
   verify provider tip visibility in fixture; pet sprite gating in draft.
7. Re-run tools/parity runner, review diff per screen, commit each slice against axcode-port-base.
