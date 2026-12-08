//! `archagent <noun> <verb> [--param]`. Milestone 1 runs the engine in-process.

mod render;

use std::path::PathBuf;
use std::process::ExitCode;

use archagent_core::Level;
use archagent_core::delivery::Extent;
use archagent_engine::Engine;
use archagent_snapshot::parse_range;
use clap::{Args, Parser, Subcommand, ValueEnum};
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
    #[command(subcommand)]
    noun: Noun,
}

#[derive(Subcommand)]
enum Noun {
    /// Check a change against the architecture.
    Check {
        #[command(subcommand)]
        verb: CheckVerb,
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

/// Exit codes: 0 ok, 1 the check fails, 2 usage or configuration error.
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

fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    let dir = cli.dir.clone().unwrap_or_else(|| PathBuf::from("."));
    let mut engine = Engine::open(&dir)?;
    match cli.noun {
        Noun::Check { verb: CheckVerb::Run(args) } => {
            let (original, changed) = parse_range(&args.range).map_err(anyhow::Error::msg)?;
            let report = engine.check(&original, &changed)?;
            let budget = args.budget.unwrap_or_else(|| engine.policy.budget());
            let sel = report.select(args.extent.into(), budget, args.page);
            if cli.json {
                let out = json!({
                    "original": report.original,
                    "changed": report.changed,
                    "extent": Extent::from(args.extent),
                    "selection": sel,
                    "notices": report.notices,
                });
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                print!("{}", render::check(&report, &sel, &args.range));
            }
            Ok(if sel.fails { ExitCode::from(1) } else { ExitCode::SUCCESS })
        }
        Noun::Module { verb: ModuleVerb::List } => {
            let modules = engine.modules();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&modules)?);
            } else {
                print!("{}", render::modules(&modules));
            }
            Ok(ExitCode::SUCCESS)
        }
        Noun::View { verb: ViewVerb::Show { path } } => {
            let rows: Vec<_> = engine
                .modules()
                .into_iter()
                .map(|m| {
                    let eff = engine.policy.effective(&m.name, &path, Level::Warn);
                    json!({ "module": m.name, "level": eff.level, "views": eff.views, "params": eff.params })
                })
                .collect();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&json!({ "path": path, "modules": rows }))?);
            } else {
                print!("{}", render::view(&path, &rows));
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}
