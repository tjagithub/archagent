use super::*;

fn put(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn the_running_list_comes_before_the_transcript() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    assert_eq!(lookup(d, "a"), None);
    put(d, "projects/p/a.jsonl", "{\"type\":\"ai-title\",\"aiTitle\":\"old work\"}\n");
    assert_eq!(lookup(d, "a").as_deref(), Some("old work"));
    put(d, "sessions/1.json", r#"{"sessionId":"b","name":"other"}"#);
    put(d, "sessions/2.json", r#"{"sessionId":"a","name":"new\nwork"}"#);
    assert_eq!(lookup(d, "a").as_deref(), Some("newwork"));
}

#[test]
fn a_given_title_wins_and_only_the_end_is_read() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let given = "{\"type\":\"custom-title\",\"customTitle\":\"mine\"}\n";
    let made = "{\"type\":\"ai-title\",\"aiTitle\":\"made\"}\n";
    put(d, "projects/p/a.jsonl", &format!("{given}{made}not json custom-title\n"));
    assert_eq!(lookup(d, "a").as_deref(), Some("mine"));
    let long = "x".repeat(usize::try_from(TAIL).unwrap());
    put(d, "projects/p/a.jsonl", &format!("{given}{long}\n{made}"));
    assert_eq!(lookup(d, "a").as_deref(), Some("made"));
}
