//! `markdown:structure`: the frontmatter parses, one H1, no skipped heading levels (ADR 17).

use std::collections::BTreeMap;

use archagent_core::doc::Doc;
use archagent_core::{Finding, Level, Policy};

use crate::Analysis;

const MODULE: &str = "markdown:structure";

/// Key part, line, symbol, message and fix.
type Problem = (String, u32, Option<String>, String, &'static str);

#[hotpath::measure]
pub fn check(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    let mut out = Vec::new();
    for (path, facts) in &analysis.docs {
        let Some(doc) = &facts.doc else { continue };
        let eff = policy.effective(MODULE, path);
        if eff.level == Level::Off {
            continue;
        }
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for (part, line, symbol, message, fix) in problems(path, doc) {
            let n = seen.entry(part.clone()).or_default();
            *n += 1;
            out.push(Finding {
                module: MODULE.into(),
                key: format!("{MODULE}:{path}:{part}#{n}"),
                path: path.clone(),
                line,
                symbol,
                message,
                fix: Some(fix.into()),
                metric: None,
                related: vec![],
                level: eff.level,
                views: eff.views.clone(),
            });
        }
    }
    out
}

fn problems(path: &str, doc: &Doc) -> Vec<Problem> {
    let mut out = Vec::new();
    if let Some(Err(why)) = doc.frontmatter.as_ref().map(|f| &f.values) {
        let message = format!("the frontmatter does not parse: {why}");
        out.push(("frontmatter".into(), 1, None, message, "Quote a value that holds `: ` or starts with a symbol."));
    }
    // The full text of a site is its pages end to end, each with its own title.
    let many = path.rsplit('/').next() == Some("llms-full.txt");
    let mut top = doc.headings.iter().filter(|h| h.level == 1);
    let titled = doc.frontmatter.as_ref().and_then(|f| f.values.as_ref().ok()).is_some_and(|v| v.contains_key("title"));
    if top.next().is_none() && !titled && !doc.headings.is_empty() {
        let line = doc.headings[0].line;
        out.push((
            "no-h1".into(),
            line,
            None,
            "no H1 heading names the document".into(),
            "Start it with one `# Title`.",
        ));
    }
    for h in top.filter(|_| !many) {
        let message = format!("a second H1, `{}`", h.text);
        let fix = "Make it `##`, or move it to its own file.";
        out.push((format!("h1:{}", h.anchor), h.line, Some(h.text.clone()), message, fix));
    }
    for pair in doc.headings.windows(2) {
        let (above, h) = (&pair[0], &pair[1]);
        if h.level > above.level + 1 {
            let message = format!("`{}` is H{} under an H{}: a level is skipped", h.text, h.level, above.level);
            let fix = "Use the next level down.";
            out.push((format!("skip:{}", h.anchor), h.line, Some(h.text.clone()), message, fix));
        }
    }
    out
}

#[cfg(test)]
mod tests;
