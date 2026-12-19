//! Verbs of the `view`, `findings` and `claim` nouns, and the extent flag.

use archagent_core::Level;
use archagent_core::delivery::Extent;
use clap::{Args, Subcommand, ValueEnum};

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
pub(crate) enum ViewVerb {
    /// Show the effective level of every module at a path.
    Show { path: String },
    /// Open a runtime view for a task, inside ARCHAGENT_VIEW if set. Prints its ID.
    Open(OpenArgs),
    /// Close a view and its open children. Prints the roll-up its parent keeps.
    Close {
        #[arg(env = "ARCHAGENT_VIEW")]
        id: String,
    },
    /// Show runtime views as a tree, with the roll-ups of closed children.
    Tree {
        /// Closed views too.
        #[arg(long)]
        all: bool,
    },
}

#[derive(Args)]
pub(crate) struct OpenArgs {
    #[arg(long)]
    pub name: Option<String>,
    /// A glob the view covers (repeatable). A child view narrows its parent's paths.
    #[arg(long = "path", value_name = "GLOB")]
    pub paths: Vec<String>,
    /// The original snapshot of checks in this view, in range grammar, such as `main...`.
    #[arg(long)]
    pub base: Option<String>,
    #[arg(long, value_enum)]
    pub extent: Option<ExtentArg>,
    #[arg(long)]
    pub budget: Option<usize>,
    /// Run a module or group at this level at least (repeatable). Levels only go up.
    #[arg(long, value_name = "MODULE=LEVEL", value_parser = raise)]
    pub raise: Vec<(String, Level)>,
    #[arg(long, env = "ARCHAGENT_VIEW")]
    pub parent: Option<String>,
    /// The session that owns the view; it closes when the session ends. Default: this agent's.
    #[arg(long, env = "ARCHAGENT_SESSION")]
    pub session: Option<String>,
}

fn raise(s: &str) -> Result<(String, Level), String> {
    let (module, level) = s.split_once('=').ok_or("expected MODULE=LEVEL")?;
    let level = serde_json::from_value(serde_json::Value::String(level.into()))
        .map_err(|_| format!("unknown level {level}; use observe, warn or enforce"))?;
    Ok((module.into(), level))
}

#[derive(Subcommand)]
pub(crate) enum FindingsVerb {
    /// Show the findings not yet sent to this view or session, one budget at a time, and mark them sent.
    Next {
        range: Vec<String>,
        #[arg(long, value_enum)]
        extent: Option<ExtentArg>,
        #[arg(long)]
        budget: Option<usize>,
        #[command(flatten)]
        to: Recipient,
    },
    /// Acknowledge findings by key: they are not sent again unless their level or metric changes.
    Ack {
        #[arg(required = true, value_name = "KEY")]
        keys: Vec<String>,
        #[command(flatten)]
        to: Recipient,
    },
    /// Defer findings by key: not sent again, and handed to the parent when the view closes.
    Defer {
        #[arg(required = true, value_name = "KEY")]
        keys: Vec<String>,
        #[arg(long)]
        reason: Option<String>,
        #[command(flatten)]
        to: Recipient,
    },
}

/// Findings go to the view, else to the session. Default: this agent's session.
#[derive(Args)]
pub(crate) struct Recipient {
    #[arg(long, env = "ARCHAGENT_VIEW")]
    pub view: Option<String>,
    #[arg(long, env = "ARCHAGENT_SESSION")]
    pub session: Option<String>,
}

#[derive(Subcommand)]
pub(crate) enum ClaimVerb {
    /// Reserve a scope for this session: `context:<name>`, `layer:<name>`, `symbol:<path>#<name>`, `lines:<path>:<first>-<last>` or a path glob.
    /// An edit claims the symbols or lines it changes by itself; use this for a wider scope.
    /// Exits 1 when another session's claim overlaps.
    Acquire {
        scope: String,
        #[arg(long)]
        reason: Option<String>,
        /// Claim even when another session's claim overlaps.
        #[arg(long)]
        force: bool,
        #[arg(long, env = "ARCHAGENT_SESSION")]
        session: Option<String>,
    },
    /// Release claims by ID.
    Release {
        #[arg(required = true, value_name = "ID")]
        ids: Vec<String>,
    },
    /// Live claims; `--all` adds released ones and those of ended sessions.
    List {
        #[arg(long)]
        all: bool,
    },
}
