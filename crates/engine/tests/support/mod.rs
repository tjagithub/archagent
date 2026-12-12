//! Temporary git repositories for the end-to-end tests.
#![allow(dead_code)]

use std::path::Path;
use std::process::Command;

pub fn git(dir: &Path, args: &[&str]) -> String {
    let user = ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"];
    let out = Command::new("git").current_dir(dir).args(user).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

pub fn put(dir: &Path, path: &str, text: &str) {
    let p = dir.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

pub const CONFIG: &str = r#"
[modules]
layers = "enforce"

[[layer]]
name = "domain"
paths = ["src/domain/**"]

[[layer]]
name = "infra"
paths = ["src/infra/**"]
may_import = ["domain"]
"#;

pub const DB: &str = "import { FOOBAR } from '../domain/file1';\nexport const db = FOOBAR;\n";
pub const ORDER: &str = "import { db } from '../infra/db';\nexport const order = db;\n";

/// `main` with `config` and two clean files, then a `feature` branch checked out.
pub fn repo(config: &str) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", config);
    put(d, "src/domain/file1.ts", "export const FOOBAR = 0;\n");
    put(d, "src/infra/db.ts", DB);
    git(d, &["add", "."]);
    git(d, &["commit", "-q", "-m", "base"]);
    git(d, &["checkout", "-q", "-b", "feature"]);
    tmp
}
