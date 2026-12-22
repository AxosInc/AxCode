
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartInputs {
    pub headless: bool,
    pub rooted: bool,
    pub harness_writes: bool,
    pub opt_in: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Normal,
    Headless,
    HarnessWindowSuppressed,
    ScratchRootSuppressed,
    OptedIn,
}

impl Decision {
    pub const fn allowed(self) -> bool {
        matches!(self, Self::Normal | Self::OptedIn)
    }
}

pub const fn decide(input: StartInputs) -> Decision {
    if input.headless {
        return Decision::Headless;
    }
    if !input.rooted {
        return Decision::Normal;
    }
    if input.opt_in {
        return Decision::OptedIn;
    }
    if input.harness_writes {
        return Decision::HarnessWindowSuppressed;
    }
    Decision::ScratchRootSuppressed
}

fn non_empty(v: Option<&str>) -> Option<&str> {
    v.map(str::trim).filter(|s| !s.is_empty())
}

pub fn opt_in_active(
    debug_assertions: bool,
    accepts_legacy_release_url: bool,
    update_feed: Option<&str>,
    release_url: Option<&str>,
    allow_harness_updates: Option<&str>,
) -> bool {
    if non_empty(allow_harness_updates) == Some("1") {
        return true;
    }
    if !debug_assertions {
        return false;
    }
    non_empty(update_feed).is_some()
        || (accepts_legacy_release_url && non_empty(release_url).is_some())
}