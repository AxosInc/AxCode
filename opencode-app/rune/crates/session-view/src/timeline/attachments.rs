
use std::borrow::Cow;
use std::path::Path;

use opencode_kit::model::{self, Attachment, Message, Part};
use rune::{El, FileDialogOptions, SurfaceFit, Tx, col, el, icon, row};

use crate::TimelineHost;
use crate::composer::attachments::{card, type_label};
use crate::images::{Fetched, OUTLINE_PHOTO, Strip, opens};
use crate::palette::Pal;
use crate::style::BUBBLE_MAX;

const THUMB: (f32, f32) = (132.0, 88.0);

pub fn any(id: &str) -> bool {
    !model::user_files(id).is_empty() || !opencode_kit::mention::user_path_attachments(id).is_empty()
}

pub fn view<S: TimelineHost>(s: &S, p: &Pal, id: &str) -> Option<El> {
    let files = model::user_files(id);
    let refs = opencode_kit::mention::user_path_attachments(id);
    if files.is_empty() && refs.is_empty() {
        return None;
    }
    let mut items = row().key("attachments").w_frac(0.82).max_w(BUBBLE_MAX).gap(8.0).flex_wrap().justify_end().items_start();
    for (i, r) in refs.iter().enumerate() {
        items = items.child(card(p, &r.name, type_label(&r.name)).key(format!("ref-{i}")).help(r.path.clone()));
    }
    for (i, f) in files.iter().enumerate() {
        items = items.child(if f.is_image() { thumb(s, p, id, &files, i) } else { file_card::<S>(p, i, f) });
    }
    Some(row().w_full().justify_end().child(items))
}

fn thumb<S: TimelineHost>(s: &S, p: &Pal, message: &str, files: &std::sync::Arc<[Attachment]>, i: usize) -> El {
    let f = &files[i];
    let store = s.media_store();
    let key = format!("file-{i}");
    let image = store.image_sized(f, 264.0).filter(|img| img.error().is_none());
    let (w, h) = THUMB;
    let ring = el().key("ring").absolute(0.0, 0.0).size(w, h).radius(6.0).box_shadow(Pal::ring_in(p.border)).inert();
    let tile = el().key(key.clone()).label(f.name.clone()).size(w, h).radius(6.0).fill(p.layer2);
    match image {
        Some(img) => {
            let thumb = tile.pixels_fit(img.pixels(), SurfaceFit::Fill).child(ring);
            let held = el().key(format!("{key}-held")).size(w, h);
            opens(s, thumb, held, Strip::new(format!("user-attachments:{message}"), files.clone(), i), img, Some(message))
        }
        None if store.fetched(f) == Some(Fetched::Loading) => tile.child(ring),
        None => {
            let retry = f.clone();
            tile.role("button")
                .label(opencode_i18n::t!("ui.fileMedia.state.error", kind = opencode_i18n::t!("ui.fileMedia.kind.image")))
                .center()
                .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                    tx.instant();
                    s.media_store().retry(&retry);
                })
                .child(icon(&OUTLINE_PHOTO, 20.0).color(p.icon_faint))
                .child(ring)
        }
    }
}

fn file_card<S: TimelineHost>(p: &Pal, i: usize, f: &Attachment) -> El {
    let name = opencode_kit::path::basename(&f.name).to_owned();
    let label = if f.mime == "application/pdf" { "PDF".to_owned() } else { type_label(&f.name) };
    let file = f.clone();
    card(p, &name, label)
        .key(format!("file-{i}"))
        .role("button")
        .focusable(true)
        .help(f.name.clone())
        .on_press_tx(move |s: &mut S, tx: &mut Tx| open(s, &file, tx))
}

fn open<S: TimelineHost>(s: &mut S, f: &Attachment, tx: &mut Tx) {
    let path = Path::new(&f.name);
    if path.is_absolute() && s.reveal_file(path) {
        return;
    }
    let Some(bytes) = s.media_store().bytes(f) else { return };
    let name = opencode_kit::path::basename(&f.name);
    let options = FileDialogOptions { file_name: Some(if name.is_empty() { "attachment".into() } else { name.to_owned() }), ..Default::default() };
    tx.save_file(options, move |_: &mut S, answer, _| {
        if let Ok(Some(path)) = answer
            && let Err(e) = std::fs::write(&path, &bytes)
        {
            eprintln!("save attachment: {e}");
        }
    });
}

pub(super) fn group_tool_image_ids(steps: &[crate::turns::Step<'_>]) -> Vec<String> {
    let mut tools = Vec::new();
    for st in steps {
        if let Some(t) = st.tool_ref()
            && crate::images::shows(t.files)
        {
            let call_id = t.metadata["sourceCallID"].as_str().filter(|s| !s.is_empty()).unwrap_or(t.id);
            if !tools.iter().any(|existing: &String| existing == call_id) {
                tools.push(call_id.to_owned());
            }
        }
    }
    tools
}

pub(super) fn tool_images<S: TimelineHost>(s: &S, p: &Pal, messages: &[Message], tools: &[String]) -> El {
    let find = |tool_id: &str| -> Option<&[Attachment]> {
        messages.iter().find_map(|m| {
            let step = match m {
                Message::Assistant(a) => Some(a),
                Message::Note { step, .. } => Some(&**step),
                _ => None,
            };
            step?.parts.iter().find_map(|part| match part {
                Part::Tool { id, files, .. } if id == tool_id => Some(files.as_slice()),
                _ => None,
            })
        })
    };
    let files: Cow<'_, [Attachment]> = if let [only] = tools {
        Cow::Borrowed(find(only).unwrap_or(&[]))
    } else {
        let mut combined = Vec::new();
        for tool_id in tools {
            if let Some(f) = find(tool_id) {
                combined.extend(f.iter().cloned());
            }
        }
        Cow::Owned(combined)
    };
    let key = tools.first().map_or_else(|| "tool-images".to_owned(), |id| format!("tool-images-{id}"));
    crate::images::gallery(s, p, &key, &files, false, 0.0, None)
        .map_or_else(col, |g| g.pt(super::rhythm::S - super::rhythm::LINE_INSET))
}