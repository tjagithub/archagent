//! Against a real server. Run with `ARCHAGENT_TSC` set to a native TypeScript binary and `--run-ignored all`.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use archagent_lang_ts::server::{Layer, Limits, Server, locate};

/// The binary and its version, which `ARCHAGENT_TSC_VERSION` names.
fn binary() -> PathBuf {
    let path = PathBuf::from(std::env::var_os("ARCHAGENT_TSC").expect("set ARCHAGENT_TSC"));
    let version = std::env::var("ARCHAGENT_TSC_VERSION").unwrap_or_else(|_| "7.1.2".into());
    locate(&[path], &version, &[], Duration::from_secs(10)).unwrap()
}

#[test]
#[ignore = "needs ARCHAGENT_TSC"]
fn reads_a_type_in_a_referenced_project() {
    let binary = binary();
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write("tsconfig.json", r#"{ "files": [], "references": [{ "path": "./app" }] }"#);
    write("app/tsconfig.json", r#"{ "compilerOptions": { "composite": true, "strict": true } }"#);
    let source = "// é 😀\nexport const parsed = JSON.parse(\"1\");\nexport const count = 1 + 1;\n";
    write("app/a.ts", source);

    let mut server = Server::start(&binary, dir.path(), Limits::default()).unwrap();
    let snapshot = server.open(&[dir.path().join("tsconfig.json")], &Layer::default()).unwrap();
    let file = dir.path().join("app/a.ts");
    let project = server.project_of(&snapshot, &file).unwrap().expect("the file is in the referenced project");
    for (name, expected) in [("parsed", "any"), ("count", "number")] {
        // Positions count UTF-16 units, as TypeScript's do.
        let byte = source.find(name).unwrap();
        let position = source[..byte].encode_utf16().count() as u32;
        let of = server.type_at(&snapshot, project, &file, position).unwrap().expect("a type");
        assert_eq!(server.type_string(&snapshot, project, of).unwrap(), expected, "{name}");
    }
    server.release(snapshot).unwrap();
}
