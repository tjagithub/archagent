//! Request and answer types survive JSON text unchanged, and absent optional fields take their defaults.

use proptest::collection::vec;
use proptest::option::of;
use proptest::prelude::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::arb::{claim, extent, path, settings, summary, text};
use crate::protocol::{
    CheckParams, ClaimParams, Claimed, Conflict, EditParams, EnterParams, FindingsParams, HookParams, IdsParams,
    ListParams, MarkParams, RegisterParams, ViewOpenParams, WatchParams, WorktreeState,
};

/// Serializes, parses the text back and serializes again; the two JSON values agree.
pub(crate) fn round_trip<T: Serialize + DeserializeOwned>(v: &T) -> Result<Value, TestCaseError> {
    let first = serde_json::to_value(v).map_err(|e| TestCaseError::fail(e.to_string()))?;
    let text = first.to_string();
    let back: T = serde_json::from_str(&text).map_err(|e| TestCaseError::fail(format!("{e}: {text}")))?;
    prop_assert_eq!(serde_json::to_value(&back).unwrap(), first.clone());
    Ok(first)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn check_params_round_trip(
        dir in path(), range in vec(text(), 0..3), extent in of(extent()), budget in of(0usize..100),
        page in 1usize..50, accept in vec(text(), 0..3), view in of(text()), session in of(text()),
    ) {
        let empty = accept.is_empty();
        let json = round_trip(&CheckParams { dir, range, extent, budget, page, accept, view, session })?;
        prop_assert_eq!(json.get("accept").is_none(), empty, "an empty accept list is left out");
    }

    #[test]
    fn edit_and_hook_params_round_trip(dir in path(), session in of(text()), path in text(), text in text()) {
        round_trip(&EditParams { dir: dir.clone(), session: session.clone(), path, text: text.clone() })?;
        round_trip(&HookParams { dir, session, event: json!({ "hook_event_name": text, "n": 1 }) })?;
    }

    #[test]
    fn findings_and_mark_params_round_trip(
        dir in path(), range in vec(text(), 0..3), extent in of(extent()), budget in of(0usize..100),
        view in of(text()), session in of(text()), turn_end in any::<bool>(), keys in vec(text(), 0..4),
        reason in of(text()),
    ) {
        let (v, s) = (view.clone(), session.clone());
        round_trip(&FindingsParams { dir, range, extent, budget, view, session, turn_end })?;
        round_trip(&MarkParams { keys, view: v, session: s, reason })?;
    }

    #[test]
    fn claim_params_and_answers_round_trip(
        dir in path(), session in of(text()), scope in text(), reason in of(text()), force in any::<bool>(),
        held in of(claim()), files in 0usize..500, conflicts in vec((claim(), vec(text(), 0..4)), 0..3),
    ) {
        round_trip(&ClaimParams { dir, session, scope, reason, force })?;
        let none = conflicts.is_empty();
        let conflicts = conflicts.into_iter().map(|(claim, files)| Conflict { claim, files }).collect();
        let json = round_trip(&Claimed { claim: held, files, conflicts })?;
        prop_assert_eq!(json.get("conflicts").is_none(), none, "no conflicts: the field is left out");
    }

    #[test]
    fn ids_enter_and_list_params_round_trip(ids in vec(text(), 0..4), dir in path(), session in text(), all in any::<bool>()) {
        round_trip(&IdsParams { ids })?;
        round_trip(&EnterParams { dir, session })?;
        round_trip(&ListParams { all })?;
    }

    #[test]
    fn view_open_params_round_trip_with_flattened_settings(
        dir in path(), parent in of(text()), session in of(text()), settings in settings(),
    ) {
        let json = round_trip(&ViewOpenParams { dir, parent, session, settings: settings.clone() })?;
        let back: ViewOpenParams = serde_json::from_value(json).unwrap();
        prop_assert_eq!(back.settings, settings);
    }

    #[test]
    fn register_and_watch_params_round_trip(
        dir in path(), parent in of(text()), client in of(text()), label in of(text()), harness in of(text()),
        pid in of(any::<u32>()), pid_start in of(text()), wdir in of(path()), budget in of(0usize..100),
        since in of(any::<u64>()),
    ) {
        round_trip(&RegisterParams { dir, parent, client, label, harness, pid, pid_start })?;
        round_trip(&WatchParams { dir: wdir, budget, since })?;
    }

    #[test]
    fn worktree_states_round_trip(
        root in path(), branch in of(text()), head in of("[0-9a-f]{40}"), summary in of(summary()),
        fails in any::<bool>(), error in of(text()),
    ) {
        round_trip(&WorktreeState { root, branch, head, summary, fails, error })?;
    }
}

#[test]
fn a_check_without_page_or_lists_asks_for_the_first_page_of_everything() {
    let p: CheckParams = serde_json::from_value(json!({ "dir": "/r" })).unwrap();
    assert_eq!((p.page, p.range.len(), p.accept.len()), (1, 0, 0));
    assert!(p.extent.is_none() && p.budget.is_none() && p.view.is_none() && p.session.is_none());
}

#[test]
fn optional_flags_default_to_off() {
    let f: FindingsParams = serde_json::from_value(json!({ "dir": "/r" })).unwrap();
    let c: ClaimParams = serde_json::from_value(json!({ "dir": "/r", "scope": "src/**" })).unwrap();
    let l: ListParams = serde_json::from_value(json!({})).unwrap();
    let w: WatchParams = serde_json::from_value(json!({})).unwrap();
    assert!(!f.turn_end && !c.force && !l.all);
    assert!(w.dir.is_none() && w.budget.is_none() && w.since.is_none());
}

#[test]
fn a_param_of_the_wrong_type_is_refused() {
    assert!(serde_json::from_value::<CheckParams>(json!({ "dir": "/r", "page": "two" })).is_err());
    assert!(serde_json::from_value::<EnterParams>(json!({ "dir": "/r" })).is_err(), "session is required");
    assert!(serde_json::from_value::<ClaimParams>(json!({ "dir": "/r", "scope": 3 })).is_err());
}
