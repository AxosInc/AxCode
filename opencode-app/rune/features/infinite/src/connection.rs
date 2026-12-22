use crate::{InfiniteHost, mode_label};
use crate::worker;

#[cfg(not(target_arch = "wasm32"))]
pub fn select_mode(host: &mut dyn InfiniteHost, choice: String) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy && choice != "NONE" {
        return;
    }
    st.busy = true;
    st.selected = choice.clone();
    st.status_message = format!("Switching connection ({})Ã¢â‚¬Â¦", mode_label(&choice));
    worker::spawn_set_mode(st.tx.clone(), waker, choice);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn rotate_now(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    st.status_message = "Rotating IPÃ¢â‚¬Â¦".into();
    worker::spawn_new_ip(st.tx.clone(), waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn new_ip_now(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    st.status_message = "Getting a new IPÃ¢â‚¬Â¦".into();
    worker::spawn_new_ip(st.tx.clone(), waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn fix_connection(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    st.status_message = "Finding a working routeÃ¢â‚¬Â¦".into();
    worker::spawn_fix_connection(st.tx.clone(), waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn stop_connection_lock(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    st.busy = false;
    st.status_message = "Stopping pending connection actionÃ¢â‚¬Â¦".into();
    worker::spawn_stop_lock(st.tx.clone(), waker);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn check_ip_now(host: &mut dyn InfiniteHost) {
    let waker = host.waker();
    let st = host.infinite_mut();
    if st.busy {
        return;
    }
    st.busy = true;
    worker::spawn_check_ip(st.tx.clone(), waker);
}
