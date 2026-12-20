//! Which language adapter reads a file, and its facts.

use archagent_core::facts::FileFacts;

/// Files some language adapter reads: TypeScript and JavaScript, Rust, and Cargo manifests.
pub fn is_source(path: &str) -> bool {
    archagent_lang_ts::is_source(path) || archagent_lang_rust::is_source(path)
}

#[hotpath::measure]
pub(crate) fn analyze(path: &str, src: &str) -> FileFacts {
    if archagent_lang_md::is_markdown(path) {
        FileFacts { doc: Some(Box::new(archagent_lang_md::analyze(src))), ..FileFacts::default() }
    } else if archagent_lang_rust::is_source(path) {
        archagent_lang_rust::analyze(path, src)
    } else {
        archagent_lang_ts::analyze(path, src)
    }
}
/// Files the rules read: source, and Markdown documents.
pub fn is_read(path: &str) -> bool {
    is_source(path) || archagent_lang_md::is_markdown(path)
}

/// Facts of one text, as `path` would hold it; none for a file no adapter reads.
pub fn facts(path: &str, text: &str) -> FileFacts {
    if is_source(path) { analyze(path, text) } else { FileFacts::default() }
}
