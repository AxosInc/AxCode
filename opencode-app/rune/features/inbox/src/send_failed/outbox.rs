
use std::time::Duration;

use opencode_kit::client::Write;
use opencode_kit::model::{Delivery, InboxItem, Message, Transcript};
use opencode_ui::prompt_history::Entry;

pub(super) use super::machine::Operation;
use super::store::{self, Forward, Mail, Store};
use super::{AfterCheck, Event, Log, Phase, Retry, SendFailedHost, Sent, State, machine};

impl Log {
    pub fn absorb(&mut self, from: Log) {
        for s in from.sent {
            if !self.sent.iter().any(|x| x.id == s.id) {
                self.sent.push(s);
            }
        }
        self.sent.sort_by_key(|s| s.seq);
        if self.store == Store::Memory {
            self.store = from.store;
        }
    }
}

pub fn open_outbox(host: &mut dyn SendFailedHost) {
    if !host.live_allow_send() {
        return;
    }
    let Some(server) = host.live_server() else { return };
    let base = server.base;
    *host.unsent_mut() = Log::default();
    if !host.persists() {
        return;
    }
    let waker = host.waker();
    let window = host.window_id().to_owned();
    store::listen(&base, waker);
    host.with_storage(store::read_op(&base, &window));
    host.unsent_mut().store = Store::Reading { server: base };
}

pub fn listen_outbox(host: &dyn SendFailedHost) {
    if let Some(server) = host.unsent().store.server() {
        store::listen(server, host.waker());
    }
}

pub(super) fn take_mail(host: &mut dyn SendFailedHost) -> bool {
    let Some(server) = host.unsent().store.server().map(str::to_owned) else { return false };
    store::listen(&server, host.waker());
    let mail = store::take(&server);
    let changed = !mail.is_empty();
    for m in mail {
        match m {
            Mail::Read(rows) => stored_prompts(host, &server, rows),
            Mail::NotSaved { id, handoff } => {
                if let Some(s) = host.unsent_mut().sent.iter_mut().find(|s| s.id == id) {
                    s.row = store::Row::None;
                }
                super::step_send(host, &id, Event::NotSaved { handoff });
            }
            Mail::NotSent { id, handoff } => {
                super::step_send(host, &id, Event::NotSent { why: "waiting for connection", handoff });
            }
        }
    }
    changed
}

fn stored_prompts(host: &mut dyn SendFailedHost, server: &str, rows: Result<Vec<Sent>, String>) {
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            eprintln!("opencode-rune: outbox not readable, kept in memory: {e}");
            host.unsent_mut().store = Store::Memory;
            return;
        }
    };
    {
        let unsent = host.unsent_mut();
        if !matches!(unsent.store, Store::Reading { .. }) && unsent.store != (Store::Open { server: server.to_owned() }) {
            return;
        }
        unsent.store = Store::Open { server: server.to_owned() };
        for mut s in rows {
            if unsent.sent.iter().any(|x| x.id == s.id) {
                continue;
            }
            machine::step(&mut s, Event::Reopened);
            unsent.note(s);
        }
        unsent.sent.sort_by_key(|s| s.seq);
    }
    show_outbox(host);
    pump_outbox(host);
}

pub fn show_outbox(host: &mut dyn SendFailedHost) {
    let pending: Vec<Sent> = host
        .unsent()
        .sent
        .iter()
        .filter(|s| s.journaled && s.phase != Phase::Accepted)
        .cloned()
        .collect();
    for s in &pending {
        let already_in_inbox = host.inboxes().get(&s.session).is_some_and(|i| i.items.iter().any(|i| i.id == s.id));
        if already_in_inbox {
            continue;
        }
        let has_steering = host.inboxes().get(&s.session).is_some_and(|i| i.steering().next().is_some());
        if s.inbox && has_steering {
            let delivery = s.prompt.as_ref().and_then(|p| p.delivery).unwrap_or(Delivery::Steer);
            let item = InboxItem { id: s.id.clone(), text: s.draft.text.clone(), files: s.files.clone(), delivery };
            let later_pos = (delivery == Delivery::Queue)
                .then(|| {
                    host.inboxes().get(&s.session).and_then(|inbox| {
                        inbox.items.iter().position(|other| {
                            other.delivery == Delivery::Queue
                                && pending.iter().any(|p| p.session == s.session && p.id == other.id && p.seq > s.seq)
                        })
                    })
                })
                .flatten();
            let inbox = host.inboxes_mut().entry(s.session.clone()).or_default();
            match later_pos {
                Some(at) => inbox.items.insert(at, item),
                None => inbox.upsert(item),
            }
            continue;
        }
        let t = host
            .transcripts_mut()
            .entry(s.session.clone())
            .or_insert_with(|| Transcript { session: s.session.clone(), messages: vec![] });
        if !t.messages.iter().any(|m| m.id() == s.id) {
            let msg = Message::User { id: s.id.clone(), text: s.draft.text.clone() };
            let later_pos = t
                .messages
                .iter()
                .position(|m| pending.iter().any(|p| p.session == s.session && p.id == m.id() && p.seq > s.seq));
            match later_pos {
                Some(at) => t.messages.insert(at, msg),
                None => t.messages.push(msg),
            }
            opencode_kit::model::set_user_files(&s.id, s.files.clone());
            if let Some(p) = &s.prompt {
                opencode_kit::model::set_user_comments(&s.id, p.comments.clone());
            }
        }
    }
}

pub fn enqueue_prepared(host: &mut dyn SendFailedHost, sent: Sent, write: Write) -> bool {
    enqueue_prompt_as(host, sent, write, true, false)
}

pub fn release_prepared(host: &mut dyn SendFailedHost, id: &str, directory: Option<String>) {
    if let Some(dir) = directory
        && let Some(s) = host.unsent_mut().sent.iter_mut().find(|s| s.id == id)
    {
        s.operation = Operation::Start(dir);
    }
    super::step_send(host, id, Event::Prepared);
    pump_outbox(host);
}

pub fn enqueue_prompt(host: &mut dyn SendFailedHost, sent: Sent, write: Write) -> bool {
    enqueue_prompt_as(host, sent, write, false, false)
}

pub fn enqueue_prompt_first(host: &mut dyn SendFailedHost, sent: Sent, write: Write) -> bool {
    enqueue_prompt_as(host, sent, write, false, true)
}

fn seq_before_queued(sent: &mut [Sent], session: &str, exclude: Option<&str>) -> (i64, Vec<String>) {
    let pos = sent.iter().position(|s| {
        exclude != Some(s.id.as_str())
            && s.journaled
            && s.session == session
            && s.inbox
            && !matches!(s.phase, Phase::Accepted | Phase::Failed { .. } | Phase::Preparing)
            && s.prompt.as_ref().and_then(|p| p.delivery) == Some(Delivery::Queue)
    });
    let Some(at) = pos else {
        return (store::next_seq(), Vec::new());
    };
    let next_seq = sent[at].seq;
    let prev_seq = at.checked_sub(1).map(|i| sent[i].seq);
    match prev_seq {
        None => (next_seq.saturating_sub(1024), Vec::new()),
        Some(prev) if next_seq - prev > 1 => (prev + (next_seq - prev) / 2, Vec::new()),
        Some(prev) => {
            let mut bumped = Vec::new();
            for s in &mut sent[at..] {
                s.seq = s.seq.saturating_add(1024);
                s.row = store::Row::None;
                bumped.push(s.id.clone());
            }
            (prev.saturating_add(512), bumped)
        }
    }
}

fn persist_ids(host: &mut dyn SendFailedHost, ids: Vec<String>) {
    for id in ids {
        if let Some(op) = host.unsent_mut().persist_op(&id, None) {
            host.with_storage(op);
        }
    }
}

fn enqueue_prompt_as(host: &mut dyn SendFailedHost, mut sent: Sent, write: Write, preparing: bool, first: bool) -> bool {
    sent.operation = match write {
        Write::Send { .. } => Operation::Send,
        Write::StartAs { directory, .. } => Operation::Start(directory),
        Write::StartInNewWorktree { project, from, branch, .. } => Operation::Worktree { project, from, branch },
        Write::SendFromRevert { .. } => Operation::Revert,
        _ => return false,
    };
    if first {
        sent.operation = sent.operation.into_first();
    }
    sent.journaled = true;
    let (seq, bumped) = if first {
        seq_before_queued(&mut host.unsent_mut().sent, &sent.session, None)
    } else {
        (store::next_seq(), Vec::new())
    };
    sent.seq = seq;
    let updated_after: Vec<String> = if first {
        let mut ids = Vec::new();
        for other in &mut host.unsent_mut().sent {
            if other.journaled
                && other.session == sent.session
                && other.seq > seq
                && !matches!(other.phase, Phase::Accepted | Phase::Failed { .. })
                && let Some(after) = other.operation.first_after_mut()
                && !after.contains(&sent.id)
            {
                after.push(sent.id.clone());
                ids.push(other.id.clone());
            }
        }
        ids
    } else {
        Vec::new()
    };
    persist_ids(host, bumped);
    persist_ids(host, updated_after);
    if host.is_session_here(&sent.session)
        && !host.composer().text.is_empty()
        && Entry::of(host.composer()) == sent.draft
        && host.unsent().store != Store::Memory
        && let Some(key) = host.active_draft_document()
    {
        let rev = host.hand_off_draft_doc(&key);
        sent.left_draft = super::LeftDraft::Pending { key, rev };
    }
    let offline = host.is_reconnect_down() || host.live_writer().is_none();
    sent.phase = if preparing {
        Phase::Preparing
    } else {
        Phase::Waiting { why: if offline { "waiting for connection".into() } else { String::new() } }
    };
    let (id, session) = (sent.id.clone(), sent.session.clone());
    host.unsent_mut().note(sent);
    opencode_platform::telemetry::send_receipt(&session, &id, "saved", 0);
    pump_outbox(host);
    if host.unsent().state(&id) == Some(State::Waiting)
        && let Some(op) = host.unsent_mut().persist_op(&id, None)
    {
        host.with_storage(op);
    }
    true
}

pub fn remap_first_after(host: &mut dyn SendFailedHost, session: &str, moved: &[(String, String)]) {
    if moved.is_empty() {
        return;
    }
    let mut updated = Vec::new();
    for s in &mut host.unsent_mut().sent {
        if !s.journaled || s.session != session || matches!(s.phase, Phase::Accepted | Phase::Failed { .. }) {
            continue;
        }
        let Some(after) = s.operation.first_after_mut() else { continue };
        let mut changed = false;
        for anchor in after.iter_mut() {
            if let Some((_, next)) = moved.iter().find(|(old, _)| old == anchor) {
                anchor.clone_from(next);
                changed = true;
            }
        }
        if changed {
            updated.push(s.id.clone());
        }
    }
    persist_ids(host, updated);
}

pub fn steer_waiting_outbox(host: &mut dyn SendFailedHost, session: &str, id: &str) -> bool {
    let Some(at) = host
        .unsent()
        .sent
        .iter()
        .position(|s| s.id == id && s.session == session && s.journaled && matches!(s.phase, Phase::Waiting { .. }))
    else {
        return false;
    };
    let (target_seq, mut bumped) = seq_before_queued(&mut host.unsent_mut().sent, session, Some(id));
    bumped.retain(|b| b != id);
    {
        let unsent = host.unsent_mut();
        let s = &mut unsent.sent[at];
        if let Some(p) = &mut s.prompt {
            p.delivery = Some(Delivery::Steer);
        }
        s.operation = std::mem::take(&mut s.operation).into_plain();
        if s.seq > target_seq {
            s.seq = target_seq;
        }
        s.row = store::Row::None;
        unsent.sent.sort_by_key(|x| x.seq);
    }
    persist_ids(host, bumped);
    persist_ids(host, vec![id.to_owned()]);
    if let Some(inbox) = host.inboxes_mut().get_mut(session) {
        inbox.set_delivery(id, Delivery::Steer);
    }
    pump_outbox(host);
    true
}

pub(super) fn defer_outbox(host: &mut dyn SendFailedHost) {
    let now = host.clock();
    let unsent = host.unsent_mut();
    let attempts = match unsent.retry {
        Retry::Ready => 0,
        Retry::Backoff { attempts, .. } => attempts,
    };
    let delay = (0.25 * 2_f64.powi(attempts.min(5) as i32)).min(5.0);
    unsent.retry = Retry::Backoff { attempts: attempts + 1, until: now + delay };
}

pub fn tick_outbox(host: &mut dyn SendFailedHost, tx: &mut rune::Tx) -> bool {
    let now = host.clock();
    let (mut changed, slow_at) = if host.unsent_untracked().slow_writes(now) {
        host.unsent_mut().tell_slow(now)
    } else {
        host.unsent_untracked().slow_next()
    };
    if let Some(at) = slow_at {
        tx.wake_at(at);
    }
    if !host.unsent().waiting_for_link() {
        return changed;
    }
    let due = match host.unsent().retry {
        Retry::Ready => now,
        Retry::Backoff { until, .. } => until,
    };
    if now >= due {
        changed |= pump_outbox(host);
        defer_outbox(host);
    }
    let next = match host.unsent().retry {
        Retry::Ready => host.clock(),
        Retry::Backoff { until, .. } => until,
    };
    tx.wake_after(Duration::from_secs_f64((next - host.clock()).max(0.01)));
    changed
}

pub fn pump_outbox(host: &mut dyn SendFailedHost) -> bool {
    if host.is_reconnect_down() || matches!(host.unsent().store, Store::Reading { .. }) || !host.live_allow_send() {
        return false;
    }
    let Some(writer) = host.live_writer() else { return false };
    super::check_sends_if_idle(host);
    let sent = &host.unsent().sent;
    let mut blocked: std::collections::HashSet<&str> = sent.iter()
        .filter(|s| s.journaled && matches!(s.phase, Phase::Sending { .. } | Phase::Unconfirmed { .. }))
        .map(|s| s.session.as_str()).collect();
    let ready: Vec<_> = sent.iter().filter(|s| {
        s.journaled && matches!(s.phase, Phase::Waiting { .. })
            && !host.is_queue_busy(&s.session) && blocked.insert(&s.session)
    }).filter_map(|s| s.prompt.clone().map(|prompt| (s.id.clone(), s.session.clone(), prompt, s.operation.clone()))).collect();
    let changed = !ready.is_empty();
    for (id, session, prompt, operation) in ready {
        let by = host.peer_token();
        let now = host.clock();
        super::step_send(host, &id, Event::Send { by, now });
        let Some(Phase::Sending { handoff, .. }) = host.unsent().get(&id).map(|s| s.phase.clone()) else { continue };
        let write = operation.write(session, prompt);
        if host.unsent().store == Store::Memory {
            if writer.send(write).is_err() {
                super::step_send(host, &id, Event::NotSent { why: "waiting for connection", handoff });
            }
            continue;
        }
        match hand_over(&writer, write, handoff) {
            Some(forward) => {
                if let Some(op) = host.unsent_mut().persist_op(&id, Some(forward)) {
                    host.with_storage(op);
                }
            }
            None => {
                super::step_send(host, &id, Event::NotSent { why: "waiting for connection", handoff });
            }
        }
    }
    changed
}

pub fn restore_draft(host: &mut dyn SendFailedHost, sent: Sent) {
    host.retain_echoes_without(&sent.id);
    host.remove_prompt_history(&sent.draft);
    if host.composer().text.is_empty() && !host.composer_has_attachments() && !host.composer_has_quotes() {
        let caret = sent.draft.text.len();
        sent.draft.put(host.composer_mut(), caret);
        for f in sent.files {
            host.add_composer_file(f);
        }
        for p in sent.paths {
            host.add_composer_path(p);
        }
        if let Some(prompt) = sent.prompt {
            for quote in prompt.comments {
                host.push_composer_quote(quote);
            }
        }
    }
}

pub(super) fn restore_rejection(host: &mut dyn SendFailedHost, id: &str) {
    let Some(s) = host.unsent().get(id).cloned() else { return };
    if !host.is_session_here(&s.session) {
        host.remove_prompt_history(&s.draft);
        let quotes = s.prompt.map(|p| p.comments).unwrap_or_default();
        host.restore_inactive_draft(&s.session, s.draft, s.files, s.paths, quotes);
        return;
    }
    if host.composer().text.is_empty() && !host.composer_has_attachments() && !host.composer_has_quotes() {
        for entry in host.unsent_mut().sent.iter_mut().filter(|entry| entry.session == s.session && entry.id != id) {
            if let Phase::Failed { restored, .. } = &mut entry.phase {
                *restored = false;
            }
        }
        super::step_send(host, id, Event::Restored);
    }
    restore_draft(host, s);
}

fn matches_restored(host: &dyn SendFailedHost, s: &Sent) -> bool {
    host.is_session_here(&s.session)
        && Entry::of(host.composer()) == s.draft
        && host.composer_files() == s.files.as_slice()
        && host.composer_paths() == s.paths.as_slice()
        && !host.composer_has_context_or_uploads()
        && s.prompt.as_ref().is_some_and(|p| p.comments == host.composer_quotes())
}

pub fn retry_restored(host: &mut dyn SendFailedHost) -> bool {
    let picked = host.picked_choice();
    let Some(id) = host
        .unsent()
        .sent
        .iter()
        .rev()
        .find(|s| {
            matches!(s.phase, Phase::Failed { restored: true, .. })
                && matches_restored(host, s)
                && s.prompt.as_ref().is_some_and(|p| (p.agent.clone(), p.model.clone()) == picked)
        })
        .map(|s| s.id.clone())
    else {
        return false;
    };
    outbox_action(host, &id, "outbox-retry");
    true
}

pub(super) fn run_outbox_action(host: &mut dyn SendFailedHost, id: &str, action: AfterCheck) {
    let elsewhere = host.unsent().get(id).is_some_and(|s| !host.is_session_here(&s.session));
    if action == AfterCheck::Edit && elsewhere {
        super::step_send(host, id, Event::Parked);
        return;
    }
    remove_from_outbox(host, id, action);
}

pub fn outbox_action(host: &mut dyn SendFailedHost, id: &str, action: &str) {
    let Some(s) = host.unsent().get(id).filter(|s| s.journaled).cloned() else {
        return;
    };
    if action == "outbox-retry" {
        if s.state() == State::Failed {
            super::step_send(host, id, Event::Retry);
            if matches!(s.phase, Phase::Failed { restored: true, .. }) && matches_restored(host, &s) {
                host.composer_mut().clear();
                host.clear_composer_attachments_and_quotes();
            }
        }
        if let Retry::Backoff { attempts, .. } = host.unsent().retry {
            host.unsent_mut().retry = Retry::Backoff { attempts, until: 0.0 };
        }
        pump_outbox(host);
        return;
    }
    let act = if action == "outbox-edit" { AfterCheck::Edit } else { AfterCheck::Delete };
    if act == AfterCheck::Edit && matches!(s.phase, Phase::Waiting { .. } | Phase::Failed { .. }) && !host.is_session_here(&s.session) {
        return;
    }
    super::step_send(host, id, Event::Act(act));
}

fn remove_from_outbox(host: &mut dyn SendFailedHost, id: &str, action: AfterCheck) {
    let (s, delete_op) = {
        let unsent = host.unsent_mut();
        let Some(at) = unsent.sent.iter().position(|s| s.id == id) else { return };
        let mut s = unsent.sent.remove(at);
        let op = unsent.forget_op(&mut s);
        (s, op)
    };
    if let Some(op) = delete_op {
        host.with_storage(op);
    }
    if let Some(t) = host.transcripts_mut().get_mut(&s.session) {
        t.messages.retain(|m| m.id() != id);
    }
    if let Some(i) = host.inboxes_mut().get_mut(&s.session) {
        i.remove(id);
    }
    host.retain_echoes_without(id);
    if action != AfterCheck::Edit {
        return;
    }
    let mut draft = Entry::of(host.composer());
    if draft.text != s.draft.text {
        if !draft.text.is_empty() {
            draft.text.push_str("\n\n");
        }
        let offset = draft.text.len();
        draft.text.push_str(&s.draft.text);
        draft.pills.extend(s.draft.pills.into_iter().map(|(r, p)| (r.start + offset..r.end + offset, p)));
    }
    let caret = draft.text.len();
    draft.put(host.composer_mut(), caret);
    for f in s.files {
        host.add_composer_file(f);
    }
    for p in s.paths {
        host.add_composer_path(p);
    }
    if let Some(prompt) = s.prompt {
        for quote in prompt.comments {
            if !host.composer_quotes().contains(&quote) {
                host.push_composer_quote(quote);
            }
        }
    }
    if !opencode_ui::style::touch_controls() {
        host.composer_mut().focused = true;
    }
}

fn hand_over(writer: &std::sync::mpsc::Sender<Write>, write: Write, handoff: u32) -> Option<Forward> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (gate, held) = std::sync::mpsc::sync_channel(1);
        writer.send(Write::Gated { gate: held, write: Box::new(write) }).ok()?;
        Some(Forward::Gate { gate, handoff })
    }
    #[cfg(target_arch = "wasm32")]
    Some(Forward::After { writer: writer.clone(), write: Box::new(write), handoff })
}