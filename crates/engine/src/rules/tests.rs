use super::*;

fn rules(files: &[(&str, &str)]) -> Rules {
    Rules { files: files.iter().map(|(d, t)| (d.to_string(), t.to_string())).collect() }
}

#[test]
fn the_root_file_alone_keeps_the_hash_it_always_had() {
    let text = "[repo]\ntarget = \"main\"\n";
    let r = rules(&[("", text)]);
    assert_eq!(r.sha(), crate::policy_sha(text));
    assert_eq!(r.id(), crate::baseline::policy_id(text.as_bytes()));
}

#[test]
fn a_folder_file_changes_the_hash() {
    let (a, b) = (rules(&[("", "")]), rules(&[("", ""), ("x", "")]));
    assert_ne!((a.id(), a.sha()), (b.id(), b.sha()));
}

#[test]
fn the_config_holds_the_folder_rules() {
    let r = rules(&[("", ""), ("x", "[[layer]]\nname = \"a\"\npaths = [\"**\"]\n")]);
    assert_eq!(r.config().unwrap().layers[0].paths, ["x/**"]);
}
