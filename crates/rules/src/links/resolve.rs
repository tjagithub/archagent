//! Where a link leads in one snapshot.

use std::collections::BTreeSet;

use archagent_core::doc::{Doc, Link, LinkKind};

use crate::Analysis;

pub(super) enum Found {
    /// It resolves, or it leads out of what the repository can tell.
    Yes,
    NoFile(String),
    NoAnchor(String, String),
}

/// Every file of the snapshot, and every directory that holds one.
pub(super) struct Paths<'a> {
    analysis: &'a Analysis,
    files: BTreeSet<&'a str>,
    directories: BTreeSet<&'a str>,
}

impl<'a> Paths<'a> {
    pub fn new(analysis: &'a Analysis) -> Self {
        let keys = analysis.files.keys().chain(analysis.docs.keys()).chain(analysis.others.iter());
        let files: BTreeSet<&str> = keys.map(String::as_str).collect();
        let directories = files.iter().flat_map(|f| f.match_indices('/').map(|(i, _)| &f[..i])).collect();
        Self { analysis, files, directories }
    }

    fn exists(&self, path: &str) -> bool {
        // A submodule or a linked directory is one entry, so what lies in it cannot be told.
        let inside = || path.match_indices('/').any(|(i, _)| self.files.contains(&path[..i]));
        path.is_empty() || self.files.contains(path) || self.directories.contains(path) || inside()
    }

    pub fn find(&self, from: &str, link: &Link, obsidian: bool) -> Found {
        let target = decode(link.target.split('?').next().unwrap_or_default());
        if self.untold(from, &target, link.kind) {
            return Found::Yes;
        }
        let to = match self.target(from, &target, link.kind, obsidian) {
            Ok(to) => to,
            Err(found) => return found,
        };
        let Some(fragment) = link.fragment.as_deref().map(decode).filter(|f| !f.is_empty()) else { return Found::Yes };
        let judged = !(to.ends_with(".mdx") || to.ends_with(".qmd"));
        match self.analysis.docs.get(&to).and_then(|f| f.doc.as_deref()) {
            Some(doc) if judged && !anchored(doc, &fragment, obsidian) => Found::NoAnchor(to, fragment),
            _ => Found::Yes,
        }
    }

    /// A placeholder of a template, a path of the machine, or a route of a site such as `/faq/`.
    fn untold(&self, from: &str, target: &str, kind: LinkKind) -> bool {
        if target.contains(['{', '}', '<', '>', '*', '$']) || target.starts_with('~') || target == "..." {
            return true;
        }
        if !target.starts_with('/') {
            return false;
        }
        let path = target.trim_end_matches('/');
        let route = !path.rsplit('/').next().is_some_and(|n| n.contains('.'));
        let found = || self.exists(path.trim_start_matches('/')) || self.rooted(from, target).is_some();
        kind == LinkKind::Import || (route && !found())
    }

    /// The file the link names; else what to answer.
    fn target(&self, from: &str, target: &str, kind: LinkKind, obsidian: bool) -> Result<String, Found> {
        match kind {
            LinkKind::Anchor => Ok(from.to_string()),
            LinkKind::Wikilink if target.is_empty() => Ok(from.to_string()),
            LinkKind::Wikilink => self.note(from, target).ok_or_else(|| Found::NoFile(target.into())),
            _ => {
                let to = join(from, target).ok_or(Found::Yes)?;
                if self.exists(&to) {
                    return Ok(to);
                }
                // Obsidian reads a path from the vault root too.
                let vault = || obsidian.then(|| self.note(from, target)).flatten();
                self.rooted(from, target).or_else(vault).ok_or(Found::NoFile(to))
            }
        }
    }

    /// A site serves `/x` from one of the folders above the document.
    fn rooted(&self, from: &str, target: &str) -> Option<String> {
        let rest = target.strip_prefix('/')?.trim_end_matches('/');
        let above = from.match_indices('/').map(|(i, _)| &from[..=i]);
        above.map(|d| format!("{d}{rest}")).find(|p| self.exists(p))
    }

    /// Obsidian's resolution: by path from the vault root or by any tail of it, whatever the case; `.md` may be left out.
    fn note(&self, from: &str, name: &str) -> Option<String> {
        let vaults = self.analysis.site.vaults.iter();
        let root = vaults.filter(|v| from.starts_with(v.as_str())).max_by_key(|v| v.len()).map_or("", String::as_str);
        let name = name.trim_start_matches('/').to_lowercase();
        let wanted = [format!("{name}.md"), name];
        let matches = |file: &str| {
            let Some(inside) = file.strip_prefix(root) else { return false };
            let inside = inside.to_lowercase();
            wanted.iter().any(|w| inside.strip_suffix(w.as_str()).is_some_and(|d| d.is_empty() || d.ends_with('/')))
        };
        self.files.iter().filter(|f| matches(f)).min_by_key(|f| f.len()).map(|f| (*f).to_string())
    }
}

/// The repository path of `target` as written in `from`; none when it leaves the repository.
fn join(from: &str, target: &str) -> Option<String> {
    let dir = match target.starts_with('/') {
        true => "",
        false => from.rsplit_once('/').map_or("", |(d, _)| d),
    };
    let mut out: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(out.pop()?),
            p => out.push(p),
        }
    }
    Some(out.join("/"))
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |at: usize| bytes.get(at).and_then(|b| char::from(*b).to_digit(16));
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push(u8::try_from(high * 16 + low).unwrap_or(b'%'));
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether `fragment` names something in `doc`: GitHub's slug or an id, and in Obsidian a heading's text.
fn anchored(doc: &Doc, fragment: &str, obsidian: bool) -> bool {
    // GitHub's own: the top of the page, and lines of the source.
    let lines = fragment.strip_prefix('L').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    let fragment = fragment.strip_prefix("user-content-").unwrap_or(fragment);
    // `#A#B` is Obsidian's way to a heading under a heading.
    let last = fragment.rsplit('#').next().unwrap_or(fragment).to_lowercase();
    lines
        || fragment == "top"
        || doc.ids.iter().any(|i| i == fragment)
        || doc.headings.iter().any(|h| h.anchor == fragment || (obsidian && h.text.to_lowercase() == last))
}
