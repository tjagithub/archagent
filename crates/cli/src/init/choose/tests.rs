use archagent_core::init::{Repository, UserTemplate};

use super::*;

/// Answers as told, and keeps the questions it got.
#[derive(Default)]
struct Script {
    template: &'static str,
    keep: Vec<usize>,
    branch: Option<&'static str>,
    asked: Vec<String>,
}

impl Ask for Script {
    fn one(&mut self, question: &str, options: Vec<String>, start: usize) -> anyhow::Result<usize> {
        self.asked.push(format!("{question} at {}", options[start].split_whitespace().next().unwrap()));
        Ok(options.iter().position(|o| o.starts_with(self.template)).unwrap())
    }

    fn many(&mut self, question: &str, options: Vec<String>) -> anyhow::Result<Vec<usize>> {
        self.asked.push(format!("{question}: {}", options.join(" ")));
        Ok(self.keep.clone())
    }

    fn text(&mut self, question: &str, default: &str) -> anyhow::Result<String> {
        self.asked.push(format!("{question} [{default}]"));
        Ok(self.branch.unwrap_or(default).to_owned())
    }
}

fn run(args: InitArgs, user: &[UserTemplate], ask: Option<&mut Script>) -> anyhow::Result<Proposal> {
    let files = ["Cargo.toml", "a/Cargo.toml", "b/Cargo.toml"].map(String::from);
    let read = |p: &str| {
        Some(match p {
            "Cargo.toml" => "[workspace]\nmembers = [\"a\", \"b\"]\n".into(),
            _ => format!("[package]\nname = \"{}\"\n", &p[..1]),
        })
    };
    let repo = Repository { files: &files, read: &read };
    choose(&args, &repo, user, "trunk", ask.map(|a| a as &mut dyn Ask))
}

#[test]
fn every_left_out_flag_is_asked_for() {
    let mut script = Script { template: "rust-workspace", keep: vec![1], ..Script::default() };
    let text = run(InitArgs::default(), &[], Some(&mut script)).unwrap().text;
    assert_eq!(script.asked, ["Template at rust-workspace", "Packages to give a layer: a b", "Target branch [trunk]"]);
    assert!(text.contains("name = \"b\"") && !text.contains("name = \"a\""), "{text}");
    assert!(text.ends_with("[repo]\ntarget = \"trunk\"\n"), "{text}");
}

#[test]
fn given_flags_are_not_asked_for() {
    let args = InitArgs {
        from: Some("rust-workspace".into()),
        exclude: vec!["a".into()],
        target: Some("main".into()),
        ..InitArgs::default()
    };
    let mut script = Script::default();
    let text = run(args, &[], Some(&mut script)).unwrap().text;
    assert!(script.asked.is_empty(), "{:?}", script.asked);
    assert!(!text.contains("[repo]"), "{text}");
}

#[test]
fn without_a_terminal_the_flags_alone_decide() {
    let text = run(InitArgs::default(), &[], None).unwrap().text;
    assert!(text.contains("name = \"a\"") && !text.contains("[repo]"), "{text}");
}

#[test]
fn a_template_with_a_target_keeps_it() {
    let user =
        [UserTemplate { name: "team".into(), path: "team.toml".into(), text: "[repo]\ntarget = \"dev\"\n".into() }];
    let mut script = Script { template: "team", ..Script::default() };
    run(InitArgs::default(), &user, Some(&mut script)).unwrap();
    assert_eq!(script.asked, ["Template at rust-workspace"]);
    let args = InitArgs { from: Some("team".into()), target: Some("main".into()), ..InitArgs::default() };
    assert!(run(args, &user, None).unwrap_err().to_string().contains("--target"));
}
