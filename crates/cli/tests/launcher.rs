//! `plugin/bin/archagent`: the first run builds from what the environment or the user file names.
//! `cargo` is a script first on `PATH`; its build says which repository and branch it was started with.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use common::{Repo, git, put};

const CARGO: &str = r#"#!/bin/sh
for target; do :; done
mkdir -p "$target/release"
printf '#!/bin/sh\necho "$ARCHAGENT_REPO $ARCHAGENT_BRANCH"\n' > "$target/release/archagent"
chmod +x "$target/release/archagent"
"#;

fn launch(config: &str, env: &[(&str, &str)]) -> String {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    put(dir, "tools/cargo", CARGO);
    std::fs::set_permissions(dir.join("tools/cargo"), PermissionsExt::from_mode(0o755)).unwrap();
    put(dir, "config/archagent/config.toml", config);
    let launcher = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugin/bin/archagent");
    let mut c = Command::new(launcher);
    for k in ["SOURCE", "BRANCH", "REPO"] {
        c.env_remove(format!("ARCHAGENT_{k}"));
    }
    let path = format!("{}:{}", dir.join("tools").display(), std::env::var("PATH").unwrap());
    c.env("PATH", path).env("ARCHAGENT_HOME", dir.join("home")).env("XDG_CONFIG_HOME", dir.join("config"));
    let out = c.envs(env.iter().copied()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn source() -> Repo {
    let r = Repo::new();
    git(r.path(), &["branch", "next"]);
    r
}

#[test]
fn the_user_file_names_the_source_branch_and_repository() {
    let r = source();
    let path = r.path().display();
    let config = format!(
        "[claims]\non_conflict = \"deny\"\n[update] # mine\nsource = \"{path}\"\nbranch = 'next' # trial\nrepo = \"me/fork\"\n"
    );
    assert_eq!(launch(&config, &[]), "me/fork next");
    let dotted = format!("update.source = \"{path}\"\nupdate.branch = \"next\"\n");
    assert_eq!(launch(&dotted, &[]), "tjagithub/archagent next");
}

#[test]
fn the_environment_wins_over_the_user_file() {
    let r = source();
    let config = "[update]\nsource = \"/nowhere\"\nbranch = \"gone\"\nrepo = \"me/fork\"\n";
    let env = [("ARCHAGENT_SOURCE", r.path().to_str().unwrap()), ("ARCHAGENT_BRANCH", "next")];
    assert_eq!(launch(config, &env), "me/fork next");
}
