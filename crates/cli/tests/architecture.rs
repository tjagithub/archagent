//! Architecture rules for archagent's own workspace, checked with archunit.
use archunit::{FileInfo, ImportKind, assert_passes, pattern, project_files};

#[test]
fn source_files_stay_under_300_lines() {
    let rule = project_files()
        .in_path("crates/**")
        .should()
        .adhere_to(|file: &FileInfo| file.non_blank_line_count <= 300, "stay under 300 non-blank lines");
    assert_passes!(rule);
}

#[test]
fn the_broker_uses_only_the_standard_library() {
    let rule = project_files()
        .in_path("crates/broker/src/**")
        .should()
        .depend_on_external_modules()
        .matching("std")
        .matching("core");
    assert_passes!(rule);
}

#[test]
/// Waits observe an event or a deadline. The permits are the exception: no file lock can wait for any of N slots.
fn no_code_sleeps_in_a_loop() {
    let sources = pattern("crates/*/src/**").except("crates/*/src/tests.rs").except("crates/broker/src/permits.rs");
    let rule = project_files()
        .in_path(sources)
        .should()
        .adhere_to(|file: &FileInfo| !file.content.contains("thread::sleep"), "wait for an event, not sleep");
    assert_passes!(rule);
}

#[test]
fn the_daemon_protocol_does_not_know_the_server_or_client() {
    let (root, parts) = ("crates/daemon/src/protocol.rs", "crates/daemon/src/protocol/**");
    for subject in [root, parts] {
        let rule = project_files()
            .in_path(subject)
            .should_not()
            .depend_on_files()
            .in_path(pattern("crates/daemon/src/**").except(root).except(parts));
        assert_passes!(rule);
    }
}

#[test]
/// A crate root may call its modules while they use its types; cycles among modules are the problem.
fn modules_have_no_dependency_cycles() {
    let rule = project_files()
        .in_path(pattern("crates/**").except("crates/*/src/lib.rs").except("crates/*/src/main.rs"))
        .should()
        .have_no_cycles()
        .excluding_dependency_kinds([ImportKind::Mod, ImportKind::PubUse]);
    assert_passes!(rule);
}
