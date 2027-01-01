use archagent_core::Level;
use archagent_core::config::{Config, LayerConfig, ViewConfig};
use archagent_engine::{GATED, ModuleInfo};
use proptest::prelude::*;

use super::*;
use crate::tests::support::level;

fn layer() -> impl Strategy<Value = LayerConfig> {
    let names = || prop::collection::vec("[a-z]{1,6}", 0..3);
    ("[a-z]{1,8}", prop::collection::vec("[a-z]{1,6}/\\*\\*", 1..3), names(), names()).prop_map(
        |(name, paths, may_import, deny_packages)| LayerConfig {
            name,
            paths,
            may_import,
            deny_packages,
            scope: String::new(),
        },
    )
}

fn config() -> impl Strategy<Value = Config> {
    let views = prop::collection::vec(("[a-z]{1,6}", prop::collection::vec("[a-z]{1,6}/\\*\\*", 1..3)), 0..3);
    (prop::collection::vec(layer(), 0..4), views).prop_map(|(layers, views)| Config {
        layers,
        views: views
            .into_iter()
            .map(|(name, paths)| ViewConfig { name, paths, scope: String::new(), modules: Default::default() })
            .collect(),
        ..Config::default()
    })
}

/// Modules named `m0`, `m1`, ... so that a name is never part of another's line.
fn modules() -> impl Strategy<Value = Vec<ModuleInfo>> {
    let one = (level(), any::<bool>(), prop::sample::select(vec!["", "layers", "package-paths"]));
    prop::collection::vec(one, 0..8).prop_map(|v| {
        let named = v.into_iter().enumerate();
        named
            .map(|(i, (level, off, name))| ModuleInfo {
                name: if name.is_empty() { format!("m{i}") } else { name.to_string() },
                level,
                about: format!("about {i}"),
                requires: vec![],
                inactive: off.then(|| "not configured".into()),
            })
            .collect()
    })
}

fn active(m: &[ModuleInfo], level: Level) -> usize {
    m.iter().filter(|m| m.level == level && m.inactive.is_none()).count()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn the_line_counts_layers_and_active_rules(c in config(), m in modules(), sha in "[0-9a-f]{8}") {
        let want = format!(
            "archagent: {}, {} must pass, {} only warn (archagent.toml {sha})",
            count(c.layers.len(), "layer"),
            count(active(&m, Level::Enforce), "rule"),
            active(&m, Level::Warn)
        );
        prop_assert_eq!(line(&c, &m, &sha), want);
    }

    #[test]
    fn the_text_lists_each_layer_and_only_active_rules(c in config(), m in modules(), sha in "[0-9a-f]{8}") {
        let out = text(&c, &m, &sha);
        let head = format!("archagent checks the architecture of this repository. Its rules are in archagent.toml ({sha}).\n");
        prop_assert!(out.starts_with(&head), "{}", out);
        prop_assert_eq!(out.contains("Layers, and what each may import"), !c.layers.is_empty());
        for l in &c.layers {
            let may = if l.may_import.is_empty() { "nothing".to_string() } else { l.may_import.join(", ") };
            let head = format!("- {} ({}): {may}", l.name, l.paths.join(", "));
            let row = out.lines().find(|r| r.starts_with(&head));
            prop_assert!(row.is_some(), "{head}");
            prop_assert_eq!(row.unwrap().contains("; never the packages "), !l.deny_packages.is_empty());
        }
        for mi in &m {
            let row = format!("- {}: {}", mi.name, mi.about);
            prop_assert_eq!(out.lines().any(|r| r == row), mi.inactive.is_none() && matches!(mi.level, Level::Enforce | Level::Warn));
        }
        prop_assert_eq!(out.contains("Rules that must pass:"), active(&m, Level::Enforce) > 0);
        prop_assert_eq!(out.contains("Rules that only warn:"), active(&m, Level::Warn) > 0);
        prop_assert_eq!(out.contains("Some paths have other levels: "), !c.views.is_empty());
        prop_assert!(out.ends_with("lists the rules for one path.\n"));
    }

    #[test]
    fn the_refusal_names_only_active_gated_rules(m in modules()) {
        let out = text(&Config::default(), &m, "00000000");
        let gated: Vec<&str> =
            m.iter().filter(|x| GATED.contains(&x.name.as_str()) && x.inactive.is_none()).map(|x| x.name.as_str()).collect();
        prop_assert!(out.contains(&format!("An edit that breaks {} where that must pass", gated.join(" or "))), "{}", out);
    }
}

#[test]
fn a_finding_name_with_its_own_level_is_told() {
    let toml = "[modules]\nskipped-headings = \"off\"\nlayers = \"warn\"\n";
    let out = text(&Config::parse(toml, "t").unwrap(), &[], "abc");
    assert!(out.contains("whatever their rule has: skipped-headings (off).\n"), "{out}");
    assert!(!text(&Config::default(), &[], "abc").contains("whatever their rule has"));
}

#[test]
fn an_empty_config_still_explains_how_findings_arrive() {
    let out = text(&Config::default(), &[], "abc");
    assert!(!out.contains("Layers,") && !out.contains("Rules that"));
    assert!(out.contains("How findings arrive:"));
    assert!(out.contains("choose a fix with them in mind"));
    assert_eq!(
        line(&Config::default(), &[], "abc"),
        "archagent: 0 layers, 0 rules must pass, 0 only warn (archagent.toml abc)"
    );
}
