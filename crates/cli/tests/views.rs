//! Runtime views, the findings sent to them, and the events that tell of both.

mod common;

use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use common::{CLEAN, LEAK, Repo, put};

const KEY: &str = "layers:src/export/track.ts:src/ui/time.ts";

fn open(r: &Repo, args: &[&str]) -> String {
    r.ok(&[&["view", "open"], args].concat()).trim().to_owned()
}

#[test]
fn a_view_closes_with_its_children_and_fails_with_its_findings() {
    let r = Repo::new();
    assert_eq!(r.ok(&["view", "tree"]), "no views\n");
    put(r.path(), "src/export/track.ts", LEAK);
    let session = r.ok(&["session", "register"]);
    let top = open(&r, &["--name", "task", "--path", "src/**", "--session", session.trim(), "--extent", "global"]);
    let child = open(&r, &["--parent", &top, "--path", "src/ui/**", "--raise", "complexity=enforce", "--budget", "1"]);
    let (code, inner, _) = r.cli(&["view", "open"], &[("ARCHAGENT_VIEW", &child)]);
    assert_eq!(code, 0);
    let tree = r.ok(&["view", "tree"]);
    let lines: Vec<&str> = tree.lines().collect();
    assert!(lines[0].starts_with(&format!("{top} task [src/**]")) && lines.len() == 3, "{tree}");
    assert!(lines[1].starts_with(&format!("  {child} ")) && lines[1].contains("raise complexity=enforce"), "{tree}");
    assert!(lines[2].starts_with(&format!("    {}", inner.trim())), "{tree}");

    assert_eq!(r.cli(&["check", "run", "--view", &top], &[]).0, 1);
    assert_eq!(r.cli(&["check", "run"], &[("ARCHAGENT_VIEW", &child)]).0, 0, "the finding is outside the child");
    let (code, out, _) = r.cli(&["view", "close", &child], &[]);
    assert!(code == 0 && out.lines().count() == 2 && out.contains(&format!("closed {child}: 0 new")), "{out}");
    let (code, out, _) = r.cli(&["--json", "view", "close"], &[("ARCHAGENT_VIEW", &top)]);
    assert!(code == 1 && out.contains("\"fails\":true"), "{out}");
    let (code, _, err) = r.cli(&["view", "close", &top], &[]);
    assert!(code == 2 && err.contains(&top), "{err}");
    assert_eq!(r.ok(&["view", "tree"]), "no views\n");
    assert_eq!(r.json(&["view", "tree", "--all"]).as_array().unwrap().len(), 3);
}

#[test]
fn a_view_whose_check_fails_still_closes_and_says_why() {
    let r = Repo::new();
    let view = open(&r, &["--base", "no-such"]);
    assert_eq!(r.cli(&["check", "run", "--view", &view], &[]).0, 2);
    let out = r.ok(&["view", "close", &view]);
    assert!(out.starts_with(&format!("closed {view}: not checked: ")) && out.contains("no-such"), "{out}");
    assert!(r.ok(&["view", "tree", "--all"]).contains(" closed: not checked: "));
}

#[test]
fn findings_go_once_to_a_view_or_session_until_they_change() {
    let r = Repo::new();
    put(r.path(), "src/export/track.ts", LEAK);
    for args in [&["next"][..], &["ack", "k"], &["defer", "k"], &["next", "--view", "", "--session", ""]] {
        let (code, _, err) = r.cli(&[&["findings"], args].concat(), &[]);
        assert!(code == 2 && err.contains("set --view or --session"), "{args:?}: {err}");
    }
    let session = r.ok(&["session", "register"]);
    let to = ["--session", session.trim()];
    let next = |to: &[&str]| r.cli(&[&["findings", "next", "--extent", "change"], to].concat(), &[]);
    let (code, out, _) = next(&to);
    assert!(code == 1 && out.contains(KEY) && !out.contains("sent again"), "{out}");
    let (code, out, _) = next(&to);
    assert!(code == 1 && !out.contains(KEY), "sent once, but the rule still fails: {out}");
    assert_eq!(r.ok(&[&["findings", "ack", KEY], &to[..]].concat()), "acknowledged 1\n");

    let view = open(&r, &[]);
    let to = ["--view", view.as_str()];
    let defer = [&["findings", "defer", KEY, "--reason", "later"], &to[..]].concat();
    assert_eq!(r.ok(&defer), "deferred 1\n");
    assert!(!next(&to).1.contains(KEY), "a deferred finding stays back");
    put(r.path(), "src/export/track.ts", CLEAN);
    assert_eq!(next(&to).0, 0);
}

#[test]
fn a_finding_that_got_worse_is_sent_again() {
    let r = Repo::new();
    let tangled = |n| {
        let body: String = (0..n).map(|i| format!("{}if (a > {i}) {{\n", " ".repeat(i))).collect();
        format!("export function f(a: number) {{\n{body}{}return a;\n}}\n", "}".repeat(n))
    };
    let view = open(&r, &[]);
    let next = || r.ok(&["findings", "next", "--view", &view]);
    put(r.path(), "src/ui/f.ts", &tangled(8));
    let first = next();
    assert!(first.contains("warn complexity new (1)") && !first.contains("sent again"), "{first}");
    put(r.path(), "src/ui/f.ts", &tangled(10));
    let again = next();
    assert!(again.contains("sent again, changed since: complexity:"), "{again}");
}

struct Events(Child, Receiver<String>);

impl Events {
    fn watch(r: &Repo, args: &[&str]) -> Self {
        let mut child = r.command(args, &[]).stdout(Stdio::piped()).spawn().unwrap();
        let (tx, rx) = channel();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        std::thread::spawn(move || lines.map_while(Result::ok).all(|l| tx.send(l).is_ok()));
        Self(child, rx)
    }

    fn until(&self, what: &str) -> String {
        let next = || self.1.recv_timeout(Duration::from_secs(15));
        std::iter::from_fn(|| next().ok()).find(|l| l.contains(what)).unwrap_or_else(|| panic!("no line with {what}"))
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn events_tell_of_findings_and_closed_views_and_replay_from_a_number() {
    let r = Repo::new();
    let view = open(&r, &[]);
    r.ok(&["view", "close", &view]);
    let text = Events::watch(&r, &["events", "watch", "--since", "0"]);
    let closed = text.until(" closed: ");
    assert!(closed.starts_with('#') && closed.contains(&view), "{closed}");
    put(r.path(), "src/export/track.ts", LEAK);
    text.until("+ enforce layers");
    let json = Events::watch(&r, &["--json", "events", "watch", "--all", "--since", "0"]);
    let event: serde_json::Value = serde_json::from_str(&json.until(KEY)).unwrap();
    assert!(event.to_string().contains("findings.changed"), "{event}");
    r.ok(&["daemon", "stop"]);
    for mut watch in [text, json] {
        assert_eq!(watch.0.wait().unwrap().code(), Some(0), "a watch ends with its daemon");
    }
}
