use std::sync::Arc;

use crate::{Analysis, Graph, Target};

fn analysis(files: &[(&str, &str)]) -> Analysis {
    let facts = |p: &str, s: &str| Arc::new(archagent_lang_ts::analyze(p, s));
    Analysis { files: files.iter().map(|(p, s)| (p.to_string(), facts(p, s))).collect(), ..Analysis::default() }
}

#[test]
fn tsconfig_paths_base_url_and_subpath_imports_resolve() {
    let base = r#"{
        // paths are relative to baseUrl
        "compilerOptions": { "baseUrl": ".", "paths": { "@app/*": ["src/app/*"], "@app/core": ["src/core/index.ts"], }, },
    }"#;
    let a = analysis(&[
        ("tsconfig.base.json", base),
        ("pkg/tsconfig.json", r#"{"extends": "../tsconfig.base"}"#),
        ("pkg/x.ts", "import '@app/core';\nimport '@app/util';\nimport 'src/lib/z';\nimport 'react';\n"),
        ("src/core/index.ts", ""),
        ("src/app/util.ts", ""),
        ("src/app/core.ts", ""),
        ("src/lib/z.ts", ""),
        ("web/package.json", r##"{"name": "web", "imports": {"#lib/*": "./lib/*.js", "#dep": "lodash"}}"##),
        ("web/lib/a.ts", ""),
        ("web/m.ts", "import '#lib/a';\nimport '#dep';\n"),
    ]);
    let g = Graph::build(&a);
    let file = |f: &str| Target::File(f.into());
    let targets = |p: &str| g.imports[p].iter().map(|(t, _)| t.clone()).collect::<Vec<_>>();
    assert_eq!(
        targets("pkg/x.ts"),
        [file("src/core/index.ts"), file("src/app/util.ts"), file("src/lib/z.ts"), Target::Package("react".into())]
    );
    assert_eq!(targets("web/m.ts"), [file("web/lib/a.ts"), Target::Package("#dep".into())]);
}

#[test]
fn paths_without_base_url_are_relative_to_their_config() {
    let a = analysis(&[
        ("app/tsconfig.json", r#"{"compilerOptions": {"paths": {"~/*": ["./src/*"]}}}"#),
        ("app/src/a.ts", "import '~/b';\nimport 'b';\n"),
        ("app/src/b.ts", ""),
    ]);
    let g = Graph::build(&a);
    let got: Vec<_> = g.imports["app/src/a.ts"].iter().map(|(t, _)| t.clone()).collect();
    assert_eq!(got, [Target::File("app/src/b.ts".into()), Target::Package("b".into())]);
}
