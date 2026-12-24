//! The base and the worktree as the TypeScript server sees them.

mod support;

use std::path::Path;
use std::time::Duration;

use archagent_core::Status;
use archagent_engine::{Engine, Layer, Limits, Server, locate};
use archagent_snapshot::Spec;
use support::{git, put, repo};

const LIB: &str = "packages/lib/index.ts";

/// A base where `out` is a number, under strict settings; a worktree that changes both, and adds and removes a file.
fn changed() -> tempfile::TempDir {
    let tmp = repo("");
    let d = tmp.path();
    put(d, ".gitignore", "node_modules\n");
    put(d, "tsconfig.base.json", r#"{ "compilerOptions": { "strict": true } }"#);
    put(d, "app/tsconfig.json", r#"{ "extends": "../tsconfig.base", "compilerOptions": { "module": "nodenext" } }"#);
    put(d, "app/package.json", r#"{ "type": "module", "dependencies": { "lib": "*" } }"#);
    put(d, "app/a.ts", "import { value } from 'lib';\nexport const out = value;\nexport const nothing = null;\n");
    put(d, "app/old.ts", "export const old = 1;\n");
    put(d, "packages/lib/package.json", r#"{ "name": "lib", "type": "module", "exports": "./index.ts" }"#);
    put(d, LIB, "export const value: number = 1;\n");
    std::fs::create_dir_all(d.join("app/node_modules")).unwrap();
    std::os::unix::fs::symlink("../../packages/lib", d.join("app/node_modules/lib")).unwrap();
    git(d, &["add", "."]);
    git(d, &["commit", "-qm", "typed"]);
    put(d, LIB, "export const value: string = 'a';\n");
    put(d, "tsconfig.base.json", r#"{ "compilerOptions": { "strict": false } }"#);
    put(d, "app/new.ts", "export const fresh = 1;\n");
    std::fs::remove_file(d.join("app/old.ts")).unwrap();
    tmp
}

#[test]
fn a_layer_holds_what_differs_from_the_disk() {
    let tmp = changed();
    let engine = Engine::open(tmp.path()).unwrap();
    let root = &engine.repo.root;
    assert_eq!(engine.layer(&Spec::Worktree, None).unwrap(), Layer::default());

    let base = engine.layer(&Spec::Head, None).unwrap();
    assert_eq!(
        base.files.keys().collect::<Vec<_>>(),
        [&root.join("app/old.ts"), &root.join(LIB), &root.join("tsconfig.base.json")]
    );
    assert!(base.files[&root.join(LIB)].contains("number"));
    assert_eq!(base.removed, [root.join("app/new.ts")]);

    let under = engine.layer(&Spec::Worktree, Some(&Spec::Head)).unwrap();
    assert_eq!(under.files.keys().collect::<Vec<_>>(), [&root.join("tsconfig.base.json")]);
    assert!(under.files.values().all(|text| text.contains("true")) && under.removed.is_empty());
    assert_eq!(engine.missing_packages().unwrap(), []);
}

/// The types of `out` and `nothing` in `app/a.ts`, and whether `old.ts` and `new.ts` are in a project.
fn typed(server: &mut Server, root: &Path, layer: &Layer) -> (String, String, bool, bool) {
    let snapshot = server.open(&[root.join("app/tsconfig.json")], layer).unwrap();
    let file = root.join("app/a.ts");
    let project = server.project_of(&snapshot, &file).unwrap().unwrap();
    let source = std::fs::read_to_string(&file).unwrap();
    let mut of = |name: &str| {
        let position = source.find(&format!("const {name}")).unwrap() as u32 + 6;
        let found = server.type_at(&snapshot, project, &file, position).unwrap().unwrap();
        server.type_string(&snapshot, project, found).unwrap()
    };
    let (out, nothing) = (of("out"), of("nothing"));
    let holds =
        |server: &mut Server, path: &str| server.project_of(&snapshot, &root.join(path)).is_ok_and(|p| p.is_some());
    let files = (holds(server, "app/old.ts"), holds(server, "app/new.ts"));
    server.release(snapshot).unwrap();
    (out, nothing, files.0, files.1)
}

const STRICT: &str = r#"
[types]
typescript = "VERSION"

[modules]
"types:any-crossing" = "enforce"
"#;

/// A committed file with one loose entry, and a new one in the worktree.
fn loose(version: &str) -> tempfile::TempDir {
    let tmp = repo(&STRICT.replace("VERSION", version));
    let d = tmp.path();
    put(d, "tsconfig.json", r#"{ "compilerOptions": { "strict": true } }"#);
    put(d, "a.ts", "export const old = JSON.parse('1');\n");
    git(d, &["add", "."]);
    git(d, &["commit", "-qm", "loose"]);
    put(d, "a.ts", "export const old = JSON.parse('1');\nexport const fresh = JSON.parse('2');\n");
    tmp
}

fn check(dir: &Path) -> Vec<(String, Status, bool)> {
    let engine = Engine::open(dir).unwrap();
    let report = engine.check(&Spec::Head, &Spec::Worktree, &[]).unwrap();
    report.compared.iter().map(|c| (c.finding.key.clone(), c.status, c.fails())).collect()
}

#[test]
fn a_check_without_types_is_no_pass() {
    let tmp = loose("0.0.0");
    let key = "types:any-crossing:archagent.toml:unavailable";
    assert_eq!(check(tmp.path()), [(key.to_string(), Status::New, true)]);
}

#[test]
#[ignore = "needs ARCHAGENT_TSC"]
fn only_the_new_any_fails() {
    let tmp = loose("7.1.2");
    let key = |name: &str| format!("types:any-crossing:a.ts:{name}#1");
    let expected = [(key("fresh"), Status::New, true), (key("old"), Status::Unchanged, false)];
    assert_eq!(check(tmp.path()), expected);
}

#[test]
#[ignore = "needs ARCHAGENT_TSC"]
fn the_base_and_the_worktree_are_typed_without_a_checkout() {
    let path = std::env::var_os("ARCHAGENT_TSC").expect("set ARCHAGENT_TSC");
    let binary = locate(&[path.into()], "7.1.2", &[], Duration::from_secs(10)).unwrap();
    let tmp = changed();
    let engine = Engine::open(tmp.path()).unwrap();
    let root = engine.repo.root.clone();
    let mut server = Server::start(&binary, &root, Limits::default()).unwrap();
    let layer = |target, configs| engine.layer(target, configs).unwrap();
    let see = |out: &str, nothing: &str, old, new| (out.to_string(), nothing.to_string(), old, new);

    let worktree = layer(&Spec::Worktree, None);
    assert_eq!(typed(&mut server, &root, &worktree), see("string", "any", false, true));
    assert_eq!(typed(&mut server, &root, &layer(&Spec::Head, None)), see("number", "null", true, false));
    let under = layer(&Spec::Worktree, Some(&Spec::Head));
    assert_eq!(typed(&mut server, &root, &under), see("string", "null", false, true));
    // A later snapshot reads the disk again.
    put(&root, LIB, "export const value: boolean = true;\n");
    assert_eq!(typed(&mut server, &root, &worktree).0, "boolean");
}
