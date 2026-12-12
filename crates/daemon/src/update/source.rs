//! Builds from source: a branch of a checkout or a git URL, fetched into a clone of the home, so what the checkout
//! has checked out or not committed never counts.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::cmd::run;

pub(crate) struct Source {
    pub(crate) source: OsString,
    pub(crate) branch: String,
}

impl Source {
    /// The branch's commit.
    pub(crate) fn want(&self) -> Result<Option<String>, String> {
        let line =
            run(Command::new("git").arg("ls-remote").arg(&self.source).arg(format!("refs/heads/{}", self.branch)))?;
        match line.split_whitespace().next() {
            Some(head) => Ok(Some(head.to_owned())),
            None => Err(format!("{} has no branch {}", self.source.to_string_lossy(), self.branch)),
        }
    }

    /// Fetches the branch into the home's clone and builds it; gives the binary and the commit it was built from.
    pub(crate) fn fetch(&self, home: &Path, _: &str) -> Result<(PathBuf, String), String> {
        let src = home.join("src");
        if !src.join(".git").exists() {
            let tmp = home.join(format!("src.{}", std::process::id()));
            run(Command::new("git").args(["clone", "-q", "--no-checkout"]).arg(&self.source).arg(&tmp))?;
            if fs::rename(&tmp, &src).is_err() {
                let _ = fs::remove_dir_all(&tmp);
            }
        }
        let git = || {
            let mut cmd = Command::new("git");
            cmd.arg("-C").arg(&src);
            cmd
        };
        run(git().args(["fetch", "-q"]).arg(&self.source).arg(&self.branch))?;
        run(git().args(["checkout", "-q", "--detach", "--force", "FETCH_HEAD"]))?;
        let head = run(git().args(["rev-parse", "HEAD"]))?;
        let log = home.join("build.log");
        let out = fs::File::create(&log).map_err(|e| format!("{}: {e}", log.display()))?;
        let err = out.try_clone().map_err(|e| e.to_string())?;
        let target = home.join("target");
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
        Ok((target.join("release").join("archagent"), head))
    }
}
