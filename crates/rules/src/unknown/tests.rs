use archagent_core::Config;
use archagent_core::folder::merge;

use super::*;

fn notices(toml: &str, folders: &[(String, String)]) -> Vec<(String, String)> {
    let config = merge(Config::parse(toml, "t").unwrap(), folders).unwrap();
    check(&Policy::new(config).unwrap()).into_iter().map(|n| (n.module, n.message)).collect()
}

#[test]
fn rules_groups_findings_and_own_signatures_are_known() {
    let toml = "[modules]\nlayers = \"warn\"\nmarkdown = \"off\"\nskipped-headings = \"warn\"\n\"gfm.table\" = \"off\"\n\
                \"signature:mine\" = \"warn\"\n\n[[signature]]\nname = \"mine\"\nsame = [\"name\"]\n";
    assert_eq!(notices(toml, &[]), []);
}

#[test]
fn an_unknown_name_is_told_with_its_place() {
    let toml =
        "[modules]\nskiped-headings = \"off\"\n\n[[view]]\nname = \"old\"\npaths = [\"old/**\"]\nlayer = \"off\"\n";
    let folder = ("web".to_string(), "[modules]\ncycle = \"off\"\n".to_string());
    let found = notices(toml, &[folder]);
    let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["skiped-headings", "layer", "cycle"]);
    for ((_, message), place) in
        found.iter().zip(["archagent.toml [modules]", "archagent.toml view old", "web/archagent.toml [modules]"])
    {
        assert!(message.starts_with(&format!("{place} sets this, ")), "{message}");
    }
}
