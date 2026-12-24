//! Entries judged by a real server, set up as in `server.rs`.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use archagent_lang_ts::entries;
use archagent_lang_ts::server::{Layer, Limits, Server, locate};

fn binary() -> PathBuf {
    let path = PathBuf::from(std::env::var_os("ARCHAGENT_TSC").expect("set ARCHAGENT_TSC"));
    let version = std::env::var("ARCHAGENT_TSC_VERSION").unwrap_or_else(|_| "7.1.2".into());
    locate(&[path], &version, &[], Duration::from_secs(10)).unwrap()
}

#[test]
#[ignore = "needs ARCHAGENT_TSC"]
fn marks_the_loose_entries() {
    let binary = binary();
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| fs::write(dir.path().join(path), text).unwrap();
    write("tsconfig.json", r#"{ "compilerOptions": { "strict": true } }"#);
    write("lib.ts", "export const raw = (s: string): any => s;\nexport const n = (): number => 1;\n");
    let source = "// é 😀\nimport { raw, n } from \"./lib\";\nimport gone from \"gone\";\n\
                  const a = raw(\"1\");\nconst b = n();\nconst c = JSON.parse(\"1\");\n\
                  export function f(x: any, y: string) { return [a, b, c, gone, y]; }\n";
    write("a.ts", source);

    let mut server = Server::start(&binary, dir.path(), Limits::default()).unwrap();
    let snapshot = server.open(&[dir.path().join("tsconfig.json")], &Layer::default()).unwrap();
    let file = dir.path().join("a.ts");
    let project = server.project_of(&snapshot, &file).unwrap().expect("in the project");
    let found = entries("a.ts", source);
    let positions: Vec<u32> = found.iter().map(|e| e.position).collect();
    let judged = server.looseness(&snapshot, project, &file, &positions).unwrap();
    let loose: Vec<(&str, bool)> = found
        .iter()
        .zip(judged)
        .filter(|(_, l)| l.any || l.returns_any)
        .map(|(e, l)| (e.name.as_str(), l.returns_any))
        .collect();
    assert_eq!(loose, [("raw", true), ("gone", false), ("a", false), ("c", false), ("f(x)", false)]);
}
