use std::collections::HashMap;

use super::*;

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    move |k| map.get(k).cloned()
}

#[test]
fn the_nearest_layer_that_sets_a_value_wins() {
    let layers = |u, r, e| [(Origin::User, u), (Origin::Repository, r), (Origin::Environment, e)];
    assert_eq!(pick(3, layers(None, None, None)), Setting { value: 3, origin: Origin::Default });
    assert_eq!(pick(3, layers(Some(5), None, None)), Setting { value: 5, origin: Origin::User });
    assert_eq!(pick(3, layers(Some(5), Some(6), None)), Setting { value: 6, origin: Origin::Repository });
    assert_eq!(pick(3, layers(Some(5), Some(6), Some(7))), Setting { value: 7, origin: Origin::Environment });
}

#[test]
fn the_environment_is_read_and_checked() {
    let b = from_env(env(&[("ARCHAGENT_ON_CONFLICT", "deny"), ("ARCHAGENT_BUDGET", "9")])).unwrap();
    assert_eq!(
        (b.claims.on_conflict, b.delivery.budget, b.check.accept_trailers),
        (Some(OnConflict::Deny), Some(9), None)
    );
    assert!(from_env(env(&[("ARCHAGENT_ON_CONFLICT", "maybe")])).is_err());
    assert!(from_env(env(&[("ARCHAGENT_BUDGET", "many")])).is_err());
    assert!(from_env(env(&[("ARCHAGENT_ACCEPT_TRAILERS", "yes")])).is_err());
}

#[test]
fn a_user_file_holds_behaviour_and_the_update_source_but_no_rules() {
    let ok: UserFile = toml::from_str("[claims]\non_conflict = \"deny\"\n[update]\nsource = \"/src\"\n").unwrap();
    assert_eq!(ok.behaviour.claims.on_conflict, Some(OnConflict::Deny));
    assert_eq!(ok.update.source.as_deref(), Some("/src"));
    assert!(toml::from_str::<UserFile>("[[layer]]\nname = \"a\"\npaths = []\n").is_err());
    assert!(toml::from_str::<UserFile>("[modules]\nlayers = \"warn\"\n").is_err());
}

#[test]
fn a_set_environment_binary_stands_alone() {
    let user: UserFile = toml::from_str("[types]\ntsc = [\"/a/tsc\", \"/b/tsc\"]\n").unwrap();
    let from = |env: Option<&str>| compilers(&user.types, env.map(PathBuf::from));
    assert_eq!(from(None), Setting { value: user.types.tsc.clone(), origin: Origin::User });
    assert_eq!(from(Some("")).origin, Origin::User);
    assert_eq!(from(Some("/c/tsc")), Setting { value: vec!["/c/tsc".into()], origin: Origin::Environment });
    assert_eq!(compilers(&TypesMachine::default(), None).origin, Origin::Default);
}
