//! `config show`: each effective setting and the layer it came from (ADR 19).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use archagent_core::Config;
use archagent_core::config::user_file;
use archagent_core::settings::{Origin, Setting, compilers};
use serde_json::json;

use crate::print;

fn row<T: ToString>(key: &str, r: Setting<T>) -> (String, String, &'static str) {
    (key.into(), r.value.to_string(), r.origin.label())
}

pub(crate) fn show(dir: &Path, json: bool) -> anyhow::Result<ExitCode> {
    let c = Config::load(dir)?;
    let conflict = c.on_conflict();
    let mut rows = vec![
        row(
            "claims.on_conflict",
            Setting { value: format!("{:?}", conflict.value).to_lowercase(), origin: conflict.origin },
        ),
        row("delivery.budget", c.budget()),
        row("check.accept_trailers", c.accept_trailers()),
    ];
    if let Some(version) = &c.types.typescript {
        rows.push(row("types.typescript", Setting { value: version.clone(), origin: Origin::Repository }));
    }
    let tsc = compilers(&user_file()?.types, std::env::var_os("ARCHAGENT_TSC").map(PathBuf::from));
    if !tsc.value.is_empty() {
        let paths = tsc.value.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ");
        rows.push(row("types.tsc", Setting { value: paths, origin: tsc.origin }));
    }
    let as_json = rows.iter().map(|(k, v, o)| json!({ "key": k, "value": v, "origin": o })).collect::<Vec<_>>();
    print(json, &as_json, |_| rows.iter().map(|(k, v, o)| format!("{k} = {v}  ({o})\n")).collect())?;
    Ok(ExitCode::SUCCESS)
}
