use super::*;

pub(crate) fn draft_page(s: &App, p: &Pal, width: f32) -> El {
    if let Route::Draft(id) = &*s.route
        && let Some(tab) = s.tab(id)
        && let Some(cover) = super::server_unavailable::cover(&tab.server)
    {
        return col().key("draft").grow(1.0).w_full().child(super::server_unavailable::panel(p, cover, &tab.server, Some(id)));
    }
    let above_h = rune::memo::layout_with("draft", |r| r[3]).map(|h| (0.25375 * h - 48.0).max(0.0));
    let egg = s.kernel.slots.untracked(&crate::egg::EGG).live.is_some();
    let composer = crate::egg::view::composer_part(s, composer(s, p).max_w(880.0));
    let composer = if egg { composer.paint_order(1) } else { composer };
    let tray = crate::egg::view::composer_part(s, super::draft_location::location(s, p, width));
    let wrap = col().key("draft-composer").w_full().mt(32.0).gap(4.0).child(composer).child(tray).children(crate::egg::view::front(s));
    let after = crate::plugin_host::draft_composer_after_slots(s, p);
    let content = col()
        .key("draft-content")
        .w_full()
        .max_w(880.0)
        .child(crate::egg::view::wordmark(s, p, width, above_h.map(|a| 48.0 + a), p.dark))
        .child(crate::egg::view::composer_wrap(s, wrap))
        .children((!after.is_empty()).then(|| col().key("plugin-draft-composer-after").w_full().mt(12.0).gap(8.0).children(after)));
    let above = match above_h {
        Some(h) => el().key("above").h(h).shrink(),
        None => el().key("above").grow(0.3),
    };
    col()
        .key("draft")
        .grow(1.0)
        .w_full()
        .children(crate::egg::view::under(s).into_iter().flatten())
        .child(row().key("header").h(48.0).pl(14.0).center_y().window_drag().child(collapsed_slot(s)))
        .child(above)
        .child(col().key("draft-column").w_full().px(24.0).center().child(content))
        .child(el().key("below").grow(0.7))
        .children(s.diag.debug.then(|| status_bar(s, p, None)))
        .children(super::home::tip::new_session(s, p))
        .children(crate::egg::view::over(s, p))
}