//! `config show`: each effective setting and the layer it came from (ADR 19).

use std::path::Path;
use std::process::ExitCode;

use archagent_core::Config;
use archagent_core::settings::Setting;
use serde_json::json;

use crate::print;

fn row<T: ToString>(key: &str, r: Setting<T>) -> (String, String, &'static str) {
    (key.into(), r.value.to_string(), r.origin.label())
}

pub(crate) fn show(dir: &Path, json: bool) -> anyhow::Result<ExitCode> {
    let c = Config::load(dir)?;
    let conflict = c.on_conflict();
    let rows = [
        row(
            "claims.on_conflict",
            Setting { value: format!("{:?}", conflict.value).to_lowercase(), origin: conflict.origin },
        ),
        row("delivery.budget", c.budget()),
        row("check.accept_trailers", c.accept_trailers()),
    ];
    let as_json = rows.iter().map(|(k, v, o)| json!({ "key": k, "value": v, "origin": o })).collect::<Vec<_>>();
    print(json, &as_json, |_| rows.iter().map(|(k, v, o)| format!("{k} = {v}  ({o})\n")).collect())?;
    Ok(ExitCode::SUCCESS)
}
