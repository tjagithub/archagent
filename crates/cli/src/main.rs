//! `archagent <noun> <verb> [--param]`. Commands go through the repository daemon,
//! or run the engine in-process with `--no-daemon` (or `ARCHAGENT_NO_DAEMON=1`).

mod render;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::anyhow;
use archagent_core::delivery::Extent;
use archagent_daemon::protocol::{CheckParams, DirParams, ViewParams, WatchParams, WorktreeState};
use archagent_daemon::{Client, ClientError, DaemonError, Options, serve};
use archagent_engine::{CheckOutput, Engine, ModuleInfo, ViewRow};
use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;

#[derive(Parser)]
#[command(name = "archagent", version, about = "Keeps code on its architecture")]
struct Cli {
    /// Run as if started in this directory.
    #[arg(short = 'C', global = true, value_name = "DIR")]
    dir: Option<PathBuf>,
    /// Print JSON instead of text.
    #[arg(long, global = true)]
    json: bool,
    /// Run the engine in this process; never start or use the daemon. Also ARCHAGENT_NO_DAEMON=1.
    #[arg(long, global = true)]
    no_daemon: bool,
    #[command(subcommand)]
    noun: Noun,
}

#[derive(Subcommand)]
enum Noun {
    /// Start, stop or inspect the repository daemon.
    Daemon {
        #[command(subcommand)]
        verb: DaemonVerb,
    },
    /// Check a change against the architecture.
    Check {
        #[command(subcommand)]
        verb: CheckVerb,
    },
    /// Stream finding changes as files change.
    Events {
        #[command(subcommand)]
        verb: EventsVerb,
    },
    /// Inspect the modules and their levels.
    Module {
        #[command(subcommand)]
        verb: ModuleVerb,
    },
    /// Inspect the views that apply to a path.
    View {
        #[command(subcommand)]
        verb: ViewVerb,
    },
    /// Inspect the worktrees the daemon watches.
    Worktree {
        #[command(subcommand)]
        verb: WorktreeVerb,
    },
}

#[derive(Subcommand)]
enum DaemonVerb {
    /// Start the daemon in the background, if it does not run.
    Start,
    /// Stop the daemon.
    Stop,
    /// Show the daemon and its worktrees. Exit 3 when no daemon runs.
    Status,
    /// Run the daemon in the foreground.
    #[command(hide = true)]
    Run,
}

#[derive(Subcommand)]
enum EventsVerb {
    /// Print an event each time the findings of this worktree change.
    Watch {
        /// Events of every worktree, not only this one.
        #[arg(long)]
        all: bool,
        /// Findings per event. 0 shows all.
        #[arg(long)]
        budget: Option<usize>,
    },
}

#[derive(Subcommand)]
enum WorktreeVerb {
    /// List worktrees with their last base → worktree summary.
    List,
}

#[derive(Subcommand)]
enum CheckVerb {
    /// Compare two snapshots. RANGE uses git diff grammar: none, `staged`, A, A B, A..B, A...B, X^!.
    Run(RunArgs),
}

#[derive(Args)]
struct RunArgs {
    range: Vec<String>,
    #[arg(long, value_enum, default_value_t = ExtentArg::Change)]
    extent: ExtentArg,
    /// Groups per page. 0 shows all. Default: [delivery] budget in archagent.toml.
    #[arg(long)]
    budget: Option<usize>,
    #[arg(long, default_value_t = 1)]
    page: usize,
}

#[derive(Clone, Copy, ValueEnum)]
enum ExtentArg {
    Change,
    Touched,
    Global,
}

impl From<ExtentArg> for Extent {
    fn from(e: ExtentArg) -> Self {
        match e {
            ExtentArg::Change => Extent::Change,
            ExtentArg::Touched => Extent::Touched,
            ExtentArg::Global => Extent::Global,
        }
    }
}

#[derive(Subcommand)]
enum ModuleVerb {
    /// List modules, their root levels and the axes they need.
    List,
}

#[derive(Subcommand)]
enum ViewVerb {
    /// Show the effective level of every module at a path.
    Show { path: String },
}

/// Exit codes: 0 ok, 1 the check fails, 2 usage or configuration error, 3 no daemon (`daemon status`).
fn main() -> ExitCode {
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
    Client::ensure(dir, &std::env::current_exe()?)
}

/// Calls the daemon; runs `local` when the daemon is off or cannot be reached, but not after a start timeout.
fn call<P: Serialize, T: DeserializeOwned>(
    dir: &Path,
    no_daemon: bool,
    method: &str,
    params: &P,
    local: impl FnOnce(&Engine) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    if !no_daemon {
        match connect(dir).and_then(|mut c| c.call(method, params)) {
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
        println!("{}", serde_json::to_string_pretty(value)?);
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
            let params = CheckParams {
                dir: dir.clone(),
                range: args.range.clone(),
                extent: args.extent.into(),
                budget: args.budget,
                page: args.page,
            };
            let out: CheckOutput = call(&dir, no_daemon, "check.run", &params, |e| {
                Ok(e.run(&params.range, params.extent, params.budget, params.page)?)
            })?;
            print(json, &out, |o| render::check(o, &args.range))?;
            Ok(if out.selection.fails { ExitCode::from(1) } else { ExitCode::SUCCESS })
        }
        Noun::Module { verb: ModuleVerb::List } => {
            let params = DirParams { dir: dir.clone() };
            let modules: Vec<ModuleInfo> = call(&dir, no_daemon, "module.list", &params, |e| Ok(e.modules()))?;
            print(json, &modules, |m| render::modules(m))?;
            Ok(ExitCode::SUCCESS)
        }
        Noun::View { verb: ViewVerb::Show { path } } => {
            let params = ViewParams { dir: dir.clone(), path: path.clone() };
            let rows: Vec<ViewRow> = call(&dir, no_daemon, "view.show", &params, |e| Ok(e.view_show(&path)))?;
            print(json, &json!({ "path": path, "modules": rows }), |_| render::view(&path, &rows))?;
            Ok(ExitCode::SUCCESS)
        }
        noun if no_daemon => {
            let name = match noun {
                Noun::Daemon { .. } => "daemon",
                Noun::Events { .. } => "events",
                _ => "worktree",
            };
            Err(anyhow!("`{name}` needs the daemon; drop --no-daemon or ARCHAGENT_NO_DAEMON"))
        }
        Noun::Daemon { verb } => daemon(&dir, verb, json),
        Noun::Worktree { verb: WorktreeVerb::List } => {
            let list: Vec<WorktreeState> = connect(&dir)?.call("worktree.list", &json!({}))?;
            print(json, &list, |l| render::worktrees(l))?;
            Ok(ExitCode::SUCCESS)
        }
        Noun::Events { verb: EventsVerb::Watch { all, budget } } => {
            let params = WatchParams { dir: (!all).then(|| dir.clone()), budget };
            let mut stdout = std::io::stdout();
            connect(&dir)?.watch(&params, |event| {
                let text = if json {
                    serde_json::to_string(&event).map(|s| s + "\n").unwrap_or_default()
                } else {
                    render::event(&event)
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
