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
fn an_open_calendar_refreshes_other_writers_and_keeps_local_dismissals() {
    use super::super::tests::{at, draft};
    let dir = tempfile::tempdir().unwrap();
    let mut writer = Store::open(Some(dir.path().into()));
    let start = at(2026, 12, 7, 9, 0);
    let same = draft("First", start);
    let first = writer.put(None, &same, "Max").unwrap();
    let mut reader = Store::open(Some(dir.path().into()));
    reader.dismiss(first, start.date);
    let now = zone().instant(start);
    assert!(reader.due(now).is_empty());

    let second = writer.put(None, &draft("Second", start), "Max").unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while reader.get(second).is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "disk refresh did not finish"
        );
        reader.poll_disk();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        reader.due(now).iter().map(|due| due.id).collect::<Vec<_>>(),
        [second]
    );

    let later = at(2026, 12, 7, 11, 0);
    writer
        .put(Some(first), &draft("First", later), "Max")
        .unwrap();
    let current = fs::read(dir.path().join(FILE)).unwrap();
    reader.reload_snapshot(Some(&current), zone());
    assert_eq!(reader.due(zone().instant(later))[0].id, first);

    reader.reload_snapshot(Some(b"broken"), zone());
    assert_eq!(reader.len(), 2);
}

#[test]
fn reloading_a_deleted_meeting_in_the_same_zone_refreshes_calendar_queries() {
    use super::super::tests::{at, draft};
    let dir = tempfile::tempdir().unwrap();
    let here = Zone::named("UTC").unwrap();
    let mut writer = Store::open_in(Some(dir.path().into()), here);
    let start = at(2026, 12, 7, 9, 0);
    let id = writer
        .put_in(None, &draft("Review", start), "Max", here)
        .unwrap();
    let mut reader = Store::open_in(Some(dir.path().into()), here);
    let day = start.date;
    let now = here.instant(start);

    assert_eq!(reader.due_in(now, here)[0].id, id);
    assert_eq!(reader.between_in(day, day, here)[0].event.id, id);
    assert!(reader.days_with_meetings(day, day, here).contains(&day));

    writer.remove(id).unwrap();
    let current = fs::read(dir.path().join(FILE)).unwrap();
    reader.reload_snapshot(Some(&current), here);

    assert!(reader.due_in(now, here).is_empty());
    assert!(reader.between_in(day, day, here).is_empty());
    assert!(reader.days_with_meetings(day, day, here).is_empty());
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

#[test]
fn duration_only_changes_restore_the_reminder_for_host_and_guest() {
    use super::super::tests::{at, draft};
    let mut host = Store::open(None);
    let mut guest = Store::open(None);
    let start = at(2026, 12, 7, 10, 0);
    let now = zone().instant(start);
    let mut plan = draft("Review", start);
    let id = host.put(None, &plan, "Max").unwrap();
    guest.import(host.export(id).unwrap().as_bytes()).unwrap();
    let received = guest.due(now)[0].id;
    host.dismiss(id, start.date);
    guest.dismiss(received, start.date);
    assert!(host.due(now).is_empty());
    assert!(guest.due(now).is_empty());

    plan.minutes += 15;
    host.put(Some(id), &plan, "Max").unwrap();
    let update = guest.import(host.export(id).unwrap().as_bytes()).unwrap();
    assert_eq!(update.updated, 1);
    assert_eq!(host.due(now)[0].id, id);
    assert_eq!(guest.due(now)[0].id, received);
}

#[test]
fn clearing_a_dismissal_refreshes_the_current_minute() {
    use super::super::tests::{at, draft};
    let mut store = Store::open(None);
    let start = at(2026, 12, 7, 10, 0);
    let now = zone().instant(start);
    let id = store.put(None, &draft("Review", start), "Max").unwrap();
    assert_eq!(store.due(now)[0].id, id);
    store.dismiss(id, start.date);
    assert!(store.due(now).is_empty());
    store.clear_dismissals(id);
    assert_eq!(store.due(now)[0].id, id);
}

#[test]
fn a_received_meetings_alarm_changes_only_through_its_local_override() {
    use super::super::tests::{at, draft};
    let mut host = Store::open(None);
    let mut guest = Store::open(None);
    let plan = draft("Review", at(2026, 12, 7, 10, 0));
    let id = host.put(None, &plan, "Max").unwrap();
    let file = host.export(id).unwrap();
    guest.import(file.as_bytes()).unwrap();
    let received = guest.events[0].id;
    guest.set_received_reminder(received, None).unwrap();
    guest.put(Some(received), &plan, "Max").unwrap();
    assert_eq!(guest.get(received).unwrap().reminder_minutes, None);
    assert_eq!(guest.import(file.as_bytes()).unwrap().updated, 1);
    assert_eq!(guest.get(received).unwrap().reminder_minutes, None);
}

#[test]
fn a_saved_uid_is_never_shortened_to_another_meetings_id() {
    let dir = tempfile::tempdir().unwrap();
    let uid = "é".repeat(super::super::MAX_UID);
    let mut file = CalendarFile {
        events: vec![Event {
            uid,
            ..Event::default()
        }],
        format_version: FILE_FORMAT_VERSION,
        ..CalendarFile::default()
    };
    let path = dir.path().join(FILE);
    fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();
    assert_eq!(Store::open(Some(dir.path().into())).len(), 1);
    file.events[0].uid.push('x');
    let bytes = serde_json::to_vec(&file).unwrap();
    fs::write(&path, &bytes).unwrap();
    let store = Store::open(Some(dir.path().into()));
    assert_eq!(store.len(), 0);
    assert!(store.problem.unwrap().contains("meeting ID"));
    assert_eq!(
        fs::read(dir.path().join("calendar.json.bad")).unwrap(),
        bytes
    );
}

#[test]
fn exceptions_are_sorted_unique_and_bounded() {
    let first = Date::new(2026, 12, 7).unwrap();
    let mut event = Event::default();
    for day in (0..=5_000).rev() {
        event.exceptions.extend([first.add_days(day); 2]);
    }
    let event = clean_event(event, Zone::UTC);
    assert_eq!(event.exceptions.len(), 5_000);
    assert_eq!(event.exceptions[0], first);
    assert_eq!(event.exceptions[4_999], first.add_days(4_999));
}

#[test]
fn format_two_still_reads_received_meetings_and_local_overrides() {
    // Keep this fixture independent of MailCraft's current serializer. A round trip
    // through the same revision would miss fields renamed by a dependency update.
    let bytes = br#"{
        "formatVersion": 2, "zone": "UTC", "receivedReminders": [7],
        "events": [{
            "id": 7, "uid": "review@example.org", "imported": "ics",
            "title": "Review", "startZone": "UTC", "reminderMinutes": 0,
            "start": {"date":{"year":2026,"month":12,"day":7},"hour":9,"minute":0,"second":0},
            "end": {"date":{"year":2026,"month":12,"day":7},"hour":9,"minute":30,"second":0}
        }]
    }"#;
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(FILE), bytes).unwrap();
    let store = Store::open_in(Some(dir.path().into()), Zone::UTC);
    let event = store.get(7).unwrap();
    assert_eq!(event.uid, "review@example.org");
    assert!(!hosting(event));
    assert_eq!(event.start_zone, "UTC");
    assert_eq!(event.start, super::super::tests::at(2026, 12, 7, 9, 0));
    assert_eq!(event.end, event.start.add_minutes(30));
    assert_eq!(event.reminder_minutes, Some(0));
    assert!(store.received_reminders.contains(&7));
}
