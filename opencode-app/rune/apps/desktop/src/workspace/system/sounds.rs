

use crate::App;

#[cfg(all(not(target_arch = "wasm32"), not(bundle_assets)))]
macro_rules! clips {
    ($($id:literal),+ $(,)?) => {
        &[$(($id, include_bytes!(concat!("../../../assets/sounds/", $id, ".wav")))),+]
    };
}

#[cfg(any(target_arch = "wasm32", bundle_assets))]
macro_rules! clips {
    ($($id:literal),+ $(,)?) => {
        &[$(($id, &[])),+]
    };
}

static CLIPS: &[(&str, &[u8])] = clips![
    "alert-01", "alert-02", "alert-03", "alert-04", "alert-05", "alert-06", "alert-07", "alert-08", "alert-09", "alert-10",
    "bip-bop-01", "bip-bop-02", "bip-bop-03", "bip-bop-04", "bip-bop-05", "bip-bop-06", "bip-bop-07", "bip-bop-08", "bip-bop-09", "bip-bop-10",
    "staplebops-01", "staplebops-02", "staplebops-03", "staplebops-04", "staplebops-05", "staplebops-06", "staplebops-07",
    "nope-01", "nope-02", "nope-03", "nope-04", "nope-05", "nope-06", "nope-07", "nope-08", "nope-09", "nope-10", "nope-11", "nope-12",
    "yup-01", "yup-02", "yup-03", "yup-04", "yup-05", "yup-06",
];

pub fn play(id: &str) {
    if crate::headless() {
        return;
    }
    if let Some((_, wav)) = CLIPS.iter().find(|(c, _)| *c == id) {
        platform::play(id, wav);
    }
}

const MAX_CLAIMED: usize = 500;

thread_local! {
    static CLAIMED: std::cell::RefCell<std::collections::VecDeque<String>> =
        const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

fn claim_key(key: &str) -> bool {
    CLAIMED.with_borrow_mut(|claimed| {
        if claimed.iter().any(|k| k == key) {
            return false;
        }
        if claimed.len() >= MAX_CLAIMED {
            claimed.pop_front();
        }
        claimed.push_back(key.to_owned());
        true
    })
}

pub fn event(app: &App, e: &crate::events::StreamEvent, sid: &str) {
    if !app.persists() {
        return;
    }
    let Some((id, dedup_key)) = decide(app, e.ty.as_str(), &e.data, sid, e.done.running_child) else {
        return;
    };
    if !crate::events::StreamEvent::take(&e.sound, true) {
        return;
    }
    if let Some(key) = dedup_key
        && !claim_key(&key)
    {
        return;
    }
    play(id);
}

fn decide<'a>(app: &'a App, ty: &str, data: &serde_json::Value, sid: &str, running_child: bool) -> Option<(&'a str, Option<String>)> {
    let sounds = &app.settings.sounds;
    let server = crate::servers::runtime::active(app);
    if crate::servers::registry::is_hidden(app, server) {
        return None;
    }
    let eligible = |id: &str| app.session_alert_title(id).is_some();
    let silenced = |id: &str| crate::session_menu::preferences::silenced(app, server, id);
    let exec_key = || {
        data["executionEventID"]
            .as_str()
            .or_else(|| data["eventID"].as_str())
            .filter(|id| !id.is_empty())
            .map(|id| format!("{}\0{id}", server.as_str()))
    };
    match ty {
        "session.execution.succeeded" => {
            let known_root = app
                .session(sid)
                .or_else(|| app.inbox_archived().iter().find(|a| a.id == sid))
                .is_some_and(|s| s.parent.is_none());
            if running_child || silenced(sid) || !known_root || !eligible(sid) {
                return None;
            }
            Some((sounds.agent.as_deref()?, exec_key()))
        }
        "session.execution.failed" => {
            let not_child = app.session(sid).is_none_or(|s| s.parent.is_none());
            if silenced(sid) || !not_child || !eligible(sid) {
                return None;
            }
            Some((sounds.errors.as_deref()?, exec_key()))
        }
        "permission.asked" | "form.created" => {
            let (kind, asker, request_id, sound) = if ty == "permission.asked" {
                let asker = data["sessionID"].as_str().unwrap_or(sid);
                let required = data["metadata"]["required"].as_bool() == Some(true);
                if !required && app.auto_accepts(asker) {
                    return None;
                }
                ("permission", asker, data["id"].as_str().unwrap_or(""), sounds.permissions.as_deref())
            } else {
                let form = if data["form"].is_object() { &data["form"] } else { data };
                let kind = form["metadata"]["kind"].as_str()?;
                let sound = match kind {
                    "question" | "mcp-elicitation" => sounds.questions.as_deref(),
                    "websearch.provider" => sounds.permissions.as_deref(),
                    _ => return None,
                };
                let asker = form["sessionID"].as_str().or(data["sessionID"].as_str()).unwrap_or(sid);
                (kind, asker, form["id"].as_str().unwrap_or(""), sound)
            };
            if request_id.is_empty()
                || silenced(asker)
                || !(eligible(asker) || eligible(app.root_of(asker)))
                || !app.pending.iter().any(|p| p.id() == request_id)
            {
                return None;
            }
            Some((sound?, Some(format!("{}\0{kind}:{request_id}", server.as_str()))))
        }
        _ => None,
    }
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
mod platform {
    use std::ffi::c_void;

    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(sound: *const u16, module: *mut c_void, flags: u32) -> i32;
    }

    pub fn play(_: &str, wav: &'static [u8]) {
        unsafe {
            PlaySoundW(wav.as_ptr().cast(), std::ptr::null_mut(), SND_ASYNC | SND_NODEFAULT | SND_MEMORY);
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod platform {
    use std::cell::RefCell;

    thread_local! {
        static PLAYING: RefCell<Option<web_sys::HtmlAudioElement>> = const { RefCell::new(None) };
    }

    pub fn play(id: &str, _: &'static [u8]) {
        let Ok(audio) = web_sys::HtmlAudioElement::new_with_src(&format!("sounds/{id}.wav")) else { return };
        if let Ok(playing) = audio.play() {
            wasm_bindgen_futures::spawn_local(async move { let _ = wasm_bindgen_futures::JsFuture::from(playing).await; });
        }
        if let Some(last) = PLAYING.replace(Some(audio)) {
            let _ = last.pause();
        }
    }
}

#[cfg(not(any(target_os = "windows", target_arch = "wasm32")))]
mod platform {
    #[cfg(not(bundle_assets))]
    pub fn play(id: &str, wav: &'static [u8]) {
        let Some(dir) = crate::dirs::data().map(|d| d.join("sounds")) else { return };
        let path = dir.join(format!("{id}.wav"));
        std::thread::spawn(move || {
            if !path.exists() {
                std::fs::create_dir_all(&dir).ok();
                if std::fs::write(&path, wav).is_err() {
                    return;
                }
            }
            run(&path);
        });
    }

    #[cfg(bundle_assets)]
    pub fn play(id: &str, _: &'static [u8]) {
        let Some(path) = crate::bundle::path(&format!("sounds/{id}.wav")) else { return };
        std::thread::spawn(move || run(&path));
    }

    fn run(path: &std::path::Path) {
        let players: &[&str] = if cfg!(target_os = "macos") { &["afplay"] } else { &["paplay", "aplay"] };
        for player in players {
            if std::process::Command::new(player).arg(path).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success()) {
                return;
            }
        }
    }
}