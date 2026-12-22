
#![forbid(unsafe_code)]

pub mod activity;
pub mod jobs;
pub mod reply;
pub mod shells;

use std::collections::HashSet;

use opencode_kit::model::{self, Message, Part, SessionInfo, ToolStatus, Transcript};
use rune::{Edge, Effect, El, KeyEvent, Reveal, SpringPair, Transition, Tx, col, row, text};
use rune_knobs::{Knob, Knobs};
use session_view::focus::FocusExt;
use session_view::inline::InlineSwap;
use session_view::odometer::odometer;
use session_view::palette::{Elevate as _, Pal};
use session_view::roll::SLIDE;
use session_view::style::{INSTANT, UI, UI_MED, activity_ring_sized};

pub use session_view::knobs::CAPSULE_RADIUS;
pub use session_view::subagent_card::{elapsed, run_time};
pub use shells::follow as shell_follow;
pub use shells::tail as shell_tail;
pub use shells::view as shells_view;
pub use shells::{JobListReply, Shell, Shells, StopTarget, SubagentJob, SubagentReply, SubagentRequest, apply_reply, execute_request};

pub const CAPSULE_FILL: Knob = Knob::new("Capsule fill", 0.0, 1.0, 1.0).about("How solid the subagent capsule fill is");
pub const CAPSULE_RING: Knob = Knob::new("Capsule ring", 0.0, 1.0, 1.0).about("Strength of the subagent capsule hairline");

pub const CHIP_H: f32 = session_view::jump::CHIP_H;

#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    pub session: String,
    pub agent: String,
    pub label: String,
    pub started: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubagentModel {
    pub provider: Option<String>,
    pub name: String,
    pub variant: Option<String>,
}

pub trait SubagentsHost: opencode_kernel::AppEnv + opencode_kernel::AppFeedback {
    fn shells(&self) -> &Shells;
    fn shells_mut(&mut self) -> &mut Shells;

    fn session_info(&self, id: &str) -> Option<&SessionInfo>;
    fn sessions(&self) -> &[SessionInfo];
    fn transcript(&self, id: &str) -> Option<&Transcript>;
    fn transcripts_version(&self) -> Option<u64> {
        None
    }
    fn transcript_changed_from(&self, _session: &str, _since: u64) -> Option<usize> {
        None
    }
    fn running_sessions(&self) -> &HashSet<String>;
    fn run_started(&self, child: &str, call: Option<i64>) -> i64 {
        let info = self.session_info(child);
        let created = info.map_or(0, |i| i.created);
        let idle = info.and_then(|i| i.idle).unwrap_or(0);
        created.max(idle).max(call.unwrap_or(0))
    }

    fn background_activity_enabled(&self) -> bool {
        true
    }
    fn composer_is_empty(&self) -> bool {
        false
    }
    fn shows_esc_keycap(&self) -> bool {
        true
    }
    fn subagent_model(&self, _id: &str) -> Option<SubagentModel> {
        None
    }
    fn is_shell_console_open(&self, call: &session_view::tools::Call<'_>) -> bool {
        let _ = call;
        false
    }

    fn knobs(&self) -> &Knobs;

    fn prefetch_session(&self, id: &str) {
        let _ = id;
    }
    fn open_subagent_session(&mut self, parent: &str, child: &str, title: &str, agent: &str, tx: &mut Tx);
    fn continue_subagent(&mut self, child: &str, tx: &mut Tx) {
        let _ = (child, tx);
    }
    fn navigate_to_session(&mut self, id: &str, tx: &mut Tx);
    fn on_activity_toggled(&mut self, open: bool) {
        let _ = open;
    }
    fn spawn_shell_request(&mut self, job: SubagentJob);

    fn server_scope(&self) -> &str {
        ""
    }

    fn activity_clock_sec(&self) -> i64 {
        self.now_ms().div_euclid(1000)
    }

    fn set_activity_clock_sec(&mut self, _second: i64) {}
}

pub fn ancestors<'a>(host: &'a dyn SubagentsHost, id: &'a str) -> impl Iterator<Item = &'a str> {
    std::iter::successors(Some(id), move |cur| host.session_info(cur)?.parent.as_deref()).take(33)
}

pub fn descends(host: &dyn SubagentsHost, id: &str, ancestor: &str) -> bool {
    ancestors(host, id).take(32).any(|cur| cur == ancestor)
}

pub fn subtree_running(host: &dyn SubagentsHost, id: &str) -> bool {
    host.running_sessions().iter().any(|r| descends(host, r, id))
}

pub fn run_clock(host: &dyn SubagentsHost) -> i64 {
    host.now_ms().div_euclid(1000) * 1000
}

pub(crate) fn panel_clock(host: &dyn SubagentsHost) -> i64 {
    host.activity_clock_sec() * 1000
}

pub fn running_subagents(host: &dyn SubagentsHost, id: &str) -> Vec<Running> {
    let mut below: Vec<&str> = host.running_sessions().iter().map(String::as_str).collect();
    below.extend(jobs::running(host).flat_map(|j| ancestors(host, j.owner()).take(32)));
    below.sort_unstable();
    below.dedup();
    below.retain(|r| *r != id && descends(host, r, id));
    if below.is_empty() {
        return Vec::new();
    }
    let mut calls: Vec<(&str, &str, &str, Option<i64>)> = Vec::new();
    for m in host.transcript(id).map_or(&[][..], |t| &t.messages[..]) {
        let Message::Assistant(a) = m else { continue };
        for p in &a.parts {
            if let Part::Tool { name, title, input, metadata, .. } = p
                && matches!(name.as_str(), "task" | "subagent")
                && let Some(child) = model::subagent_session(input, metadata)
            {
                let agent = input["agent"].as_str().or(input["subagent_type"].as_str()).unwrap_or("");
                calls.push((child, title, agent, model::tool_ran(metadata)));
            }
        }
    }
    let mut out: Vec<Running> = below
        .into_iter()
        .map(|r| {
            let info = host.session_info(r);
            let call = calls.iter().rev().find(|c| c.0 == r);
            let agent = call.map(|c| c.2).filter(|a| !a.is_empty()).or(info.map(|i| i.agent.as_str())).unwrap_or("");
            let label = call
                .map(|c| c.1.to_owned())
                .filter(|l| !l.is_empty())
                .or(info.map(|i| i.title.clone()))
                .unwrap_or_else(|| r.to_owned());
            let started = if info.is_some_and(|i| i.created > 0) { host.run_started(r, call.and_then(|c| c.3)) } else { 0 };
            Running { session: r.to_owned(), agent: agent.to_owned(), label, started }
        })
        .collect();
    out.sort_by(|a, b| (a.started, &a.session).cmp(&(b.started, &b.session)));
    out
}

pub fn stopped_subagents<'a>(host: &'a dyn SubagentsHost, id: &str) -> Vec<&'a SessionInfo> {
    let mut out: Vec<&SessionInfo> = Vec::new();
    for m in host.transcript(id).map_or(&[][..], |t| &t.messages[..]) {
        let Message::Assistant(a) = m else { continue };
        for p in &a.parts {
            let Part::Tool { name, status, input, metadata, .. } = p else { continue };
            if !matches!(name.as_str(), "task" | "subagent") {
                continue;
            }
            if !matches!(status, ToolStatus::Running | ToolStatus::Error) {
                continue;
            }
            let Some(child) = model::subagent_session(input, metadata) else { continue };
            if host.running_sessions().contains(child) {
                continue;
            }
            let Some(info) = host.session_info(child) else { continue };
            if out.iter().any(|x| x.id == info.id) {
                continue;
            }
            out.push(info);
        }
    }
    out
}

pub fn continue_stopped(host: &mut dyn SubagentsHost, id: &str, tx: &mut Tx) {
    let stopped: Vec<String> = stopped_subagents(host, id).into_iter().map(|i| i.id.clone()).collect();
    for child in stopped {
        host.continue_subagent(&child, tx);
    }
}

pub fn open_child(host: &mut dyn SubagentsHost, parent: &str, child: &str, title: &str, agent: &str, tx: &mut Tx) {
    shells::set_open(host, false);
    host.open_subagent_session(parent, child, title, agent, tx);
}

pub fn has_parent(host: &dyn SubagentsHost) -> bool {
    host.active_session_id().and_then(|id| host.session_info(id)).is_some_and(|s| s.parent.is_some())
}

pub fn open_parent(host: &mut dyn SubagentsHost, tx: &mut Tx) -> bool {
    let Some(id) = host.active_session_id() else { return false };
    let Some(parent) = host.session_info(id).and_then(|s| s.parent.clone()) else { return false };
    host.navigate_to_session(&parent, tx);
    true
}

pub fn child_of<'a>(host: &'a dyn SubagentsHost, parent: &str, named: Option<&'a str>, description: &str) -> Option<&'a str> {
    named.or_else(|| {
        host.sessions()
            .iter()
            .filter(|x| x.parent.as_deref() == Some(parent) && (description.is_empty() || x.title.starts_with(description)))
            .max_by_key(|x| x.created)
            .map(|x| x.id.as_str())
    })
}

pub fn toggle_activity(host: &mut dyn SubagentsHost, tx: &mut Tx) {
    let next = !host.shells().activity.is_open();
    shells::set_open(host, next);
    let open = host.shells().activity.is_open();
    host.on_activity_toggled(open);
    session_view::popover::motion::toggled(host.knobs(), tx, open);
}

pub fn has_capsule(host: &dyn SubagentsHost, id: &str) -> bool {
    let (subs, scr, sh) = counts(host, id);
    subs + scr + sh > 0
}

pub fn capsule<H: SubagentsHost + 'static>(host: &H, p: &Pal, id: &str) -> Option<El> {
    let (subs, scr, sh) = counts(host, id);
    if subs + scr + sh == 0 {
        return None;
    }
    Some(build_capsule_shell(host, p, id, subs, scr, sh).on_press_tx(|s: &mut H, tx: &mut Tx| toggle_activity(s, tx)))
}

pub fn counts(host: &dyn SubagentsHost, id: &str) -> (usize, usize, usize) {
    (
        running_subagents(host, id).len(),
        jobs::scripts(host, id).len(),
        shells::running_for(host, id).len() + usize::from(shells::held(host)),
    )
}

struct CapsuleStyle<'a> {
    p: &'a Pal,
    id: &'a str,
    seen: bool,
    reduced: bool,
}

fn capsule_group(st: &CapsuleStyle<'_>, key: &str, label: &str, n: usize, trailing_sep: Option<&str>, is_trailing: bool) -> El {
    let (p, id, seen, reduced) = (st.p, st.id, st.seen, st.reduced);
    let num_end = label.find(char::is_whitespace).unwrap_or(label.len());
    let num_str = &label[..num_end];
    let (count_el, noun_str) = if num_str.parse::<usize>().is_ok() {
        let num = if reduced {
            text(num_str.to_owned()).key("n").font(UI.features("'tnum' 1")).color(p.text)
        } else {
            odometer(format!("chip-{key}-{id}"), num_str.to_owned(), n as f64, UI, p.text)
        };
        (Some(num), &label[num_end..])
    } else {
        (None, label)
    };

    let mut grp = row().key(format!("chip-grp-{key}")).gap(0.0).center_y();
    if !reduced {
        grp = grp.animate_layout().animated_changes().motion(SLIDE);
    }
    if let Some(num) = count_el {
        grp = grp.child(num);
    }
    if !noun_str.is_empty() {
        grp = grp.child(
            InlineSwap::new(format!("chip-word-{key}-{id}"), noun_str, UI, p.text)
                .extend(true)
                .reduced(reduced)
                .build(),
        );
    }
    if let Some(sep) = trailing_sep {
        let mut sep_el = text(sep.to_owned()).key("sep").px(8.0).font(UI).color(p.faint);
        if seen {
            sep_el = if reduced {
                sep_el.transition(Transition::opacity())
            } else {
                sep_el.transition(
                    Transition::opacity()
                        .springs(SpringPair::new(SLIDE, SLIDE))
                        .hold_layout(),
                )
            };
        }
        grp = grp.child(sep_el);
    }
    if seen {
        if reduced {
            grp = grp.transition(Transition::opacity());
        } else {
            let fade = Effect { opacity: 0.0, ..Effect::IDENTITY };
            let wipe = Effect {
                reveal: Some(Reveal { edge: Edge::Leading, feather: 8.0 }),
                ..Effect::IDENTITY
            };
            let effect = if is_trailing { fade } else { wipe };
            grp = grp.transition(
                Transition { insertion: effect, removal: effect, ..Transition::identity() }
                    .springs(SpringPair::new(SLIDE, SLIDE))
                    .hold_layout(),
            );
        }
    }
    grp
}

fn build_capsule_shell(host: &dyn SubagentsHost, p: &Pal, id: &str, subs: usize, scr: usize, sh: usize) -> El {
    let reduced = host.reduced_motion();
    let seen = host.shells().capsule_seen(id);
    let summary = activity::summary(subs, scr, sh);
    let mut chip = chip(host, p, "activity-chip", summary.label, host.shells().activity.is_open())
        .pl(8.0)
        .gap(6.0)
        .child(activity_ring_sized(p, 16.0));
    if !reduced {
        chip = chip.animate_layout().animated_changes().motion(SLIDE);
    }
    let mut words = row().key("chip-summary").h(session_view::jump::chip_height()).gap(0.0).center_y().clip_soft(0.0);
    if !reduced {
        words = words.animate_layout().animated_changes().motion(SLIDE);
    }
    let active: Vec<(&str, &str, usize)> = [
        ("count", summary.subagents.as_str(), subs),
        ("scripts", summary.scripts.as_str(), scr),
        ("shells", summary.shells.as_str(), sh),
    ]
    .into_iter()
    .filter(|g| g.2 > 0)
    .collect();
    let style = CapsuleStyle { p, id, seen, reduced };
    let len = active.len();
    for (i, (key, label, n)) in active.into_iter().enumerate() {
        let sep = (i + 1 < len).then_some(summary.between.as_str());
        let is_trailing = i > 0 && i + 1 == len;
        words = words.child(capsule_group(&style, key, label, n, sep, is_trailing));
    }
    chip.child(words)
}

pub fn chip(host: &dyn SubagentsHost, p: &Pal, key: &str, label: String, open: bool) -> El {
    chip_with_knobs(host.knobs(), p, key, label, open)
}

pub fn chip_with_knobs(knobs: &Knobs, p: &Pal, key: &str, label: String, open: bool) -> El {
    let solid = knobs.get(&CAPSULE_FILL);
    let bg = match (open, p.dark) {
        (false, _) => session_view::composer::composer_fill(p),
        (true, false) => p.layer1,
        (true, true) => p.layer2,
    };
    let [far, near, ring, edge] = p.raised;
    let thin = |sh: rune::Shadow| rune::Shadow { color: sh.color.alpha(sh.color.a * solid), ..sh };
    let ring = rune::Shadow { color: p.border_muted.mix(ring.color, knobs.get(&CAPSULE_RING)), ..ring };
    let chip = row()
        .key(key)
        .role("button")
        .label(label)
        .expanded(open)
        .focus_default(p)
        .h(session_view::jump::chip_height())
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(knobs.get(&CAPSULE_RADIUS))
        .fill(bg.alpha(bg.a * solid))
        .box_shadow(thin(edge))
        .box_shadow(ring)
        .box_shadow(thin(near))
        .box_shadow(thin(far))
        .hover_motion(INSTANT, INSTANT);
    if open { chip } else { chip.hover(p.hover).press(p.pressed) }
}

pub fn panel<H: SubagentsHost + 'static>(host: &H, p: &Pal, id: &str) -> Option<El> {
    if !host.shells().activity.is_open() {
        return None;
    }
    if host.shells().activity.shown().is_some() {
        return shells_view::panel(host, p);
    }
    let layout = prepare_panel_layout(host, id)?;
    let clock = panel_clock(host);
    let mut list = col().key("activity-list").w_full().padding(PANEL_PAD);
    for it in &layout.items {
        let (parent, child, title, agent) = (id.to_owned(), it.session.clone(), it.label.clone(), it.agent.clone());
        let (visible, hover, stop_key) = (child.clone(), child.clone(), child.clone());
        let name = subagent_name(it);
        let ms = (it.started > 0).then(|| clock - it.started);
        let end_el = shells_view::end(host, p, &it.session, activity::Kind::Subagent, ms, layout.time_w);
        list = list.child(
            build_subagent_row_shell(p, it, name, layout.agent_w, end_el)
                .on_visible(move |s: &mut H, on, tx: &mut Tx| prefetch_on_visible(s, &visible, on, tx))
                .on_hover_change(move |s: &mut H, inside, tx: &mut Tx| prefetch_on_hover(s, &hover, inside, tx))
                .on_press_tx(move |s: &mut H, tx: &mut Tx| open_child_instant(s, &parent, &child, &title, &agent, tx))
                .on_key(move |s: &mut H, ev: &KeyEvent, tx: &mut Tx| shells_view::stop_on_delete(s, &stop_key, activity::Kind::Subagent, ev, tx)),
        );
    }
    for sc in &layout.scripts {
        list = list.child(shells_view::script_row(host, p, sc, layout.span, layout.time_w));
    }
    for sh in &layout.shell_items {
        list = list.child(shells_view::row_of(host, p, sh, layout.span, layout.time_w));
    }
    let rows = session_view::scroller::scroller("activity-scroll")
        .bar(session_view::scroller::Bar::MenuScroll)
        .build::<H>(p, col().w_full().h(layout.h).scroll_edge_fade(12.0).scroll_margin(PANEL_PAD).instant_changes(), list);
    Some(build_panel_frame(host.knobs(), p, layout.natural, layout.label, rows).on_press(|_: &mut H| {}))
}

struct PanelLayout {
    items: Vec<Running>,
    scripts: Vec<jobs::Script>,
    shell_items: Vec<Shell>,
    agent_w: f32,
    time_w: f32,
    span: f32,
    natural: f32,
    h: f32,
    label: String,
}

fn prepare_panel_layout(host: &dyn SubagentsHost, id: &str) -> Option<PanelLayout> {
    let items = running_subagents(host, id);
    let scripts = jobs::scripts(host, id);
    let shell_items: Vec<Shell> = shells::running_for(host, id).into_iter().cloned().collect();
    if items.is_empty() && scripts.is_empty() && shell_items.is_empty() {
        return None;
    }
    let clock = panel_clock(host);
    let time_at = |started: i64| if started > 0 { elapsed(clock - started) } else { String::new() };
    let width = |t: &str, style| rune::text::measure(t, &[], style, None).0;
    let agent_w = items.iter().map(|it| width(&subagent_name(it), UI_MED)).fold(0.0, f32::max);
    let times = items.iter().map(|it| it.started).chain(scripts.iter().map(|sc| sc.started)).chain(shell_items.iter().map(|sh| sh.started));
    let time_w = time_column(times.map(time_at), &width);
    let label_w = items.iter().map(|it| width(&it.label, UI)).fold(0.0, f32::max);
    let commands = scripts.iter().map(|sc| sc.label.as_str()).chain(shell_items.iter().map(|sh| sh.command.as_str()));
    let command_w = commands.map(|c| width(&shells_view::one_line(c), shells_view::COMMAND)).fold(0.0, f32::max);
    let span = (agent_w + 6.0 + label_w).max(command_w);
    let natural = 2.0 * (PANEL_PAD + 0.5 + 4.0) + 16.0 + 6.0 + span + 14.0 + time_w + if session_view::style::hover_none() { 46.0 } else { 0.0 };
    let n = items.len() + scripts.len() + shell_items.len();
    let h = (n as f32 * panel_row() + 2.0 * PANEL_PAD).min(PANEL_MAX_H);
    let label = activity::summary(items.len(), scripts.len(), shell_items.len()).label;
    Some(PanelLayout { items, scripts, shell_items, agent_w, time_w, span, natural, h, label })
}

fn subagent_name(it: &Running) -> String {
    if it.agent.is_empty() { opencode_i18n::t!("ui.tool.agent.default").to_owned() } else { model::capitalize(&it.agent) }
}

fn build_subagent_row_shell(p: &Pal, it: &Running, name: String, agent_w: f32, end_el: El) -> El {
    row()
        .key(format!("sub-{}", it.session))
        .role("menuitem")
        .label(format!("{name} {}", it.label))
        .w_full()
        .h(panel_row())
        .px(4.0)
        .gap(6.0)
        .center_y()
        .radius(4.0)
        .focus_default(p)
        .hover(p.hover)
        .hover_motion(INSTANT, INSTANT)
        .hover_group_focus()
        .child(activity_ring_sized(p, 16.0))
        .child(text(name).font(UI_MED).color(p.text).w(agent_w))
        .child(text(it.label.clone()).key("label").dir(rune::Direction::Auto).font(UI).color(p.muted).truncate_fade().grow(1.0).shrink().min_w(0.0))
        .child(end_el)
}

fn build_panel_frame(knobs: &Knobs, p: &Pal, natural: f32, label: String, rows: El) -> El {
    col()
        .key("activity-panel")
        .role("menu")
        .label(label)
        .above("activity-chip", 8.0)
        .w(natural.clamp(240.0, 360.0).ceil())
        .radius(10.0)
        .fill(p.layer1)
        .elevate(p.floating)
        .clip_soft(0.0)
        .transition(session_view::popover::motion::transition(knobs, rune::Side::Top, rune::Align::Start))
        .child(rows)
}

fn prefetch_on_visible(host: &mut dyn SubagentsHost, id: &str, on: bool, tx: &mut Tx) {
    tx.live_only();
    if on {
        host.prefetch_session(id);
    }
}

fn prefetch_on_hover(host: &mut dyn SubagentsHost, id: &str, inside: bool, tx: &mut Tx) {
    tx.live_only();
    if inside {
        host.prefetch_session(id);
    }
}

fn open_child_instant(host: &mut dyn SubagentsHost, parent: &str, child: &str, title: &str, agent: &str, tx: &mut Tx) {
    tx.instant();
    open_child(host, parent, child, title, agent, tx);
}

fn time_column(times: impl Iterator<Item = String>, width: &impl Fn(&str, rune::TextStyle) -> f32) -> f32 {
    let widest = |t: &str| width(&t.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect::<String>(), ELAPSED);
    times.map(|t| widest(&t)).fold(20.0, f32::max)
}

pub(crate) const PANEL_PAD: f32 = 4.0;
pub(crate) fn panel_row() -> f32 {
    if session_view::style::hover_none() { 44.0 } else { 28.0 }
}
const PANEL_MAX_H: f32 = 270.0;

pub(crate) const ELAPSED: rune::TextStyle = rune::TextStyle::new(11.0, 440.0).lh(16.0).features("\"tnum\"");