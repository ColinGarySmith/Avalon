use super::*;
struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}
fn fixture() -> (Fixture, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("Avalon-batch-{:?}", windows::core::GUID::new().unwrap()));
    let a = root.join("from").join("資料");
    let b = root.join("to").join("資料");
    fs::create_dir_all(a.join("nested/empty")).unwrap();
    fs::create_dir_all(&b).unwrap();
    fs::write(a.join("nested/new.txt"), "fresh").unwrap();
    fs::write(a.join("café-東.txt"), "incoming").unwrap();
    fs::write(b.join("café-東.txt"), "original").unwrap();
    fs::write(b.join("unrelated.txt"), "unrelated").unwrap();
    (Fixture(root), a, b)
}

#[test]
fn merge_and_replace_via_broker_before_deleting_any_sources() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), Some(55), &p).unwrap();
    assert!(plan.items[plan.next().unwrap()].folder());
    plan.choose(0, Choice::Replace, true);
    let file = plan.next().unwrap();
    assert!(!plan.items[file].folder());
    plan.choose(file, Choice::Replace, true);
    plan.admin = true;
    let result = plan.run(&p).unwrap();
    if let JobProduct::ProtectedError(msg, _) = result { panic!("{msg}"); }
    assert!(matches!(result, JobProduct::Moved(crate::undo::UndoAction::Batch(_), 55)));
    assert!(!a.exists());
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"incoming");
    assert_eq!(fs::read(b.join("unrelated.txt")).unwrap(), b"unrelated");
    assert_eq!(fs::read(b.join("nested/new.txt")).unwrap(), b"fresh");
    assert!(b.join("nested/empty").is_dir());
    let JobProduct::Moved(crate::undo::UndoAction::Batch(log), _) = result else { panic!() };
    let mut history = log.lock().unwrap();
    history.replay(&p).unwrap();
    assert_eq!(fs::read(a.join("café-東.txt")).unwrap(), b"incoming");
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"original");
    assert!(a.join("nested/empty").is_dir());
    assert_eq!(fs::read(a.join("nested/new.txt")).unwrap(), b"fresh");
    assert!(!b.join("nested").exists());
    assert_eq!(fs::read(b.join("unrelated.txt")).unwrap(), b"unrelated");
    history.replay(&p).unwrap();
    assert!(!a.exists());
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"incoming");
    assert!(b.join("nested/empty").is_dir());
    assert_eq!(fs::read(b.join("unrelated.txt")).unwrap(), b"unrelated");
}

#[test]
fn skip_in_merged_move_preserves_the_source_and_parent() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), Some(55), &p).unwrap();
    plan.choose(0, Choice::Replace, true);
    plan.choose(plan.next().unwrap(), Choice::Skip, true);
    assert!(matches!(plan.run(&p).unwrap(), JobProduct::Undo(crate::undo::UndoAction::Batch(_))));
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"original");
    assert_eq!(fs::read(a.join("café-東.txt")).unwrap(), b"incoming");
    assert!(!a.join("nested").exists());
}

#[test]
fn keep_both_redirects_every_descendant() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), None, &p).unwrap();
    plan.choose(0, Choice::Both, false);
    assert!(plan.next().is_none());
    plan.run(&p).unwrap();
    assert!(a.exists() && !b.join("nested").exists());
    assert_eq!(fs::read(b.with_file_name("資料 (2)").join("café-東.txt")).unwrap(), b"incoming");
}

#[test]
fn changed_target_aborts_before_any_write() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), Some(12), &p).unwrap();
    plan.choose(0, Choice::Replace, true);
    plan.choose(plan.next().unwrap(), Choice::Replace, true);
    fs::write(b.join("café-東.txt"), "concurrent edit").unwrap();
    assert!(plan.run(&p).is_err());
    assert!(a.join("nested/new.txt").exists() && !b.join("nested").exists());
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"concurrent edit");
}

#[test]
fn late_write_to_a_verified_destination_retains_every_source() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), Some(42), &p).unwrap();
    plan.choose(0, Choice::Replace, true);
    plan.choose(plan.next().unwrap(), Choice::Replace, true);
    // Identical length but different content: size-only verification would lose a file.
    fs::write(b.join("café-東.txt"), "xxxxxxxx").unwrap();
    fs::create_dir_all(b.join("nested/empty")).unwrap();
    fs::copy(a.join("nested/new.txt"), b.join("nested/new.txt")).unwrap();
    assert!(super::super::verified_move::finish(&plan.items, &p, true, &mut crate::jobs::journal::Journal::new(&plan.dir, false)).is_err());
    assert!(a.join("nested/new.txt").exists() && a.join("café-東.txt").exists());
}

#[test]
fn same_drive_new_folder_move_is_an_undoable_rename() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let empty = b.parent().unwrap().join("fresh");
    fs::create_dir(&empty).unwrap();
    let plan = inspect(vec![a.clone()], empty.clone(), Some(9), &p).unwrap();
    assert_eq!(plan.items.len(), 1);
    assert!(matches!(plan.run(&p).unwrap(), JobProduct::Moved(_, 9)));
    assert!(!a.exists() && empty.join(a.file_name().unwrap()).join("nested/new.txt").exists());
}

#[test]
fn folder_skip_and_cancel_do_not_touch_either_tree() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), Some(123), &p).unwrap();
    plan.choose(0, Choice::Skip, true);
    assert!(matches!(plan.run(&p).unwrap(), JobProduct::Declined));
    assert!(a.join("nested/new.txt").exists() && !b.join("nested").exists());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), Some(123), &p).unwrap();
    plan.choose(0, Choice::Replace, true);
    plan.choose(plan.next().unwrap(), Choice::Replace, true);
    plan.admin = true;
    p.cancel.store(true, Relaxed);
    assert!(matches!(plan.run(&p).unwrap(), JobProduct::Declined));
    assert!(a.join("nested/new.txt").exists() && !b.join("nested").exists());
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"original");
}

#[test]
fn folder_file_mismatch_never_substitutes_a_tree() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    fs::write(b.join("nested"), "keep").unwrap();
    let mut plan = inspect(vec![a], b.parent().unwrap().to_owned(), None, &p).unwrap();
    plan.choose(0, Choice::Replace, true);
    while let Some(n) = plan.next() {
        let item = &plan.items[n];
        if item.folder() {
            assert!(!item.compatible());
            plan.choose(n, Choice::Both, false);
        } else { plan.choose(n, Choice::Skip, false); }
    }
    plan.run(&p).unwrap();
    assert_eq!(fs::read(b.join("nested")).unwrap(), b"keep");
    assert!(b.join("nested (2)/empty").is_dir());
}


#[test]
fn skipping_the_only_protected_change_avoids_elevation() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), Some(87), &p).unwrap();
    for i in &mut plan.items { i.admin = i.choice == Choice::Ask && !i.folder(); }
    plan.admin = true;
    plan.choose(0, Choice::Replace, true);
    assert!(plan.admin);
    plan.choose(plan.next().unwrap(), Choice::Skip, true);
    assert!(!plan.admin);
    assert!(a.join("nested/new.txt").exists() && !b.join("nested").exists());
}

#[test]
fn protected_conflict_refusal_discards_staging_without_removing_a_source() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), Some(87), &p).unwrap();
    plan.choose(0, Choice::Replace, true);
    plan.choose(plan.next().unwrap(), Choice::Replace, true);
    let result = protected::transfer(&plan.dir, &plan.items, &p, |pairs, _, _| {
        assert_eq!(pairs.len(), 2);
        assert!(pairs.iter().all(|(temp, _)| temp.exists()));
        crate::sh::Outcome::Cancelled
    }).unwrap();
    assert_eq!(result, crate::sh::Outcome::Cancelled);
    assert!(a.join("nested/new.txt").exists() && !b.join("nested").exists());
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"original");
}

#[test]
fn changing_a_child_during_review_blocks_a_merged_move() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), Some(8), &p).unwrap();
    plan.choose(0, Choice::Replace, true);
    plan.choose(plan.next().unwrap(), Choice::Replace, true);
    fs::write(a.join("nested/new.txt"), "the source was edited").unwrap();
    assert!(plan.run(&p).is_err());
    assert_eq!(fs::read(a.join("nested/new.txt")).unwrap(), b"the source was edited");
    assert!(!b.join("nested").exists());
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"original");
}

#[test]
fn ordinary_merge_restores_old_bytes_and_refuses_a_later_edit() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), None, &p).unwrap();
    plan.choose(0, Choice::Replace, true);
    plan.choose(plan.next().unwrap(), Choice::Replace, true);
    let JobProduct::Undo(crate::undo::UndoAction::Batch(log)) = plan.run(&p).unwrap() else { panic!() };
    let mut history = log.lock().unwrap();
    history.replay(&p).unwrap();
    assert!(a.join("nested/new.txt").exists() && !b.join("nested").exists());
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"original");
    history.replay(&p).unwrap();
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"incoming");
    fs::write(b.join("café-東.txt"), "new edit").unwrap();
    assert!(history.replay(&p).is_err());
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"new edit");
    assert!(b.join("nested/new.txt").exists());
}

#[test]
fn sharing_violation_after_first_source_removal_is_reversible() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), Some(77), &p).unwrap();
    plan.choose(0, Choice::Replace, true);
    plan.choose(plan.next().unwrap(), Choice::Replace, true);
    // Allow both reads, deny deletion of the second file in cleanup order.
    let file = plan.items.iter().rev().filter(|i| !i.folder()).nth(1).unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&file.src).unwrap();
    let result = plan.run(&p).unwrap();
    let JobProduct::Logged(crate::undo::UndoAction::Batch(log), Some(_)) = result else { panic!("missing partial history"); };
    drop(held);
    assert_ne!(a.join("café-東.txt").exists(), a.join("nested/new.txt").exists());
    let mut history = log.lock().unwrap();
    history.replay(&p).unwrap();
    assert!(a.join("nested/empty").is_dir() && !b.join("nested").exists());
    assert_eq!(fs::read(a.join("nested/new.txt")).unwrap(), b"fresh");
    assert_eq!(fs::read(a.join("café-東.txt")).unwrap(), b"incoming");
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"original");
    assert_eq!(fs::read(b.join("unrelated.txt")).unwrap(), b"unrelated");
}

#[test]
fn recreated_source_name_blocks_rollback_and_can_be_retried() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), Some(45), &p).unwrap();
    plan.choose(0, Choice::Replace, true);
    plan.choose(plan.next().unwrap(), Choice::Replace, true);
    let JobProduct::Moved(crate::undo::UndoAction::Batch(log), _) = plan.run(&p).unwrap() else { panic!() };
    fs::create_dir(&a).unwrap();
    let mut history = log.lock().unwrap();
    assert!(history.replay(&p).is_err());
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"incoming");
    fs::remove_dir(&a).unwrap();
    history.replay(&p).unwrap();
    assert_eq!(fs::read(a.join("café-東.txt")).unwrap(), b"incoming");
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"original");
}

#[test]
fn cancel_after_one_write_reverses_only_that_write() {
    use super::super::journal::Journal;
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), Some(23), &p).unwrap();
    plan.choose(0, Choice::Replace, true);
    plan.choose(plan.next().unwrap(), Choice::Replace, true);
    let mut log = Journal::new(&plan.dir, false);
    log.prepare(&plan.items, &p).unwrap();
    let first = plan.items.iter().find(|i| i.choice == Choice::Replace).unwrap();
    first.replace(&p).unwrap();
    p.cancel.store(true, Relaxed);
    log.written(first).unwrap();
    let crate::undo::UndoAction::Batch(history) = log.action().unwrap() else { panic!() };
    history.lock().unwrap().replay(&Progress::new(String::new())).unwrap();
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"original");
    assert!(a.join("nested/empty").is_dir() && !b.join("nested").exists());
}

#[test]
fn rollback_leaves_new_user_files_inside_added_subtrees_alone() {
    let (_fixture, a, b) = fixture();
    let p = Progress::new(String::new());
    let mut plan = inspect(vec![a.clone()], b.parent().unwrap().to_owned(), None, &p).unwrap();
    plan.choose(0, Choice::Replace, true);
    plan.choose(plan.next().unwrap(), Choice::Replace, true);
    plan.admin = true;
    let JobProduct::Undo(crate::undo::UndoAction::Batch(history)) = plan.run(&p).unwrap() else { panic!() };
    fs::write(b.join("nested/empty/personal.txt"), "added later").unwrap();
    history.lock().unwrap().replay(&p).unwrap();
    assert_eq!(fs::read(b.join("nested/empty/personal.txt")).unwrap(), b"added later");
    assert_eq!(fs::read(b.join("café-東.txt")).unwrap(), b"original");
    assert!(!b.join("nested/new.txt").exists());
    history.lock().unwrap().replay(&p).unwrap();
    assert_eq!(fs::read(b.join("nested/empty/personal.txt")).unwrap(), b"added later");
    assert!(b.join("nested/new.txt").exists());
}
