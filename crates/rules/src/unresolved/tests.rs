use std::sync::Arc;

use archagent_core::{Config, Policy};

use crate::{Analysis, evaluate, missing_target};

fn missing(files: &[(&str, &str)], others: &[&str]) -> Vec<(u32, String)> {
    let facts = |p: &str, s: &str| Arc::new(archagent_lang_ts::analyze(p, s));
    let a = Analysis {
        files: files.iter().map(|(p, s)| (p.to_string(), facts(p, s))).collect(),
        others: Arc::new(others.iter().map(|p| p.to_string()).collect()),
        ..Analysis::default()
    };
    let findings = evaluate(&a, &Policy::new(Config::default()).unwrap()).unwrap().findings;
    let mut out: Vec<_> = findings.iter().filter_map(|f| Some((f.line, missing_target(f)?.to_string()))).collect();
    out.sort();
    out
}

#[test]
fn a_relative_import_of_no_file_is_found() {
    let src = "import './gone';\nexport * from '../up/gone.js';\nimport './gone.json';\nconst f = () => import('./lazy');\n\
               import './b';\nimport 'left-pad';\nimport '/public.js';\nimport '../../outside';\n";
    let got = missing(&[("src/a.ts", src), ("src/b.ts", "")], &[]);
    let want = [(1, "src/gone"), (2, "up/gone.js"), (3, "src/gone.json"), (4, "src/lazy")];
    assert_eq!(got, want.map(|(l, p)| (l, p.to_string())));
}

#[test]
fn files_that_are_not_parsed_still_exist() {
    let src = "import './a.css';\nimport './types';\nimport './types.js';\nimport './d.json';\nimport './d';\nimport '../sub/x';\n\
               import '../lib';\nimport './decl';\nimport './c.d';\nimport './v.js';\nimport './$types';\nimport '..';\n";
    let files = [("src/x.ts", src), ("lib/package.json", "{}"), ("index.ts", ""), ("src/v.tsx", "")];
    let others = ["src/a.css", "src/c.d.ts", "src/types.d.ts", "src/d.json", "sub", "src/decl/index.d.ts"];
    assert!(missing(&files, &others).is_empty(), "{:?}", missing(&files, &others));
}

#[test]
fn an_alias_that_cannot_be_a_package_must_lead_to_a_file() {
    let config =
        r#"{"compilerOptions": {"paths": {"@/*": ["./src/*"], "lib/*": ["./lib/*"], "~/*": ["./a/*", "./b/*"]}}}"#;
    let manifest = r##"{"name": "x", "imports": {"#in/*": "./src/*.ts", "#dep": "left-pad"}}"##;
    let src = "import '@/gone';\nimport 'lib/gone';\nimport '~/gone';\nimport '#in/gone';\nimport '#dep';\nimport '@/s.css';\n";
    let files = [("tsconfig.json", config), ("package.json", manifest), ("src/a.ts", src)];
    let want = [(1, "src/gone".to_string()), (4, "src/gone.ts".to_string())];
    assert_eq!(missing(&files, &["src/s.css"]), want);
}
