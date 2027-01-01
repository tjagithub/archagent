//! Generators of engine output, a scripted `Port`, and throwaway git repositories for the hook's tests.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use archagent_core::claims::{Holder, Joined};
use archagent_core::delivery::{Group, Selection, Summary};
use archagent_core::finding::{Location, Metric};
use archagent_core::{Compared, Finding, Level, Status};
use archagent_engine::{CheckOutput, Engine, Hidden, Notice};
use mockall::mock;
use proptest::prelude::*;

use crate::Port;

pub fn level() -> impl Strategy<Value = Level> {
    prop_oneof![Just(Level::Off), Just(Level::Observe), Just(Level::Warn), Just(Level::Enforce)]
}

pub fn status() -> impl Strategy<Value = Status> {
    prop_oneof![
        Just(Status::New),
        Just(Status::Worsened),
        Just(Status::Unchanged),
        Just(Status::Improved),
        Just(Status::Resolved)
    ]
}

fn metric() -> impl Strategy<Value = Metric> {
    ("[a-z]{3,8}", -1e6f64..1e6, 0f64..100.0).prop_map(|(name, value, budget)| Metric { name, value, budget })
}

fn location() -> impl Strategy<Value = Location> {
    ("[a-z]{1,6}\\.rs", 1u32..500, prop::option::of("[a-z ]{1,10}")).prop_map(|(path, line, note)| Location {
        path,
        line,
        note,
    })
}

pub fn compared() -> impl Strategy<Value = Compared> {
    let place = ("[a-z]{1,6}(/[a-z]{1,6}){0,2}\\.rs", 1u32..5000, "[A-Za-z][A-Za-z ]{0,30}", level());
    let extra = (prop::option::of(metric()), prop::collection::vec(location(), 0..3), prop::option::of("[a-z ]{1,20}"));
    let views = prop::collection::vec("[a-z]{1,6}", 0..3);
    let tail = (status(), prop::option::of(-1e3f64..1e3), prop::collection::vec("[a-z]{1,8}", 0..2), views);
    (place, extra, tail).prop_map(
        |((path, line, message, level), (metric, related, fix), (status, before, accepted, views))| {
            let key = format!("m:{path}:{message}");
            let finding = Finding {
                module: "m".into(),
                name: "ms".into(),
                key,
                path,
                line,
                symbol: None,
                message,
                fix,
                metric,
                related,
                level,
                views,
            };
            Compared { status, finding, before, accepted }
        },
    )
}

/// An enforced new finding of the layers rule.
pub fn sample() -> Compared {
    let finding = Finding {
        module: "layers".into(),
        name: "forbidden-layer-imports".into(),
        key: "layers:src/a.rs:b".into(),
        path: "src/a.rs".into(),
        line: 4,
        symbol: None,
        message: "a imports b".into(),
        fix: Some("move it".into()),
        metric: None,
        related: vec![],
        level: Level::Enforce,
        views: vec![],
    };
    Compared { status: Status::New, finding, before: None, accepted: vec![] }
}

fn group() -> impl Strategy<Value = Group> {
    ("[a-z]{1,8}", level(), status(), prop::collection::vec(compared(), 0..4))
        .prop_map(|(module, level, status, findings)| Group { module, level, status, findings })
}

fn summary() -> impl Strategy<Value = Summary> {
    let n = || 0usize..8;
    (n(), n(), n(), n(), n(), n()).prop_map(|(new, worsened, unchanged, improved, resolved, accepted)| Summary {
        new,
        worsened,
        unchanged,
        improved,
        resolved,
        accepted,
    })
}

pub fn output() -> impl Strategy<Value = CheckOutput> {
    let selection = (prop::collection::vec(group(), 0..4), 0usize..3, 1usize..4, summary(), any::<bool>())
        .prop_map(|(groups, remaining, page, summary, fails)| Selection { groups, remaining, page, summary, fails });
    let notices = prop::collection::vec(("[a-z]{1,6}", "[a-z ]{1,20}"), 0..3)
        .prop_map(|v| v.into_iter().map(|(module, message)| Notice { module, message }).collect());
    let open = prop::collection::vec(compared(), 0..3);
    (selection, 0usize..20, notices, any::<bool>(), open).prop_map(|(selection, files, notices, repeat, open)| {
        CheckOutput {
            original: "main".into(),
            changed: "worktree".into(),
            extent: Default::default(),
            selection,
            files,
            notices,
            redelivered: vec![],
            repeat,
            open,
        }
    })
}

mock! {
    pub Port {}
    impl Port for Port {
        fn engine(&mut self, root: &Path) -> anyhow::Result<Arc<Engine>>;
        fn enter(&mut self, root: &Path) -> anyhow::Result<usize>;
        fn check_edit(&mut self, root: &Path, path: &str, text: &str) -> anyhow::Result<Vec<Compared>>;
        fn worktrees(&mut self, root: &Path) -> anyhow::Result<Vec<PathBuf>>;
        fn next(&mut self, root: &Path, again: bool) -> anyhow::Result<Option<CheckOutput>>;
        fn hidden(&mut self, root: &Path, again: bool) -> anyhow::Result<Option<Hidden>>;
        fn claim_edit(&mut self, root: &Path, path: &str, text: &str) -> anyhow::Result<Vec<Holder>>;
        fn joined(&mut self) -> anyhow::Result<Vec<Joined>>;
        fn titled(&mut self, title: &str) -> anyhow::Result<()>;
        fn remembers(&self) -> bool;
    }
}

/// A mock whose `engine` opens the real one at the root it is asked for.
pub fn port() -> MockPort {
    let mut p = MockPort::new();
    p.expect_engine().returning(|root| Ok(Arc::new(Engine::open(root)?)));
    p
}

static DIRS: AtomicUsize = AtomicUsize::new(0);

/// A fresh directory under the system temp dir, removed on drop.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new() -> Self {
        let n = DIRS.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("archagent-hook-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir.canonicalize().unwrap())
    }

    /// A git repository on `main` with one commit of `files`.
    pub fn repo(files: &[(&str, &str)]) -> Self {
        let d = Self::new();
        d.git(&["init", "-q", "-b", "main"]);
        for (path, text) in files {
            d.put(path, text);
        }
        d.git(&["add", "-A"]);
        d.git(&["commit", "-q", "--allow-empty", "-m", "base"]);
        d
    }

    pub fn put(&self, path: &str, text: &str) {
        let p = self.0.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let user = ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"];
        let out = Command::new("git").current_dir(&self.0).args(user).args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
