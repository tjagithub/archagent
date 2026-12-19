//! A repository with two layers and the state of its daemon, without a socket or a file watcher.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use archagent_store::{NewSession, Store};

use crate::Options;
use crate::state::State;

const CONFIG: &str = r#"
[[layer]]
name = "domain"
paths = ["src/domain/**"]

[[layer]]
name = "infra"
paths = ["src/infra/**"]
may_import = ["domain"]
"#;
/// Breaks the layers when written to `src/domain`.
pub(crate) const LEAK: &str = "import { db } from '../infra/db';\nexport const leak = db;\n";

pub(crate) struct Repo {
    _tmp: tempfile::TempDir,
    pub dir: PathBuf,
    pub state: Arc<State>,
}

pub(crate) fn git(dir: &Path, args: &[&str]) {
    let user = ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"];
    let out = Command::new("git").current_dir(dir).args(user).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

pub(crate) fn opts() -> Options {
    Options { workers: 2, queue: 8, ..Options::default() }
}

pub(crate) fn state(common: &Path, opts: Options) -> Arc<State> {
    State::new(common.into(), common.join("test.sock"), opts, Store::in_memory().unwrap()).unwrap()
}

impl Repo {
    pub fn new() -> Self {
        Self::with(opts())
    }

    pub fn with(opts: Options) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(tmp.path()).unwrap().join("repo");
        std::fs::create_dir(&dir).unwrap();
        git(&dir, &["init", "-q", "-b", "main"]);
        let state = state(&dir.join(".git"), opts);
        let repo = Self { _tmp: tmp, dir, state };
        repo.put("archagent.toml", CONFIG);
        repo.put(".gitignore", "gen/\n");
        repo.put("src/domain/order.ts", "export const order = 1;\n");
        repo.put("src/infra/db.ts", "export const db = 1;\n");
        git(&repo.dir, &["add", "."]);
        git(&repo.dir, &["commit", "-q", "-m", "base"]);
        repo
    }

    pub fn put(&self, path: &str, text: &str) {
        let p = self.dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// The ID of a new session in the repository.
    pub fn session(&self) -> String {
        let new = NewSession { worktree: self.dir.clone(), ..NewSession::default() };
        self.state.store.register(&new).unwrap().id
    }
}
