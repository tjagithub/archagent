//! `baseline record|show|push|fetch`: findings recorded per commit in git notes (ADR 16).
//! These run in-process: CI has no daemon, and push and fetch are git's work.

use std::path::Path;
use std::process::ExitCode;

use archagent_engine::Engine;
use archagent_snapshot::NOTES_REF;
use serde_json::json;

use crate::args::BaselineVerb;
use crate::{print, render};

pub(crate) fn baseline(dir: &Path, verb: BaselineVerb, json: bool) -> anyhow::Result<ExitCode> {
    let engine = Engine::open(dir)?;
    match verb {
        BaselineVerb::Record { rev } => {
            let recorded = {
                let _permit = archagent_daemon::machine::hold();
                engine.record(&rev)?
            };
            print(json, &recorded, render::recorded_one)?;
        }
        BaselineVerb::Show { rev } => print(json, &engine.recorded(&rev)?, |sets| render::recorded(sets, &rev))?,
        BaselineVerb::Push { remote } => {
            engine.repo.push_notes(&remote)?;
            print(json, &json!({ "pushed": NOTES_REF, "remote": remote }), |_| {
                format!("pushed {NOTES_REF} to {remote}\n")
            })?;
        }
        BaselineVerb::Fetch { remote } => {
            let fetched = engine.repo.fetch_notes(&remote)?;
            let text = |_: &_| match fetched {
                true => format!("merged {NOTES_REF} from {remote}\n"),
                false => format!("{remote} has no {NOTES_REF}\n"),
            };
            print(json, &json!({ "fetched": fetched, "remote": remote }), text)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
