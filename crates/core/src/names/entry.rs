/// What a finding of one name is, and why it is reported.
pub struct Explained {
    pub id: &'static str,
    pub rule: &'static str,
    /// `None` where the rule reports this one thing, which its `about` says.
    pub what: Option<&'static str>,
    pub why: &'static str,
    /// Text that gives the finding; empty when words say it better.
    pub example: &'static str,
    /// Where others write the same rule; empty for one of archagent's own.
    pub see: &'static str,
}

/// A rule with one finding, which shares its name.
pub(super) const fn only(rule: &'static str, why: &'static str, example: &'static str, see: &'static str) -> Explained {
    Explained { id: rule, rule, what: None, why, example, see }
}
