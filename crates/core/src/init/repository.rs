/// What `init` can read of a repository: its tracked paths, and the text of a file.
pub struct Repository<'a> {
    pub files: &'a [String],
    pub read: &'a dyn Fn(&str) -> Option<String>,
}
