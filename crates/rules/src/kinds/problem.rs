use archagent_core::doc::Heading;

/// What is wrong in one document: the finding's name, its key part, and what it says.
pub(crate) struct Problem {
    pub(crate) name: &'static str,
    pub(crate) part: String,
    pub(crate) line: u32,
    pub(crate) symbol: Option<String>,
    pub(crate) message: String,
    pub(crate) fix: &'static str,
}

pub(crate) fn at(name: &'static str, part: &str, line: u32, message: String, fix: &'static str) -> Problem {
    Problem { name, part: part.into(), line, symbol: None, message, fix }
}

/// A problem of one heading, which its key names by anchor after `kind`.
pub(crate) fn heading(name: &'static str, kind: &str, h: &Heading, message: String, fix: &'static str) -> Problem {
    Problem { symbol: Some(h.text.clone()), ..at(name, &format!("{kind}:{}", h.anchor), h.line, message, fix) }
}
