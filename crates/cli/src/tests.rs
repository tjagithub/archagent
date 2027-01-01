//! The usage spec in `archagent.usage.kdl` must match the clap definitions.

pub(crate) mod arb;
mod args;
mod explain;
mod render;

use clap::CommandFactory;
use usage::{Spec, SpecCommand, SpecCommandEffect as Effect};

use crate::USAGE_SPEC;
use crate::args::Cli;

/// What each command does to state; a new command must be listed here.
fn effect(path: &str) -> Option<Effect> {
    Some(match path {
        "daemon status" | "check run" | "events watch" | "session watch" | "module list" | "view show"
        | "session list" | "session tree" | "view tree" | "claim list" | "worktree list" | "baseline show"
        | "config show" | "explain" | "usage" => Effect::Read,
        "daemon start" | "daemon stop" | "session register" | "session end" | "baseline record" | "baseline push"
        | "baseline fetch" | "view open" | "view close" | "findings next" | "findings ack" | "findings defer"
        | "claim acquire" | "claim release" | "hook claude" | "update check" | "init" => Effect::Write,
        _ => return None,
    })
}

fn annotate(cmd: &mut SpecCommand, path: &str, missing: &mut Vec<String>) {
    if cmd.subcommands.is_empty() && !cmd.hide {
        match effect(path) {
            Some(e) => cmd.effect = Some(e),
            None => missing.push(path.to_string()),
        }
    }
    for (name, sub) in cmd.subcommands.iter_mut() {
        annotate(sub, format!("{path} {name}").trim(), missing);
    }
}

/// usage-lib does not copy clap's `env`; without it an env-backed argument looks required.
fn envs(clap: &clap::Command, cmd: &mut SpecCommand) {
    let env = |a: &clap::Arg| a.get_env().map(|e| e.to_string_lossy().into_owned());
    for (a, s) in clap.get_positionals().zip(cmd.args.iter_mut()) {
        s.env = env(a);
    }
    for a in clap.get_arguments().filter(|a| !a.is_positional()) {
        let long = |f: &&mut usage::SpecFlag| a.get_long().is_some_and(|l| f.long.iter().any(|x| x == l));
        if let Some(f) = cmd.flags.iter_mut().find(long) {
            f.env = env(a);
        }
    }
    for sub in clap.get_subcommands() {
        if let Some(s) = cmd.subcommands.get_mut(sub.get_name()) {
            envs(sub, s);
        }
    }
}

fn spec() -> String {
    let clap = Cli::command();
    let mut spec = Spec::from(&clap);
    envs(&clap, &mut spec.cmd);
    spec.bin = "archagent".into();
    let mut missing = vec![];
    annotate(&mut spec.cmd, "", &mut missing);
    assert!(missing.is_empty(), "commands without an effect: {missing:?}");
    format!("// @generated from the clap definitions; UPDATE_USAGE=1 cargo test -p archagent rewrites it\n{spec}")
}

#[test]
fn the_usage_spec_is_current() {
    let spec = spec();
    if std::env::var_os("UPDATE_USAGE").is_some() {
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/archagent.usage.kdl"), &spec).unwrap();
    } else {
        assert!(USAGE_SPEC == spec, "archagent.usage.kdl is stale: run UPDATE_USAGE=1 cargo test -p archagent");
    }
}
