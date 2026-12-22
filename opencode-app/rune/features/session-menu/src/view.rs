
use opencode_i18n::t;
use opencode_ui::popup::{self, PopupHost};
use opencode_ui::widgets::{BODY, DialogSize, Fit, button, dialog_window, sized};
use rune::{Color, Cx, Direction, El, TextStyle, Tx, col, el, row, spacer, text};
use rune_kit::ButtonVariant;
use opencode_ui::palette::flat;
use opencode_ui::palette::{Elevate as _, Pal, kit};

use crate::host::SessionMenuHost;
use crate::{Line, Spot, Target};

pub const TITLE: TextStyle = TextStyle::new(15.0, 530.0).lh(20.0).tracking(-0.13);

const CARET_ROOM: f32 = 2.0;

fn field_shell(host: &dyn SessionMenuHost, p: &Pal, target: &Target, style: TextStyle) -> Option<El> {
    if !host.menus().renames(target) {
        return None;
    }
    let input = opencode_ui::style::field(&host.menus().edit, style)
        .key("rename")
        .spellcheck(host.spellcheck())
        .single_line()
        .dir(Direction::Auto)
        .truncate_fade()
        .h(style.line_px());
    let input = match target.spot {
        Spot::Tab => input.grow(1.0),
        _ => input.w(rune::text::measure(&host.menus().edit.display().0, &[], style, None).0 + CARET_ROOM),
    };
    Some(input.color(p.text).caret(p.text, p.selection).selection_style(p.field_selection))
}

fn submit_inline_rename(host: &mut dyn SessionMenuHost, tx: &mut Tx) {
    tx.instant();
    crate::finish_rename(host, true);
}

pub fn field<H: SessionMenuHost + 'static>(s: &H, p: &Pal, target: &Target, style: TextStyle) -> Option<El> {
    field_shell(s, p, target, style).map(|input| {
        input
            .on_edit(|s: &mut H| &mut s.menus_mut().edit)
            .on_input_key(|s: &mut H, ev, tx: &mut Tx| crate::key(s, ev, tx))
            .on_submit(|s: &mut H, tx: &mut Tx| submit_inline_rename(s, tx))
    })
}

pub fn confirm<H: SessionMenuHost + 'static>(s: &H, p: &Pal, cx: &Cx<H>) -> Vec<El> {
    let Some(asked) = s.menus().asked() else {
        return vec![];
    };
    let name = asked.title.clone();
    let k = kit(p);
    let cancel = button(t!("common.cancel"), ButtonVariant::Ghost)
        .on_press_tx(|s: &mut H, tx: &mut Tx| crate::cancel_delete(s, tx))
        .build(k)
        .key("delete-cancel")
        .autofocus();
    let delete = button(t!("session.delete.button"), ButtonVariant::Danger)
        .on_press_tx(|s: &mut H, tx: &mut Tx| crate::delete_session(s, tx))
        .build(k)
        .key("delete-confirm");
    let delete = if p.dark && p.theme == 0 { delete.fill(flat(Color::WHITE.alpha(0.06), p.layer1)) } else { delete };
    let card = col()
        .key("delete-card")
        .role("dialog")
        .label_static(t!("session.delete.title"))
        .radius(6.0)
        .fill(p.layer1)
        .elevate(p.overlay)
        .clip_soft(0.0)
        .modal_tx(true, |s: &mut H, tx: &mut Tx| crate::cancel_delete(s, tx))
        .child(
            col()
                .key("delete-header")
                .w_full()
                .padding(16.0)
                .gap(4.0)
                .child(text(t!("session.delete.title")).font(TITLE).color(p.text))
                .child(text(t!("session.delete.confirm", name = name)).font(BODY).color(p.muted).wrap().w_full()),
        )
        .child(row().key("delete-footer").w_full().padding(16.0).gap(8.0).child(spacer()).child(cancel).child(delete));
    let card = sized(card, DialogSize::Normal, Fit::Content, dialog_window(cx, s.zoom()));
    vec![
        el().key("delete-scrim").absolute(0.0, 0.0).w_full().h_full().fill(p.scrim),
        el().key("delete-modal").absolute(0.0, 0.0).w_full().h_full().center().child(card).raise(),
    ]
}

pub fn preview(host: &dyn SessionMenuHost, p: &Pal, key: &str, lines: &[Line], hot: Option<&str>) -> El {
    let lit = lines.iter().position(|l| matches!(l, Line::Item(i) if hot == Some(i.id)));
    host.popup_surface(p, &crate::menu(lines), lit).key(key.to_owned()).raise()
}

pub fn preview_for<H: PopupHost + 'static>(p: &Pal, key: &str, lines: &[Line], hot: Option<&str>) -> El {
    let lit = lines.iter().position(|l| matches!(l, Line::Item(i) if hot == Some(i.id)));
    popup::surface::<H>(p, &crate::menu(lines), lit).key(key.to_owned()).raise()
}