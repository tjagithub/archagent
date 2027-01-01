use std::collections::BTreeMap;

use archagent_core::finding::Metric;
use archagent_core::{Finding, Level, Policy};

use crate::Analysis;

const MODULE: &str = "complexity";
const DEFAULT_MAX_COGNITIVE: u32 = 15;

#[hotpath::measure]
pub fn check(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    let mut out = Vec::new();
    for (path, facts) in &analysis.files {
        let eff = policy.effective(MODULE, path);
        if eff.level == Level::Off {
            continue;
        }
        let budget = eff.param_u32("max_cognitive", DEFAULT_MAX_COGNITIVE);
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for f in &facts.functions {
            let n = seen.entry(f.name.as_str()).or_default();
            *n += 1;
            if f.cognitive <= budget {
                continue;
            }
            out.push(Finding {
                module: MODULE.into(),
                name: MODULE.into(),
                key: format!("{MODULE}:{path}:{}#{n}", f.name),
                path: path.clone(),
                line: f.line,
                symbol: Some(f.name.clone()),
                message: format!("{} has cognitive complexity {} (budget {budget})", f.name, f.cognitive),
                fix: Some("Extract nested branches into named functions, or flatten them with early returns.".into()),
                metric: Some(Metric { name: "cognitive".into(), value: f.cognitive.into(), budget: budget.into() }),
                related: vec![],
                level: eff.level,
                views: eff.views.clone(),
            });
        }
    }
    out
}
