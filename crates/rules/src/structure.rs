//! `markdown:structure`: the frontmatter parses, one H1, no skipped heading levels (ADR 17).

use archagent_core::doc::Doc;
use archagent_core::{Finding, Policy};

use crate::Analysis;
use crate::kinds::problem::{Problem, at, heading};
use crate::kinds::run;

const MODULE: &str = "markdown:structure";

#[hotpath::measure]
pub fn check(analysis: &Analysis, policy: &Policy) -> Vec<Finding> {
    run(analysis, policy, MODULE, &|_| true, &problems)
}

fn problems(path: &str, doc: &Doc) -> Vec<Problem> {
    let mut out = Vec::new();
    if let Some(Err(why)) = doc.frontmatter.as_ref().map(|f| &f.values) {
        let message = format!("the frontmatter does not parse: {why}");
        let fix = "Quote a value that holds `: ` or starts with a symbol.";
        out.push(at("invalid-frontmatter", "frontmatter", 1, message, fix));
    }
    // The full text of a site is its pages end to end, each with its own title.
    let many = path.rsplit('/').next() == Some("llms-full.txt");
    let mut top = doc.headings.iter().filter(|h| h.level == 1);
    let titled = doc.frontmatter.as_ref().and_then(|f| f.values.as_ref().ok()).is_some_and(|v| v.contains_key("title"));
    if top.next().is_none() && !titled && !doc.headings.is_empty() {
        let line = doc.headings[0].line;
        let message = "no H1 heading names the document".into();
        out.push(at("missing-titles", "no-h1", line, message, "Start it with one `# Title`."));
    }
    for h in top.filter(|_| !many) {
        let message = format!("a second H1, `{}`", h.text);
        let fix = "Make it `##`, or move it to its own file.";
        out.push(heading("extra-titles", "h1", h, message, fix));
    }
    for pair in doc.headings.windows(2) {
        let (above, h) = (&pair[0], &pair[1]);
        if h.level > above.level + 1 {
            let message = format!("`{}` is H{} under an H{}: a level is skipped", h.text, h.level, above.level);
            let fix = "Use the next level down.";
            out.push(heading("skipped-headings", "skip", h, message, fix));
        }
    }
    out
}

#[cfg(test)]
mod tests;
