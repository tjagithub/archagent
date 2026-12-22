//! A small repository with layers, and the hook run on it.
#![allow(dead_code, reason = "each test binary uses some of it")]

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

pub const CONFIG: &str = r#"
[[layer]]
name = "shared"
paths = ["src/shared/**"]

[[layer]]
name = "export"
paths = ["src/export/**"]
may_import = ["shared"]

[[layer]]
name = "ui"
paths = ["src/ui/**"]
may_import = ["shared", "export"]
"#;
pub const LEAK: &str = "import { time } from '../ui/time';\nexport const track = time;\n";
pub const CLEAN: &str = "export const track = 1;\n";

pub fn git(dir: &Path, args: &[&str]) {
    let user = ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"];
    let out = Command::new("git").current_dir(dir).args(user).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

pub fn put(dir: &Path, path: &str, text: &str) {
    let p = dir.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

pub fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", CONFIG);
    put(d, "src/ui/time.ts", "export const time = 1;\n");
    put(d, "src/export/track.ts", CLEAN);
    git(d, &["add", "archagent.toml", "src"]);
    git(d, &["commit", "-q", "-m", "base"]);
    tmp
}

pub fn archagent(dir: &Path, args: &[&str], stdin: &str) -> std::process::Output {
    run(Path::new(env!("CARGO_BIN_EXE_archagent")), dir, args, stdin)
}

pub fn run(exe: &Path, dir: &Path, args: &[&str], stdin: &str) -> std::process::Output {
    run_as(exe, dir, args, stdin, "hook-test")
}

/// A process of its own for each agent but the default, as two Claude Code processes have: a process holds one session.
/// The `cat` ends when the test process does, as its stdin closes.
fn agent_pid(agent: &str) -> u32 {
    use std::collections::HashMap;
    use std::process::Child;
    use std::sync::{LazyLock, Mutex};
    static AGENTS: LazyLock<Mutex<HashMap<String, Child>>> = LazyLock::new(Mutex::default);
    if agent == "hook-test" {
        return std::process::id();
    }
    let mut agents = AGENTS.lock().unwrap();
    agents
        .entry(agent.into())
        .or_insert_with(|| Command::new("cat").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap())
        .id()
}

/// As `run`, for the Claude Code session `agent`.
pub fn run_as(exe: &Path, dir: &Path, args: &[&str], stdin: &str, agent: &str) -> std::process::Output {
    let mut child = Command::new(exe)
        .args(args)
        .current_dir(dir)
        .env_remove("ARCHAGENT_SESSION")
        .env_remove("ARCHAGENT_NO_DAEMON")
        .env("XDG_CONFIG_HOME", std::env::temp_dir().join("archagent-test-no-user-config"))
        .env("CLAUDE_CODE_SESSION_ID", agent)
        .env("CLAUDE_CONFIG_DIR", dir.join(".git/claude"))
        .env("CLAUDE_PID", agent_pid(agent).to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

/// A repository whose daemon stops with the test.
pub struct Repo(tempfile::TempDir);

impl Repo {
    pub fn new() -> Self {
        Self(repo())
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }

    /// Runs `archagent` outside any agent, with only these `ARCHAGENT_*` variables: exit code, stdout, stderr.
    pub fn cli(&self, args: &[&str], env: &[(&str, &str)]) -> (i32, String, String) {
        let out = self.command(args, env).output().unwrap();
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        (out.status.code().unwrap(), text(out.stdout), text(out.stderr))
    }

    /// The output of a command that must succeed outside any agent.
    pub fn ok(&self, args: &[&str]) -> String {
        let (code, out, err) = self.cli(args, &[]);
        assert_eq!(code, 0, "{args:?}: {out}{err}");
        out
    }

    pub fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(&[&["--json"], args].concat())).unwrap()
    }

    pub fn command(&self, args: &[&str], env: &[(&str, &str)]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_archagent"));
        c.args(args).current_dir(self.path()).stdin(Stdio::null());
        for k in ["ARCHAGENT_SESSION", "ARCHAGENT_VIEW", "ARCHAGENT_NO_DAEMON", "CLAUDE_CODE_SESSION_ID", "CLAUDE_PID"]
        {
            c.env_remove(k);
        }
        c.env_remove("CODEX_THREAD_ID").envs(env.iter().copied());
        c
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = self.command(&["daemon", "stop"], &[]).output();
    }
}

/// The hook's answer; null when it prints nothing.
pub fn hook(dir: &Path, daemon: bool, event: &str, more: Value) -> Value {
    let args: &[&str] = if daemon { &["hook", "claude"] } else { &["--no-daemon", "hook", "claude"] };
    answer(dir, args, "hook-test", event, more)
}

/// The daemon's answer to a hook event of the Claude Code session `agent`.
pub fn hook_as(dir: &Path, agent: &str, event: &str, more: Value) -> Value {
    answer(dir, &["hook", "claude"], agent, event, more)
}

fn answer(dir: &Path, args: &[&str], agent: &str, event: &str, more: Value) -> Value {
    let mut input = json!({ "hook_event_name": event, "session_id": agent, "cwd": dir });
    input.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let out = run_as(Path::new(env!("CARGO_BIN_EXE_archagent")), dir, args, &input.to_string(), agent);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    if out.stdout.is_empty() { Value::Null } else { serde_json::from_slice(&out.stdout).unwrap() }
}

pub fn write_call(dir: &Path, path: &str, text: &str) -> Value {
    json!({ "tool_name": "Write", "tool_input": { "file_path": dir.join(path), "content": text } })
}

pub fn decision(answer: &Value) -> (&str, &str) {
    let out = &answer["hookSpecificOutput"];
    (out["permissionDecision"].as_str().unwrap(), out["permissionDecisionReason"].as_str().unwrap())
}
