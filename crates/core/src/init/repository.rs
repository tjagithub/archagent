/// What `init` can read of a repository: its tracked paths, and the text of a file.
pub struct Repository<'a> {
    pub files: &'a [String],
    pub read: &'a dyn Fn(&str) -> Option<String>,
}

/// A template of the user: `<name>.toml` in the user's rules folder, copied as written.
#[derive(Debug, Clone)]
pub struct UserTemplate {
    pub name: String,
    pub path: String,
    pub text: String,
}
