use coursemanager_core::{old_preview, Store};
use std::fs;
use tempfile::TempDir;
fn setup() -> (TempDir, Store, String, String) {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = Store::open(&tmp.path().join("vault")).unwrap();
    let sem = s.add_semester("2026 秋季").unwrap();
    let a = s.add_course(&sem, "数据结构").unwrap();
    let b = s.add_course(&sem, "离散数学").unwrap();
    (tmp, s, a, b)
}
#[test]
fn stable_ids_and_tasks_survive_restart() {
    let (tmp, mut s, a, _) = setup();
    s.add_task(&a, "作业", Some("2028-02-29".into())).unwrap();
    assert!(s.add_task(&a, "无效", Some("2026-02-29".into())).is_err());
    assert!(s.add_task(&a, "无效", Some("2028-0中29".into())).is_err());
    let id = s.snapshot().tasks[0].id.clone();
    s.set_done(&id, true).unwrap();
    drop(s);
    let data = Store::open(&tmp.path().join("vault")).unwrap().snapshot();
    assert_eq!(data.tasks[0].id, id);
    assert_eq!(data.tasks[0].course_id, a);
    assert!(data.tasks[0].done);
}
#[test]
fn duplicate_is_per_course_and_source_remains() {
    let (t, mut s, a, b) = setup();
    let p = t.path().join("课件.txt");
    fs::write(&p, b"exact content").unwrap();
    let result = s.import(&[(p.clone(), a.clone()), (p.clone(), b)]).unwrap();
    assert_eq!((result.copied, result.duplicates), (2, 0));
    let result = s.import(&[(p.clone(), a)]).unwrap();
    assert_eq!((result.copied, result.duplicates), (0, 1));
    assert_eq!(fs::read(&p).unwrap(), b"exact content");
    assert_eq!(
        s.snapshot().materials[0].sha256,
        s.snapshot().materials[1].sha256
    );
}
#[test]
fn same_name_is_not_overwritten() {
    let (t, mut s, a, _) = setup();
    let p = t.path().join("讲义.txt");
    let folder = t.path().join("second");
    fs::create_dir(&folder).unwrap();
    let q = folder.join("讲义.txt");
    fs::write(&p, b"old").unwrap();
    fs::write(&q, b"new").unwrap();
    assert_eq!(s.import(&[(p, a.clone()), (q, a)]).unwrap().copied, 2);
    let items = s.snapshot().materials;
    let one = s.reveal_path(&items[0].id).unwrap();
    let two = s.reveal_path(&items[1].id).unwrap();
    assert_ne!(one, two);
    assert_eq!(fs::read(one).unwrap(), b"old");
    assert_eq!(fs::read(two).unwrap(), b"new");
}
#[test]
fn stale_index_is_not_a_false_duplicate() {
    let (t, mut s, a, _) = setup();
    let p = t.path().join("original.txt");
    fs::write(&p, b"aaa").unwrap();
    s.import(&[(p.clone(), a.clone())]).unwrap();
    let dst = s.reveal_path(&s.snapshot().materials[0].id).unwrap();
    fs::write(dst, b"bbb").unwrap();
    assert_eq!(s.import(&[(p, a)]).unwrap().copied, 1);
}
#[test]
fn invalid_batch_plans_do_not_create_materials() {
    let (t, mut s, a, _) = setup();
    let p = t.path().join("demo.txt");
    fs::write(&p, b"untouched").unwrap();
    assert!(s
        .import(&[(p.clone(), a), (p.clone(), "C9999".to_owned())])
        .is_err());
    assert!(s.snapshot().materials.is_empty());
    assert_eq!(fs::read(p).unwrap(), b"untouched");
}
#[test]
fn damaged_index_is_preserved() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("coursemanager.json");
    fs::write(&p, b"not json").unwrap();
    assert!(Store::open(t.path()).is_err());
    assert_eq!(fs::read(p).unwrap(), b"not json");
}
#[test]
fn selects_structure_without_writing_original() {
    let (t, mut s, _, _) = setup();
    let root = t.path().join("old");
    let folder = root.join("2027 春季");
    fs::create_dir_all(&folder).unwrap();
    let master = br#"{"Semesters":[{"Name":"2027","Folder":"2027 \u6625\u5b63"}]}"#;
    fs::write(root.join("workspace.json"), master).unwrap();
    fs::write(
        folder.join("semester.json"),
        br#"{"Courses":[{"Name":"Operating Systems"},{"Name":"Hidden","Archived":true}]}"#,
    )
    .unwrap();
    let preview = old_preview(&root).unwrap();
    assert_eq!(preview[0].courses, ["Operating Systems"]);
    assert_eq!(s.old_apply(&preview).unwrap(), 1);
    assert_eq!(s.old_apply(&preview).unwrap(), 0);
    assert_eq!(fs::read(root.join("workspace.json")).unwrap(), master);
}
#[test]
fn rejects_legacy_traversal() {
    let t = tempfile::tempdir().unwrap();
    fs::write(
        t.path().join("workspace.json"),
        br#"{"semesters":[{"name":"bad","folder":"../other"}]}"#,
    )
    .unwrap();
    assert!(old_preview(t.path()).is_err());
}

#[test]
fn connects_and_refreshes_legacy_read_only() {
    use coursemanager_core::scan_legacy;
    use std::fs;
    let old = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let semester = old.path().join("Term");
    let materials = semester.join("Algorithms/Notes");
    let inbox = semester.join("_INBOX/Algorithms");
    fs::create_dir_all(&materials).unwrap();
    fs::create_dir_all(&inbox).unwrap();
    fs::write(
        old.path().join("workspace.json"),
        r#"{"Semesters":[{"Name":"Year 2","Folder":"Term"}]}"#,
    )
    .unwrap();
    fs::write(
        semester.join("semester.json"),
        r#"{"Courses":[{"Name":"Algorithms"}]}"#,
    )
    .unwrap();
    let file = materials.join("handout.txt");
    fs::write(&file, b"original bytes").unwrap();
    fs::write(inbox.join("problem.txt"), b"pending").unwrap();
    fs::write(materials.join(".secrets"), b"ignored").unwrap();
    let mut store = Store::open(data.path()).unwrap();
    let plan = scan_legacy(old.path()).unwrap();
    assert_eq!(plan.preview().files, 2);
    assert_eq!(plan.preview().skipped, 1);
    store.connect_legacy(plan).unwrap();
    let before = store.snapshot();
    assert_eq!(before.courses.len(), 1);
    assert_eq!(before.materials.len(), 2);
    let row = before
        .materials
        .iter()
        .find(|m| m.name == "handout.txt")
        .unwrap();
    assert_eq!(
        store.reveal_path(&row.id).unwrap(),
        file.canonicalize().unwrap()
    );
    assert_eq!(row.legacy_location.as_deref(), Some("Notes / handout.txt"));
    let mut reopened = Store::open(data.path()).unwrap();
    assert_eq!(reopened.snapshot().materials.len(), 2);
    assert!(reopened.snapshot().materials.iter().any(|m| m.id == row.id));
    let renamed = materials.join("renamed.txt");
    fs::rename(&file, &renamed).unwrap();
    assert!(reopened.reveal_path(&row.id).is_err());
    reopened.refresh_legacy().unwrap();
    assert!(!reopened.snapshot().materials.iter().any(|m| m.id == row.id));
    assert_eq!(fs::read(renamed).unwrap(), b"original bytes");
    let stored = fs::read_to_string(data.path().join("coursemanager.json")).unwrap();
    assert!(!stored.contains("renamed.txt"));
    fs::rename(
        old.path().join("workspace.json"),
        old.path().join("offline.json"),
    )
    .unwrap();
    let offline = Store::open(data.path()).unwrap().snapshot();
    assert!(offline.legacy_unavailable);
    assert_eq!(offline.courses.len(), 1);
    assert!(offline.materials.is_empty());
}

#[test]
fn rejects_unsafe_legacy_course_name_before_indexing() {
    use coursemanager_core::scan_legacy;
    use std::fs;
    let old = tempfile::tempdir().unwrap();
    fs::create_dir(old.path().join("Term")).unwrap();
    fs::write(
        old.path().join("workspace.json"),
        r#"{"Semesters":[{"Name":"Year 2","Folder":"Term"}]}"#,
    )
    .unwrap();
    fs::write(
        old.path().join("Term/semester.json"),
        r#"{"Courses":[{"Name":".."}]}"#,
    )
    .unwrap();
    assert!(scan_legacy(old.path()).is_err());
}
