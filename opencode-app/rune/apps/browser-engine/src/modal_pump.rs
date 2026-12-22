
use std::cell::Cell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::SetTimer;

const STUCK: Duration = Duration::from_millis(150);
const EVERY_MS: u32 = 16;

type Turn = *mut (dyn FnMut() + 'static);

thread_local! {
    static WORK: Cell<Option<(Instant, Option<Turn>)>> = const { Cell::new(None) };
}

#[allow(unsafe_code)]
pub(crate) fn install() {
    unsafe { SetTimer(None, 0, EVERY_MS, Some(on_timer)) };
}

#[allow(unsafe_code)]
pub(crate) fn work(turn: &mut dyn FnMut()) {
    let turn: Turn = unsafe { std::mem::transmute::<*mut (dyn FnMut() + '_), Turn>(turn) };
    let outer = WORK.replace(Some((Instant::now(), Some(turn))));
    cef::do_message_loop_work();
    WORK.set(outer);
}

#[allow(unsafe_code)]
unsafe extern "system" fn on_timer(_: HWND, _: u32, _: usize, _: u32) {
    let Some((since, Some(turn))) = WORK.get() else { return };
    if since.elapsed() < STUCK {
        return;
    }
    WORK.set(Some((since, None)));
    unsafe { (*turn)() };
    WORK.set(Some((since, Some(turn))));
}