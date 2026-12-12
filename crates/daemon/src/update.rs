//! Self-update: the launcher's binary is replaced by the latest release, or by a build of a branch when
//! `ARCHAGENT_SOURCE` is set. A client of the new binary has another build ID and replaces this daemon.

mod cmd;
mod release;
mod source;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::lock;
use release::Release;
use source::Source;

/// Where the launcher keeps the binary and what it follows.
pub(crate) struct Update {
    home: PathBuf,
    way: Way,
    now: Mutex<Now>,
}

enum Way {
    Release(Release),
    Source(Source),
}

#[derive(Default)]
enum Now {
    #[default]
    Idle,
    Checking,
    Building(String),
    /// What failed, so it is not tried again, and why.
    Failed(String, String),
}

impl Way {
    fn want(&self, home: &Path) -> Result<Option<String>, String> {
        match self {
            Way::Release(r) => r.want(home),
            Way::Source(s) => s.want(),
        }
    }

    fn fetch(&self, home: &Path, want: &str) -> Result<(PathBuf, String), String> {
        match self {
            Way::Release(r) => r.fetch(home, want),
            Way::Source(s) => s.fetch(home, want),
        }
    }

    fn what(&self) -> String {
        match self {
            Way::Release(r) => format!("the latest release of {}", r.repo),
            Way::Source(s) => s.branch.clone(),
        }
    }
}

impl Update {
    /// None unless this process runs `$ARCHAGENT_HOME/bin/archagent`: test and development builds never replace
    /// themselves.
    pub(crate) fn from_env() -> Option<Self> {
        let var = |k| std::env::var_os(k).filter(|v| !v.is_empty());
        let home = PathBuf::from(var("ARCHAGENT_HOME")?);
        let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
        if exe != home.join("bin").join("archagent").canonicalize().ok()? {
            return None;
        }
        let way = match var("ARCHAGENT_SOURCE") {
            Some(source) => {
                let branch =
                    var("ARCHAGENT_BRANCH").and_then(|b| b.into_string().ok()).unwrap_or_else(|| "main".into());
                Way::Source(Source { source, branch })
            }
            None => Way::Release(Release { repo: var("ARCHAGENT_REPO")?.into_string().ok()? }),
        };
        Some(Self { home, way, now: Mutex::default() })
    }

    /// For the user: what the update does now. None while nothing does.
    pub(crate) fn note(&self) -> Option<String> {
        match &*lock(&self.now) {
            Now::Idle | Now::Checking => None,
            Now::Building(name) => Some(format!("updating archagent to {name}")),
            Now::Failed(name, why) => Some(format!("the update to {name} failed: {why}")),
        }
    }

    /// What the binary was built or downloaded from: a commit or a release tag.
    fn key(&self) -> PathBuf {
        self.home.join("bin").join("archagent.from")
    }

    fn has(&self, want: &str) -> bool {
        fs::read_to_string(self.key()).is_ok_and(|k| k.trim() == want)
    }

    /// Asks what is wanted, then fetches it unless the binary or a failed try already has it.
    fn run(&self, before: Now, changed: &dyn Fn()) -> Now {
        let want = match self.way.want(&self.home) {
            Ok(Some(want)) => want,
            Ok(None) if matches!(before, Now::Failed(..)) => return before,
            Ok(None) => return Now::Idle,
            Err(why) => return Now::Failed(self.way.what(), why),
        };
        let name = if want.len() == 40 { want[..8].to_owned() } else { want.clone() };
        if let Now::Failed(failed, _) = &before
            && *failed == name
        {
            return before;
        }
        if self.has(&want) {
            return Now::Idle;
        }
        *lock(&self.now) = Now::Building(name.clone());
        changed();
        // Daemons of other repositories share the home; the second finds the work done.
        let held = crate::open_lock(&self.home.join("update.lock")).and_then(|f| f.lock().map(|()| f));
        if let Err(e) = held {
            return Now::Failed(name, e.to_string());
        }
        if self.has(&want) {
            return Now::Idle;
        }
        let done = self.way.fetch(&self.home, &want).and_then(|(bin, from)| self.swap(&bin, &from));
        done.map_or_else(|why| Now::Failed(name, why), |()| Now::Idle)
    }

    /// Renames the new binary over the old one, which the running daemon keeps open.
    fn swap(&self, new: &Path, from: &str) -> Result<(), String> {
        let bin = self.home.join("bin").join("archagent");
        let next = bin.with_extension(std::process::id().to_string());
        let io = |e: std::io::Error| format!("{}: {e}", bin.display());
        fs::copy(new, &next).map_err(io)?;
        fs::rename(&next, &bin).map_err(io)?;
        fs::write(self.key(), from).map_err(io)
    }
}

/// Checks in the background unless a check runs; calls `changed` as the note changes.
pub(crate) fn check(update: &Arc<Update>, changed: impl Fn() + Send + 'static) {
    let before = {
        let mut now = lock(&update.now);
        if matches!(*now, Now::Checking | Now::Building(_)) {
            return;
        }
        std::mem::replace(&mut *now, Now::Checking)
    };
    let update = update.clone();
    thread::spawn(move || {
        let next = update.run(before, &changed);
        *lock(&update.now) = next;
        changed();
    });
}
