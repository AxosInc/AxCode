
#[cfg(target_arch = "wasm32")]
mod web {
    use rune::{FrameEncoded, Runtime};

    use crate::App;

    #[derive(Clone, Default)]
    pub struct Diagnostics;

    impl Diagnostics {
        pub fn drawn(&self, _: &Runtime<App>) {}
        pub fn encoded(&self, _: &FrameEncoded) {}
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::Diagnostics;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::{cell::RefCell, rc::Rc};

    use rune::time::Instant;
    use rune::{FrameEncoded, FrameOutcome, Runtime};
    use rune_perf::{Config, Frame, Outcome, Recorder};

    use crate::App;

    #[derive(Clone, Default)]
    pub struct Diagnostics(Rc<RefCell<State>>);

    #[derive(Default)]
    enum State {
        #[default]
        Unstarted,
        Inactive,
        Recording {
            recorder: Recorder,
            last_drawn: Option<Instant>,
        },
    }

    enum Event {
        Drawn { live: bool, headless: bool },
        Started(Option<Recorder>),
        Encoded {
            seq: u64,
            outcome: FrameOutcome,
            at: Instant,
            input: Option<Instant>,
            update_ms: Option<f64>,
            encode_ms: Option<f64>,
            allocated_bytes: Option<u64>,
        },
        Shutdown,
    }

    enum Effect {
        Start,
        Record(Frame),
        Shutdown(Recorder),
    }

    fn step(state: &mut State, event: Event) -> Option<Effect> {
        match (state, event) {
            (State::Unstarted, Event::Drawn { live: true, headless: false }) => Some(Effect::Start),
            (state @ State::Unstarted, Event::Started(recorder)) => {
                *state = match recorder {
                    Some(recorder) => State::Recording { recorder, last_drawn: None },
                    None => State::Inactive,
                };
                None
            }
            (
                State::Recording { last_drawn, .. },
                Event::Encoded { seq, outcome, at, input, update_ms, encode_ms, allocated_bytes },
            ) => {
                let outcome = match outcome {
                    FrameOutcome::Drawn => Outcome::Drawn,
                    FrameOutcome::Unchanged => Outcome::Unchanged,
                    _ => Outcome::Skipped,
                };
                let mut input_ms = None;
                if outcome == Outcome::Drawn {
                    input_ms = input
                        .filter(|t| last_drawn.is_none_or(|d| *t > d))
                        .and_then(|t| at.checked_duration_since(t))
                        .map(|d| d.as_secs_f64() * 1000.0);
                    *last_drawn = Some(at);
                }
                Some(Effect::Record(
                    Frame::new(0, seq, outcome)
                        .update_ms(update_ms)
                        .render_ms(encode_ms)
                        .input_to_frame_ms(input_ms)
                        .allocated_bytes(allocated_bytes),
                ))
            }
            (state, Event::Shutdown) => match std::mem::replace(state, State::Inactive) {
                State::Recording { recorder, .. } => Some(Effect::Shutdown(recorder)),
                State::Unstarted | State::Inactive => None,
            },
            _ => None,
        }
    }

    impl Diagnostics {
        pub fn drawn(&self, rt: &Runtime<App>) {
            let should_start = {
                let mut s = self.0.borrow_mut();
                matches!(step(&mut s, Event::Drawn { live: rt.state.live(), headless: crate::headless() }), Some(Effect::Start))
            };
            if should_start {
                let recorder = start();
                step(&mut self.0.borrow_mut(), Event::Started(recorder));
            }
        }

        pub fn encoded(&self, f: &FrameEncoded) {
            self.record(f.seq(), f.outcome(), f.at(), f.update_ms(), f.encode_ms());
        }

        fn record(&self, seq: u64, outcome: FrameOutcome, at: Instant, update_ms: Option<f64>, encode_ms: Option<f64>) {
            let mut s = self.0.borrow_mut();
            if !matches!(*s, State::Recording { .. }) {
                return;
            }
            let event = Event::Encoded {
                seq,
                outcome,
                at,
                input: rune::last_input(),
                update_ms,
                encode_ms,
                allocated_bytes: rune_perf::take_allocated_bytes(),
            };
            if let Some(Effect::Record(frame)) = step(&mut s, event)
                && let State::Recording { recorder, .. } = &*s
            {
                recorder.record(frame);
            }
        }

        pub fn shutdown(&self) {
            let effect = step(&mut self.0.borrow_mut(), Event::Shutdown);
            if let Some(Effect::Shutdown(r)) = effect {
                r.shutdown().ok();
            }
        }
    }

    fn start() -> Option<Recorder> {
        let dir = crate::dirs::logs()?.join("perf");
        let config = Config::new(dir, "OpenCode (Rune)").build(env!("CARGO_PKG_VERSION"));
        match Recorder::start(config) {
            Ok(r) => {
                rune_perf::take_allocated_bytes();
                Some(r)
            }
            Err(e) => {
                eprintln!("opencode-rune: frame diagnostics unavailable: {e}");
                None
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::Diagnostics;