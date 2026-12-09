//! Command-line grammar: `archagent <noun> <verb> [--param]`.

use std::path::PathBuf;

use archagent_core::delivery::Extent;
use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(name = "archagent", version, about = "Keeps code on its architecture")]
pub(crate) struct Cli {
    /// Run as if started in this directory.
    #[arg(short = 'C', global = true, value_name = "DIR")]
    pub dir: Option<PathBuf>,
    /// Print JSON instead of text.
    #[arg(long, global = true)]
    pub json: bool,
    /// Run the engine in this process; never start or use the daemon. Also ARCHAGENT_NO_DAEMON=1.
    #[arg(long, global = true)]
    pub no_daemon: bool,
    #[command(subcommand)]
    pub noun: Noun,
}

#[derive(Subcommand)]
pub(crate) enum Noun {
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
    /// Register agent sessions and show their tree.
    Session {
        #[command(subcommand)]
        verb: SessionVerb,
    },
    /// Inspect the worktrees the daemon watches.
    Worktree {
        #[command(subcommand)]
        verb: WorktreeVerb,
    },
    /// Record findings per commit in git notes (refs/notes/archagent) and share them.
    Baseline {
        #[command(subcommand)]
        verb: BaselineVerb,
    },
    /// Print the usage spec (usage.jdx.dev) for completions, docs and agents.
    Usage,
}

#[derive(Subcommand)]
pub(crate) enum BaselineVerb {
    /// Evaluate a commit and record its findings in its note. Checks against that commit then reuse them.
    Record {
        #[arg(default_value = "HEAD")]
        rev: String,
    },
    /// Show the findings recorded on a commit.
    Show {
        #[arg(default_value = "HEAD")]
        rev: String,
    },
    /// Push the notes without force; a rejected push fetches, merges and retries.
    Push {
        #[arg(default_value = "origin")]
        remote: String,
    },
    /// Fetch the remote's notes and merge them into the local ones.
    Fetch {
        #[arg(default_value = "origin")]
        remote: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum DaemonVerb {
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
pub(crate) enum EventsVerb {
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
pub(crate) enum WorktreeVerb {
    /// List worktrees with their last base → worktree summary.
    List,
}

#[derive(Subcommand)]
pub(crate) enum CheckVerb {
    /// Compare two snapshots. RANGE uses git diff grammar: none, `staged`, A, A B, A..B, A...B, X^!.
    Run(RunArgs),
}

#[derive(Args)]
pub(crate) struct RunArgs {
    pub range: Vec<String>,
    #[arg(long, value_enum, default_value_t = ExtentArg::Change)]
    pub extent: ExtentArg,
    /// Groups per page. 0 shows all. Default: [delivery] budget in archagent.toml.
    #[arg(long)]
    pub budget: Option<usize>,
    #[arg(long, default_value_t = 1)]
    pub page: usize,
    /// Accept one new or worse finding by its key (repeatable). It is shown as accepted and does not fail.
    #[arg(long = "accept", value_name = "KEY")]
    pub accept: Vec<String>,
}

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum ExtentArg {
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
pub(crate) enum ModuleVerb {
    /// List modules, their root levels and the axes they need.
    List,
}

#[derive(Subcommand)]
pub(crate) enum SessionVerb {
    /// Register a session for this worktree and print its ID. Export it as ARCHAGENT_SESSION.
    Register {
        /// The parent session, for a subagent. Default: ARCHAGENT_SESSION.
        #[arg(long, env = "ARCHAGENT_SESSION")]
        parent: Option<String>,
        /// A stable key from the agent, such as its own session ID. Registering it again returns the same session.
        #[arg(long)]
        client: Option<String>,
        #[arg(long)]
        label: Option<String>,
    },
    /// End a session and its subagent sessions.
    End {
        /// Default: ARCHAGENT_SESSION.
        #[arg(env = "ARCHAGENT_SESSION")]
        id: String,
    },
    /// List open sessions.
    List {
        /// Ended sessions too.
        #[arg(long)]
        all: bool,
    },
    /// Show sessions as a tree of agents and subagents.
    Tree {
        #[arg(long)]
        all: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum ViewVerb {
    /// Show the effective level of every module at a path.
    Show { path: String },
}
