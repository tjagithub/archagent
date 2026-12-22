//! A folder's `archagent.toml` stands alone: the root's rules do not reach the files beside it.

mod common;

use common::{archagent, git, put};

const ROOT: &str = "[modules]\ncycles = \"off\"\n\
    [[layer]]\nname = \"a\"\npaths = [\"**/a*.ts\"]\n\
    [[layer]]\nname = \"b\"\npaths = [\"**/b.ts\"]\n";

#[test]
fn the_root_layers_stop_at_a_folder_with_its_own_file() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"]);
    put(d, "archagent.toml", ROOT);
    put(d, "foo/bar/archagent.toml", "");
    git(d, &["add", "archagent.toml", "foo/bar/archagent.toml"]);
    git(d, &["commit", "-q", "-m", "rules"]);
    for dir in ["foo", "foo/bar"] {
        put(d, &format!("{dir}/a.ts"), "import './b';\n");
        put(d, &format!("{dir}/b.ts"), "export const b = 1;\n");
    }
    put(d, "foo/bar/a_out.ts", "import '../b';\n");
    put(d, "foo/c.ts", "import './bar/b';\n");
    let out = archagent(d, &["--no-daemon", "check", "run"], "");
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("foo/a.ts") && !text.contains("foo/bar/a.ts"), "{text}");
    assert!(text.contains("foo/bar/a_out.ts"), "an import that leaves the folder is the root's to judge: {text}");
    let fact = "New coupling: foo/bar/a_out.ts (enforce) now depends on foo/b.ts (enforce), \
        so foo/b.ts's limits propagate to foo/bar/a_out.ts.";
    assert!(text.contains(fact) && text.matches("New coupling").count() == 2, "{text}");
    assert!(text.contains("foo/c.ts (enforce) now depends on foo/bar/ (enforce)"), "an allowed import counts: {text}");
}
