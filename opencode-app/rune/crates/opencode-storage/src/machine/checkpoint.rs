
use rune::machine::{Attempt, Effects, Seq};

pub const IDLE_CHECKPOINT_MS: u64 = 5_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WalState {
    #[default]
    Clean,
    Dirty {
        attempt: Attempt,
        boot_stale: bool,
    },
}

pub enum WalEvent {
    Committed { boot: bool },
    TimerFired { attempt: Attempt },
    QuitRequested,
    Checkpointed,
    CheckpointFailed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum WalEffect {
    ArmTimer { attempt: Attempt, delay_ms: u64 },
    CancelTimer,
    Checkpoint { rebuild_boot: bool },
}

pub fn step(seq: &mut Seq, state: &mut WalState, event: WalEvent) -> Effects<WalEffect> {
    match (*state, event) {
        (s, WalEvent::Committed { boot }) => {
            let stale = matches!(s, WalState::Dirty { boot_stale: true, .. }) || boot;
            let attempt = seq.next();
            *state = WalState::Dirty { attempt, boot_stale: stale };
            Effects::one(WalEffect::ArmTimer { attempt, delay_ms: IDLE_CHECKPOINT_MS })
        }
        (WalState::Dirty { attempt, boot_stale }, WalEvent::TimerFired { attempt: fired }) if attempt == fired => Effects::one(WalEffect::Checkpoint { rebuild_boot: boot_stale }),
        (WalState::Dirty { boot_stale, .. }, WalEvent::QuitRequested) => Effects::two(WalEffect::CancelTimer, WalEffect::Checkpoint { rebuild_boot: boot_stale }),
        (WalState::Dirty { .. }, WalEvent::Checkpointed) => {
            *state = WalState::Clean;
            Effects::one(WalEffect::CancelTimer)
        }
        (WalState::Dirty { boot_stale, .. }, WalEvent::CheckpointFailed) => {
            let attempt = seq.next();
            *state = WalState::Dirty { attempt, boot_stale };
            Effects::one(WalEffect::ArmTimer { attempt, delay_ms: IDLE_CHECKPOINT_MS })
        }
        _ => Effects::none(),
    }
}