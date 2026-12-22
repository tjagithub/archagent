use std::path::PathBuf;

use proptest::prelude::*;

use super::{Config, ConfigError, FILE_NAME, OnConflict};
use crate::level::Level;
use crate::settings::Origin;

const LEVELS: [Level; 4] = [Level::Off, Level::Observe, Level::Warn, Level::Enforce];

fn parse(text: &str) -> Result<Config, ConfigError> {
    Config::parse(text, "archagent.toml")
}

fn level() -> impl Strategy<Value = Level> {
    prop::sample::select(LEVELS.to_vec())
}

fn empty_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archagent-core-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_repository_value_beats_the_user_file_and_the_environment_beats_both() {
    let mut c = Config::parse("[delivery]\nbudget = 5\n", "x").unwrap();
    c.user = toml::from_str("[claims]\non_conflict = \"deny\"\n[delivery]\nbudget = 9\n").unwrap();
    assert_eq!((c.budget().value, c.budget().origin), (5, Origin::Repository));
    assert_eq!((c.on_conflict().value, c.on_conflict().origin), (OnConflict::Deny, Origin::User));
    c.env = toml::from_str("[delivery]\nbudget = 1\n").unwrap();
    assert_eq!((c.budget().value, c.budget().origin), (1, Origin::Environment));
    assert_eq!(c.accept_trailers().origin, Origin::Default);
}

#[test]
fn a_repository_may_not_set_the_update_source() {
    assert!(Config::parse("[update]\nsource = \"/x\"\n", "x").is_err());
}

#[test]
fn an_empty_file_gives_the_defaults() {
    for c in [parse("").unwrap(), Config::default()] {
        assert_eq!((c.repo.target.as_str(), c.budget().value, c.on_conflict().value), ("main", 3, OnConflict::Ask));
        assert!(!c.accept_trailers().value && c.modules.is_empty() && c.views.is_empty());
        assert!(c.layers.is_empty() && c.contexts.is_empty() && c.signatures.is_empty());
    }
}

#[test]
fn every_section_parses() {
    let text = r#"
[repo]
target = "trunk"
[modules]
layers = "enforce"
complexity = { max_cognitive = 12 }
[delivery]
budget = 0
[check]
accept_trailers = true
[claims]
on_conflict = "deny"
[[view]]
name = "legacy"
paths = ["legacy/**"]
complexity = "off"
[[layer]]
name = "domain"
paths = ["src/domain/**"]
may_import = ["shared"]
deny_packages = ["express"]
[[context]]
name = "billing"
paths = ["src/billing/**"]
[[signature]]
name = "ids"
same = ["UserId"]
fix = "use one type"
"#;
    let c = parse(text).unwrap();
    assert_eq!(c.repo.target, "trunk");
    assert_eq!((c.modules["layers"].level(), c.modules["complexity"].level()), (Some(Level::Enforce), None));
    assert_eq!(c.modules["complexity"].params().unwrap()["max_cognitive"].as_integer(), Some(12));
    assert_eq!((c.budget().value, c.accept_trailers().value, c.on_conflict().value), (0, true, OnConflict::Deny));
    assert_eq!((c.views[0].name.as_str(), c.views[0].modules["complexity"].level()), ("legacy", Some(Level::Off)));
    assert_eq!((c.layers[0].may_import.len(), c.layers[0].deny_packages[0].as_str()), (1, "express"));
    assert_eq!((c.contexts[0].name.as_str(), c.signatures[0].differ.len()), ("billing", 0));
    assert_eq!(c.signatures[0].fix.as_deref(), Some("use one type"));
}

#[test]
fn unknown_keys_and_bad_values_are_refused() {
    let refused = [
        "typo = 1",
        "[repo]\nbranch = \"x\"",
        "[claims]\non_conflict = \"maybe\"",
        "[delivery]\nbudget = -1",
        "[modules]\nm = 3",
        "[modules]\nm = { level = \"loud\" }",
        "[[layer]]\nname = \"l\"\npaths = []\nextra = 1",
        "[[view]]\nname = \"v\"\npaths = []\ncomplexity = 3",
        "[[signature]]\nname = \"s\"",
    ];
    for text in refused {
        let err = parse(text).unwrap_err().to_string();
        assert!(err.starts_with("invalid archagent.toml"), "{text}: {err}");
    }
    let view = parse("[[view]]\nname = \"v\"\npaths = []\nanything = \"warn\"").unwrap();
    assert_eq!(view.views[0].modules["anything"].level(), Some(Level::Warn), "a view takes any key as a module");
}

#[test]
fn load_reads_the_file_and_defaults_when_it_is_missing() {
    let dir = empty_dir("config-load");
    assert_eq!(Config::load(&dir).unwrap().repo.target, "main");
    std::fs::write(dir.join(FILE_NAME), "[repo]\ntarget = \"dev\"\n").unwrap();
    assert_eq!(Config::load(&dir).unwrap().repo.target, "dev");
    std::fs::write(dir.join(FILE_NAME), "[repo\n").unwrap();
    assert!(matches!(Config::load(&dir), Err(ConfigError::Parse { path, .. }) if path.ends_with(FILE_NAME)));
    std::fs::remove_file(dir.join(FILE_NAME)).unwrap();
    std::fs::create_dir(dir.join(FILE_NAME)).unwrap();
    assert!(matches!(Config::load(&dir), Err(ConfigError::Read { .. })), "a directory is not a config");
    std::fs::remove_dir_all(dir).unwrap();
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_level_string_parses_to_its_level(l in level()) {
        let c = parse(&format!("[modules]\nm = \"{}\"", l.as_str())).unwrap();
        prop_assert_eq!((c.modules["m"].level(), c.modules["m"].params()), (Some(l), None));
    }

    #[test]
    fn a_module_table_splits_its_level_from_its_params(l in prop::option::of(level()), n in any::<i64>(), key in "[a-z_]{1,8}") {
        prop_assume!(key != "level");
        let set = l.map_or(String::new(), |l| format!("level = \"{}\", ", l.as_str()));
        let c = parse(&format!("[modules]\nm = {{ {set}{key} = {n} }}")).unwrap();
        let params = c.modules["m"].params().unwrap();
        prop_assert_eq!(c.modules["m"].level(), l);
        prop_assert_eq!((params.len(), params[key.as_str()].as_integer()), (1, Some(n)));
    }

    #[test]
    fn the_budget_and_target_read_back(budget in any::<u32>(), target in "[a-zA-Z0-9/_.-]{1,20}") {
        let c = parse(&format!("[repo]\ntarget = {target:?}\n[delivery]\nbudget = {budget}")).unwrap();
        prop_assert_eq!((c.budget().value, c.repo.target), (budget as usize, target));
    }

    #[test]
    fn parse_never_panics_on_toml_like_text(text in "[a-z\\[\\]=\"{}, .#\n_0-9-]{0,120}") {
        let _ = parse(&text);
    }

    #[test]
    fn parse_never_panics_on_any_text(text in "\\PC{0,200}") {
        let _ = parse(&text);
    }
}
