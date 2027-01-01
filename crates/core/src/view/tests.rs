use proptest::prelude::*;

use super::*;

const TOML: &str = r#"
[modules]
complexity = { level = "enforce", max_cognitive = 15 }
signature = "warn"

[[view]]
name = "legacy"
paths = ["legacy/**"]
complexity = "observe"

[[view]]
name = "domain"
paths = ["src/domain/**"]
complexity = { max_cognitive = 10 }

[[view]]
name = "orders"
paths = ["src/domain/orders/**"]
"signature:conflicting-truth" = "enforce"
"#;

fn policy() -> Policy {
    Policy::new(Config::parse(TOML, "test").unwrap()).unwrap()
}

#[test]
fn root_settings_apply_outside_views() {
    let e = policy().effective("complexity", "src/app/a.ts");
    assert_eq!(e.level, Level::Enforce);
    assert_eq!(e.param_u32("max_cognitive", 0), 15);
    assert!(e.views.is_empty());
}

#[test]
fn views_lower_levels_and_override_params() {
    let p = policy();
    assert_eq!(p.effective("complexity", "legacy/x.ts").level, Level::Observe);
    let domain = p.effective("complexity", "src/domain/orders/o.ts");
    assert_eq!(domain.level, Level::Enforce);
    assert_eq!(domain.param_u32("max_cognitive", 0), 10);
    assert_eq!(domain.views, vec!["domain"]);
}

#[test]
fn group_key_then_specific_key() {
    let p = policy();
    let other = p.effective("signature:shadowing", "src/domain/orders/o.ts");
    assert_eq!(other.level, Level::Warn);
    let ct = p.effective("signature:conflicting-truth", "src/domain/orders/o.ts");
    assert_eq!(ct.level, Level::Enforce);
    assert_eq!(ct.views, vec!["orders"]);
}

#[test]
fn unconfigured_module_uses_default() {
    assert_eq!(policy().effective("layers", "a.ts").level, Level::Enforce);
    assert_eq!(Policy::new(Config::default()).unwrap().effective("complexity", "a.ts").level, Level::Warn);
}

fn named(toml: &str) -> Policy {
    Policy::new(Config::parse(toml, "test").unwrap()).unwrap()
}

fn level_of(p: &Policy, path: &str, name: &str) -> Option<Level> {
    p.levels("markdown:structure", path).and_then(|l| l.of(name).map(|e| e.level))
}

#[test]
fn a_finding_name_beats_its_rule_and_the_group() {
    let p =
        named("[modules]\nmarkdown = \"enforce\"\n\"markdown:structure\" = \"observe\"\nskipped-headings = \"off\"\n");
    assert_eq!(level_of(&p, "a.md", "skipped-headings"), None);
    assert_eq!(level_of(&p, "a.md", "extra-titles"), Some(Level::Observe));
}

#[test]
fn a_finding_name_can_be_on_while_its_rule_is_off() {
    let p = named("[modules]\n\"markdown:structure\" = \"off\"\nextra-titles = \"warn\"\n");
    assert_eq!(level_of(&p, "a.md", "extra-titles"), Some(Level::Warn));
    assert_eq!(level_of(&p, "a.md", "skipped-headings"), None);
    let off = named("[modules]\n\"markdown:structure\" = \"off\"\nextra-titles = \"off\"\n");
    assert!(off.levels("markdown:structure", "a.md").is_none());
}

#[test]
fn a_view_beats_a_name_set_at_the_root() {
    let view = "[[view]]\nname = \"docs\"\npaths = [\"docs/**\"]\n\"markdown:structure\" = \"enforce\"\n";
    let p = named(&format!("[modules]\nextra-titles = \"off\"\n{view}"));
    assert_eq!(level_of(&p, "docs/a.md", "extra-titles"), Some(Level::Enforce));
    assert_eq!(level_of(&p, "a.md", "extra-titles"), None);
}

const LEVELS: [Level; 4] = [Level::Off, Level::Observe, Level::Warn, Level::Enforce];
const NESTED: [(&str, &str); 3] = [("outer", "a/**"), ("mid", "a/b/**"), ("inner", "a/b/c/**")];

fn level() -> impl Strategy<Value = Level> {
    prop::sample::select(LEVELS.to_vec())
}

#[test]
fn a_bad_view_glob_names_its_view() {
    let config = Config::parse("[[view]]\nname = \"v\"\npaths = [\"a/[b\"]\n", "t").unwrap();
    let err = Policy::new(config).err().unwrap().to_string();
    assert!(err.contains("view v") && err.contains("a/[b"), "{err}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn specificity_is_the_literal_prefix(glob in "[a-z/.*?\\[{]{0,12}") {
        let s = specificity(&glob);
        prop_assert!(s <= glob.len());
        let meta = |c: char| "*?[{".contains(c);
        prop_assert!(!glob[..s].contains(meta), "no meta before the prefix ends");
        prop_assert!(glob[s..].chars().next().is_none_or(meta), "a meta character ends it");
    }

    #[test]
    fn param_u32_reads_only_integers_that_fit(v in any::<i64>(), default in any::<u32>()) {
        let mut e = Effective { level: Level::Warn, params: toml::Table::new(), views: vec![] };
        e.params.insert("k".into(), toml::Value::Integer(v));
        e.params.insert("s".into(), toml::Value::String(v.to_string()));
        prop_assert_eq!(e.param_u32("k", default), u32::try_from(v).unwrap_or(default));
        prop_assert_eq!((e.param_u32("s", default), e.param_u32("none", default)), (default, default));
    }

    #[test]
    fn the_innermost_view_wins_whatever_the_declaration_order(
        root in prop::option::of(level()),
        set in prop::collection::vec(prop::option::of(level()), 3),
        order in Just(vec![0usize, 1, 2]).prop_shuffle(),
    ) {
        let mut toml = root.map_or(String::new(), |l| format!("[modules]\ncomplexity = \"{}\"\n", l.as_str()));
        for &i in &order {
            let (name, glob) = NESTED[i];
            toml += &format!("[[view]]\nname = \"{name}\"\npaths = [\"{glob}\"]\n");
            if let Some(l) = set[i] {
                toml += &format!("complexity = \"{}\"\n", l.as_str());
            }
        }
        let policy = Policy::new(Config::parse(&toml, "t").unwrap()).unwrap();
        let e = policy.effective("complexity", "a/b/c/x.ts");
        let level = set.iter().rev().flatten().next().copied().or(root).unwrap_or(Level::Warn);
        let applied: Vec<String> = (0..3).filter(|&i| set[i].is_some()).map(|i| NESTED[i].0.to_string()).collect();
        prop_assert_eq!((e.level, e.views), (level, applied));
        let outside = policy.effective("complexity", "b/x.ts");
        prop_assert_eq!((outside.level, outside.views.len()), (root.unwrap_or(Level::Warn), 0));
    }

    #[test]
    fn an_unconfigured_module_runs_at_its_default(
        module in prop::sample::select(vec!["layers", "cycles", "unresolved", "package-paths", "complexity", "signature:x"]),
        path in "[a-z/.]{0,10}",
    ) {
        let level = Policy::new(Config::default()).unwrap().effective(module, &path).level;
        prop_assert_eq!(level, Level::default_for(module));
    }
}
