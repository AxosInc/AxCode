
pub use opencode_runtime::detail;
pub use opencode_ui::keymap::base as keymap;
pub use opencode_ui::{dialog, focus, inline, odometer, palette, roll, scroller, sheet, themes};

pub mod activity;
pub mod agent_start;
pub mod arrivals;
pub mod compaction;
pub mod composer;
pub mod copied;
pub mod diagram;
pub mod disclosure;
pub mod experiments;
pub mod dock;
pub mod fixture;
pub mod fold;
pub mod follow;
pub mod genui;
pub mod images;
mod video;
pub mod jump;
pub mod knobs;
pub mod line_reveal;
pub mod pickers;
pub mod popover;
pub mod question_row;
pub mod recall;
pub mod returning;
pub mod run_state;
pub mod session_chips;
pub mod sources_chip;
pub mod story;
pub mod style;
pub mod subagent_card;
pub mod timeline;
pub mod title;
pub mod tools;
pub mod traits;
pub mod turn_diff;
pub mod turn_errors;
pub mod turns;
pub mod usage;
pub mod user_parts;
pub mod user_quotes;
pub mod working;

use std::ops::Range;

use opencode_kit::client::Request;
use opencode_kit::model::{Inbox, InboxItem, ModelRef, ToolStatus, Transcript};
use rune::{Cx, El, ScrollPos, SelectionChange, TextHighlight, Tx, Waker};
use rune_knobs::Knobs;

pub use traits::{TimelineActions, TimelineClock, TimelineStateAccess, TranscriptSource};

#[derive(Default)]
pub struct ViewState {
    pub expanded: disclosure::Disclosures,
    pub copied: copied::Copied,
    pub working: working::Working,
    pub diagram: diagram::Diagrams,
    pub media: images::MediaStore,
    pub line_hold: line_reveal::Hold,
    pub ends: jump::Ends,
    pub composer: composer::ComposerState,
    pub math: rune_kit::math::Client,
}

impl ViewState {
    pub fn setup(&mut self, waker: Waker, _headless: bool) {
        self.math.set_waker(waker.clone());
        self.media.set_waker(waker);
    }
}

#[macro_export]
macro_rules! delegate_view_state {
    ($field:ident) => {
        fn expanded(&self) -> &$crate::disclosure::Disclosures { &self.$field.expanded }
        fn expanded_mut(&mut self) -> &mut $crate::disclosure::Disclosures { &mut self.$field.expanded }
        fn copied_state(&self) -> &$crate::copied::Copied { &self.$field.copied }
        fn copied_state_mut(&mut self) -> &mut $crate::copied::Copied { &mut self.$field.copied }
        fn working_state(&self) -> &$crate::working::Working { &self.$field.working }
        fn working_state_mut(&mut self) -> &mut $crate::working::Working { &mut self.$field.working }
        fn diagrams(&self) -> &$crate::diagram::Diagrams { &self.$field.diagram }
        fn diagrams_mut(&mut self) -> &mut $crate::diagram::Diagrams { &mut self.$field.diagram }
        fn media_store(&self) -> &$crate::images::MediaStore { &self.$field.media }
        fn media_store_mut(&mut self) -> &mut $crate::images::MediaStore { &mut self.$field.media }
        fn line_hold(&self) -> &$crate::line_reveal::Hold { &self.$field.line_hold }
        fn line_hold_mut(&mut self) -> &mut $crate::line_reveal::Hold { &mut self.$field.line_hold }
        fn ends(&self) -> &$crate::jump::Ends { &self.$field.ends }
        fn ends_mut(&mut self) -> &mut $crate::jump::Ends { &mut self.$field.ends }
        fn math_client(&self) -> Option<&rune_kit::math::Client> { Some(&self.$field.math) }
    };
}

pub trait TimelineHost: Sized + 'static {
    fn knobs(&self) -> &Knobs;
    fn clock(&self) -> f64;
    fn display_hz(&self) -> Option<f64> {
        None
    }
    fn now_ms(&self) -> i64 {
        0
    }
    fn reduced_motion(&self) -> bool {
        false
    }
    fn smooth_timeline(&self) -> bool {
        false
    }

    fn active_session_id(&self) -> Option<&str>;
    fn transcript(&self, _session: &str) -> Option<&Transcript> {
        None
    }
    fn with_transcript<R>(&self, session: &str, f: impl FnOnce(&Transcript) -> R) -> Option<R> {
        Self::transcript(self, session).map(f)
    }
    fn transcript_version(&self, _session: &str) -> Option<u64> {
        None
    }
    fn transcript_changed_from(&self, _session: &str, _since: u64) -> Option<usize> {
        None
    }
    fn session_directory(&self, _session: &str) -> Option<&str> {
        None
    }

    fn save_tool_output(&mut self, session: &str, id: &str, tx: &mut rune::Tx) {
        let Some(raw) = tools::raw_output(self, session, id) else { return };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let options = rune::FileDialogOptions { title: opencode_i18n::t!("rune.scale.save").into(), file_name: Some("output.txt".into()), ..Default::default() };
            tx.save_file(options, move |s: &mut Self, answer, _| match answer {
                Ok(Some(path)) => {
                    let report = s.output_save_reporter();
                    if let Err(e) = rune::task::spawn("save-tool-output", move || {
                        use std::io::Write;
                        let write = || -> std::io::Result<()> {
                            let dir = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
                            let mut temp = tempfile::NamedTempFile::new_in(dir)?;
                            temp.write_all(raw.as_bytes())?;
                            temp.as_file().sync_all()?;
                            temp.persist(path)?;
                            Ok(())
                        };
                        if let Err(e) = write() { report(e.to_string()); }
                    }) { s.output_save_failed(e.to_string()); }
                }
                Err(e) => s.output_save_failed(e.to_string()),
                Ok(None) => {}
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = tx;
            if let Err(e) = opencode_kit::client::save_download("output.txt", &raw) { self.output_save_failed(e); }
        }
    }

    fn output_save_failed(&mut self, reason: String) { eprintln!("save output: {reason}"); }
    fn output_save_reporter(&mut self) -> Box<dyn FnOnce(String) + Send> { Box::new(|why| eprintln!("save output: {why}")) }
    fn session_title(&self, _session: &str) -> Option<String> {
        None
    }
    fn timeline_busy(&self, transcript: &opencode_kit::model::Transcript) -> bool { transcript.busy() }

    fn is_session_live(&self, session: &str) -> bool {
        Self::with_transcript(self, session, Transcript::busy).unwrap_or(false)
    }
    fn is_session_stopped(&self, _session: &str) -> bool {
        false
    }
    fn run_state(&self, session: &str) -> run_state::SessionRunState {
        run_state::derive(self, session)
    }
    fn working_label_for(&self, _session: &str) -> Option<&'static str> {
        None
    }
    fn session_waiting(&self, _session: &str) -> Option<working::Waiting> {
        None
    }
    fn subagents_awaited(&self, _session: &str) -> usize {
        0
    }
    fn session_revert(&self, _session: &str) -> Option<&str> {
        None
    }
    fn for_each_tracked_session(&self, mut f: impl FnMut(&str)) {
        if let Some(id) = Self::active_session_id(self) {
            f(id);
        }
    }

    fn code_block_lang(&self, language: &str) -> bool {
        language == "ui"
    }
    #[allow(clippy::too_many_arguments)]
    fn code_block(&self, _p: &palette::Pal, _language: &str, _key: &str, _code: &str, _streaming: bool, _version: u64, native: El) -> Option<El> {
        Some(native)
    }

    fn expanded(&self) -> &disclosure::Disclosures;
    fn expanded_mut(&mut self) -> &mut disclosure::Disclosures;

    fn copied_state(&self) -> &copied::Copied;
    fn copied_state_mut(&mut self) -> &mut copied::Copied;

    fn working_state(&self) -> &working::Working;
    fn working_state_mut(&mut self) -> &mut working::Working;

    fn diagrams(&self) -> &diagram::Diagrams;
    fn diagrams_mut(&mut self) -> &mut diagram::Diagrams;

    fn media_store(&self) -> &images::MediaStore;
    fn media_store_mut(&mut self) -> &mut images::MediaStore;

    fn line_hold(&self) -> &line_reveal::Hold;
    fn line_hold_mut(&mut self) -> &mut line_reveal::Hold;

    fn ends(&self) -> &jump::Ends;
    fn ends_mut(&mut self) -> &mut jump::Ends;

    fn math_client(&self) -> Option<&rune_kit::math::Client> {
        None
    }

    fn fold_user_messages(&self) -> bool {
        true
    }
    fn inline_quotes(&self) -> bool {
        true
    }
    fn reply_link_menu(&mut self, _url: &str, _press: rune::PointerPress, _tx: &mut Tx) -> bool { false }
    fn reply_video_source(&self, _url: &str) -> Option<String> { None }
    fn load_reply_video(&mut self, _url: &str, _tx: &mut Tx) -> Option<String> { None }

    fn open_link(&mut self, _url: &str, _tx: &mut Tx) {}
    fn context_menu(&mut self, at: images::menu::MenuAt, press: rune::PointerPress, tx: &mut Tx) {
        images::menu::open_default(self, at, press, tx);
    }
    fn open_file(&mut self, path: std::path::PathBuf) {
        images::menu::open_with_system(&path);
    }
    fn reveal_file(&mut self, path: &std::path::Path) -> bool {
        images::menu::reveal_with_system(path)
    }
    fn shell_output(&self, _shell: &str) -> Option<&str> {
        None
    }
    fn shell_output_version(&self) -> u64 {
        0
    }
    fn reply_link_help(_url: &str) -> Option<String> {
        None
    }
    fn code_links(&self, _body: &str, _live: bool) -> Option<std::rc::Rc<std::collections::HashSet<String>>> {
        None
    }
    fn code_links_version(&self) -> u64 {
        0
    }
    fn rewrite_markdown(_src: &str) -> Option<String> {
        None
    }
    fn code_block_actions(_p: &palette::Pal, _language: Option<&str>, _source: &str) -> Vec<El> {
        Vec::new()
    }
    fn send_request(&self, _req: Request) {}
    fn can_switch_model(&self) -> bool {
        false
    }
    fn switch_model(&mut self, _tx: &mut Tx) {}
    fn focus_composer(&mut self, _tx: &mut Tx) {}
    fn model_speed_switch(&self, _model: &ModelRef, _previous: &ModelRef) -> Option<Option<String>> {
        None
    }
    fn model_name(&self, model: &ModelRef) -> String {
        if model.id.is_empty() {
            model.provider.clone()
        } else {
            model.id.clone()
        }
    }
    fn tool_row_action(&self, _p: &palette::Pal, _session: &str, _call: &tools::Call) -> Option<El> {
        None
    }
    fn tool_row_action_version(&self, _id: &str) -> u64 {
        0
    }

    fn can_open_subagent(&self) -> bool {
        false
    }
    fn subagent_hover(&self) -> Option<&str> {
        None
    }
    fn set_subagent_hover(&mut self, _call: Option<String>) {}
    fn resolve_subagent<'a>(&'a self, _parent: &str, session: Option<&'a str>, _title: &str) -> Option<&'a str> {
        session
    }
    fn subagent_run(&self, _parent: &str, _call: &str, _child: Option<&str>, status: &ToolStatus) -> subagent_card::Run {
        subagent_card::Run::from_status(status)
    }
    fn prefetch_subagent(&self, _child: &str) {}
    fn open_subagent(&mut self, _parent: &str, _child: &str, _title: &str, _agent: &str, _tx: &mut Tx) {}
    fn can_continue_subagent(&self) -> bool {
        false
    }
    fn continue_subagent(&mut self, _child: &str, _tx: &mut Tx) {}
    fn can_open_session(&self) -> bool {
        false
    }
    fn open_session(&mut self, _id: &str, _tx: &mut Tx) {}
    fn session_ref(&self, _id: &str) -> Option<session_chips::SessionRef> {
        None
    }
    fn session_chip_menu(&mut self, _id: &str, _press: rune::PointerPress, _tx: &mut Tx) {}

    fn loading_error(&self, _session: &str) -> Option<&str> {
        None
    }
    fn retry_loading(&mut self, _session: &str, _tx: &mut Tx) {}
    fn partial_output(&self, _session:&str) -> Option<&str>{None}
    fn loading_older(&self, _session: &str) -> bool {
        false
    }
    fn more_above(&self, _session: &str) -> bool {
        false
    }
    fn assistive(&self) -> bool {
        true
    }
    #[allow(clippy::type_complexity)]
    fn watch_scroll_top(&self, _session: &str) -> Option<Box<dyn Fn(ScrollPos)>> {
        None
    }
    fn on_timeline_selection_change(_s: &mut Self, _change: &SelectionChange, _tx: &mut Tx) {}
    fn on_timeline_key(&mut self, _ev: &rune::KeyEvent, _tx: &mut Tx) -> bool {
        false
    }

    fn find_row_version(&self, _row_key: &str) -> u64 {
        0
    }
    fn find_text_highlights(&self, _p: &palette::Pal, _row_key: &str) -> Vec<TextHighlight> {
        Vec::new()
    }
    fn find_markdown_highlights(&self, _p: &palette::Pal, _row_key: &str) -> Vec<(&[Range<usize>], rune_kit::Highlight)> {
        Vec::new()
    }
    #[allow(clippy::type_complexity)]
    fn find_row_hits(&self, _row_key: &str) -> Option<(&[Vec<Range<usize>>], Option<usize>)> {
        None
    }

    fn user_glow_at(&self, _id: &str) -> Option<f64> {
        None
    }
    fn user_menu_open_on(&self, _id: &str) -> bool {
        false
    }
    fn quote_more_open(&self, id: &str) -> bool {
        Self::expanded(self).contains(&format!("quote-more:{id}"))
    }
    fn open_quote_more(&mut self, id: String) {
        Self::expanded_mut(self).insert(format!("quote-more:{id}"));
    }
    fn user_menu(&self, p: &palette::Pal, _session: &str, id: &str, body: &str, _pending: bool) -> Option<El> {
        timeline::default_user_menu(self, p, id, body)
    }
    fn user_status(&self, _p: &palette::Pal, _id: &str) -> Option<El> { None }
    fn user_status_version(&self, _id: &str) -> u64 { 0 }

    fn inbox_for(&self, _session: &str) -> Option<&Inbox> {
        None
    }
    fn queued_compaction(&self, _session: &str) -> Option<&str> {
        None
    }
    fn pending_steer_label(&self, item: &InboxItem) -> String {
        item.text.clone()
    }
    fn turn_tail_extra(&self, _p: &palette::Pal, _session: &str, _lane: bool) -> Option<El> {
        None
    }
    fn message_footer(&self, _p: &palette::Pal, _info: &timeline::MessageFooterInfo<'_>) -> Vec<El> {
        Vec::new()
    }
    fn message_footer_version(&self) -> u64 {
        0
    }
    fn timeline_highlighted_row(&self, _session: &str) -> Option<&str> {
        None
    }

    fn timeline_detail(&self) -> detail::Detail {
        detail::Detail::default()
    }
    fn turn_diffs(&self) -> bool {
        false
    }
    fn full_codemode(&self, _session: &str) -> bool {
        false
    }
    fn flatten_code_mode(&self) -> bool {
        false
    }
    fn wrap_code_blocks(&self) -> bool {
        false
    }
    fn code_wrap_overrides(&self) -> Option<&std::collections::HashMap<String, bool>> {
        None
    }
    fn set_code_wrap_override(&mut self, _key: String, _override: Option<bool>) {}
    fn turn_diff(&self, _session: &str, _from: &str) -> turn_diff::State<'_> {
        turn_diff::State::Failed
    }
    fn retry_turn_diff(&mut self, _session: &str, _from: &str) {}
    fn timeline_frame(&self) -> Option<&'static str> {
        None
    }
    fn lane_align(&self) -> jump::Align {
        jump::Align::Start
    }
    fn content_width(&self) -> f32 {
        style::CONTENT_W
    }
}

pub fn timeline_area<S: TimelineHost>(s: &S, p: &palette::Pal, id: &str, t: Option<&Transcript>, pills: Vec<El>, header: Option<El>) -> El {
    style::set_content_w(s.content_width());
    let lane = jump::lane(!pills.is_empty());
    let top = if header.is_some() { style::HEADER_H } else { 0.0 };
    jump::over(s, p, id, timeline::timeline(s, p, id, t, lane, header), pills, top)
}

pub fn read_only<S: TimelineHost>(s: &S, p: &palette::Pal, id: &str, t: Option<&Transcript>) -> El {
    diagram::prepare(s);
    timeline_area(s, p, id, t, Vec::new(), None)
}

pub fn overlays<S: TimelineHost>(s: &S, p: &palette::Pal, cx: &mut Cx<S>) -> Vec<El> {
    let mut out = Vec::new();
    out.extend(images::viewer(s, p, cx));
    out.extend(diagram::view(s, p, cx));
    out.extend(tools::details_overlay(s, p, cx));
    out
}

pub(crate) fn plain_click(tx: &Tx) -> bool {
    let m = tx.mods();
    !(m.shift || m.alt || m.ctrl || m.cmd || m.logo)
}

pub fn poll<S: TimelineHost>(s: &mut S, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    changed |= turn_errors::poll(s, tx);
    changed |= working::sync(s, tx);
    changed |= disclosure::poll(s, now, tx);
    changed |= timeline::projection_poll(s, tx);
    changed |= line_reveal::poll(s, now, tx);
    changed |= copied::poll(s, now, tx);
    changed |= diagram::poll(s, now, tx);
    changed |= images::poll(s, now, tx);
    changed |= poll_math(s);
    changed
}

pub fn poll_math<S: TimelineHost>(s: &S) -> bool {
    s.math_client().is_some_and(rune_kit::math::Client::changed)
}

pub const KNOB_GROUPS: &[rune_knobs::Group] = &[
    knobs::TIMELINE_GROUP,
    disclosure::GROUP,
    knobs::WORKING,
    compaction::GROUP,
    copied::GROUP,
];