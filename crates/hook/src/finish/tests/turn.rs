//! The end of a turn as a state machine: the first stop or one sent `again`, times what the port finds.

use archagent_core::delivery::{Group, Selection, Summary};
use archagent_core::{Compared, Level, Status};
use archagent_engine::{CheckOutput, Hidden, Notice};

use super::super::*;
use super::failing;
use crate::tests::support::{Dir, MockPort, sample};

#[derive(Clone, Copy, Debug)]
enum Found {
    Error,
    Nothing,
    Clean,
    StillFails,
    Failing,
}

const FOUND: [Found; 5] = [Found::Error, Found::Nothing, Found::Clean, Found::StillFails, Found::Failing];

fn clean() -> CheckOutput {
    let mut out = failing();
    (out.selection.groups, out.selection.summary, out.selection.fails, out.files) =
        (vec![], Summary::default(), false, 0);
    out
}

fn output(f: Found) -> anyhow::Result<Option<CheckOutput>> {
    match f {
        Found::Error => Err(anyhow::anyhow!("boom")),
        Found::Nothing => Ok(None),
        Found::Clean => Ok(Some(clean())),
        Found::StillFails => {
            Ok(Some(CheckOutput { selection: Selection { fails: true, ..clean().selection }, ..clean() }))
        }
        Found::Failing => Ok(Some(failing())),
    }
}

fn hidden(f: Found) -> anyhow::Result<Option<Hidden>> {
    output(f).map(|o| o.map(|out| Hidden { old: "aaaa".into(), new: Some("bbbb".into()), out }))
}

/// What the user is told and whether the agent is sent back, for one cell.
fn expected(again: bool, h: Found, n: Found) -> (bool, Vec<&'static str>) {
    let block = matches!(h, Found::Failing) || matches!(n, Found::Failing);
    let mut notes = vec![];
    match h {
        Found::Error => notes.push("changes to archagent.toml were not checked: boom"),
        Found::Nothing => {}
        Found::Failing => notes.push("differs from the rules this work began with (aaaa → bbbb) and hides 1 finding"),
        Found::Clean | Found::StillFails => notes.push("differs from the rules this work began with (aaaa → bbbb)"),
    }
    match n {
        Found::Error => notes.push("the rules were not checked: boom"),
        Found::StillFails if again => notes.push("0 files changed, a rule that must pass still fails"),
        Found::Failing => notes.push("1 file changed, 1 finding that must pass, sent back to the agent"),
        _ => {}
    }
    (block, notes)
}

#[test]
fn turn_end_machine_walks_every_stop_and_port_outcome() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    for again in [false, true] {
        for h in FOUND {
            for n in FOUND {
                let mut p = MockPort::new();
                let (mut ho, mut no) = (Some(hidden(h)), Some(output(n)));
                p.expect_worktrees().returning(|_| Ok(vec![]));
                p.expect_hidden().withf(move |_, a| *a == again).times(1).returning(move |_, _| ho.take().unwrap());
                p.expect_remembers().return_const(true);
                p.expect_next().withf(move |_, a| *a == again).times(1).returning(move |_, _| no.take().unwrap());
                let got = stop(&d.0, again, &mut p);
                let (block, notes) = expected(again, h, n);
                let cell = format!("again {again}, hidden {h:?}, next {n:?}: {got:?}");
                let got = got.unwrap_or_default();
                assert_eq!(got.get("decision").is_some(), block, "{cell}");
                let note = got.get("systemMessage").and_then(|v| v.as_str()).unwrap_or_default();
                assert_eq!(note.lines().filter(|l| !l.starts_with("  ")).count(), notes.len(), "{cell}");
                assert!(notes.iter().all(|n| note.contains(n)), "{cell}");
            }
        }
    }
}

fn out(failing: usize, warn: usize, summary: Summary, fails: bool) -> CheckOutput {
    let finding = |level| {
        let mut c = sample();
        c.finding.level = level;
        c
    };
    let mut findings: Vec<Compared> = (0..failing).map(|_| finding(Level::Enforce)).collect();
    findings.extend((0..warn).map(|_| finding(Level::Warn)));
    let group = Group { module: "layers".into(), level: Level::Enforce, status: Status::New, findings };
    let selection = Selection { groups: vec![group], remaining: 0, page: 1, summary, fails };
    CheckOutput { selection, files: 1, ..super::failing() }
}

#[test]
fn the_user_note_names_each_mix_of_failing_and_warning_findings() {
    let s = |new, accepted, resolved, unchanged| Summary { new, accepted, resolved, unchanged, ..Summary::default() };
    let cases = [
        (out(0, 0, s(0, 0, 0, 0), true), "a rule that must pass still fails: CMD"),
        (out(0, 0, s(2, 1, 0, 0), false), "nothing new (1 reported before)"),
        (out(0, 0, s(1, 1, 0, 0), false), "no new findings"),
        (out(0, 2, s(0, 0, 0, 0), false), "2 new warnings"),
        (out(1, 0, s(0, 0, 3, 0), true), "1 finding that must pass, sent back to the agent, 3 resolved"),
        (
            out(2, 1, s(0, 0, 0, 4), true),
            "2 findings that must pass, sent back to the agent, and 1 new warning, 4 from before",
        ),
        (out(6, 0, s(0, 0, 0, 0), true), "6 findings that must pass, sent back to the agent"),
    ];
    for (o, want) in cases {
        let text = result(&o, true, false, "CMD").unwrap();
        assert_eq!(text.lines().next().unwrap(), format!("1 file changed, {want}"));
        assert_eq!(text.ends_with("and more: CMD"), o.failing() > LISTED, "{text}");
    }
    let mut more = out(1, 0, s(0, 0, 0, 0), true);
    more.selection.remaining = 1;
    assert!(result(&more, false, false, "CMD").unwrap().ends_with("\n  and more: CMD"), "groups not shown");
    let mut accepted = out(0, 1, s(0, 0, 0, 0), false);
    accepted.selection.groups[0].findings[0].accepted = vec!["k".into()];
    accepted.repeat = true;
    assert_eq!(result(&accepted, false, false, "CMD"), None, "an accepted finding is not open");
}

/// One new warning and a claim met, as `next` returns them.
fn warned() -> CheckOutput {
    let mut o = out(0, 1, Summary { new: 1, ..Summary::default() }, false);
    let notice = |module: &str, message: &str| Notice { module: module.into(), message: message.into() };
    o.notices = vec![notice("claim", "another session holds src"), notice("accept", "k matches nothing")];
    o
}

#[test]
fn warnings_and_met_claims_reach_the_agent_without_blocking() {
    let d = Dir::repo(&[("archagent.toml", "")]);
    for tells in [false, true] {
        let mut p = MockPort::new();
        p.expect_worktrees().returning(|_| Ok(vec![]));
        p.expect_hidden().returning(|_, _| Ok(None));
        p.expect_remembers().return_const(tells);
        p.expect_next().returning(|_, _| Ok(Some(warned())));
        let got = stop(&d.0, false, &mut p).unwrap();
        assert!(got.get("decision").is_none(), "{got}");
        let context = got["hookSpecificOutput"]["additionalContext"].as_str();
        let note = got["systemMessage"].as_str().unwrap();
        assert_eq!(note.contains("1 new warning, sent to the agent"), tells, "{note}");
        assert_eq!(context.is_some(), tells, "{got}");
        let Some(context) = context else { continue };
        assert!(context.contains("src/a.rs:4  a imports b"), "{context}");
        assert!(context.contains("another session holds src") && !context.contains("matches nothing"), "{context}");
    }
}

#[test]
fn a_finding_reported_before_stays_named() {
    let mut o = out(0, 0, Summary { new: 1, ..Summary::default() }, false);
    o.open = vec![sample()];
    let text = result(&o, false, true, "CMD").unwrap();
    assert!(text.contains("nothing new (1 reported before)"), "{text}");
    assert!(text.ends_with("\n  src/a.rs:4  a imports b [forbidden-layer-imports] (reported before)"), "{text}");
    assert_eq!(advice(&o), None);
}
