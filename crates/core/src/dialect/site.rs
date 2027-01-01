//! Who renders a file: what the repository says, and the dialects that follow.

use super::Dialect::{self, Agent, Docusaurus, Gfm, Github, Hugo, Jekyll, Mdx, Obsidian, Quarto};

/// What the repository says about who renders its documents.
#[derive(Debug, Clone, Default)]
pub struct Site {
    /// The `origin` remote is on github.com.
    pub github: bool,
    /// Directories that hold `.obsidian/`, as `""` or with a trailing `/`.
    pub vaults: Vec<String>,
    /// Directories that hold a site generator's config, and the generator.
    pub generators: Vec<(String, Dialect)>,
    /// Features that a generator's config turns off below a directory.
    pub off: Vec<(String, Vec<&'static str>)>,
}

impl Site {
    pub fn new<'a>(github: bool, paths: impl Iterator<Item = &'a str>) -> Self {
        let (mut vaults, mut generators) = (Vec::new(), Vec::new());
        for path in paths {
            if let Some(dir) = vault(path) {
                vaults.push(dir.to_string());
            } else if let Some(found) = generator(path) {
                generators.push(found);
            }
        }
        vaults.sort();
        vaults.dedup();
        generators.sort();
        generators.dedup();
        Self { github, vaults, generators, off: Vec::new() }
    }

    /// Reads a generator's config for the features it turns off. Only Hugo's `hugo.toml` is read.
    pub fn narrow(&mut self, path: &str, text: &str) {
        let Some((dir, Hugo)) = generator(path) else { return };
        if path.ends_with(".toml") && !text.is_empty() {
            let off = hugo_off(text);
            if !off.is_empty() {
                self.off.push((dir, off));
            }
        }
    }

    /// The features turned off for a file by the nearest config above it.
    pub fn off_for(&self, path: &str) -> Vec<&'static str> {
        let nearest =
            self.off.iter().filter(|(dir, _)| path.starts_with(dir.as_str())).max_by_key(|(dir, _)| dir.len());
        nearest.map(|(_, off)| off.clone()).unwrap_or_default()
    }
}

/// Goldmark extensions that `markup.goldmark.extensions` sets to false.
fn hugo_off(text: &str) -> Vec<&'static str> {
    let Ok(value) = text.parse::<toml::Table>() else { return Vec::new() };
    let extensions = value.get("markup").and_then(|m| m.get("goldmark")).and_then(|g| g.get("extensions"));
    const MAP: [(&str, &str); 6] = [
        ("table", "gfm.table"),
        ("strikethrough", "gfm.strikethrough"),
        ("linkify", "gfm.autolink"),
        ("taskList", "gfm.tasklist"),
        ("footnote", "footnote"),
        ("definitionList", "definition-list"),
    ];
    MAP.iter()
        .filter(|(key, _)| extensions.and_then(|e| e.get(key)).and_then(|v| v.as_bool()) == Some(false))
        .map(|(_, id)| *id)
        .collect()
}

fn vault(path: &str) -> Option<&str> {
    let at = if path.starts_with(".obsidian/") { 0 } else { path.find("/.obsidian/")? + 1 };
    Some(&path[..at])
}

/// A config at the top of a directory names its generator. `_config.yml` is Jekyll's.
fn generator(path: &str) -> Option<(String, Dialect)> {
    let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (&path[..d.len() + 1], n));
    let stem = name.split_once('.').map_or(name, |(s, _)| s);
    let ext = name.rsplit('.').next().unwrap_or_default();
    let dialect = match (stem, ext) {
        ("_quarto", "yml" | "yaml") => Quarto,
        ("hugo", "toml" | "yaml" | "yml" | "json") => Hugo,
        ("_config", "yml" | "yaml") => Jekyll,
        ("docusaurus", "js" | "cjs" | "mjs" | "ts" | "cts" | "mts") if name.starts_with("docusaurus.config.") => {
            Docusaurus
        }
        _ => return None,
    };
    // Hugo also reads `config/_default/hugo.toml`, which is the config of the directory above `config/`.
    let dir = dir.strip_suffix("config/_default/").unwrap_or(dir);
    Some((dir.to_string(), dialect))
}

/// Files a harness or a model reads by name.
const AGENT_FILES: [&str; 6] = ["CLAUDE.md", "CLAUDE.local.md", "AGENTS.md", "SKILL.md", "llms.txt", "llms-full.txt"];

/// Docusaurus builds pages from folders beside its config: not from a README next to it, nor from `.github/`.
fn builds(generator: Dialect, inside: &str) -> bool {
    generator != Docusaurus || (inside.contains('/') && !inside.starts_with('.'))
}

/// The renderers of a file that no `[[markdown]]` block names a dialect for.
pub fn detect(path: &str, site: &Site) -> Vec<Dialect> {
    let name = path.rsplit('/').next().unwrap_or(path);
    // A file on GitHub is read in both places: strict first.
    let also = |own: Dialect| if site.github { vec![own, Github] } else { vec![own] };
    let above = |(dir, own): &&(String, Dialect)| path.strip_prefix(dir.as_str()).is_some_and(|p| builds(*own, p));
    let nearest = site.generators.iter().filter(above).max_by_key(|(dir, _)| dir.len()).map(|(_, own)| *own);
    if path.ends_with(".mdx") {
        vec![if nearest == Some(Docusaurus) { Docusaurus } else { Mdx }]
    } else if path.ends_with(".qmd") {
        vec![Quarto]
    } else if site.vaults.iter().any(|v| path.starts_with(v.as_str())) {
        also(Obsidian)
    } else if AGENT_FILES.contains(&name) {
        vec![Agent]
    } else if nearest == Some(Docusaurus) {
        // Its syntax is never GitHub's, so its pages are judged as the site shows them.
        vec![Docusaurus]
    } else if let Some(own) = nearest {
        also(own)
    } else if site.github {
        vec![Github]
    } else {
        vec![Gfm]
    }
}
