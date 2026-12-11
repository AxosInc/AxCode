
use std::path::PathBuf;

use rune::machine::Effects;

#[derive(Debug, PartialEq, Eq)]
pub struct VerifiedPaths(Vec<PathBuf>);

impl VerifiedPaths {
    pub fn paths(&self) -> &[PathBuf] {
        &self.0
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub enum ImportState {
    #[default]
    MigratingSchema,
    ScanningSources {
        seed_settled: bool,
    },
    ImportingLegacyFiles {
        files: usize,
    },
    VerifyingImport {
        files: usize,
    },
    RetireDeferred {
        verified: VerifiedPaths,
        kept: usize,
    },
    RetiringLegacyFiles {
        kept: usize,
    },
    SeedDeferred,
    SeedingFromOfficial,
    Ready,
    DegradedInMemory {
        error: String,
    },
}

#[derive(Debug)]
pub enum ImportEvent {
    SchemaReady { pending: bool, seed_settled: bool },
    OpenOrMigrateFailed { error: String },
    FoundRuneFiles { files: usize },
    NoRuneFiles { fresh: bool },
    CommittedAndCheckpointed,
    ImportFailed { error: String },
    Verified { matched: Vec<PathBuf>, mismatched: Vec<PathBuf> },
    FirstFramePresented,
    FilesRetired { failed: usize },
    OfficialSeedSettled,
    OfficialSeedFailed { error: String },
}

#[derive(Debug, PartialEq, Eq)]
pub enum ImportEffect {
    Scan,
    Import,
    Verify,
    Retire(VerifiedPaths),
    Seed,
    MarkGroupsSettled,
    MarkSeedSettled,
    FallBackToMemory,
    Report(String),
}

pub fn step(state: &mut ImportState, event: ImportEvent) -> Effects<ImportEffect> {
    let (next, effects) = transition(std::mem::take(state), event);
    *state = next;
    effects
}

fn transition(state: ImportState, event: ImportEvent) -> (ImportState, Effects<ImportEffect>) {
    use ImportEffect as E;
    use ImportEvent as Ev;
    use ImportState as S;
    match (state, event) {
        (S::MigratingSchema, Ev::OpenOrMigrateFailed { error }) => (S::DegradedInMemory { error: error.clone() }, Effects::two(E::FallBackToMemory, E::Report(error))),
        (S::MigratingSchema, Ev::SchemaReady { pending: false, seed_settled: true }) => (S::Ready, Effects::none()),
        (S::MigratingSchema, Ev::SchemaReady { seed_settled, .. }) => (S::ScanningSources { seed_settled }, Effects::one(E::Scan)),
        (S::ScanningSources { .. }, Ev::FoundRuneFiles { files }) => (S::ImportingLegacyFiles { files }, Effects::one(E::Import)),
        (S::ScanningSources { seed_settled: false }, Ev::NoRuneFiles { fresh: true }) => (S::SeedingFromOfficial, Effects::one(E::Seed)),
        (S::ScanningSources { .. }, Ev::NoRuneFiles { .. }) => (S::Ready, Effects::two(E::MarkGroupsSettled, E::MarkSeedSettled)),
        (S::ImportingLegacyFiles { files }, Ev::CommittedAndCheckpointed) => (S::VerifyingImport { files }, Effects::one(E::Verify)),
        (S::ImportingLegacyFiles { .. }, Ev::ImportFailed { error }) => (S::Ready, Effects::one(E::Report(format!("legacy import failed, files kept: {error}")))),
        (S::VerifyingImport { .. }, Ev::Verified { matched, mismatched }) => {
            let kept = mismatched.len();
            let report = (kept > 0).then(|| E::Report(format!("{kept} legacy file(s) didn't verify and stay on disk: {mismatched:?}")));
            let mut effects = Effects::none();
            effects.extend(report);
            effects.push(E::MarkSeedSettled);
            (S::RetireDeferred { verified: VerifiedPaths(matched), kept }, effects)
        }
        (S::RetireDeferred { verified, kept }, Ev::FirstFramePresented) => (S::RetiringLegacyFiles { kept }, Effects::one(E::Retire(verified))),
        (S::RetiringLegacyFiles { kept }, Ev::FilesRetired { failed }) => {
            if kept == 0 && failed == 0 {
                return (S::Ready, Effects::one(E::MarkGroupsSettled));
            }
            (S::Ready, Effects::one(E::Report(format!("legacy import stays unsettled: {kept} unverified, {failed} not retired"))))
        }
        (S::SeedDeferred, Ev::FirstFramePresented) => (S::SeedingFromOfficial, Effects::one(E::Seed)),
        (S::SeedingFromOfficial, Ev::OfficialSeedSettled) => (S::Ready, Effects::none()),
        (S::SeedingFromOfficial, Ev::OfficialSeedFailed { error }) => (S::Ready, Effects::one(E::Report(error))),
        (state, _) => (state, Effects::none()),
    }
}