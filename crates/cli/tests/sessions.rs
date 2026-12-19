//! `session` and `claim` by hand, outside any agent.

mod common;

use std::io::{BufRead, BufReader, Read};
use std::process::Stdio;

use common::{Repo, put, run_as};

fn register(r: &Repo, args: &[&str]) -> String {
    r.ok(&[&["session", "register"], args].concat()).trim().to_owned()
}

#[test]
fn sessions_nest_and_end_with_their_parent() {
    let r = Repo::new();
    for verb in ["list", "tree"] {
        assert_eq!(r.ok(&["session", verb]), "no sessions\n");
    }
    let top = register(&r, &["--client", "me", "--label", "top"]);
    assert_eq!(register(&r, &["--client", "me"]), top, "one client key is one session");
    let child = register(&r, &["--parent", &top]);
    let (code, own, _) = r.cli(&["session", "register"], &[("ARCHAGENT_SESSION", &top)]);
    assert_eq!(code, 0, "the parent from the environment");
    let root = register(&r, &["--parent", ""]);

    let tree = r.ok(&["session", "tree"]);
    let depth = |id: &str| tree.lines().find(|l| l.contains(id)).map(|l| l.len() - l.trim_start().len());
    assert_eq!([&top, &child, own.trim(), &root].map(depth), [Some(0), Some(2), Some(2), Some(0)], "{tree}");
    assert!(r.ok(&["session", "list"]).lines().all(|l| !l.starts_with(' ')));
    assert_eq!(r.json(&["session", "list"]).as_array().unwrap().len(), 4);

    let ended = r.ok(&["session", "end", &top]);
    assert!(ended.lines().count() == 3 && ended.contains(&format!("ended {top}\n")), "{ended}");
    assert_eq!(r.json(&["session", "list"]).as_array().unwrap().len(), 1);
    assert_eq!(r.ok(&["session", "list", "--all"]).matches("(ended)").count(), 3);
    let (code, _, err) = r.cli(&["session", "end", "no-such"], &[]);
    assert!(code == 2 && err.contains("no-such"), "{err}");
}

#[test]
fn a_watch_prints_text_until_its_session_ends_and_needs_one() {
    let r = Repo::new();
    let (code, _, err) = r.cli(&["session", "watch"], &[]);
    assert!(code == 2 && err.contains("no session: give its ID"), "{err}");
    let id = register(&r, &[]);
    let watches =
        [(&["session", "watch", &id][..], vec![]), (&["session", "watch"], vec![("ARCHAGENT_SESSION", &*id)])];
    let started = watches.map(|(args, env)| {
        let mut child = r.command(args, &env).stdout(Stdio::piped()).spawn().unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut first = String::new();
        out.read_line(&mut first).unwrap();
        assert!(first.contains(": "), "{args:?}: {first}");
        (child, out)
    });
    r.ok(&["session", "end", &id]);
    for (mut child, mut out) in started {
        out.read_to_string(&mut String::new()).unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(0));
    }
}

#[test]
fn a_claim_needs_a_session_and_an_overlap_needs_force() {
    let r = Repo::new();
    assert_eq!(r.ok(&["claim", "list"]), "no claims\n");
    let (code, _, err) = r.cli(&["claim", "acquire", "layer:ui"], &[]);
    assert!(code == 2 && err.contains("a claim belongs to a session"), "{err}");
    let (a, b) = (register(&r, &[]), register(&r, &[]));
    let acquire = |scope: &str, session: &str, more: &[&str]| {
        r.cli(&[&["claim", "acquire", scope, "--session", session], more].concat(), &[])
    };
    let (code, out, _) = acquire("layer:ui", &a, &["--reason", "rewrite"]);
    assert!(code == 0 && out.starts_with("claimed ") && out.ends_with(" layer:ui: 1 file\n"), "{out}");
    put(r.path(), "src/ui/more.ts", "export const more = 1;\n");
    let (code, out, _) = acquire("src/ui/**", &b, &[]);
    assert!(code == 1 && out.starts_with("not claimed: src/ui/** overlaps"), "{out}");
    assert!(out.contains(&format!("layer:ui (session {a}): src/ui/")), "{out}");
    let (code, out, _) = acquire("src/ui/**", &b, &["--force"]);
    assert!(code == 0 && out.contains(" src/ui/**: 2 files\n"), "{out}");
    let (code, out, _) = acquire("src/new/**", &b, &[]);
    assert!(code == 0 && out.contains("no files yet"), "{out}");
    let (code, _, err) = acquire("layer:none", &b, &[]);
    assert!(code == 2 && err.contains("none"), "{err}");

    let list = r.json(&["claim", "list"]);
    assert_eq!(list.as_array().unwrap().len(), 3);
    assert!(r.ok(&["claim", "list"]).contains("  (rewrite)\n"));
    let id = list.as_array().unwrap().iter().find(|c| c["scope"] == "layer:ui").unwrap()["id"].as_str().unwrap();
    assert_eq!(r.ok(&["claim", "release", id]), format!("released {id}\n"));
    assert_eq!(r.ok(&["claim", "list"]).lines().count(), 2);
    assert_eq!(r.ok(&["claim", "list", "--all"]).matches("  released\n").count(), 1);
}

#[test]
fn an_overlap_names_five_files_and_counts_the_rest() {
    let r = Repo::new();
    (0..6).for_each(|i| put(r.path(), &format!("src/ui/f{i}.ts"), "export const x = 1;\n"));
    let (a, b) = (register(&r, &[]), register(&r, &[]));
    r.ok(&["claim", "acquire", "layer:ui", "--session", &a]);
    let (code, out, _) = r.cli(&["claim", "acquire", "src/ui/**", "--session", &b], &[]);
    assert!(code == 1 && out.ends_with(" and 2 more\n") && out.matches("src/ui/f").count() == 5, "{out}");
}

#[test]
fn inside_an_agent_a_claim_goes_to_the_agent_s_session() {
    let r = Repo::new();
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_archagent"));
    let out = run_as(exe, r.path(), &["claim", "acquire", "layer:ui"], "", "agent-a");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let sessions = r.json(&["session", "list"]);
    assert_eq!(sessions[0]["client"], "claude:agent-a");
    assert_eq!(r.json(&["claim", "list"])[0]["session"], sessions[0]["id"]);
}

#[test]
fn a_codex_session_belongs_to_the_process_named_codex() {
    let r = Repo::new();
    let codex = r.path().join("codex");
    std::os::unix::fs::symlink("/bin/bash", &codex).unwrap();
    let script = r#""$0" session register >/dev/null; "$0" --json session list; echo $$"#;
    let mut c = std::process::Command::new(&codex);
    c.args(["-c", script, env!("CARGO_BIN_EXE_archagent")]).current_dir(r.path()).env("CODEX_THREAD_ID", "t1");
    for k in ["ARCHAGENT_SESSION", "ARCHAGENT_VIEW", "ARCHAGENT_NO_DAEMON", "CLAUDE_CODE_SESSION_ID", "CLAUDE_PID"] {
        c.env_remove(k);
    }
    let out = String::from_utf8(c.output().unwrap().stdout).unwrap();
    let (list, pid) = out.trim().rsplit_once('\n').unwrap();
    let list: serde_json::Value = serde_json::from_str(list).unwrap();
    assert_eq!((&list[0]["harness"], list[0]["pid"].to_string()), (&"codex".into(), pid.to_owned()), "{list}");
}

#[test]
fn the_permits_of_the_machine_can_be_moved_and_counted() {
    let r = Repo::new();
    let permits = tempfile::tempdir().unwrap();
    let env = [("ARCHAGENT_PERMITS", "1"), ("ARCHAGENT_PERMITS_DIR", permits.path().to_str().unwrap())];
    let (code, out, err) = r.cli(&["check", "run"], &env);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(std::fs::read_dir(permits.path()).unwrap().count(), 1);
}
