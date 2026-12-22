
use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::PathBuf;

use crate::crx::constant_time_eq;
use crate::manifest::{Manifest, compare_versions, covers_pattern, extension_access, review_hosts};
use crate::{
    ExtensionAccess, ExtensionSource, InstallFailure, InstallReview, ReviewedGrants, StoredExtension,
};

pub const REVIEW_TTL_MS: u64 = 10 * 60 * 1000;

const MAX_SITE_CHARS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessReview {
    pub grants: ReviewedGrants,
    pub sites: Vec<String>,
    pub added: Option<ReviewedGrants>,
}

pub fn review_access(manifest: &Manifest, previous: Option<&ReviewedGrants>) -> AccessReview {
    let hosts = review_hosts(manifest);
    let host_set: HashSet<&str> = hosts.iter().map(String::as_str).collect();
    let permissions: Vec<String> = manifest
        .permissions
        .iter()
        .filter(|p| !host_set.contains(p.as_str()))
        .cloned()
        .collect();
    let access = extension_access(manifest);
    let externally_connectable = manifest.externally_connectable.clone();
    let web_accessible_resources = manifest.web_accessible_resources.clone();
    let grants = ReviewedGrants {
        access: access.clone(),
        hosts: hosts.clone(),
        permissions: permissions.clone(),
        externally_connectable: externally_connectable.clone(),
        web_accessible_resources: web_accessible_resources.clone(),
    };

    let mut site_set = HashSet::new();
    for pattern in &hosts {
        if let Some(site) = summarize_pattern_site(pattern) {
            site_set.insert(site);
        }
    }
    let mut sites: Vec<String> = site_set.into_iter().collect();
    sites.sort();

    let added = previous.and_then(|prev| {
        let added_access: Vec<ExtensionAccess> = access
            .iter()
            .copied()
            .filter(|&item| {
                !prev.access.contains(&item)
                    && !(item == ExtensionAccess::SomeSites && prev.access.contains(&ExtensionAccess::AllSites))
            })
            .collect();
        let added_hosts: Vec<String> = hosts
            .iter()
            .filter(|item| !prev.hosts.iter().any(|g| g == *item || covers_pattern(g, item)))
            .cloned()
            .collect();
        let added_perms: Vec<String> = permissions
            .iter()
            .filter(|item| !prev.permissions.contains(item))
            .cloned()
            .collect();
        let added_ext_conn: Vec<String> = externally_connectable
            .iter()
            .filter(|item| !prev.externally_connectable.contains(item))
            .cloned()
            .collect();
        let added_war: Vec<String> = web_accessible_resources
            .iter()
            .filter(|item| !prev.web_accessible_resources.contains(item))
            .cloned()
            .collect();
        if added_access.is_empty()
            && added_hosts.is_empty()
            && added_perms.is_empty()
            && added_ext_conn.is_empty()
            && added_war.is_empty()
        {
            None
        } else {
            Some(ReviewedGrants {
                access: added_access,
                hosts: added_hosts,
                permissions: added_perms,
                externally_connectable: added_ext_conn,
                web_accessible_resources: added_war,
            })
        }
    });

    AccessReview { grants, sites, added }
}

pub fn is_downgrade(previous_version: &str, new_version: &str) -> bool {
    matches!(compare_versions(new_version, previous_version), Some(Ordering::Less) | None)
}

fn summarize_pattern_site(pattern: &str) -> Option<String> {
    let (_, rest) = pattern.split_once("://")?;
    let authority = rest.split('/').next()?;
    let (wildcard, raw_host) = match authority.strip_prefix("*.") {
        Some(h) => (true, h),
        None => (false, authority),
    };
    if let Some(after_open) = raw_host.strip_prefix('[') {
        let (inner, trailing) = after_open.split_once(']')?;
        if !trailing.is_empty() {
            let port = trailing.strip_prefix(':')?;
            if port != "*" && (port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit())) {
                return None;
            }
        }
        let ip = inner.parse::<std::net::Ipv6Addr>().ok()?;
        let label = format!("[{ip}]");
        return Some(cap_site_label(&label));
    }
    let host_only = match raw_host.split_once(':') {
        Some((h, port)) if port == "*" || (!port.is_empty() && port.bytes().all(|b| b.is_ascii_digit())) => h,
        Some(_) => return None,
        None => raw_host,
    };
    let trimmed = host_only.trim().trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "*" || trimmed.contains('*') {
        return None;
    }
    let ascii = trimmed.to_ascii_lowercase();
    if is_safe_ascii_host(&ascii) {
        let domain = registrable_domain(&ascii);
        let label = if let Some(d) = domain {
            d
        } else if wildcard {
            format!("*.{ascii}")
        } else {
            ascii
        };
        return Some(cap_site_label(&label));
    }
    let sanitized: String = trimmed
        .chars()
        .filter(|&c| {
            !c.is_control()
                && !c.is_whitespace()
                && !matches!(
                    c,
                    '\u{202A}'..='\u{202E}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{200E}'
                        | '\u{200F}'
                        | '\u{061C}'
                )
        })
        .collect::<String>()
        .to_lowercase();
    if sanitized.is_empty() || sanitized == "*" || sanitized.contains('*') {
        return None;
    }
    let label = if wildcard { format!("*.{sanitized}") } else { sanitized };
    Some(cap_site_label(&label))
}

fn is_safe_ascii_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 || host == "*" || host.contains('*') {
        return false;
    }
    if host.bytes().any(|b| !(b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')) {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
    })
}

fn cap_site_label(site: &str) -> String {
    let chars: Vec<char> = site.chars().collect();
    if chars.len() <= MAX_SITE_CHARS {
        return site.to_owned();
    }
    let tail_len = MAX_SITE_CHARS.saturating_sub(1);
    let tail: String = chars[chars.len() - tail_len..].iter().collect();
    format!("…{tail}")
}

const MULTI_LABEL_SUFFIXES: &[&str] = &[
    "co.uk", "org.uk", "ac.uk", "gov.uk", "me.uk", "net.uk",
    "com.au", "net.au", "org.au", "edu.au", "gov.au",
    "co.jp", "ne.jp", "or.jp", "ac.jp", "go.jp",
    "co.nz", "org.nz", "net.nz", "govt.nz",
    "co.kr", "or.kr", "go.kr",
    "co.in", "org.in", "net.in", "gov.in",
    "co.za", "org.za", "gov.za",
    "co.il", "org.il", "co.id", "or.id",
    "com.br", "org.br", "net.br", "gov.br",
    "com.cn", "org.cn", "net.cn", "gov.cn",
    "com.hk", "org.hk", "com.tw", "org.tw", "com.sg", "org.sg",
    "com.mx", "org.mx", "com.ar", "com.tr", "com.pl", "com.ua",
    "com.es", "com.fr", "com.de", "com.my", "com.ph", "com.vn",
    "github.io", "gitlab.io", "pages.dev", "workers.dev", "r2.dev", "deno.dev",
    "vercel.app", "netlify.app", "herokuapp.com", "appspot.com", "web.app",
    "firebaseapp.com", "cloudfront.net", "amazonaws.com", "s3.amazonaws.com",
    "azurewebsites.net", "fly.dev", "onrender.com", "blogspot.com", "wordpress.com",
    "tumblr.com", "myshopify.com", "ngrok.io", "ngrok-free.app", "trycloudflare.com",
];

fn registrable_domain(host: &str) -> Option<String> {
    let trimmed = host.trim_end_matches('.');
    if trimmed.is_empty()
        || trimmed == "localhost"
        || trimmed.starts_with('[')
        || trimmed.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    {
        return None;
    }
    if MULTI_LABEL_SUFFIXES.contains(&trimmed) {
        return None;
    }
    let labels: Vec<&str> = trimmed.split('.').collect();
    if labels.len() < 2 {
        return None;
    }
    if labels.len() >= 4 {
        let last_three = format!(
            "{}.{}.{}",
            labels[labels.len() - 3],
            labels[labels.len() - 2],
            labels[labels.len() - 1]
        );
        if MULTI_LABEL_SUFFIXES.contains(&last_three.as_str()) {
            return Some(format!("{}.{last_three}", labels[labels.len() - 4]));
        }
    }
    if labels.len() >= 3 {
        let last_two = format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1]);
        if MULTI_LABEL_SUFFIXES.contains(&last_two.as_str()) {
            return Some(format!("{}.{last_two}", labels[labels.len() - 3]));
        }
    }
    Some(format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1]))
}

#[derive(Clone, Debug, Default)]
pub struct InstallMachine {
    pub state: InstallState,
    last_generation: u64,
}

impl InstallMachine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn last_generation(&self) -> u64 {
        self.last_generation
    }

    pub fn step(&mut self, event: InstallEvent, now_ms: u64) -> Vec<InstallEffect> {
        step_machine(self, event, now_ms)
    }
}

#[derive(Clone, Debug, Default)]
pub enum InstallState {
    #[default]
    Idle,
    Staging {
        generation: u64,
        source: ExtensionSource,
    },
    Reviewing {
        token: String,
        created_at_ms: u64,
        expires_at_ms: u64,
        staged_dir: PathBuf,
        record: Box<StoredExtension>,
        review: Box<InstallReview>,
    },
    Swapping {
        staged_dir: PathBuf,
        record: Box<StoredExtension>,
    },
    Failed {
        reason: InstallFailure,
        message: Option<String>,
    },
}

#[derive(Clone, Debug)]
pub enum InstallEvent {
    BeginStage {
        generation: u64,
        source: ExtensionSource,
    },
    Staged {
        generation: u64,
        token: String,
        staged_dir: PathBuf,
        record: Box<StoredExtension>,
        review: Box<InstallReview>,
    },
    StageFailed {
        generation: u64,
        reason: InstallFailure,
        message: Option<String>,
    },
    Approve {
        token: String,
    },
    SwapSucceeded,
    SwapFailed {
        reason: InstallFailure,
        message: Option<String>,
    },
    Cancel,
    ExtensionRemoved {
        id: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallEffect {
    RemoveStagingDir(PathBuf),
    VerifyAndSwap {
        token: String,
        staged_dir: PathBuf,
        record: Box<StoredExtension>,
        review: Box<InstallReview>,
    },
    RejectApproval(InstallFailure),
}

pub fn step(machine: &mut InstallMachine, event: InstallEvent, now_ms: u64) -> Vec<InstallEffect> {
    step_machine(machine, event, now_ms)
}

fn step_machine(machine: &mut InstallMachine, event: InstallEvent, now_ms: u64) -> Vec<InstallEffect> {
    let mut effects = Vec::new();
    match event {
        InstallEvent::BeginStage { generation, source } => {
            if matches!(machine.state, InstallState::Swapping { .. }) {
                return effects;
            }
            if generation == 0 || generation <= machine.last_generation {
                return effects;
            }
            machine.last_generation = generation;
            if let InstallState::Reviewing { staged_dir, .. } = std::mem::take(&mut machine.state) {
                effects.push(InstallEffect::RemoveStagingDir(staged_dir));
            }
            machine.state = InstallState::Staging { generation, source };
        }
        InstallEvent::Staged { generation, token, staged_dir, record, review } => {
            if matches!(machine.state, InstallState::Staging { generation: g, .. } if g == generation) {
                match now_ms.checked_add(REVIEW_TTL_MS) {
                    Some(expires_at_ms) => {
                        machine.state = InstallState::Reviewing {
                            token,
                            created_at_ms: now_ms,
                            expires_at_ms,
                            staged_dir,
                            record,
                            review,
                        };
                    }
                    None => {
                        effects.push(InstallEffect::RemoveStagingDir(staged_dir));
                        machine.state = InstallState::Failed {
                            reason: InstallFailure::Expired,
                            message: None,
                        };
                    }
                }
            } else {
                effects.push(InstallEffect::RemoveStagingDir(staged_dir));
            }
        }
        InstallEvent::StageFailed { generation, reason, message } => {
            if matches!(machine.state, InstallState::Staging { generation: g, .. } if g == generation) {
                machine.state = InstallState::Failed { reason, message };
            }
        }
        InstallEvent::Approve { token } => match std::mem::take(&mut machine.state) {
            InstallState::Reviewing {
                token: expected,
                created_at_ms,
                expires_at_ms,
                staged_dir,
                record,
                review,
            } => {
                if matches!(
                    review.compatibility.cause,
                    Some(
                        crate::UnsupportedCause::ManifestV2
                            | crate::UnsupportedCause::DisallowedPermission
                    )
                ) {
                    effects.push(InstallEffect::RemoveStagingDir(staged_dir));
                    effects.push(InstallEffect::RejectApproval(InstallFailure::Load));
                    machine.state = InstallState::Failed {
                        reason: InstallFailure::Load,
                        message: Some(if review.compatibility.cause == Some(crate::UnsupportedCause::ManifestV2) {
                            "Manifest V2 extensions are not supported in Chromium 156.".into()
                        } else {
                            "This extension requires a disallowed browser permission.".into()
                        }),
                    };
                } else if now_ms < created_at_ms
                    || now_ms >= expires_at_ms
                    || !constant_time_eq(expected.as_bytes(), token.as_bytes())
                {
                    effects.push(InstallEffect::RemoveStagingDir(staged_dir));
                    effects.push(InstallEffect::RejectApproval(InstallFailure::Expired));
                    machine.state = InstallState::Failed {
                        reason: InstallFailure::Expired,
                        message: None,
                    };
                } else {
                    effects.push(InstallEffect::VerifyAndSwap {
                        token: expected,
                        staged_dir: staged_dir.clone(),
                        record: record.clone(),
                        review,
                    });
                    machine.state = InstallState::Swapping { staged_dir, record };
                }
            }
            other => {
                machine.state = other;
                effects.push(InstallEffect::RejectApproval(InstallFailure::Expired));
            }
        },
        InstallEvent::SwapSucceeded => {
            if matches!(machine.state, InstallState::Swapping { .. }) {
                machine.state = InstallState::Idle;
            }
        }
        InstallEvent::SwapFailed { reason, message } => {
            if let InstallState::Swapping { staged_dir, .. } = &machine.state {
                effects.push(InstallEffect::RemoveStagingDir(staged_dir.clone()));
                machine.state = InstallState::Failed { reason, message };
            }
        }
        InstallEvent::Cancel => {
            if matches!(machine.state, InstallState::Swapping { .. }) {
                return effects;
            }
            if let InstallState::Reviewing { staged_dir, .. } = std::mem::take(&mut machine.state) {
                effects.push(InstallEffect::RemoveStagingDir(staged_dir));
            }
            machine.state = InstallState::Idle;
        }
        InstallEvent::ExtensionRemoved { id } => {
            if let InstallState::Reviewing { record, .. } = &machine.state
                && record.id == id
                && let InstallState::Reviewing { staged_dir, .. } = std::mem::take(&mut machine.state)
            {
                effects.push(InstallEffect::RemoveStagingDir(staged_dir));
                machine.state = InstallState::Idle;
            }
        }
    }
    effects
}