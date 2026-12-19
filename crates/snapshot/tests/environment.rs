//! The user's git settings do not change what the notes commands do. Each test sets its process's environment.

mod support;

use archagent_snapshot::{NOTES_REF, Repo};
use support::{git, init};

fn set(vars: &[(&str, &str)]) {
    for (key, value) in vars {
        // SAFETY: nextest runs each test in a process of its own, and no thread has started yet.
        unsafe { std::env::set_var(key, value) };
    }
}

#[test]
fn a_remote_without_notes_is_recognized_in_every_language() {
    set(&[("LC_ALL", "de_DE.UTF-8"), ("LANGUAGE", "de")]);
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "-q", "--bare"]);
    let tmp = init(&[("a.txt", "a")]);
    git(tmp.path(), &["remote", "add", "origin", remote.path().to_str().unwrap()]);
    let repo = Repo::discover(tmp.path(), "main").unwrap();
    assert!(!repo.fetch_notes("origin").unwrap());
}

#[test]
fn notes_without_an_identity_are_written_as_archagent() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path().to_str().unwrap();
    set(&[("HOME", home), ("XDG_CONFIG_HOME", home), ("GIT_CONFIG_NOSYSTEM", "1"), ("GIT_CONFIG_GLOBAL", "/dev/null")]);
    let tmp = init(&[("a.txt", "a")]);
    let d = tmp.path();
    let repo = Repo::discover(d, "main").unwrap();
    let sha = git(d, &["rev-parse", "HEAD"]);
    let author = || git(d, &["log", "-1", "--format=%an <%ae>", NOTES_REF]);
    repo.set_note(&sha, "one\n").unwrap();
    assert_eq!(author(), "archagent <archagent@localhost>");
    git(d, &["config", "user.name", "Ada"]);
    git(d, &["config", "user.email", "ada@example.com"]);
    repo.set_note(&sha, "two\n").unwrap();
    assert_eq!(author(), "Ada <ada@example.com>");
}
