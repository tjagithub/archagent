//! The command-line grammar, parsed without running anything. Env-backed values are not asserted.

use archagent_core::Level;
use clap::{CommandFactory, Parser};
use proptest::prelude::*;

use super::arb::level;
use crate::args::{BaselineVerb, CheckVerb, Cli, EventsVerb, Noun, ViewVerb};

fn parse(args: &[&str]) -> Cli {
    match Cli::try_parse_from(std::iter::once("archagent").chain(args.iter().copied())) {
        Ok(cli) => cli,
        Err(e) => panic!("{args:?}: {e}"),
    }
}

fn refused(args: &[&str]) -> String {
    Cli::try_parse_from(std::iter::once("archagent").chain(args.iter().copied())).err().expect("refused").to_string()
}

fn raised(args: &[&str]) -> Vec<(String, Level)> {
    let Noun::View { verb: ViewVerb::Open(open) } = parse(args).noun else { panic!("not view open") };
    open.raise
}

#[test]
fn the_grammar_is_consistent() {
    Cli::command().debug_assert();
}

#[test]
fn a_check_takes_a_range_paging_and_accepted_keys() {
    let cli =
        parse(&["check", "run", "main", "HEAD", "--budget", "0", "--page", "3", "--accept", "a", "--accept", "b"]);
    let Noun::Check { verb: CheckVerb::Run(run) } = cli.noun else { panic!("not check run") };
    assert_eq!(
        (run.range, run.budget, run.page, run.accept),
        (vec!["main".into(), "HEAD".into()], Some(0), 3, vec!["a".into(), "b".into()])
    );
    assert!(run.extent.is_none());
    let Noun::Check { verb: CheckVerb::Run(run) } = parse(&["check", "run", "--extent", "global"]).noun else {
        panic!()
    };
    assert!(run.range.is_empty() && run.page == 1 && run.budget.is_none());
    assert!(matches!(run.extent, Some(crate::args::ExtentArg::Global)));
}

#[test]
fn global_flags_go_before_or_after_the_verb() {
    for args in [
        &["-C", "/r", "--json", "--no-daemon", "module", "list"][..],
        &["module", "list", "--json", "-C", "/r", "--no-daemon"],
    ] {
        let cli = parse(args);
        assert!(cli.json && cli.no_daemon && cli.dir.as_deref() == Some(std::path::Path::new("/r")), "{args:?}");
    }
}

#[test]
fn baselines_default_to_head_and_origin() {
    assert!(
        matches!(parse(&["baseline", "show"]).noun, Noun::Baseline { verb: BaselineVerb::Show { rev } } if rev == "HEAD")
    );
    assert!(
        matches!(parse(&["baseline", "record"]).noun, Noun::Baseline { verb: BaselineVerb::Record { rev } } if rev == "HEAD")
    );
    assert!(
        matches!(parse(&["baseline", "push"]).noun, Noun::Baseline { verb: BaselineVerb::Push { remote } } if remote == "origin")
    );
    assert!(
        matches!(parse(&["baseline", "fetch", "up"]).noun, Noun::Baseline { verb: BaselineVerb::Fetch { remote } } if remote == "up")
    );
}

#[test]
fn events_watch_takes_a_budget_and_a_replay_point() {
    let cli = parse(&["events", "watch", "--all", "--budget", "0", "--since", "9"]);
    let Noun::Events { verb: EventsVerb::Watch { all, budget, since } } = cli.noun else { panic!("not events watch") };
    assert_eq!((all, budget, since), (true, Some(0), Some(9)));
}

#[test]
fn verbs_that_act_on_keys_or_ids_need_at_least_one() {
    for args in [&["findings", "ack"][..], &["findings", "defer"], &["claim", "release"]] {
        assert!(refused(args).contains("required"), "{args:?}");
    }
    assert!(refused(&["check", "run", "--page", "x"]).contains("invalid value"));
    assert!(refused(&["nothing"]).contains("unrecognized subcommand"));
    assert!(refused(&["check", "run", "--extent", "wide"]).contains("possible values: change, touched, global"));
}

#[test]
fn a_raise_needs_a_module_and_a_known_level() {
    assert!(refused(&["view", "open", "--raise", "layers"]).contains("expected MODULE=LEVEL"));
    assert!(
        refused(&["view", "open", "--raise", "layers=loud"])
            .contains("unknown level loud; use observe, warn or enforce")
    );
    assert!(refused(&["view", "open", "--raise", "layers=Warn"]).contains("unknown level Warn"));
    assert!(
        refused(&["view", "open", "--raise", "-x=warn"]).contains("unexpected argument '-x'"),
        "a leading - needs --raise="
    );
    assert!(refused(&["view", "open", "--raise", "a=b=warn"]).contains("unknown level b=warn"), "the first = splits");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn every_raise_parses_back_to_its_module_and_level_in_the_equals_form(raises in proptest::collection::vec(("[a-z:_-]{1,12}", level()), 0..4)) {
        let mut args = vec!["view".to_owned(), "open".to_owned()];
        for (m, l) in &raises {
            args.push(format!("--raise={m}={}", l.as_str()));
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        prop_assert_eq!(raised(&args), raises);
    }
}
