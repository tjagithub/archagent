//! `archagent <noun> <verb> [--param]`. Commands go through the repository daemon,
//! or run the engine in-process with `--no-daemon` (or `ARCHAGENT_NO_DAEMON=1`).

mod args;
mod baseline;
mod claims;
mod config;
mod explain;
mod findings;
mod hook;
mod init;
mod overview;
mod render;
#[cfg(test)]
mod tests;
mod verbs;
mod views;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::anyhow;
use archagent_daemon::agent::Agent;
use archagent_daemon::protocol::{
    CheckParams, DirParams, ListParams, RegisterParams, Session, SessionParams, ViewParams, WatchParams, WorktreeState,
};
use archagent_daemon::{Client, ClientError, DaemonError, Options, serve};
use archagent_engine::{CheckOutput, Engine, ModuleInfo, Request, ViewRow};
use args::*;
use clap::Parser;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;

/// Generated from the clap definitions by the unit tests (`UPDATE_USAGE=1` rewrites it).
const USAGE_SPEC: &str = include_str!("../archagent.usage.kdl");

/// Exit codes: 0 ok, 1 the check fails, 2 usage or configuration error, 3 no daemon (`daemon status`).
#[cfg(feature = "dhat-heap")]
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

#[hotpath::main]
fn main() -> ExitCode {
    #[cfg(feature = "dhat-heap")]
    let _profiler = dhat::Profiler::new_heap();
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("archagent: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn env_no_daemon() -> bool {
    std::env::var("ARCHAGENT_NO_DAEMON").is_ok_and(|v| !v.is_empty() && v != "0")
}

fn connect(dir: &Path) -> Result<Client, ClientError> {
    connect_as(dir).map(|(client, _)| client)
}

/// Connects, and registers the calling agent once so the daemon lives as long as the agent does.
/// Returns the caller's session too: `ARCHAGENT_SESSION`, else the agent's, else none.
#[hotpath::measure]
fn connect_as(dir: &Path) -> Result<(Client, Option<String>), ClientError> {
    let mut client = Client::ensure(dir, &std::env::current_exe()?)?;
    if let Some(session) = std::env::var("ARCHAGENT_SESSION").ok().filter(|s| !s.is_empty()) {
        return Ok((client, Some(session)));
    }
    let Some(agent) = Agent::from_env() else { return Ok((client, None)) };
    let params = register_params(dir, Some(&agent), None, None, None);
    let session = match client.call::<_, Session>("session.register", &params) {
        Ok(s) => Some(s.id),
        Err(e) => {
            eprintln!("archagent: could not register this agent: {e}");
            None
        }
    };
    Ok((client, session))
}

/// A subagent shares its parent's process, so only a top-level session takes the agent's client key.
fn register_params(
    dir: &Path,
    agent: Option<&Agent>,
    parent: Option<String>,
    client: Option<String>,
    label: Option<String>,
) -> RegisterParams {
    let client = client.or_else(|| parent.is_none().then(|| agent.map(|a| a.client.clone())).flatten());
    let (harness, pid, pid_start) =
        agent.map(|a| (Some(a.harness.clone()), a.pid, a.pid_start.clone())).unwrap_or_default();
    RegisterParams { dir: dir.to_path_buf(), parent, client, label, harness, pid, pid_start }
}

/// Calls the daemon, with params made for the caller's session; runs `local` when the daemon is off or cannot be
/// reached, but not after a start timeout.
fn call<P: Serialize, T: DeserializeOwned>(
    dir: &Path,
    no_daemon: bool,
    method: &str,
    params: impl FnOnce(Option<String>) -> P,
    local: impl FnOnce(&Engine) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    if !no_daemon {
        match connect_as(dir).and_then(|(mut c, session)| c.call(method, &params(session))) {
            Ok(v) => return Ok(v),
            Err(ClientError::Rpc { message, .. }) => return Err(anyhow!(message)),
            // A daemon may still be starting; a second engine here would only add load.
            Err(e @ (ClientError::StartTimeout(..) | ClientError::LowMemory(_))) => return Err(e.into()),
            Err(e) => eprintln!("archagent: daemon unavailable ({e}); running in-process"),
        }
    }
    local(&Engine::open(dir)?)
}

fn print<T: Serialize>(json: bool, value: &T, text: impl FnOnce(&T) -> String) -> anyhow::Result<()> {
    if json {
        let pretty = std::io::IsTerminal::is_terminal(&std::io::stdout());
        let out = if pretty { serde_json::to_string_pretty(value)? } else { serde_json::to_string(value)? };
        println!("{out}");
    } else {
        print!("{}", text(value));
    }
    Ok(())
}

fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    let dir = std::path::absolute(cli.dir.clone().unwrap_or_else(|| PathBuf::from(".")))?;
    let no_daemon = cli.no_daemon || env_no_daemon();
    let json = cli.json;
    match cli.noun {
        Noun::Check { verb: CheckVerb::Run(args) } => {
            let view = args.view.clone().filter(|v| !v.is_empty());
            if no_daemon && view.is_some() {
                return Err(anyhow!("--view needs the daemon; drop --no-daemon or ARCHAGENT_NO_DAEMON"));
            }
            let params = |session| CheckParams {
                dir: dir.clone(),
                range: args.range.clone(),
                extent: args.extent.map(Into::into),
                budget: args.budget,
                page: args.page,
                accept: args.accept.clone(),
                view: view.clone(),
                session,
            };
            let out: CheckOutput = call(&dir, no_daemon, "check.run", params, |e| {
                anyhow::ensure!(view.is_none(), "--view needs the daemon");
                let _permit = archagent_daemon::machine::hold();
                let CheckParams { range, extent, budget, page, accept, .. } = params(None);
                let req = Request { range, extent, budget, page, accept };
                let mut p = e.prepare(&req, None)?;
                e.hold_to_base(&req.accept, &mut p.report)?;
                Ok(p.report.output(p.extent, p.budget, page))
            })?;
            print(json, &out, |o| render::check(o, &args.range, args.verbose))?;
            Ok(if out.selection.fails { ExitCode::from(1) } else { ExitCode::SUCCESS })
        }
        Noun::Module { verb: ModuleVerb::List } => {
            let params = |_| DirParams { dir: dir.clone() };
            let modules: Vec<ModuleInfo> = call(&dir, no_daemon, "module.list", params, |e| Ok(e.modules()))?;
            print(json, &modules, |m| render::modules(m))?;
            Ok(ExitCode::SUCCESS)
        }
        Noun::View { verb: ViewVerb::Show { path } } => {
            let params = |_| ViewParams { dir: dir.clone(), path: path.clone() };
            let rows: Vec<ViewRow> = call(&dir, no_daemon, "view.show", params, |e| Ok(e.view_show(&path)))?;
            print(json, &json!({ "path": path, "modules": rows }), |_| render::view(&path, &rows))?;
            Ok(ExitCode::SUCCESS)
        }
        Noun::Config { verb: ConfigVerb::Show } => config::show(&dir, json),
        Noun::Explain { name } => explain::explain(name.as_deref(), json),
        Noun::Init(args) => init::init(&dir, &args, json),
        Noun::Hook { verb: HookVerb::Claude } => Ok(hook::claude(no_daemon)),
        Noun::Update { verb: UpdateVerb::Check } => {
            let checked = archagent_daemon::check_now().map_err(|e| anyhow!(e))?;
            print(json, &checked, render::checked)?;
            Ok(ExitCode::SUCCESS)
        }
        noun if no_daemon && !matches!(noun, Noun::Baseline { .. } | Noun::Usage | Noun::Init(_)) => {
            let name = match noun {
                Noun::Daemon { .. } => "daemon",
                Noun::Events { .. } => "events",
                Noun::Session { .. } => "session",
                Noun::Findings { .. } => "findings",
                Noun::Claim { .. } => "claim",
                Noun::View { .. } => "view open|close|tree",
                _ => "worktree",
            };
            Err(anyhow!("`{name}` needs the daemon; drop --no-daemon or ARCHAGENT_NO_DAEMON"))
        }
        Noun::Daemon { verb } => daemon(&dir, verb, json),
        Noun::Session { verb } => session(&dir, verb, json),
        Noun::View { verb } => views::view(&dir, verb, json),
        Noun::Findings { verb } => findings::findings(&dir, verb, json),
        Noun::Claim { verb } => claims::claim(&dir, verb, json),
        Noun::Baseline { verb } => baseline::baseline(&dir, verb, json),
        Noun::Usage => {
            print!("{USAGE_SPEC}");
            Ok(ExitCode::SUCCESS)
        }
        Noun::Worktree { verb: WorktreeVerb::List } => {
            let list: Vec<WorktreeState> = connect(&dir)?.call("worktree.list", &json!({}))?;
            print(json, &list, |l| render::worktrees(l))?;
            Ok(ExitCode::SUCCESS)
        }
        Noun::Events { verb: EventsVerb::Watch { all, budget, since } } => {
            let params = WatchParams { dir: (!all).then(|| dir.clone()), budget, since };
            let mut stdout = std::io::stdout();
            connect(&dir)?.watch(&params, |event| {
                let text = if json {
                    serde_json::to_string(&event).map(|s| s + "\n").unwrap_or_default()
                } else {
                    render::notice(&event)
                };
                stdout.write_all(text.as_bytes()).and_then(|()| stdout.flush()).is_ok()
            })?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn daemon(dir: &Path, verb: DaemonVerb, json: bool) -> anyhow::Result<ExitCode> {
    match verb {
        DaemonVerb::Run => match serve(dir, Options::default()) {
            Ok(()) => Ok(ExitCode::SUCCESS),
            Err(e @ DaemonError::AlreadyRunning(_)) => Err(e.into()),
            Err(e) => Err(anyhow!("daemon: {e}")),
        },
        DaemonVerb::Start => {
            let status = connect(dir)?.status()?;
            print(json, &status, render::status)?;
            Ok(ExitCode::SUCCESS)
        }
        DaemonVerb::Status | DaemonVerb::Stop => {
            let mut client = match Client::for_dir(dir) {
                Ok(c) => c,
                Err(ClientError::NotRunning(_)) => {
                    eprintln!("archagent: no daemon runs for this repository");
                    return Ok(if matches!(verb, DaemonVerb::Status) { ExitCode::from(3) } else { ExitCode::SUCCESS });
                }
                Err(e) => return Err(e.into()),
            };
            if matches!(verb, DaemonVerb::Status) {
                print(json, &client.status()?, render::status)?;
            } else {
                let pid = client.status()?.pid;
                let _: serde_json::Value = client.call("daemon.stop", &json!({}))?;
                eprintln!("archagent: stopped daemon pid {pid}");
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn session(dir: &Path, verb: SessionVerb, json: bool) -> anyhow::Result<ExitCode> {
    if let SessionVerb::Watch { id } = verb {
        return overview::watch(dir, id, json);
    }
    let mut client = Client::ensure(dir, &std::env::current_exe()?)?;
    match verb {
        SessionVerb::Watch { .. } => {}
        SessionVerb::Register { parent, client: key, label } => {
            let parent = parent.filter(|p| !p.is_empty());
            let params = register_params(dir, Agent::from_env().as_ref(), parent, key, label);
            let s: Session = client.call("session.register", &params)?;
            print(json, &s, |s| format!("{}\n", s.id))?;
        }
        SessionVerb::End { id } => {
            let ended: Vec<String> = client.call("session.end", &SessionParams { id })?;
            print(json, &ended, |e| e.iter().map(|id| format!("ended {id}\n")).collect())?;
        }
        SessionVerb::List { all } | SessionVerb::Tree { all } => {
            let tree = matches!(verb, SessionVerb::Tree { .. });
            let list: Vec<Session> = client.call("session.list", &ListParams { all })?;
            print(json, &list, |l| if tree { render::session_tree(l) } else { render::sessions(l) })?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
