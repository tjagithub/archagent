//! Command-line grammar: `archagent <noun> <verb> [--param]`.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

pub(crate) use crate::verbs::{ClaimVerb, ExtentArg, FindingsVerb, ViewVerb};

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
    /// Show the settings that apply, and the file or layer each comes from.
    Config {
        #[command(subcommand)]
        verb: ConfigVerb,
    },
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
    /// Reserve a context, layer or path glob for this session, so other sessions see the overlap.
    Claim {
        #[command(subcommand)]
        verb: ClaimVerb,
    },
    /// Take findings one budget at a time, and acknowledge or defer them.
    Findings {
        #[command(subcommand)]
        verb: FindingsVerb,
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
    /// Say what a finding means, why it is reported and how to set its level. Without a name, list them all.
    Explain {
        /// The name in brackets at the end of a finding, or a rule such as `markdown:links`.
        name: Option<String>,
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
    /// Answer an agent's hook events: introduce the rules, refuse an edit that breaks one, check the finished change.
    Hook {
        #[command(subcommand)]
        verb: HookVerb,
    },
    /// Write `archagent.toml` from a template and the workspace's packages; `--dry-run` prints it instead.
    Init(InitArgs),
    /// Print the usage spec (usage.jdx.dev) for completions, docs and agents.
    Usage,
    /// Update archagent itself, as the daemon does once a day.
    Update {
        #[command(subcommand)]
        verb: UpdateVerb,
    },
}

#[derive(Subcommand)]
pub(crate) enum UpdateVerb {
    /// Look for a newer release (or branch head, with ARCHAGENT_SOURCE) now and install it. Daemons switch at their
    /// next call.
    Check,
}

#[derive(Subcommand)]
pub(crate) enum HookVerb {
    /// Read a Claude Code hook event from stdin: SessionStart, SubagentStart, UserPromptSubmit, PreToolUse or Stop.
    Claude,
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

#[derive(clap::Args, Default)]
pub(crate) struct InitArgs {
    /// Template to copy: `rust-workspace`, `ts-monorepo` or `hexagonal`. Default: the one that fits the workspace.
    #[arg(long)]
    pub from: Option<String>,
    /// Print the file that would be written, and write nothing.
    #[arg(long)]
    pub dry_run: bool,
    /// Replace an existing `archagent.toml`.
    #[arg(long)]
    pub force: bool,
    /// Name the templates and stop.
    #[arg(long)]
    pub list: bool,
    /// Leave a workspace package out (repeat for more).
    #[arg(long = "exclude", value_name = "PACKAGE")]
    pub exclude: Vec<String>,
    /// Branch that changes are compared with; written only when it is not `main`.
    #[arg(long, value_name = "BRANCH")]
    pub target: Option<String>,
}

#[derive(Subcommand)]
pub(crate) enum ConfigVerb {
    /// Show each effective setting with its origin: default, user file, archagent.toml or environment.
    Show,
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
        /// First replay the logged events after this sequence number (the `#N` of an event).
        #[arg(long)]
        since: Option<u64>,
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
    /// Default: the view's extent, then change.
    #[arg(long, value_enum)]
    pub extent: Option<ExtentArg>,
    /// Groups per page. 0 shows all. Default: [delivery] budget in archagent.toml.
    #[arg(long)]
    pub budget: Option<usize>,
    #[arg(long, default_value_t = 1)]
    pub page: usize,
    /// Accept one new or worse finding by its key (repeatable). It is shown as accepted and does not fail.
    #[arg(long = "accept", value_name = "KEY")]
    pub accept: Vec<String>,
    /// Check through this runtime view: its paths, raised levels, base, extent and budget.
    #[arg(long, env = "ARCHAGENT_VIEW")]
    pub view: Option<String>,
    /// List every place of a repeated warning, which is one line otherwise.
    #[arg(long)]
    pub verbose: bool,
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
    /// Print a session's worktrees, open findings and claims now and after each change, until it ends.
    /// Exits 3 when there is nothing to watch: no archagent.toml here, and no daemon runs.
    Watch {
        /// Default: the calling agent's session.
        id: Option<String>,
    },
}
