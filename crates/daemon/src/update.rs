//! Self-update: a daemon run from the launcher's binary rebuilds archagent when a branch of its source moves.
//! A client of the new binary has another build ID and replaces this daemon; until then the old one keeps checking.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::lock;

/// Where the launcher keeps the binary, its clone, its build and the log, and the branch it follows.
pub(crate) struct Update {
    home: PathBuf,
    source: OsString,
    branch: String,
    now: Mutex<Now>,
}

#[derive(Default)]
enum Now {
    #[default]
    Idle,
    Checking,
    Building(String),
    /// The commit whose build failed, so it is not tried again, and what to read.
    Failed(String, String),
}

impl Update {
    /// None unless this process runs `$ARCHAGENT_HOME/bin/archagent`: test and development builds never replace
    /// themselves.
    pub(crate) fn from_env() -> Option<Self> {
        let var = |k| std::env::var_os(k).filter(|v| !v.is_empty());
        let (home, source) = (PathBuf::from(var("ARCHAGENT_HOME")?), var("ARCHAGENT_SOURCE")?);
        let branch = var("ARCHAGENT_BRANCH").and_then(|b| b.into_string().ok()).unwrap_or_else(|| "main".into());
        let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
        let ours = exe == home.join("bin").join("archagent").canonicalize().ok()?;
        ours.then(|| Self { home, source, branch, now: Mutex::default() })
    }

    /// For the user: what the update does now. None while nothing does.
    pub(crate) fn note(&self) -> Option<String> {
        match &*lock(&self.now) {
            Now::Idle | Now::Checking => None,
            Now::Building(sha) => Some(format!("updating archagent to {sha}")),
            Now::Failed(sha, why) => Some(format!("the update to {sha} failed: {why}")),
        }
    }

    fn key(&self) -> PathBuf {
        self.home.join("bin").join("archagent.commit")
    }

    fn built(&self, head: &str) -> bool {
        fs::read_to_string(self.key()).is_ok_and(|k| k.trim() == head)
    }

    /// Checks the branch, then builds it unless the binary or a failed build already has that commit.
    fn run(&self, before: Now, changed: &dyn Fn()) -> Now {
        let line =
            match git(None, ["ls-remote".into(), self.source.clone(), format!("refs/heads/{}", self.branch).into()]) {
                Ok(line) => line,
                Err(why) => return Now::Failed(self.branch.clone(), why),
            };
        let Some(head) = line.split_whitespace().next().map(str::to_owned) else {
            return Now::Failed(self.branch.clone(), format!("{:?} has no branch {}", self.source, self.branch));
        };
        let sha: String = head.chars().take(8).collect();
        if let Now::Failed(failed, _) = &before
            && *failed == sha
        {
            return before;
        }
        if self.built(&head) {
            return Now::Idle;
        }
        *lock(&self.now) = Now::Building(sha.clone());
        changed();
        // Daemons of other repositories share the clone; the second finds the work done.
        let held = crate::open_lock(&self.home.join("update.lock")).and_then(|f| f.lock().map(|()| f));
        if let Err(e) = held {
            return Now::Failed(sha, e.to_string());
        }
        if self.built(&head) {
            return Now::Idle;
        }
        self.build().map_or_else(|why| Now::Failed(sha, why), |()| Now::Idle)
    }

    /// Fetches the branch into the home's clone, builds it, then renames the binary over the old one.
    fn build(&self) -> Result<(), String> {
        let src = self.home.join("src");
        if !src.join(".git").exists() {
            let tmp = self.home.join(format!("src.{}", std::process::id()));
            git(None, ["clone".into(), "-q".into(), "--no-checkout".into(), self.source.clone(), tmp.clone().into()])?;
            if fs::rename(&tmp, &src).is_err() {
                let _ = fs::remove_dir_all(&tmp);
            }
        }
        git(
            Some(&src),
            ["fetch", "-q"].map(OsString::from).into_iter().chain([self.source.clone(), self.branch.clone().into()]),
        )?;
        git(Some(&src), ["checkout", "-q", "--detach", "--force", "FETCH_HEAD"].map(OsString::from))?;
        let head = git(Some(&src), ["rev-parse", "HEAD"].map(OsString::from))?;
        let log = self.home.join("build.log");
        let out = fs::File::create(&log).map_err(|e| format!("{}: {e}", log.display()))?;
        let err = out.try_clone().map_err(|e| e.to_string())?;
        let target = self.home.join("target");
        let status = Command::new("cargo")
            .args(["build", "--release", "--quiet", "-p", "archagent", "--manifest-path"])
            .arg(src.join("Cargo.toml"))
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
        fs::write(self.key(), head.trim()).map_err(io)
    }
}

/// Runs git and gives its first line of output, or its error text.
fn git(dir: Option<&Path>, args: impl IntoIterator<Item = OsString>) -> Result<String, String> {
    let mut cmd = Command::new("git");
    if let Some(dir) = dir {
        cmd.arg("-C").arg(dir);
    }
    let out = cmd.args(args).stdin(Stdio::null()).output().map_err(|e| format!("git: {e}"))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).lines().next().unwrap_or_default().to_owned();
    if out.status.success() { Ok(text(&out.stdout)) } else { Err(format!("git: {}", text(&out.stderr))) }
}

/// Checks the branch in the background unless a check runs; calls `changed` as the note changes.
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
