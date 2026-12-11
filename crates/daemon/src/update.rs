//! Self-update: a daemon run from the launcher's binary rebuilds archagent when its source moves to another commit.
//! A client of the new binary has another build ID and replaces this daemon; until then the old one keeps checking.

use std::fs::{self, File};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

use archagent_snapshot::{Repo, Spec};

use crate::lock;

/// Where the launcher keeps the binary, its build and the log, and the checkout it builds from.
pub(crate) struct Update {
    home: PathBuf,
    source: PathBuf,
    now: Mutex<Now>,
}

#[derive(Default)]
enum Now {
    #[default]
    Idle,
    Building(String),
    /// The commit whose build failed, so it is not tried again, and what to read.
    Failed(String, String),
}

impl Update {
    /// None unless this process runs `$ARCHAGENT_HOME/bin/archagent`: test and development builds never replace
    /// themselves.
    pub(crate) fn from_env() -> Option<Self> {
        let var = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let (home, source) = (var("ARCHAGENT_HOME")?, var("ARCHAGENT_SOURCE")?);
        let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
        let ours = exe == home.join("bin").join("archagent").canonicalize().ok()?;
        ours.then(|| Self { home, source, now: Mutex::default() })
    }

    /// For the user: what the update does now. None while nothing does.
    pub(crate) fn note(&self) -> Option<String> {
        match &*lock(&self.now) {
            Now::Idle => None,
            Now::Building(sha) => Some(format!("updating archagent to {sha}")),
            Now::Failed(sha, why) => Some(format!("the update to {sha} failed: {why}")),
        }
    }

    fn key(&self) -> PathBuf {
        self.home.join("bin").join("archagent.commit")
    }

    /// The source's commit when the binary was not built from it yet and no build of it runs or failed.
    fn wanted(&self) -> Option<String> {
        let head = Repo::discover(&self.source, "main").ok()?.resolve(&Spec::Head).ok()??.0;
        if fs::read_to_string(self.key()).is_ok_and(|k| k.trim() == head) {
            return None;
        }
        let mut now = lock(&self.now);
        let sha: String = head.chars().take(8).collect();
        match &*now {
            Now::Building(_) => return None,
            Now::Failed(failed, _) if *failed == sha => return None,
            _ => *now = Now::Building(sha),
        }
        Some(head)
    }

    /// Builds into the home's target directory, then renames the binary over the old one. Cargo's lock keeps two
    /// daemons from building at once.
    fn build(&self, head: &str) -> Result<(), String> {
        let log = self.home.join("build.log");
        let out = File::create(&log).map_err(|e| format!("{}: {e}", log.display()))?;
        let err = out.try_clone().map_err(|e| e.to_string())?;
        let target = self.home.join("target");
        let status = Command::new("cargo")
            .args(["build", "--release", "--quiet", "-p", "archagent", "--manifest-path"])
            .arg(self.source.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(&target)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            .status()
            .map_err(|e| format!("cargo: {e}"))?;
        if !status.success() {
            return Err(format!("see {}", log.display()));
        }
        let bin = self.home.join("bin").join("archagent");
        let next = bin.with_extension(std::process::id().to_string());
        let io = |e: std::io::Error| format!("{}: {e}", bin.display());
        fs::copy(target.join("release").join("archagent"), &next).map_err(io)?;
        fs::rename(&next, &bin).map_err(io)?;
        fs::write(self.key(), head).map_err(io)
    }
}

/// Starts a build when the source moved on, and calls `changed` as the note changes. The daemon goes on checking with
/// the binary it runs.
pub(crate) fn check(update: &Arc<Update>, changed: impl Fn() + Send + 'static) {
    let Some(head) = update.wanted() else { return };
    changed();
    let update = update.clone();
    thread::spawn(move || {
        let done = update.build(&head);
        let sha = head.chars().take(8).collect();
        *lock(&update.now) = done.map_or_else(|why| Now::Failed(sha, why), |()| Now::Idle);
        changed();
    });
}
