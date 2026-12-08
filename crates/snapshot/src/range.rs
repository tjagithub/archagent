/// One side of a comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spec {
    Base,
    Head,
    Staged,
    Worktree,
    Rev(String),
    /// The first parent of a revision, or the empty tree for a root commit.
    Parent(String),
    MergeBase(Box<Spec>, Box<Spec>),
}

impl Spec {
    pub fn named(s: &str) -> Spec {
        match s {
            "base" => Spec::Base,
            "head" | "HEAD" => Spec::Head,
            "staged" => Spec::Staged,
            "worktree" => Spec::Worktree,
            other => Spec::Rev(other.into()),
        }
    }

    pub fn name(&self) -> String {
        match self {
            Spec::Base => "base".into(),
            Spec::Head => "head".into(),
            Spec::Staged => "staged".into(),
            Spec::Worktree => "worktree".into(),
            Spec::Rev(r) => r.clone(),
            Spec::Parent(r) => format!("{r}^"),
            Spec::MergeBase(a, b) => format!("merge-base({}, {})", a.name(), b.name()),
        }
    }
}

/// Parses a comparison in `git diff` grammar into (original, changed).
pub fn parse_range(args: &[String]) -> Result<(Spec, Spec), String> {
    match args {
        [] => Ok((Spec::Base, Spec::Worktree)),
        [one] if one == "staged" => Ok((Spec::Head, Spec::Staged)),
        [one] => {
            if let Some(rev) = one.strip_suffix("^!") {
                return Ok((Spec::Parent(rev.into()), Spec::Rev(rev.into())));
            }
            if let Some((a, b)) = one.split_once("...") {
                let (a, b) = (side(a, Spec::Head), side(b, Spec::Head));
                return Ok((Spec::MergeBase(Box::new(a), Box::new(b.clone())), b));
            }
            if let Some((a, b)) = one.split_once("..") {
                return Ok((side(a, Spec::Head), side(b, Spec::Head)));
            }
            Ok((Spec::named(one), Spec::Worktree))
        }
        [a, b] => Ok((Spec::named(a), Spec::named(b))),
        _ => Err("expected at most two snapshots".into()),
    }
}

fn side(s: &str, default: Spec) -> Spec {
    if s.is_empty() { default } else { Spec::named(s) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> (Spec, Spec) {
        parse_range(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn git_diff_grammar() {
        assert_eq!(p(&[]), (Spec::Base, Spec::Worktree));
        assert_eq!(p(&["staged"]), (Spec::Head, Spec::Staged));
        assert_eq!(p(&["worktree", "staged"]), (Spec::Worktree, Spec::Staged));
        assert_eq!(p(&["main..feat"]), (Spec::Rev("main".into()), Spec::Rev("feat".into())));
        assert_eq!(p(&["abc^!"]), (Spec::Parent("abc".into()), Spec::Rev("abc".into())));
        assert_eq!(p(&["v1"]), (Spec::Rev("v1".into()), Spec::Worktree));
        let (a, b) = p(&["base...head"]);
        assert_eq!(a, Spec::MergeBase(Box::new(Spec::Base), Box::new(Spec::Head)));
        assert_eq!(b, Spec::Head);
    }
}
