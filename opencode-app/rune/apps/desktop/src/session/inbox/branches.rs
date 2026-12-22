use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use opencode_kit::servers::ServerKey;
use rune::Tx;

use crate::Source;

const BRANCH_BATCH: usize = 4;
const GIT_FILE_MAX_BYTES: u64 = 4096;
pub(super) const BRANCH_RETRY_DELAY: f64 = 1.0;
pub(super) const BRANCH_RETRY_MAX_DELAY: f64 = 4.0;
pub(super) const BRANCH_RETRY_LIMIT: u32 = 2;
const CHECKOUT_PLACEHOLDER_DELAY: f64 = 0.25;

type BranchKey = (ServerKey, String);

fn branch_key(server: &ServerKey, dir: &str) -> BranchKey {
    (server.clone(), opencode_servers::home::same_directory_key(dir))
}

fn read_local_git_branch(dir: &Path) -> Option<String> {
    let head = find_git_head(dir)?;
    let content = read_bounded(&head)?;
    let target = content.trim().strip_prefix("ref:")?.trim();
    let branch = target.strip_prefix("refs/heads/")?.trim();
    (!branch.is_empty()).then(|| branch.to_owned())
}

fn find_git_head(dir: &Path) -> Option<PathBuf> {
    for ancestor in dir.ancestors() {
        let dot_git = ancestor.join(".git");
        let Ok(meta) = std::fs::metadata(&dot_git) else {
            continue;
        };
        if meta.is_dir() {
            return Some(dot_git.join("HEAD"));
        }
        if meta.is_file() {
            let text = read_bounded(&dot_git)?;
            let raw = text.lines().find_map(|line| line.trim().strip_prefix("gitdir:"))?.trim();
            if raw.is_empty() {
                return None;
            }
            let gitdir = Path::new(raw);
            let resolved = if gitdir.is_absolute() { gitdir.to_path_buf() } else { ancestor.join(gitdir) };
            return Some(resolved.join("HEAD"));
        }
    }
    None
}

fn read_bounded(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut buf = String::new();
    file.take(GIT_FILE_MAX_BYTES).read_to_string(&mut buf).ok()?;
    Some(buf)
}

#[derive(Clone, Debug, PartialEq)]
enum Branch {
    Observed,
    LocalReading,
    Queued { failures: u32, since: Option<f64>, skeleton: bool },
    Loading { failures: u32, since: f64, skeleton: bool },
    Retrying { failures: u32, due: f64, since: f64, skeleton: bool, dir: String },
    Ok(Option<String>),
    Failed,
}

type BranchResult = (ServerKey, String, Result<Option<String>, ()>);

#[derive(Clone, Copy, Default, PartialEq)]
enum BranchWake {
    #[default]
    Idle,
    Armed(f64),
}

#[derive(Default)]
pub struct Branches {
    by_dir: HashMap<BranchKey, Branch>,
    queue: Vec<(BranchKey, String)>,
    local_observed: Vec<(BranchKey, String)>,
    landed: Arc<Mutex<Vec<BranchResult>>>,
    wake: BranchWake,
}

impl Branches {
    pub fn get(&self, server: &ServerKey, dir: &str) -> Option<&str> {
        match self.by_dir.get(&branch_key(server, dir)) {
            Some(Branch::Ok(b)) => b.as_deref(),
            _ => None,
        }
    }

    pub fn settled(&self, server: &ServerKey, dir: &str) -> bool {
        matches!(self.by_dir.get(&branch_key(server, dir)), Some(Branch::Ok(_) | Branch::Failed))
    }

    pub fn skeleton(&self, server: &ServerKey, dir: &str) -> bool {
        matches!(
            self.by_dir.get(&branch_key(server, dir)),
            Some(Branch::Queued { skeleton: true, .. } | Branch::Loading { skeleton: true, .. } | Branch::Retrying { skeleton: true, .. })
        )
    }

    pub(super) fn observe(&mut self, server: &ServerKey, dirs: impl IntoIterator<Item = String>) {
        for dir in dirs {
            if dir.is_empty() {
                continue;
            }
            let k = branch_key(server, &dir);
            if !self.by_dir.contains_key(&k) {
                self.by_dir.insert(k.clone(), Branch::Observed);
                self.local_observed.push((k, dir));
            }
        }
    }

    pub(super) fn enqueue_draft(&mut self, server: &ServerKey, dir: Option<String>) {
        let Some(dir) = dir.filter(|d| !d.is_empty()) else { return };
        let k = branch_key(server, &dir);
        if matches!(self.by_dir.get(&k), None | Some(Branch::Observed | Branch::LocalReading)) {
            self.by_dir.insert(k.clone(), Branch::Queued { failures: 0, since: None, skeleton: false });
            self.queue.push((k, dir));
        }
    }

    pub(crate) fn enqueue(&mut self, server: &ServerKey, dirs: impl IntoIterator<Item = String>) {
        for dir in dirs {
            if dir.is_empty() {
                continue;
            }
            let k = branch_key(server, &dir);
            if !matches!(self.by_dir.get(&k), None | Some(Branch::Observed | Branch::LocalReading | Branch::Failed)) {
                continue;
            }
            self.by_dir.insert(k.clone(), Branch::Queued { failures: 0, since: None, skeleton: false });
            self.queue.push((k, dir));
        }
    }

    pub fn updated(&mut self, server: &ServerKey, dir: &str, branch: Option<String>) {
        if !dir.is_empty() {
            self.by_dir.insert(branch_key(server, dir), Branch::Ok(branch));
        }
    }

    pub fn reconnected(&mut self, server: &ServerKey) {
        for ((srv, _), b) in &mut self.by_dir {
            if srv == server && *b == Branch::Failed {
                *b = Branch::Observed;
            }
        }
    }

    fn loading(&self) -> usize {
        self.by_dir.values().filter(|b| matches!(b, Branch::Loading { .. })).count()
    }

    pub(super) fn poll(&mut self, server_key: &ServerKey, s: &Source, waker: Option<&rune::Waker>, now: f64, tx: &mut Tx) -> bool {
        let landed = std::mem::take(&mut *self.landed.lock().unwrap_or_else(|e| e.into_inner()));
        let mut changed = !landed.is_empty();
        for (srv, dir, result) in landed {
            let k = branch_key(&srv, &dir);
            match self.by_dir.get(&k).cloned() {
                Some(Branch::LocalReading) => {
                    if let Ok(branch) = result {
                        self.by_dir.insert(k, Branch::Ok(branch));
                    }
                }
                Some(Branch::Loading { failures, since, skeleton }) => {
                    let next = match result {
                        Ok(branch) => Branch::Ok(branch),
                        Err(()) if failures >= BRANCH_RETRY_LIMIT => Branch::Failed,
                        Err(()) => {
                            let delay = (BRANCH_RETRY_DELAY * f64::from(1u32 << failures)).min(BRANCH_RETRY_MAX_DELAY);
                            Branch::Retrying { failures: failures + 1, due: now + delay, since, skeleton, dir }
                        }
                    };
                    self.by_dir.insert(k, next);
                }
                _ => {}
            }
        }
        let mut next_due = None::<f64>;
        let mut note_due = |due: f64| next_due = Some(next_due.map_or(due, |d| d.min(due)));
        for (k, b) in &mut self.by_dir {
            match b {
                Branch::Queued { since, skeleton, .. } => {
                    let t = *since.get_or_insert(now);
                    if !*skeleton {
                        if now - t >= CHECKOUT_PLACEHOLDER_DELAY {
                            *skeleton = true;
                            changed = true;
                        } else {
                            note_due(t + CHECKOUT_PLACEHOLDER_DELAY);
                        }
                    }
                }
                Branch::Loading { since, skeleton, .. } if !*skeleton => {
                    if now - *since >= CHECKOUT_PLACEHOLDER_DELAY {
                        *skeleton = true;
                        changed = true;
                    } else {
                        note_due(*since + CHECKOUT_PLACEHOLDER_DELAY);
                    }
                }
                Branch::Retrying { failures, due, since, skeleton, dir } => {
                    if !*skeleton {
                        if now - *since >= CHECKOUT_PLACEHOLDER_DELAY {
                            *skeleton = true;
                            changed = true;
                        } else {
                            note_due(*since + CHECKOUT_PLACEHOLDER_DELAY);
                        }
                    }
                    if *due <= now + 1e-9 {
                        let raw = dir.clone();
                        *b = Branch::Queued { failures: *failures, since: Some(*since), skeleton: *skeleton };
                        self.queue.push((k.clone(), raw));
                    } else {
                        note_due(*due);
                    }
                }
                _ => {}
            }
        }
        match (self.wake, next_due) {
            (_, None) => self.wake = BranchWake::Idle,
            (BranchWake::Armed(prev), Some(due)) if prev > now + 1e-9 && prev <= due + 1e-9 => {}
            (_, Some(due)) => {
                self.wake = BranchWake::Armed(due);
                tx.wake_at(due);
            }
        }
        let Source::Live { server, .. } = s else {
            for (k, _) in self.queue.drain(..) {
                self.by_dir.insert(k, Branch::Ok(None));
                changed = true;
            }
            self.local_observed.clear();
            return changed;
        };
        let mut local_batch: Vec<(ServerKey, String)> = Vec::new();
        let mut i = 0;
        while i < self.local_observed.len() {
            if self.local_observed[i].0.0 != *server_key {
                i += 1;
                continue;
            }
            let (k, dir) = self.local_observed.remove(i);
            if server.is_local() && self.by_dir.get(&k) == Some(&Branch::Observed) {
                self.by_dir.insert(k, Branch::LocalReading);
                local_batch.push((server_key.clone(), dir));
            }
        }
        if !local_batch.is_empty() {
            let keys: Vec<BranchKey> = local_batch.iter().map(|(srv, dir)| branch_key(srv, dir)).collect();
            let (landed, wake) = (Arc::clone(&self.landed), waker.cloned());
            let spawned = rune::task::spawn("inbox-local-branch", move || {
                let results: Vec<BranchResult> = local_batch
                    .into_iter()
                    .map(|(srv, dir)| {
                        let branch = read_local_git_branch(Path::new(&dir));
                        (srv, dir, Ok(branch))
                    })
                    .collect();
                landed.lock().unwrap_or_else(|e| e.into_inner()).extend(results);
                if let Some(w) = wake {
                    w();
                }
            });
            if spawned.is_err() {
                for k in keys {
                    if self.by_dir.get(&k) == Some(&Branch::LocalReading) {
                        self.by_dir.insert(k, Branch::Observed);
                    }
                }
            }
        }
        while self.loading() < BRANCH_BATCH {
            let Some(pos) = self.queue.iter().position(|((srv, _), _)| srv == server_key) else { break };
            let (k, dir) = self.queue.remove(pos);
            let Some(Branch::Queued { failures, since, skeleton }) = self.by_dir.get(&k).cloned() else { continue };
            let since = since.unwrap_or(now);
            let skeleton = skeleton || now - since >= CHECKOUT_PLACEHOLDER_DELAY;
            if !skeleton {
                tx.wake_after(Duration::from_secs_f64((since + CHECKOUT_PLACEHOLDER_DELAY - now).max(0.0)));
            }
            self.by_dir.insert(k.clone(), Branch::Loading { failures, since, skeleton });
            let (server, landed, wake) = (server.clone(), Arc::clone(&self.landed), waker.cloned());
            let (srv_spawn, dir_spawn) = (server_key.clone(), dir.clone());
            let spawned = rune::task::spawn("inbox-branch", move || {
                let path = format!("/api/vcs?location%5Bdirectory%5D={}", crate::switcher::encode(&dir_spawn));
                let result = server.get(&path).map_err(|_| ()).map(|v| {
                    let data = v.get("data").unwrap_or(&v);
                    data["branch"]["current"].as_str().map(str::to_owned)
                });
                landed.lock().unwrap_or_else(|e| e.into_inner()).push((srv_spawn, dir_spawn, result));
                if let Some(w) = wake {
                    w();
                }
            });
            if spawned.is_err() {
                self.by_dir.insert(k, Branch::Failed);
                break;
            }
        }
        changed
    }
}