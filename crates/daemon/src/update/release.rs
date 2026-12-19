//! Releases: the latest GitHub release of a repository, through `gh` as the repository may be private.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::cmd::run;

pub(crate) struct Release {
    pub(crate) repo: String,
}

impl Release {
    /// The latest release's tag, asked at most once a day unless `now`. None when there is no release yet, it is the
    /// version that runs, or the last answer is younger than a day.
    pub(crate) fn want(&self, home: &Path, now: bool) -> Result<Option<String>, String> {
        let mark = home.join("checked");
        let age = fs::metadata(&mark).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if !now && age.is_some_and(|age| age < DAY) {
            return Ok(None);
        }
        let view = ["release", "view", "--repo", &self.repo, "--json", "tagName", "--jq", ".tagName"];
        let tag = match run(Command::new("gh").args(view)) {
            Ok(tag) => Some(tag),
            Err(why) if why.contains("release not found") => None,
            Err(why) => return Err(why),
        };
        let _ = fs::write(&mark, tag.as_deref().unwrap_or_default());
        Ok(tag.filter(|tag| tag.trim_start_matches('v') != env!("CARGO_PKG_VERSION")))
    }

    /// Downloads the tag's archive for this machine. Its binary must say the tag's version, or it is not used.
    pub(crate) fn fetch(&self, home: &Path, tag: &str) -> Result<(PathBuf, String), String> {
        let dir = home.join("download");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let asset = format!("archagent-{}.tar.gz", target());
        let sum = format!("{asset}.sha256");
        let get = ["release", "download", tag, "--repo", &self.repo, "--pattern", &asset, "--pattern", &sum, "--dir"];
        run(Command::new("gh").args(get).arg(&dir))?;
        // Linux may lack shasum; only a missing program falls back.
        match run(Command::new("shasum").args(["-a", "256", "-c", &sum]).current_dir(&dir)) {
            Err(why) if why.ends_with("(os error 2)") => {
                run(Command::new("sha256sum").args(["-c", &sum]).current_dir(&dir))
            }
            checked => checked,
        }?;
        run(Command::new("tar").arg("-xzf").arg(dir.join(&asset)).arg("-C").arg(&dir))?;
        let bin = dir.join("archagent");
        let version = run(Command::new(&bin).arg("--version"))?;
        if version.split_whitespace().last() != Some(tag.trim_start_matches('v')) {
            return Err(format!("{asset} of {tag} says {version}"));
        }
        Ok((bin, tag.to_owned()))
    }
}

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// The target triple the release names its archive after.
pub(crate) fn target() -> String {
    let os = match std::env::consts::OS {
        "macos" => "apple-darwin",
        "linux" => "unknown-linux-gnu",
        os => os,
    };
    format!("{}-{os}", std::env::consts::ARCH)
}
