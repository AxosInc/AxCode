
use opencode_i18n::t;
use opencode_ui::widgets::{BODY, DialogSize, Fit, button, dialog_window, sized};
use rune::{Cx, El, Family, TextStyle, Tx, col, el, row, spacer, text};
use rune_kit::ButtonVariant;
use opencode_ui::palette::{Elevate as _, Pal, kit};

use crate::{FocusClaimEvent, TerminalSurfaceHost, ops};

pub const PASTE_OVERLAY_ID: &str = "dialog.terminal.paste";

const TITLE: TextStyle = TextStyle::new(15.0, 530.0).lh(20.0).tracking(-0.13);
const CODE: TextStyle = TextStyle::new(12.0, 400.0).lh(18.0).family(Family::Mono);
const SHOWN_LINES: usize = 8;
const SHOWN_CHARS: usize = 120;

#[derive(Debug, PartialEq, Eq)]
pub enum Paste {
    Send(String),
    Ask,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub ws: String,
    pub tab: String,
    pub text: String,
}

pub fn judge(text: &str, bracketed: bool) -> Paste {
    if text.contains("\x1b[201~") {
        return Paste::Ask;
    }
    if bracketed {
        return Paste::Send(text.to_owned());
    }
    let body = without_last_break(text);
    let runs = body.contains(['\n', '\r']) || body.chars().any(|c| c.is_control() && c != '\t');
    if runs { Paste::Ask } else { Paste::Send(body.to_owned()) }
}

pub fn without_last_break(text: &str) -> &str {
    text.strip_suffix("\r\n").or_else(|| text.strip_suffix(['\n', '\r'])).unwrap_or(text)
}

fn shown(text: &str) -> (Vec<String>, usize) {
    let lines: Vec<&str> = without_last_break(text).split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let picture = |c: char| match c {
        '\t' => ' ',
        c if (c as u32) < 0x20 => char::from_u32(0x2400 + c as u32).unwrap_or('?'),
        '\u{7f}' => '\u{2421}',
        c => c,
    };
    let shown = lines.iter().take(SHOWN_LINES).map(|l| {
        let mut s: String = l.chars().map(picture).take(SHOWN_CHARS).collect();
        if l.chars().count() > SHOWN_CHARS {
            s.push('…');
        }
        s
    });
    (shown.collect(), lines.len())
}

pub fn paste_into_terminal(host: &mut dyn TerminalSurfaceHost, ws: &str, tab: &str, text: String, tx: &mut Tx) {
    let now = host.clock();
    let Some(bracketed) = ops::terminal_tab_mut(host, ws, tab).map(|t| t.session.snapshot().bracketed_paste) else {
        return;
    };
    match judge(&text, bracketed) {
        Paste::Send(text) => {
            if let Some(t) = ops::terminal_tab_mut(host, ws, tab) {
                t.session.paste(text.clone());
                if let Some(st) = t.backend.fixture_stream() {
                    st.feed(text.as_bytes());
                }
            }
            host.terminal_mut().reset_blink(now);
        }
        Paste::Ask => {
            tx.instant();
            host.terminal_mut().pending_paste = Some(Pending { ws: ws.to_owned(), tab: tab.to_owned(), text });
            host.on_overlay_opened(PASTE_OVERLAY_ID, None);
        }
    }
}

pub fn answer_paste(host: &mut dyn TerminalSurfaceHost, send: bool, tx: &mut Tx) {
    tx.instant();
    let Some(p) = host.terminal_mut().pending_paste.take() else { return };
    host.on_overlay_closed(PASTE_OVERLAY_ID);
    if send && let Some(t) = ops::terminal_tab_mut(host, &p.ws, &p.tab) {
        t.session.paste(without_last_break(&p.text).to_owned());
    }
    drop(host.terminal_mut().focus_claim.step(FocusClaimEvent::Request));
}

pub fn dialog<H: TerminalSurfaceHost + 'static>(s: &H, p: &Pal, cx: &Cx<H>) -> Vec<El> {
    let Some(pending) = &s.terminal().pending_paste else { return Vec::new() };
    let win = dialog_window(cx, s.zoom());
    dialog_for::<H>(pending, p, win)
}

fn dialog_for<H: TerminalSurfaceHost + 'static>(pending: &Pending, p: &Pal, win: [f32; 2]) -> Vec<El> {
    let k = kit(p);
    let cancel = button(t!("common.cancel"), ButtonVariant::Ghost)
        .on_press_tx(|s: &mut H, tx: &mut Tx| answer_paste(s, false, tx))
        .build(k)
        .key("terminal-paste-cancel")
        .autofocus();
    let paste = button(t!("rune.terminal.paste.confirm"), ButtonVariant::Contrast)
        .on_press_tx(|s: &mut H, tx: &mut Tx| answer_paste(s, true, tx))
        .build(k)
        .key("terminal-paste-confirm");
    let card = build_card_shell(pending, p, cancel, paste)
        .modal_tx(true, |s: &mut H, tx: &mut Tx| answer_paste(s, false, tx));
    let card = sized(card, DialogSize::Normal, Fit::Content, win);
    vec![
        el().key("terminal-paste-scrim").absolute(0.0, 0.0).w_full().h_full().fill(p.scrim),
        el().key("terminal-paste-modal").absolute(0.0, 0.0).w_full().h_full().center().child(card).raise(),
    ]
}

fn build_card_shell(pending: &Pending, p: &Pal, cancel: El, paste: El) -> El {
    let (lines, count) = shown(&pending.text);
    let title = if count == 1 {
        t!("rune.terminal.paste.titleOne").to_owned()
    } else {
        t!("rune.terminal.paste.title", count = count.to_string())
    };
    let mut preview = col()
        .key("terminal-paste-preview")
        .w_full()
        .padding(8.0)
        .radius(4.0)
        .fill(p.layer2)
        .clip_soft(0.0);
    for (i, line) in lines.iter().enumerate() {
        preview = preview.child(text(line.clone()).key(format!("terminal-paste-line-{i}")).font(CODE).color(p.text).truncate());
    }
    if count > SHOWN_LINES {
        preview = preview.child(
            text(t!("rune.terminal.paste.more", count = (count - SHOWN_LINES).to_string()))
                .font(BODY)
                .color(p.muted),
        );
    }
    col()
        .key("terminal-paste-card")
        .role("alertdialog")
        .label(title.clone())
        .radius(6.0)
        .fill(p.layer1)
        .elevate(p.overlay)
        .clip_soft(0.0)
        .child(
            col()
                .key("terminal-paste-header")
                .w_full()
                .padding(16.0)
                .gap(8.0)
                .child(text(title).font(TITLE).color(p.text))
                .child(text(t!("rune.terminal.paste.description")).font(BODY).color(p.muted).wrap().w_full())
                .child(preview),
        )
        .child(row().key("terminal-paste-footer").w_full().padding(16.0).gap(8.0).child(spacer()).child(cancel).child(paste))
}