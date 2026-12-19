//! `update check`: only the binary the launcher runs replaces itself, and only with one that proved good.
//! `gh` and `cargo` are scripts first on `PATH`; git, shasum and tar are the real ones.

mod common;

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{Repo, git, put};
use serde_json::Value;

const GH: &str = r#"#!/bin/sh
root=$(dirname "$0")/..
if [ "$2" = view ]; then
    [ -f "$root/tag" ] && exec cat "$root/tag"
    cat "$root/why" >&2
    exit 1
fi
for dir; do :; done
cp "$root"/assets/* "$dir"
"#;
const CARGO: &str = r#"#!/bin/sh
root=$(dirname "$0")/..
if [ -f "$root/broken" ]; then
    echo "error: does not compile" >&2
    exit 101
fi
for target; do :; done
mkdir -p "$target/release"
printf '#!/bin/sh\necho built\n' > "$target/release/archagent"
chmod +x "$target/release/archagent"
"#;

/// The launcher's home with a copy of this build, and the stand-in tools beside it.
struct Home(tempfile::TempDir);

fn script(dir: &Path, path: &str, text: &str) {
    put(dir, path, text);
    std::fs::set_permissions(dir.join(path), PermissionsExt::from_mode(0o755)).unwrap();
}

impl Home {
    fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        script(home.path(), "tools/gh", GH);
        script(home.path(), "tools/cargo", CARGO);
        home.reset();
        home
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn bin(&self) -> PathBuf {
        self.path().join("bin/archagent")
    }

    /// Puts this build back as the launcher's binary.
    fn reset(&self) {
        std::fs::create_dir_all(self.path().join("bin")).unwrap();
        let _ = std::fs::remove_file(self.bin());
        std::fs::copy(env!("CARGO_BIN_EXE_archagent"), self.bin()).unwrap();
    }

    fn command(&self, args: &[&str], way: (&str, &str)) -> Command {
        let path = format!("{}:{}", self.path().join("tools").display(), std::env::var("PATH").unwrap());
        let mut c = Command::new(self.bin());
        for k in ["SOURCE", "BRANCH", "REPO", "SESSION", "VIEW", "NO_DAEMON"] {
            c.env_remove(format!("ARCHAGENT_{k}"));
        }
        for k in ["CLAUDE_CODE_SESSION_ID", "CLAUDE_PID", "CODEX_THREAD_ID"] {
            c.env_remove(k);
        }
        c.args(args).env("PATH", path).env("ARCHAGENT_HOME", self.path()).env(way.0, way.1).stdin(Stdio::null());
        c
    }

    /// Exit code and all output of `update check`.
    fn check(&self, way: (&str, &str)) -> (i32, String) {
        let out = self.command(&["update", "check"], way).output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.code().unwrap(), String::from_utf8(text).unwrap())
    }

    fn version(&self) -> String {
        let out = Command::new(self.bin()).arg("--version").output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    /// Publishes `tag` with a binary that says `version`.
    fn publish(&self, tag: &str, version: &str) {
        let dir = self.path().join("assets");
        let _ = std::fs::remove_dir_all(&dir);
        put(self.path(), "tag", tag);
        script(&dir, "archagent", &format!("#!/bin/sh\necho archagent {version}\n"));
        let os = if cfg!(target_os = "macos") { "apple-darwin" } else { "unknown-linux-gnu" };
        let asset = format!("archagent-{}-{os}.tar.gz", std::env::consts::ARCH);
        let pack = format!("tar -czf {asset} archagent && rm archagent && shasum -a 256 {asset} > {asset}.sha256");
        assert!(Command::new("sh").args(["-c", &pack]).current_dir(&dir).status().unwrap().success());
    }
}

const RELEASES: (&str, &str) = ("ARCHAGENT_REPO", "example/none");

#[test]
fn a_binary_outside_the_home_does_not_update() {
    let home = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_archagent"))
        .args(["update", "check"])
        .env("ARCHAGENT_HOME", home.path())
        .env("ARCHAGENT_REPO", "example/none")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("only the binary that plugin/bin/archagent runs"), "{err}");
    assert!(std::fs::read_dir(home.path()).unwrap().next().is_none(), "nothing written to the home");
}

#[test]
fn a_newer_release_replaces_the_binary() {
    let h = Home::new();
    h.publish("v99.0.0", "99.0.0");
    let (code, out) = h.check(RELEASES);
    assert!(code == 0 && out.contains("updated from an unknown source to v99.0.0"), "{out}");
    assert_eq!(h.version(), "archagent 99.0.0");
    h.reset();
    assert_eq!(h.check(RELEASES), (0, "archagent is up to date (v99.0.0)\n".into()), "it is not fetched twice");
}

#[test]
fn a_release_that_is_not_newer_or_not_there_changes_nothing() {
    let h = Home::new();
    let own = h.version();
    put(h.path(), "why", "release not found\n");
    let (code, out) = h.check(RELEASES);
    assert!(code == 0 && out.starts_with("archagent is up to date"), "{out}");
    h.publish(&own.replace("archagent ", "v"), "0.0.0");
    let (code, out) = h.check(RELEASES);
    assert!(code == 0 && out.starts_with("archagent is up to date"), "{out}");
    assert_eq!(h.version(), own);
}

#[test]
fn a_release_that_cannot_be_trusted_is_not_installed() {
    let h = Home::new();
    let own = h.version();
    let refused = |why: &str| {
        let (code, out) = h.check(RELEASES);
        assert!(code == 2 && out.contains(why), "{why}: {out}");
        assert_eq!(h.version(), own, "{why}");
        assert!(!h.path().join("bin/archagent.from").exists(), "{why}");
    };
    put(h.path(), "why", "not logged in\n");
    refused("gh: not logged in");
    for other in ["98.0.0", "199.0.0"] {
        h.publish("v99.0.0", other);
        refused(&format!("of v99.0.0 says archagent {other}"));
    }
    h.publish("v99.0.0", "99.0.0");
    let assets = std::fs::read_dir(h.path().join("assets")).unwrap().map(|f| f.unwrap().path());
    let archive = assets.into_iter().find(|p| p.extension().is_some_and(|e| e == "gz")).unwrap();
    std::fs::write(&archive, "changed on the way").unwrap();
    refused("shasum: ");
}

fn head(r: &Repo) -> String {
    let out = Command::new("git").current_dir(r.path()).args(["rev-parse", "HEAD"]).output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn a_branch_is_built_again_for_each_commit_and_a_broken_build_is_not_installed() {
    let (h, r) = (Home::new(), Repo::new());
    let way = ("ARCHAGENT_SOURCE", r.path().to_str().unwrap());
    let first = head(&r);
    let (code, out) = h.check(way);
    assert!(code == 0 && out.contains(&format!("to {first}")), "{out}");
    assert_eq!(h.version(), "built");
    assert_eq!(std::fs::read_to_string(h.path().join("bin/archagent.from")).unwrap(), first);

    h.reset();
    git(r.path(), &["commit", "-q", "--allow-empty", "-m", "next"]);
    put(h.path(), "broken", "");
    let (code, out) = h.check(way);
    assert!(code == 2 && out.contains("build.log"), "{out}");
    assert_eq!(std::fs::read_to_string(h.path().join("build.log")).unwrap(), "error: does not compile\n");
    assert_ne!(h.version(), "built");

    std::fs::remove_file(h.path().join("broken")).unwrap();
    let (code, out) = h.check(way);
    assert!(code == 0 && out.contains(&format!("from {first} to {}", head(&r))), "{out}");
    assert_eq!(h.version(), "built");
}

#[test]
fn a_session_sees_that_the_update_in_the_background_failed() {
    let (h, r) = (Home::new(), Repo::new());
    let way = ("ARCHAGENT_SOURCE", r.path().to_str().unwrap());
    put(h.path(), "broken", "");
    let run = |args: &[&str]| {
        let out = h.command(args, way).current_dir(r.path()).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let id = run(&["session", "register"]);
    let mut watch = h.command(&["--json", "session", "watch", &id], way);
    let mut child = watch.current_dir(r.path()).stdout(Stdio::piped()).spawn().unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut notes = lines.map(|l| serde_json::from_str::<Value>(&l.unwrap()).unwrap()["update"].clone());
    let failed = notes.find(|n| n.as_str().is_some_and(|n| n.contains("failed"))).unwrap();
    let expected = format!("the update to {} failed: see ", &head(&r)[..8]);
    assert!(failed.as_str().unwrap().starts_with(&expected), "{failed}");
    run(&["daemon", "stop"]);
    child.wait().unwrap();
}
