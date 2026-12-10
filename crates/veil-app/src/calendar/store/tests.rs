use super::*;

#[test]
fn a_held_recovery_lock_refuses_saves_but_allows_reading_the_calendar() {
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    let mut writer = Store::open(Some(dir.to_owned()));
    writer.set_settings(Settings::default()).unwrap();
    let recovery = lock_calendar(dir).unwrap();

    let mut reader = Store::open(Some(dir.to_owned()));
    assert!(reader.problem.is_none());
    let settings = Settings {
        twelve_hour: true,
        ..Settings::default()
    };
    let error = reader.set_settings(settings.clone()).unwrap_err();
    assert!(error.contains("Another Veil instance"), "{error}");
    assert!(!reader.settings.twelve_hour);

    fs::write(dir.join(FILE), b"corrupt").unwrap();
    let blocked = Store::open(Some(dir.to_owned()));
    assert!(
        blocked
            .problem
            .unwrap()
            .contains("recovery could not acquire the lock")
    );
    assert_eq!(fs::read(dir.join(FILE)).unwrap(), b"corrupt");
    assert!(!dir.join(format!("{FILE}.bad")).exists());
    let kept = set_aside(dir, |path| fs::remove_file(path)).unwrap();
    drop(recovery);

    assert!(
        reader
            .set_settings(settings.clone())
            .unwrap_err()
            .contains("reloaded")
    );
    reader.set_settings(settings).unwrap();
    assert_eq!(fs::read(dir.join(kept)).unwrap(), b"corrupt");
    assert!(Store::open(Some(dir.to_owned())).settings.twelve_hour);
}

#[test]
fn an_unwritable_lock_does_not_hide_saved_meetings() {
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    let mut store = Store::open(Some(dir.to_owned()));
    let id = store
        .put(
            None,
            &super::super::tests::draft("Review", super::super::tests::at(2026, 12, 7, 9, 0)),
            "Max",
        )
        .unwrap();
    let lock_path = dir.join("calendar.lock");
    fs::remove_file(&lock_path).unwrap();
    fs::create_dir(&lock_path).unwrap();

    let mut store = Store::open(Some(dir.to_owned()));
    assert_eq!(store.get(id).unwrap().title, "Review");
    assert!(
        store
            .set_settings(Settings::default())
            .unwrap_err()
            .contains("could not be locked")
    );
}

#[test]
fn the_rename_fallback_never_replaces_an_earlier_backup() {
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    let source = dir.join(FILE);
    let occupied = dir.join(format!("{FILE}.bad"));
    fs::write(&source, b"original").unwrap();
    fs::write(&occupied, b"prior backup").unwrap();
    assert_eq!(
        move_into_backup_dir(&source, &occupied).unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    let backup = dir.join(format!("{FILE}.bad-2"));
    move_into_backup_dir(&source, &backup).unwrap();
    assert!(!source.exists());
    assert_eq!(fs::read(occupied).unwrap(), b"prior backup");
    assert_eq!(fs::read(backup.join(FILE)).unwrap(), b"original");
}

#[test]
fn a_preserved_calendar_can_be_replaced_after_a_failed_unlink() {
    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    let mut store = Store::open(Some(dir.to_owned()));
    let source = dir.join(FILE);
    fs::write(&source, b"corrupt").unwrap();

    let recovery = lock_calendar(dir).unwrap();
    let kept = set_aside(dir, |_| Err(io::Error::from(ErrorKind::PermissionDenied))).unwrap();
    drop(recovery);
    assert_eq!(fs::read(&source).unwrap(), b"corrupt");
    assert_eq!(fs::read(dir.join(&kept)).unwrap(), b"corrupt");

    store.revision = Some(hash(b"corrupt")); // The snapshot backed up by recovery.
    store.set_settings(Settings::default()).unwrap();
    assert!(matches!(read_snapshot(dir).0, Ok(CalendarLoad::File(_))));
    assert_eq!(fs::read(dir.join(kept)).unwrap(), b"corrupt");
}

#[test]
fn concurrent_stores_reload_before_retrying_instead_of_overwriting_meetings() {
    use super::super::tests::{at, draft};
    let dir = tempfile::tempdir().unwrap();
    let mut first = Store::open(Some(dir.path().into()));
    let mut second = Store::open(Some(dir.path().into()));
    let start = at(2026, 12, 7, 9, 0);
    let x = first.put(None, &draft("First", start), "Max").unwrap();
    let second_draft = draft("Second", start);
    let problem = second.put(None, &second_draft, "Max").unwrap_err();
    assert!(problem.contains("reloaded"));
    assert_eq!(second.get(x).unwrap().title, "First");
    let y = second.put(None, &second_draft, "Max").unwrap();
    assert_ne!(x, y);
    assert!(first.remove(x).unwrap_err().contains("reloaded"));
    assert_eq!(first.len(), 2);
    let saved = Store::open(Some(dir.path().into()));
    assert_eq!(saved.get(x).unwrap().title, "First");
    assert_eq!(saved.get(y).unwrap().title, "Second");
}

#[test]
fn the_directory_lock_excludes_other_writers_and_releases_after_save() {
    let dir = tempfile::tempdir().unwrap();
    let first = lock_directory(dir.path()).unwrap();
    assert!(matches!(lock_directory(dir.path()), Err(why) if why.kind() == ErrorKind::WouldBlock));
    drop(first);
    assert!(lock_directory(dir.path()).is_ok());
}

#[test]
fn lock_fallback_recognizes_unsupported_and_enolck_errors() {
    assert!(is_lock_unsupported(&io::Error::from(
        ErrorKind::Unsupported
    )));
    #[cfg(all(
        target_os = "linux",
        any(
            target_arch = "x86_64",
            target_arch = "aarch64",
            target_arch = "x86",
            target_arch = "arm",
            target_arch = "riscv64"
        )
    ))]
    assert!(is_lock_unsupported(&io::Error::from_raw_os_error(37)));
    assert!(!is_lock_unsupported(&io::Error::from(
        ErrorKind::PermissionDenied
    )));
    assert!(!is_lock_unsupported(&io::Error::from(
        ErrorKind::WouldBlock
    )));
}
