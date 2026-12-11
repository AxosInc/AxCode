
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use web_time::Instant;

use crate::install::{Fix, Presence};
use crate::{Hex, NOT_RUNNING, OUTDATED};

mod captured;
#[cfg(windows)]
mod streamed;

pub const TAIL: Duration = Duration::from_millis(350);
const LAUNCH_WAIT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Stop,
    Cancel,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    Ready,
    Partial { stable: String, tentative: String },
    Words(String),
    Failed(Problem),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub says: String,
    pub fix: Option<Fix>,
}

pub const NOT_INSTALLED: &str = "Hex isn't installed";
pub const MIC_BLOCKED: &str = "Windows is blocking microphone access";
pub const NO_MICROPHONE: &str = "No microphone found";

impl Problem {
    pub fn not_installed() -> Problem {
        Problem { says: NOT_INSTALLED.into(), fix: Some(Fix::Install) }
    }

    pub fn of(says: impl Into<String>) -> Problem {
        let says = says.into();
        let fix = match says.as_str() {
            NOT_RUNNING | crate::NO_MODEL | crate::NO_ENGINE => Some(Fix::OpenHex),
            NOT_INSTALLED | OUTDATED => Some(Fix::Install),
            MIC_BLOCKED => Some(Fix::MicSettings),
            _ => None,
        };
        Problem { says, fix }
    }
}

pub fn dictate(file: &Path, support: &Path, source: &str, cmds: &Receiver<Cmd>, heard: &mut dyn FnMut(Heard)) {
    let warming = match crate::install::presence(file, support) {
        Presence::Missing if crate::install::MIC_WITHOUT_HEX => return heard(Heard::Failed(Problem::not_installed())),
        Presence::Missing => return heard(Heard::Failed(Problem::of(NOT_RUNNING))),
        Presence::Stopped => match start_hex(file, support, cmds) {
            Some(Ok(())) => true,
            Some(Err(p)) => return heard(Heard::Failed(p)),
            None => return,
        },
        Presence::Running => false,
    };
    match Hex::connect_at(file, source) {
        Ok(hex) => run(&hex, cmds, warming, heard),
        Err(why) => heard(Heard::Failed(Problem::of(why))),
    }
}

#[cfg(not(windows))]
fn run(hex: &Hex, cmds: &Receiver<Cmd>, warming: bool, heard: &mut dyn FnMut(Heard)) {
    captured::run(hex, cmds, warming, false, heard);
}

#[cfg(windows)]
fn run(hex: &Hex, cmds: &Receiver<Cmd>, warming: bool, heard: &mut dyn FnMut(Heard)) {
    match hex.capabilities() {
        Some(c) if c.capture => captured::run(hex, cmds, warming, true, heard),
        _ => streamed::run(hex, cmds, warming, heard),
    }
}

fn start_hex(file: &Path, support: &Path, cmds: &Receiver<Cmd>) -> Option<Result<(), Problem>> {
    if let Err(why) = crate::install::launch(support, false) {
        return Some(Err(Problem { says: why, fix: Some(Fix::OpenHex) }));
    }
    let since = Instant::now();
    while !file.exists() {
        if since.elapsed() > LAUNCH_WAIT {
            return Some(Err(Problem::of(NOT_RUNNING)));
        }
        match cmds.recv_timeout(Duration::from_millis(100)) {
            Ok(Cmd::Cancel) | Err(RecvTimeoutError::Disconnected) => return None,
            Ok(Cmd::Stop) => return Some(Err(Problem::of("Hex is still starting"))),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
    std::thread::sleep(Duration::from_millis(300));
    Some(Ok(()))
}