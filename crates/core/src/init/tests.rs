use std::collections::BTreeMap;

use super::*;

fn repo(files: &[(&str, &str)]) -> (Vec<String>, BTreeMap<String, String>) {
    (
        files.iter().map(|(p, _)| p.to_string()).collect(),
        files.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect(),
    )
}

fn propose_in(files: &[(&str, &str)], name: Option<&str>, exclude: &[&str]) -> Result<Proposal, InitError> {
    let (paths, texts) = repo(files);
    let read = |p: &str| texts.get(p).cloned();
    let exclude: Vec<String> = exclude.iter().map(|s| s.to_string()).collect();
    propose(name, &Repository { files: &paths, read: &read }, &[], &exclude)
}

const CARGO: [(&str, &str); 5] = [
    ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/old\"]\n"),
    ("crates/core/Cargo.toml", "[package]\nname = \"core\"\n[dependencies]\nserde = \"1\"\n"),
    (
        "crates/app/Cargo.toml",
        "[package]\nname = \"app\"\n[dependencies]\ncore = { path = \"../core\" }\nserde = \"1\"\n[dev-dependencies]\nx = { package = \"core\", path = \"../core\" }\n",
    ),
    ("crates/old/Cargo.toml", "[package]\nname = \"old\"\n"),
    ("crates/core/fuzz/Cargo.toml", "[package]\nname = \"fuzz\"\n"),
];

#[test]
fn a_cargo_workspace_gives_a_layer_per_member() {
    let p = propose_in(&CARGO, None, &[]).unwrap();
    assert_eq!(p.template, "rust-workspace");
    let want = [("app", "crates/app", vec!["core".to_string()]), ("core", "crates/core", vec![])];
    let got: Vec<_> = p.packages.iter().map(|p| (p.name.as_str(), p.dir.as_str(), p.deps.clone())).collect();
    assert_eq!(got, want);
    assert!(p.text.contains("name = \"app\"\npaths = [\"crates/app/**\"]\nmay_import = [\"core\"]"), "{}", p.text);
    let config = crate::Config::parse(&p.text, "archagent.toml").unwrap();
    assert_eq!((config.layers.len(), config.contexts.len()), (2, 2));
}

#[test]
fn excluded_packages_leave_no_trace() {
    let p = propose_in(&CARGO, None, &["core"]).unwrap();
    assert_eq!(p.packages.len(), 1);
    assert!(p.packages[0].deps.is_empty());
}

#[test]
fn pnpm_and_npm_workspaces_read_their_lists() {
    let pkg = |n: &str, d: &str| format!("{{\"name\":\"@s/{n}\",\"dependencies\":{{{d}}}}}");
    let (a, b) = (pkg("a", ""), pkg("b", "\"@s/a\":\"workspace:*\",\"react\":\"1\""));
    let pnpm = [
        ("pnpm-workspace.yaml", "packages:\n  - 'packages/*'  # all\n  - '!packages/skip'\n"),
        ("packages/a/package.json", &a),
        ("packages/b/package.json", &b),
        ("packages/skip/package.json", &a),
    ];
    let p = propose_in(&pnpm, None, &[]).unwrap();
    assert_eq!(p.template, "ts-monorepo");
    assert_eq!(p.packages[1].deps, ["@s/a"]);
    assert_eq!(p.packages.len(), 2);
    let root = "{\"workspaces\":{\"packages\":[\"packages/*\"]}}";
    let npm = [("package.json", root), ("packages/a/package.json", &a), ("packages/b/package.json", &b)];
    assert_eq!(propose_in(&npm, None, &[]).unwrap().packages.len(), 2);
}

#[test]
fn the_hexagonal_template_is_fixed_and_parses() {
    let p = propose_in(&[], Some("hexagonal"), &[]).unwrap();
    let c = crate::Config::parse(&p.text, "archagent.toml").unwrap();
    assert_eq!(c.layers.len(), 3);
}

#[test]
fn a_repository_without_workspace_or_with_a_wrong_name_is_refused() {
    assert!(matches!(propose_in(&[], None, &[]), Err(InitError::NoWorkspace)));
    assert!(matches!(propose_in(&[], Some("nope"), &[]), Err(InitError::Unknown(_))));
    assert!(matches!(propose_in(&[], Some("rust-workspace"), &[]), Err(InitError::NoPackages(0))));
}

fn mine(name: &str, text: &str) -> UserTemplate {
    UserTemplate { name: name.into(), path: format!("rules/{name}.toml"), text: text.into() }
}

#[test]
fn a_user_template_is_copied_and_hides_the_built_in_of_its_name() {
    let text = "[[layer]]\nname = \"mine\"\npaths = [\"x/**\"]\n";
    let user = [mine("hexagonal", text), mine("team", text)];
    let repo = Repository { files: &[], read: &|_| None };
    let p = propose(Some("hexagonal"), &repo, &user, &[]).unwrap();
    assert!(p.text.ends_with(text) && !p.text.contains("domain"), "{}", p.text);
    let listed: Vec<_> = list(&user).into_iter().map(|l| (l.name, l.source)).collect();
    let want = [
        ("hexagonal", "rules/hexagonal.toml"),
        ("team", "rules/team.toml"),
        ("rust-workspace", "built in"),
        ("ts-monorepo", "built in"),
    ];
    assert_eq!(listed, want.map(|(n, s)| (n.to_string(), s.to_string())));
}

#[test]
fn a_user_template_that_does_not_parse_is_refused() {
    let repo = Repository { files: &[], read: &|_| None };
    let bad = [mine("bad", "[[layer]\n")];
    assert!(matches!(propose(Some("bad"), &repo, &bad, &[]), Err(InitError::Template { .. })));
}
