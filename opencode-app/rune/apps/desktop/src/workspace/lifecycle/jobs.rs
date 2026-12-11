
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use opencode_kit::client::Server;
use rune::Tx;

use crate::{App, Source};

pub type Apply = Box<dyn FnOnce(&mut App, &mut Tx) + Send>;

pub struct Jobs {
    pub(crate) picker_reads: crate::connect::PickerReads,
    tx: Sender<Apply>,
    rx: Receiver<Apply>,
    window_tx: Sender<Apply>,
    window_rx: Receiver<Apply>,
}

impl Default for Jobs {
    fn default() -> Self {
        let (tx, rx) = channel();
        let (window_tx, window_rx) = channel();
        Jobs { tx, rx, window_tx, window_rx, picker_reads: Default::default() }
    }
}

impl Jobs {
    pub(crate) fn swap_server(&mut self, other: &mut Self) {
        std::mem::swap(&mut self.picker_reads, &mut other.picker_reads);
        std::mem::swap(&mut self.tx, &mut other.tx);
        std::mem::swap(&mut self.rx, &mut other.rx);
    }
}

impl App {
    pub(crate) fn job(&self, work: impl FnOnce(&Server) -> Apply + Send + 'static) {
        self.job_after(Duration::ZERO, work);
    }

    pub(crate) fn job_after(&self, delay: Duration, work: impl FnOnce(&Server) -> Apply + Send + 'static) {
        let Source::Live { server, .. } = &*self.source else { return };
        if crate::headless() && !crate::harness_writes() {
            if delay.is_zero() {
                self.jobs.tx.send(work(server)).ok();
            }
            return;
        }
        let (server, out, wake) = (server.clone(), self.jobs.tx.clone(), (*self.waker).clone());
        rune::task::spawn_after("opencode-job", delay, move || {
            out.send(work(&server)).ok();
            if let Some(w) = wake {
                w();
            }
        })
        .ok();
    }

    pub(crate) fn later(&self, apply: Apply) {
        self.jobs.window_tx.send(apply).ok();
        if let Some(w) = &*self.waker {
            w();
        }
    }

    pub(crate) fn deliverer(&self) -> impl Fn(Apply) + Send + 'static {
        let (out, wake) = (self.jobs.window_tx.clone(), (*self.waker).clone());
        move |apply| {
            out.send(apply).ok();
            if let Some(w) = &wake {
                w();
            }
        }
    }

    pub(crate) fn can_write(&self) -> bool {
        matches!(*self.source, Source::Live { allow_send: true, .. }) && self.fixture_run.stage.is_none()
    }

    pub(crate) fn poll_server_jobs(&mut self, tx: &mut Tx) -> bool {
        let done: Vec<Apply> = self.jobs.rx.try_iter().collect();
        let any = !done.is_empty();
        for apply in done {
            apply(self, tx);
        }
        let now = *self.clock;
        crate::connect::picker_reads::poll(self, now, tx);
        any
    }

    pub(crate) fn poll_jobs(&mut self, tx: &mut Tx) -> bool {
        let win_done: Vec<Apply> = self.jobs.window_rx.try_iter().collect();
        let mut any = !win_done.is_empty();
        for apply in win_done {
            apply(self, tx);
        }
        any |= self.poll_server_jobs(tx);
        any |= crate::connect::picker_reads::sync_active(self, tx);
        let inline: Vec<Apply> = self.jobs.rx.try_iter().collect();
        if !inline.is_empty() {
            any = true;
            for apply in inline {
                apply(self, tx);
            }
        }
        any
    }
}