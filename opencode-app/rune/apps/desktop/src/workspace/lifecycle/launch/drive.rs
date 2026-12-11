
use std::sync::{Mutex, PoisonError};

use rune::{AppSpec, Tx};

use crate::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Off,
    Serving,
    Opened,
}

#[derive(Clone, Copy, Debug)]
enum Event {
    Started,
    Connected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    None,
    OpenProject,
}

static PHASE: Mutex<Phase> = Mutex::new(Phase::Off);

fn step(phase: &mut Phase, event: Event) -> Effect {
    match (*phase, event) {
        (Phase::Off, Event::Started) => {
            *phase = Phase::Serving;
            Effect::None
        }
        (Phase::Serving, Event::Connected) => {
            *phase = Phase::Opened;
            Effect::OpenProject
        }
        _ => Effect::None,
    }
}

fn send(event: Event) -> Effect {
    step(&mut PHASE.lock().unwrap_or_else(PoisonError::into_inner), event)
}

pub fn requested() -> bool {
    std::env::var_os("OPENCODE_DRIVE").is_some_and(|name| !name.is_empty())
}

pub fn run() {
    let manifest = match rune_drive::Manifest::from_env() {
        Some(Ok(manifest)) => manifest,
        Some(Err(error)) => fail(&error),
        None => fail("OPENCODE_DRIVE is not set"),
    };
    let drive = rune_drive::Drive::start(manifest, env!("CARGO_PKG_VERSION").to_owned())
        .unwrap_or_else(|error| fail(&format!("the drive endpoint: {error}")));
    send(Event::Started);
    super::defer();
    let spec = AppSpec { families: crate::appearance::launch_families(), ..crate::spec(App::new) };
    let m = drive.manifest().clone();
    let text = rune::text::TextSystem::for_window(spec.fonts, spec.families);
    let mut rt = rune::Runtime::with_text((spec.init)(), spec.view, m.size, rune::Env::new(m.dark, m.scale), text);
    rt.poll = spec.poll;
    rt.on_key = spec.on_key;
    let waker = drive.waker();
    rt.set_live_waker(waker.clone());
    rt.use_clipboard(&rune::clipboard::memory());
    if let Some(setup) = spec.setup {
        let state = &mut rt.state;
        rune::text::lend(&mut rt.text, || setup(state, waker));
    }
    eprintln!("rune-drive: serving {}", drive.url());
    let scope = rune_drive::TurnScope { enter: crate::servers::runtime::enter, leave: crate::servers::runtime::leave };
    drive.run(rt, scope, |rt| {
        rt.update_if(|s, tx| {
            crate::storage::presented();
            super::ready(s, tx)
        });
    });
}

pub(super) fn connected(s: &mut App, tx: &mut Tx) {
    if send(Event::Connected) != Effect::OpenProject {
        return;
    }
    let Some(dir) = crate::arg("--directory") else { return };
    let server = crate::servers::runtime::active(s).clone();
    crate::projects::home::add(s, &server, vec![dir.clone()], tx);
    s.new_session_in(&dir, tx);
    s.composer.focused = true;
}

fn fail(message: &str) -> ! {
    eprintln!("rune-drive: {message}");
    std::process::exit(1)
}