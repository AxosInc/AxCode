
use opencode_kit::model::ToolStatus;
use rune::{El, col};
use serde_json::{Value, json};

use super::{Call, Ctx};
use crate::TimelineHost;
use crate::palette::Pal;

pub fn change_id(msg: &str, script: &str, index: usize) -> String {
    format!("{msg}-{script}-file-{index}")
}

pub fn is_card(file: &Value) -> bool {
    use crate::activity::rules::count;
    file["patch"].is_string() && (count(&file["additions"]) > 0 || count(&file["deletions"]) > 0)
}

fn payload(file: &Value) -> Value {
    use crate::activity::rules::count;
    let status = file["status"].as_str().unwrap_or("modified");
    json!({ "files": [{ "file": file["file"], "patch": file["patch"], "additions": count(&file["additions"]), "deletions": count(&file["deletions"]), "status": status }] })
}

pub const CARD_GAP: f32 = 16.0;

#[derive(Default)]
pub struct OutputPlacement<'a> {
    pub after_changes: std::collections::HashSet<&'a str>,
    pub output_after: std::collections::HashMap<String, (&'a str, String)>,
}

pub fn changes<S: TimelineHost>(
    s: &S,
    p: &Pal,
    cx: Ctx,
    list: &[(&str, &str, usize, &Value)],
    output_after: &std::collections::HashMap<String, (&str, String)>,
) -> El {
    let mut out = col().key("script-changes").w_full();
    let mut has_above = false;
    for &(msg, script, index, file) in list {
        let id = change_id(msg, script, index);
        let item = if is_card(file) {
            let probe = Call {
                id: &id,
                name: "patch",
                status: &ToolStatus::Completed,
                input: &Value::Null,
                metadata: file,
            };
            let drawn = super::cached(s, p, cx, &[probe], || {
                let metadata = payload(file);
                let call = Call { metadata: &metadata, ..probe };
                super::files::group(s, p, cx, &[call])
            });
            col().key(format!("change-{id}")).w_full().child(drawn)
        } else {
            super::files::counts_row(s, p, cx, format!("change-{id}"), file)
        };
        out = out.child(if has_above { item.mt(CARD_GAP) } else { item });
        has_above = true;
        if let Some((script_id, text)) = output_after.get(&id).filter(|(_, t)| !t.is_empty()) {
            out = out.child(super::execute::output_row(s, p, cx.session, script_id, text, true).mt(crate::timeline::rhythm::M - 2.0));
        }
    }
    out
}