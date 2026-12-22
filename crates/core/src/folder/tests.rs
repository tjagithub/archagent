use super::*;
use crate::level::Level;

fn merged(root: &str, folders: &[(&str, &str)]) -> Result<Config, ConfigError> {
    let folders: Vec<_> = folders.iter().map(|(d, t)| (d.to_string(), t.to_string())).collect();
    merge(Config::parse(root, "archagent.toml").unwrap(), &folders)
}

#[test]
fn a_folder_file_covers_its_subtree_only() {
    let c = merged(
        "[[layer]]\nname = \"app\"\npaths = [\"src/**\"]\n",
        &[(
            "services/billing",
            "[modules]\nlayers = \"warn\"\n[[layer]]\nname = \"core\"\npaths = [\"src/core/**\"]\n[[context]]\nname = \"money\"\npaths = [\"src/**\"]\n[[markdown]]\npaths = [\"docs/**\"]\ndialect = \"obsidian\"\n",
        )],
    )
    .unwrap();
    assert_eq!(c.layers.len(), 2);
    assert_eq!(
        (c.layers[1].scope.as_str(), c.layers[1].paths.as_slice()),
        ("services/billing", ["services/billing/src/core/**".to_string()].as_slice())
    );
    assert_eq!(c.layers[0].scope, "");
    assert_eq!(
        (c.views[0].name.as_str(), c.views[0].paths.as_slice()),
        ("services/billing/", ["services/billing/**".to_string()].as_slice())
    );
    assert_eq!(c.contexts[0].name, "services/billing:money");
    assert_eq!(c.markdown[0].paths, ["services/billing/docs/**"]);
}

#[test]
fn nothing_of_an_outer_file_reaches_into_a_folder_with_its_own() {
    let c = merged(
        "[modules]\n\"markdown:links\" = \"off\"\n[[view]]\nname = \"all\"\npaths = [\"**\"]\ncomplexity = \"off\"\n\
         [[markdown]]\npaths = [\"**\"]\ndialect = \"obsidian\"\n",
        &[("foo/bar", "")],
    )
    .unwrap();
    let policy = crate::view::Policy::new(c).unwrap();
    let level = |module: &str, path: &str| policy.effective(module, path).level;
    for module in ["markdown:links", "complexity"] {
        assert_eq!(level(module, "foo/bar/example.md"), Level::default_for(module), "{module}");
        assert_eq!(level(module, "foo/example.md"), Level::Off, "{module}");
    }
    let dialects = |path: &str| policy.dialects.rendering(path, &Default::default()).dialects;
    assert_ne!(dialects("foo/bar/example.md"), dialects("foo/example.md"));
}

#[test]
fn a_folder_file_may_not_hold_the_repository_s_settings() {
    for text in [
        "[delivery]\nbudget = 1\n",
        "[claims]\non_conflict = \"deny\"\n",
        "[repo]\ntarget = \"x\"\n",
        "[[signature]]\nname = \"a\"\nsame = []\n",
    ] {
        assert!(merged("", &[("a", text)]).is_err(), "{text}");
    }
}

#[test]
fn a_folder_file_that_does_not_parse_names_its_path() {
    let e = merged("", &[("a/b", "[[layer]\n")]).unwrap_err().to_string();
    assert!(e.contains("a/b/archagent.toml"), "{e}");
}
