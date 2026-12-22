/// Key part, line, symbol, message and fix.
pub(super) type Problem = (String, u32, Option<String>, String, &'static str);

pub(super) fn at(part: &str, line: u32, message: String, fix: &'static str) -> Problem {
    (part.into(), line, None, message, fix)
}
