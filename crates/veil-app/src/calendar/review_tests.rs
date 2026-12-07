//! Regression coverage for imported schedules, reminders and calendar recovery.

use super::tests::{at, draft, temp_dir};
use super::*;

#[test]
fn a_zoned_series_moves_when_only_its_organizer_changes_clocks() {
    let london = Zone::named("Europe/London").unwrap();
    let mut store = Store::open(None);
    let ics = b"BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:weekly\r\nSUMMARY:Office hours\r\nDTSTART;TZID=America/New_York:20260302T090000\r\nDTEND;TZID=America/New_York:20260302T093000\r\nRRULE:FREQ=WEEKLY\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT30M\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    store.import_in(ics, london).unwrap();
    let before = at(2026, 3, 2, 14, 0);
    let after = at(2026, 3, 9, 13, 0);
    let shown = store.between_in(before.date, after.date, london);
    assert_eq!(
        shown.iter().map(|s| s.at.start).collect::<Vec<_>>(),
        [before, after]
    );
    let id = shown[1].event.id;
    assert!(
        store
            .invitation_in(id, after.date, london)
            .unwrap()
            .contains("13:00 – 13:30")
    );
    assert!(store.due_in(after.add_minutes(-31), london).is_empty());
    assert_eq!(store.due_in(after.add_minutes(-30), london)[0].start, after);
}

#[test]
fn a_rescheduled_hosted_meeting_gets_a_new_reminder() {
    let mut store = Store::open(None);
    let first = at(2026, 12, 7, 10, 0);
    let mut plan = draft("Standup", first);
    let id = store.put(None, &plan, "Max").unwrap();
    store.dismiss(id, first.date);
    plan.title = "Daily standup".into();
    store.put(Some(id), &plan, "Max").unwrap();
    assert!(store.due(first).is_empty());
    plan.start = first.add_minutes(60);
    store.put(Some(id), &plan, "Max").unwrap();
    assert_eq!(store.due(plan.start)[0].id, id);
}

#[test]
fn only_a_saved_update_from_the_same_organizer_resets_dismissal() {
    let mut store = Store::open(None);
    let ics = |hour, host| {
        format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:weekly\r\nSUMMARY:Office hours\r\nORGANIZER:mailto:{host}\r\nDTSTART:20261207T{hour}0000\r\nDTEND:20261207T{hour}3000\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT30M\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    };
    store
        .import(ics("10", "host@example.org").as_bytes())
        .unwrap();
    let start = at(2026, 12, 7, 10, 0);
    let id = store.due(start)[0].id;
    store.dismiss(id, start.date);
    let impostor = store
        .import(ics("11", "other@example.org").as_bytes())
        .unwrap();
    assert_eq!((impostor.updated, impostor.skipped), (0, 1));

    let dir = temp_dir("review-update");
    let blocker = dir.join("file");
    std::fs::write(&blocker, b"x").unwrap();
    store.dir = Some(blocker);
    let update = ics("11", "host@example.org");
    assert!(store.import(update.as_bytes()).is_err());
    assert!(store.due(start).is_empty());
    assert_eq!(store.get(id).unwrap().start, start);
    store.dir = None;
    assert_eq!(store.import(update.as_bytes()).unwrap().updated, 1);
    assert_eq!(store.due(start.add_minutes(30))[0].id, id);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn over_count_and_read_errors_preserve_the_original_and_block_saves() {
    let dir = temp_dir("review-load");
    let file = dir.join(FILE);
    let mut existing = serde_json::to_value(Event::default()).unwrap();
    existing["title"] = "Recovered".into();
    let text = serde_json::to_vec(&serde_json::json!({
        "settings": Settings::default(),
        "events": vec![existing; MAX_EVENTS + 1],
    }))
    .unwrap();
    assert!((text.len() as u64) < MAX_FILE);
    std::fs::write(&file, &text).unwrap();
    let mut store = Store::open(Some(dir.clone()));
    assert!(
        store
            .problem
            .as_deref()
            .unwrap()
            .contains(&MAX_EVENTS.to_string())
    );
    assert!(store.set_settings(Settings::default()).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), text);
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    let mut store = Store::open(Some(dir.clone()));
    assert!(store.set_settings(Settings::default()).is_err());
    assert!(file.is_dir());
    assert!(!dir.join(format!("{FILE}.bad")).exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_imported_range_stays_bounded_and_keeps_its_attendee_metadata() {
    let mut store = Store::open(None);
    let ics = b"BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:bad-range\r\nDTSTART:20261207T090000\r\nDTEND:20261207T080000\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:PT5M\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:long\r\nDTSTART:20261207T100000\r\nDTEND:20261209T100000\r\nATTENDEE;CN=Grace:mailto:grace@example.org\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    assert_eq!(store.import(ics).unwrap().added, 2);
    let start = at(2026, 12, 7, 9, 0);
    let events = store.between(start.date, start.date);
    assert_eq!(events[0].event.duration_minutes(), 5);
    assert_eq!(events[0].event.reminder_minutes, None);
    let id = events[1].event.id;
    store
        .put(Some(id), &draft("Updated notes", start), "Max")
        .unwrap();
    let event = store.get(id).unwrap();
    assert_eq!(event.duration_minutes(), 2 * MAX_MINUTES);
    assert_eq!(event.attendees[0].address.email, "grace@example.org");
}

#[test]
fn invite_redaction_handles_adjacent_links_and_invisible_separators() {
    let text = clean_notes(
        "Agenda\tveil:~one,veil:~two\0Veil:~three\u{200b}veil:~four join=veil:~five https://example.org/veil:agenda",
    );
    assert_eq!(text.matches(INVITE_REMOVED).count(), 5, "{text}");
    assert!(text.ends_with("https://example.org/veil:agenda"));
}
