//! Cycles that only type imports close warn; a loop at run time still blocks.

mod common;

use archagent_core::Level;
use archagent_core::facts::{FileFacts, Import};
use archagent_rules::Analysis;
use common::{analysis, findings, import};

/// Files of `src/` with their imports: (importer, imported, type only).
fn files(edges: &[(&str, &str, bool)]) -> Analysis {
    let names: std::collections::BTreeSet<&str> = edges.iter().flat_map(|e| [e.0, e.1]).collect();
    let imports = |name: &str| {
        let own = edges.iter().zip(1..).filter(|(e, _)| e.0 == name);
        own.map(|(e, line)| Import { type_only: e.2, ..import(&format!("./{}", e.1), line) }).collect()
    };
    analysis(names.iter().map(|n| (format!("src/{n}.ts"), FileFacts { imports: imports(n), ..FileFacts::default() })))
}

fn found(a: &Analysis, toml: &str) -> Vec<(String, Level, f64)> {
    let all = ["cycles", "type-cycles"].map(|m| findings(a, toml, m)).concat();
    all.into_iter().map(|f| (f.key, f.level, f.metric.unwrap().value)).collect()
}

#[test]
fn a_loop_that_one_type_import_closes_only_warns() {
    let a = files(&[("a", "b", false), ("b", "a", true)]);
    assert_eq!(found(&a, ""), [("type-cycles:src".into(), Level::Warn, 2.0)]);
    let strict = "[modules]\ntype-cycles = \"enforce\"\n";
    assert_eq!(found(&a, strict), [("type-cycles:src".into(), Level::Enforce, 2.0)]);
    for off in ["type-cycles", "cycles"] {
        assert!(found(&a, &format!("[modules]\n{off} = \"off\"\n")).is_empty(), "{off}");
    }
}

#[test]
fn a_runtime_loop_inside_a_larger_group_is_one_finding_of_its_own_size() {
    let a = files(&[("a", "b", true), ("b", "a", false), ("b", "c", false), ("c", "b", false)]);
    assert_eq!(found(&a, ""), [("cycles:src".into(), Level::Enforce, 2.0)]);
}

#[test]
fn a_file_imported_for_types_and_values_loops_at_the_line_of_the_value() {
    let a = files(&[("a", "b", true), ("a", "b", false), ("b", "a", false)]);
    let cycles = findings(&a, "", "cycles");
    assert_eq!((cycles.len(), cycles[0].line), (1, 2));
}

#[test]
fn generated_files_close_no_loop() {
    assert!(found(&files(&[("a", "tree.gen", false), ("tree.gen", "a", false)]), "").is_empty());
}
