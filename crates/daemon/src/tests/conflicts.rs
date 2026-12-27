//! What an edit claims, and the states of an edit that the user was asked about.

use archagent_store::NewClaim;

use super::repo::Repo;
use crate::conflicts::{edit, settle};
use crate::lock;

const PATH: &str = "src/domain/order.ts";

fn claim(r: &Repo, session: &str, scope: &str) -> String {
    let new =
        NewClaim { session: session.into(), worktree: r.dir.clone(), scope: scope.into(), reason: None, blob: None };
    r.state.store.claim(&new).unwrap().id
}

fn scopes(r: &Repo) -> Vec<String> {
    r.state.store.claims(false).unwrap().into_iter().map(|c| c.scope).collect()
}

#[test]
fn an_edit_claims_a_new_file_but_no_ignored_one_and_nothing_twice() {
    let r = Repo::new();
    let s = r.session();
    let write = |path: &str| assert!(edit(&r.state, &s, &r.dir, path, "export const x = 1;\n").unwrap().is_empty());
    write("gen/out.ts");
    assert!(scopes(&r).is_empty(), "git ignores the file");
    write("src/domain/new.ts");
    assert_eq!(scopes(&r).len(), 1);
    write("src/domain/new.ts");
    assert_eq!(scopes(&r).len(), 1, "the file is held already");
    claim(&r, &s, "src/domain/**");
    write(PATH);
    assert_eq!(scopes(&r).len(), 2, "a held pattern covers the edit");
}

#[test]
fn an_edit_in_two_places_leaves_what_lies_between_to_another_session() {
    let r = Repo::new();
    let (a, b) = (r.session(), r.session());
    let old = "export const x = 1;\nexport const y = 1;\nexport const z = 1;\n";
    r.put(PATH, old);
    let held = format!("symbol:{PATH}#y");
    claim(&r, &a, &held);
    let text = old.replace("x = 1", "x = 2").replace("z = 1", "z = 2");
    assert!(edit(&r.state, &b, &r.dir, PATH, &text).unwrap().is_empty(), "y stays as it is");
    assert_eq!(scopes(&r), [held, format!("symbol:{PATH}#x"), format!("symbol:{PATH}#z")]);
    assert_eq!(edit(&r.state, &b, &r.dir, PATH, &text.replace("y = 1", "y = 2")).unwrap().len(), 1);
}

#[test]
fn an_edit_of_a_document_claims_each_place_it_changes() {
    let r = Repo::new();
    let s = r.session();
    // No adapter reads .gitignore, and the repository commits it.
    let old = std::fs::read_to_string(r.dir.join(".gitignore")).unwrap();
    let text = format!("first/\n{old}last/\n");
    assert!(edit(&r.state, &s, &r.dir, ".gitignore", &text).unwrap().is_empty());
    let end = old.lines().count() + 1;
    assert_eq!(scopes(&r), ["lines:.gitignore:1-0".to_string(), format!("lines:.gitignore:{end}-{}", end - 1)]);
}

#[test]
fn an_asked_edit_waits_until_the_file_changes_and_is_shared_only_when_written_as_asked() {
    let text = "export const order = 2;\n";
    for (written, shared, waits) in [(None, false, true), (Some("other\n"), false, false), (Some(text), true, false)] {
        let r = Repo::new();
        let (a, b) = (r.session(), r.session());
        claim(&r, &a, "src/domain/**");
        assert_eq!(edit(&r.state, &b, &r.dir, PATH, text).unwrap().len(), 1, "another session holds the file");
        written.iter().for_each(|t| r.put(PATH, t));
        settle(&r.state, &a).unwrap();
        assert_eq!(lock(&r.state.asked).len(), 1, "only the session that was asked settles it");
        settle(&r.state, &b).unwrap();
        assert_eq!(!lock(&r.state.asked).is_empty(), waits, "{written:?}");
        let claims = r.state.store.claims(false).unwrap();
        assert_eq!(claims[0].shared.iter().any(|s| s.session == b), shared, "{written:?}");
    }
}
