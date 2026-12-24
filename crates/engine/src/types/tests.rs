use std::collections::BTreeMap;

use archagent_snapshot::File;
use proptest::prelude::*;

use super::differences;

fn tree() -> impl Strategy<Value = BTreeMap<String, File>> {
    let entry = ("[a-d]", "[0-2]").prop_map(|(path, blob)| (path, File { blob }));
    prop::collection::vec(entry, 0..5).prop_map(|entries| entries.into_iter().collect())
}

proptest! {
    #[test]
    fn the_layer_over_the_disk_gives_the_view(view in tree(), disk in tree()) {
        let (changed, removed) = differences(&view, &disk);
        let mut seen: BTreeMap<&str, &str> = disk.iter().map(|(p, f)| (p.as_str(), f.blob.as_str())).collect();
        for path in removed {
            seen.remove(path);
        }
        for path in changed {
            prop_assert!(disk.get(path).map(|f| &f.blob) != Some(&view[path].blob));
            seen.insert(path, &view[path].blob);
        }
        let want: BTreeMap<&str, &str> = view.iter().map(|(p, f)| (p.as_str(), f.blob.as_str())).collect();
        prop_assert_eq!(seen, want);
    }
}
