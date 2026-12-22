
use opencode_ui::palette::{Pal, kit};
use opencode_ui::popup::PopupHost;
use rune::{Color, Direction, El, Shadow, TextStyle, Tx, col, row, rule, text};
use rune_kit::Switch;

use crate::host::SettingsHost;
use crate::shell;
const SECTION: TextStyle = TextStyle::new(13.0, 530.0).lh(16.0);
const BODY: TextStyle = TextStyle::new(13.0, 440.0).lh(20.0);
const ROW_TITLE: TextStyle = TextStyle::new(13.0, 530.0).lh(16.0).tracking(-0.04);

pub fn page<H: SettingsHost + PopupHost + 'static>(s: &H, p: &Pal, size: (f32, f32)) -> El {
    shell::view(s, p, size)
}

pub fn section(p: &Pal, title: &str, list: El) -> El {
    col().w_full().gap(16.0).child(text(title.to_owned()).font(SECTION).color(p.text)).child(list)
}

pub fn settings_card<'a, K: AsRef<str>, D: AsRef<str>>(p: &Pal, key: &str, items: impl IntoIterator<Item = (K, &'a str, D, El)>) -> El {
    list(p, key, items.into_iter().map(|(k, title, description, control)| setting(p, k.as_ref(), title, description.as_ref(), control)).collect())
}

pub fn list(p: &Pal, key: &str, rows: Vec<El>) -> El {
    let n = rows.len();
    rows.into_iter().enumerate().fold(
        col().key(key.to_owned()).w_full().px(20.0).radius(8.0).fill(p.layer1).box_shadow(Pal::ring_in(p.border_muted)),
        |l, (i, r)| l.child(r).children((i + 1 < n).then(|| rule(0.5, p.border))),
    )
}

pub fn setting(p: &Pal, key: &str, title: &str, description: &str, control: El) -> El {
    setting_at(p, key, title, description, control, true)
}

pub fn setting_at(p: &Pal, key: &str, title: &str, description: &str, control: El, centred: bool) -> El {
    let about = (!description.is_empty()).then(|| text(description.to_owned()).key(format!("setting-{key}-about")).font(BODY).color(p.muted).wrap());
    setting_row(p, key, title, about, control, centred)
}

thread_local! {
    static ROWS_WRAP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static COMPACT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn note_panel_width(width: f32, sm: bool) {
    ROWS_WRAP.set((width > 0.0 && width <= 520.0) || !sm);
    COMPACT.set(width > 0.0);
}

pub fn rows_wrap() -> bool {
    ROWS_WRAP.get()
}

pub fn compact() -> bool {
    COMPACT.get()
}

pub fn setting_with(p: &Pal, key: &str, title: &str, about: El, control: El, centred: bool) -> El {
    setting_row(p, key, title, Some(about), control, centred)
}

fn setting_row(p: &Pal, key: &str, title: &str, about: Option<El>, control: El, centred: bool) -> El {
    let copy = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(8.0)
        .child(text(title.to_owned()).key("title").font(ROW_TITLE).color(p.text).wrap())
        .children(about.map(|a| a.key("about").my(-3.5)));
    if ROWS_WRAP.get() {
        return col()
            .key(format!("setting-{key}"))
            .w_full()
            .gap(16.0)
            .py(20.0)
            .child(copy.w_full())
            .child(row().key("control").w_full().justify_end().child(control));
    }
    let r = row().key(format!("setting-{key}")).w_full().gap(16.0).py(20.0);
    let r = if centred { r.center_y() } else { r.items_start() };
    r.child(copy).child(row().key("control").justify_end().child(control))
}

pub fn about(p: &Pal, words: &str) -> El {
    text(words.to_owned()).font(BODY).color(p.muted)
}

pub fn link<H: SettingsHost + 'static>(p: &Pal, key: &str, words: &str, url: &'static str) -> El {
    text(words.to_owned())
        .key(key.to_owned())
        .font(BODY)
        .color(p.accent)
        .link(rune::Link::new(0..words.len(), url).role("link").label(words.to_owned()).hover(rune::LinkPaint::new().color(p.accent_hover)))
        .on_link(|s: &mut H, href: &str, tx: &mut Tx| open_external(s, href, tx))
}

pub(crate) fn open_external(host: &mut dyn SettingsHost, url: &str, tx: &mut Tx) {
    host.open_external(url, tx);
}

pub fn switch(p: &Pal, key: &str, on: bool) -> El {
    Switch::new(on).web().build(kit(p)).key(key.to_owned()).padding(4.0).labelled_by("title").described_by("about")
}

pub(crate) fn neutral_lift(p: &Pal) -> [Shadow; 4] {
    let (y, blur) = if p.dark { (1.0, 2.0) } else { (1.0, 1.5) };
    let top = if p.dark { Shadow { y: -0.5, color: Color::WHITE.alpha(0.1), ..Shadow::default() } } else { Shadow::default() };
    [Shadow { y, blur, color: p.q.neutral_shadow, ..Shadow::default() }, Pal::ring_out(p.q.neutral_ring), top, Shadow::default()]
}

pub(crate) fn input_lift(p: &Pal) -> [Shadow; 4] {
    if !p.dark {
        return neutral_lift(p);
    }
    [
        Shadow::default(),
        Pal::ring_out(Color::WHITE.alpha(0x29 as f32 / 255.0)),
        Shadow { y: -0.5, color: Color::WHITE.alpha(0x0f as f32 / 255.0), ..Shadow::default() },
        Shadow::default(),
    ]
}

pub(crate) fn ui_direction() -> Direction {
    match opencode_i18n::direction() {
        opencode_i18n::Direction::Ltr => Direction::Ltr,
        opencode_i18n::Direction::Rtl => Direction::Rtl,
    }
}