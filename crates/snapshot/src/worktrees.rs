use std::path::PathBuf;

/// One entry of `git worktree list`. Bare entries are skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub root: PathBuf,
    pub head: Option<String>,
    /// Short branch name, or `None` when detached.
    pub branch: Option<String>,
}

/// Parses `git worktree list --porcelain -z`.
pub fn parse(out: &str) -> Vec<Worktree> {
    let mut list = Vec::new();
    let mut cur: Option<Worktree> = None;
    let mut bare = false;
    for field in out.split('\0') {
        if let Some(path) = field.strip_prefix("worktree ") {
            list.extend(cur.take().filter(|_| !bare));
            bare = false;
            cur = Some(Worktree { root: PathBuf::from(path), head: None, branch: None });
        } else if let Some(w) = cur.as_mut() {
            if let Some(sha) = field.strip_prefix("HEAD ") {
                w.head = Some(sha.into());
            } else if let Some(b) = field.strip_prefix("branch ") {
                w.branch = Some(b.strip_prefix("refs/heads/").unwrap_or(b).into());
            } else if field == "bare" {
                bare = true;
            }
        }
    }
    list.extend(cur.filter(|_| !bare));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain() {
        let out = "worktree /r\0bare\0\0worktree /a\0HEAD 1111\0branch refs/heads/main\0\0\
                   worktree /b\0HEAD 2222\0detached\0\0";
        let got = parse(out);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], Worktree { root: "/a".into(), head: Some("1111".into()), branch: Some("main".into()) });
        assert_eq!((got[1].root.to_str(), got[1].branch.as_deref()), (Some("/b"), None));
    }
}
