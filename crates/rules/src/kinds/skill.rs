//! `SKILL.md`: the frontmatter that agentskills.io and Claude Code read.

use archagent_core::doc::Doc;
use serde_json::Value;

use super::problem::{Problem, at};

pub(super) const MODULE: &str = "markdown:skill";

pub(super) fn is_kind(path: &str) -> bool {
    path.rsplit('/').next() == Some("SKILL.md")
}

/// Lowercase letters, digits and single hyphens, not at either end.
fn name_is_sound(name: &str) -> bool {
    let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    !name.is_empty() && name.chars().all(ok) && !name.starts_with('-') && !name.ends_with('-') && !name.contains("--")
}

fn problem(name: &'static str, part: &str, message: String, fix: &'static str) -> Problem {
    at(name, part, 1, message, fix)
}

pub(super) fn problems(path: &str, doc: &Doc) -> Vec<Problem> {
    let Some(front) = &doc.frontmatter else {
        let message = "a skill has no frontmatter, so it has no name or description".to_string();
        return vec![problem(
            "missing-skill-frontmatter",
            "frontmatter",
            message,
            "Start the file with `---`, `name:`, `description:` and `---`.",
        )];
    };
    // A frontmatter that does not parse is `markdown:structure`'s finding.
    let Ok(values) = &front.values else { return vec![] };
    let mut out = Vec::new();
    match values.get("name") {
        Some(Value::String(name)) => {
            if name.chars().count() > 64 || !name_is_sound(name) {
                let message =
                    format!("the skill name `{name}` is not 1 to 64 lowercase letters, digits and single hyphens");
                out.push(problem(
                    "invalid-skill-names",
                    "name",
                    message,
                    "Use lowercase words joined by single hyphens.",
                ));
            }
            let dir = path.rsplit('/').nth(1);
            if let Some(dir) = dir.filter(|d| d != name) {
                let message = format!("the skill name `{name}` differs from its directory `{dir}`");
                out.push(problem(
                    "mismatched-skill-names",
                    "name-dir",
                    message,
                    "Name the directory after the skill, or the skill after its directory.",
                ));
            }
        }
        _ => out.push(problem(
            "missing-skill-names",
            "name",
            "the skill has no `name`".into(),
            "Add `name:` with the skill's directory name.",
        )),
    }
    match values.get("description") {
        Some(Value::String(text)) if !text.trim().is_empty() => {
            let long = text.chars().count();
            if long > 1024 {
                let message = format!("the description is {long} characters; the limit is 1024");
                out.push(problem(
                    "long-skill-descriptions",
                    "description-long",
                    message,
                    "Cut it to what and when: 1024 characters at most.",
                ));
            }
        }
        _ => {
            let message = "the skill has no `description`, so an agent cannot tell when to use it".to_string();
            out.push(problem(
                "missing-skill-descriptions",
                "description",
                message,
                "Add `description:`: what the skill does and when to use it.",
            ));
        }
    }
    out
}
