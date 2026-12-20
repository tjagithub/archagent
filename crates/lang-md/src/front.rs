//! The frontmatter at the top of a document: `---` YAML or `+++` TOML.

use archagent_core::doc::Frontmatter;
use serde_json::{Map, Value};

pub(crate) fn read(src: &str) -> Option<Frontmatter> {
    let mut lines = src.strip_prefix('\u{feff}').unwrap_or(src).split_inclusive('\n');
    let (format, closers): (_, &[&str]) = match lines.next()?.trim_end() {
        "---" => ("yaml", &["---", "..."]),
        "+++" => ("toml", &["+++"]),
        _ => return None,
    };
    let mut text = String::new();
    for (i, line) in lines.enumerate() {
        if closers.contains(&line.trim_end()) {
            let values = if format == "yaml" { yaml(&text) } else { table(&text) };
            return Some(Frontmatter { format, end_line: u32::try_from(i + 2).unwrap_or(u32::MAX), values });
        }
        text.push_str(line);
    }
    // Unclosed: the first line is a thematic break.
    None
}

fn yaml(text: &str) -> Result<Map<String, Value>, String> {
    if text.lines().all(|l| l.trim().is_empty() || l.trim_start().starts_with('#')) {
        return Ok(Map::new());
    }
    match serde_saphyr::from_str::<Value>(text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(Value::Null) => Ok(Map::new()),
        Ok(_) => Err("not a mapping of keys to values".into()),
        Err(e) => Err(first_line(&e.to_string())),
    }
}

fn table(text: &str) -> Result<Map<String, Value>, String> {
    let table = text.parse::<toml::Table>().map_err(|e| first_line(&e.to_string()))?;
    match serde_json::to_value(table) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err("a value that has no JSON form".into()),
    }
}

fn first_line(message: &str) -> String {
    message.lines().next().unwrap_or_default().trim().to_string()
}
