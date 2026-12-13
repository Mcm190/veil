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
    assert!(
        store
            .due_in(london.instant(after.add_minutes(-6)), london)
            .is_empty()
    );
    assert_eq!(
        store.due_in(london.instant(after.add_minutes(-5)), london)[0].start,
        after
    );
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
    assert!(store.due(zone().instant(first)).is_empty());
    plan.start = first.add_minutes(60);
    store.put(Some(id), &plan, "Max").unwrap();
    assert_eq!(store.due(zone().instant(plan.start))[0].id, id);
}

#[test]
fn a_reactivated_import_gets_its_reminder_back_and_marks_its_day() {
    let mut store = Store::open(None);
    let here = Zone::named("Europe/London").unwrap();
    let ics = |status| {
        format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:review\r\nSUMMARY:Review\r\nORGANIZER:mailto:host@example.org\r\nDTSTART:20261207T100000\r\nDTEND:20261207T103000\r\nSTATUS:{status}\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    };
    let now = here.instant(at(2026, 12, 7, 9, 55));
    let day = here.wall(now).date;
    assert!(store.days_with_meetings(day, day, here).is_empty());

    let active = ics("CONFIRMED");
    assert_eq!(store.import_in(active.as_bytes(), here).unwrap().added, 1);
    assert!(store.days_with_meetings(day, day, here).contains(&day));
    let id = store.due_in(now, here)[0].id;
    store.dismiss(id, day);
    assert!(store.due_in(now, here).is_empty());
    assert!(store.days_with_meetings(day, day, here).contains(&day));

    let cancelled = ics("CANCELLED");
    assert_eq!(
        store.import_in(cancelled.as_bytes(), here).unwrap().updated,
        1
    );
    assert!(store.due_in(now, here).is_empty());
    assert!(store.days_with_meetings(day, day, here).is_empty());

    assert_eq!(store.import_in(active.as_bytes(), here).unwrap().updated, 1);
    assert_eq!(store.due_in(now, here)[0].id, id);
    assert!(store.days_with_meetings(day, day, here).contains(&day));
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
    let id = store.due(zone().instant(start))[0].id;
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
    assert!(store.due(zone().instant(start)).is_empty());
    assert_eq!(store.get(id).unwrap().start, start);
    store.dir = None;
    assert_eq!(store.import(update.as_bytes()).unwrap().updated, 1);
    assert_eq!(store.due(zone().instant(start.add_minutes(55)))[0].id, id);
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
    assert!(
        store
            .invitation(id, start.date)
            .unwrap()
            .contains("Monday, December 7, 2026, 10:00 – Wednesday, December 9, 2026, 10:00")
    );
}

#[test]
fn invite_redaction_handles_adjacent_links_and_invisible_separators() {
    let text = clean_notes(
        "Agenda\tveil:~one,veil:~two\0Veil:~three\u{200b}veil:~four join=veil:~five https://example.org/veil:agenda",
    );
    assert_eq!(text.matches(INVITE_REMOVED).count(), 5, "{text}");
    assert!(text.ends_with("https://example.org/veil:agenda"));
}

#[test]
fn markdown_emphasis_does_not_hide_invites_from_redaction() {
    let input = "_veil:~first_ __VEIL:~second__ and unveil: the plan";
    assert_eq!(
        clean_notes(input),
        format!("_{INVITE_REMOVED}_ __{INVITE_REMOVED}__ and unveil: the plan")
    );
}

#[test]
fn categories_keep_ordinary_names_but_do_not_store_or_export_invites() {
    let ics = b"BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:categories\r\nDTSTART:20261207T090000\r\nSUMMARY:Review\r\nCATEGORIES:Important,_veil:~sample_\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let scratch = tempfile::tempdir().unwrap();
    let mut store = Store::open(Some(scratch.path().to_owned()));
    assert_eq!(store.import(ics).unwrap().added, 1);
    let event = &store.events[0];
    assert_eq!(event.categories.first().unwrap(), "Important");
    assert!(event.categories[1].contains(INVITE_REMOVED));
    assert!(
        !std::fs::read_to_string(scratch.path().join(FILE))
            .unwrap()
            .contains("~sample")
    );
    let export = store.export(event.id).unwrap();
    assert!(export.contains("CATEGORIES:Important"));
    assert!(!export.contains("~sample"));
}

#[test]
fn an_organizer_can_reschedule_after_renaming_their_profile() {
    let mut host = Store::open(None);
    let mut guest = Store::open(None);
    let mut plan = draft("Sync", at(2026, 12, 7, 9, 0));
    let id = host.put(None, &plan, "Max").unwrap();
    assert_eq!(
        guest
            .import(host.export(id).unwrap().as_bytes())
            .unwrap()
            .added,
        1
    );
    plan.start = plan.start.add_minutes(60);
    host.put(Some(id), &plan, "Max Chen").unwrap();
    assert_eq!(
        guest
            .import(host.export(id).unwrap().as_bytes())
            .unwrap()
            .updated,
        1
    );
    assert_eq!(guest.events[0].start, plan.start);
    assert_eq!(guest.len(), 1);
}

#[test]
fn unsupported_versions_stay_in_place_even_if_their_event_shape_is_unknown() {
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join(FILE);
    let future = br#"{"formatVersion":999,"events":{}}"#;
    std::fs::write(&path, future).unwrap();
    let mut store = Store::open(Some(scratch.path().to_owned()));
    assert!(
        store
            .set_settings(Settings::default())
            .unwrap_err()
            .contains("format 999")
    );
    assert_eq!(std::fs::read(&path).unwrap(), future);
    assert!(!scratch.path().join(format!("{FILE}.bad")).exists());

    let malformed = br#"{"formatVersion":1,"events":{}}"#;
    std::fs::write(path, malformed).unwrap();
    let mut store = Store::open(Some(scratch.path().to_owned()));
    assert_eq!(
        std::fs::read(scratch.path().join(format!("{FILE}.bad"))).unwrap(),
        malformed
    );
    store.set_settings(Settings::default()).unwrap();
}

#[test]
fn spring_forward_reminders_use_elapsed_minutes() {
    let new_york = Zone::named("America/New_York").unwrap();
    let utc = Zone::named("UTC").unwrap();
    let mut store = Store::open(None);
    let ics = b"BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:spring\r\nDTSTART:20260308T070300Z\r\nDTEND:20260308T073500Z\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    store.import_in(ics, new_york).unwrap();
    let due_at = utc.instant(at(2026, 3, 8, 6, 58));
    assert!(store.due_in(due_at - 1, new_york).is_empty());
    let due = store.due_in(due_at, new_york);
    assert_eq!(due[0].starts_at - due_at, 5 * 60);
    assert_eq!(due[0].start, at(2026, 3, 8, 3, 3));
}

#[test]
fn an_at_start_reminder_distinguishes_the_two_repeated_local_minutes() {
    let london = Zone::named("Europe/London").unwrap();
    let utc = Zone::named("UTC").unwrap();
    let mut store = Store::open(None);
    let ics = b"BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:fall\r\nDTSTART:20261025T013000Z\r\nDTEND:20261025T020000Z\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:PT0S\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    store.import_in(ics, london).unwrap();
    let second = utc.instant(at(2026, 10, 25, 1, 30));
    assert_eq!(london.wall(second), london.wall(second - 3600));
    assert!(store.due_in(second - 3600, london).is_empty());
    assert!(store.due_in(second - 1, london).is_empty());
    let due = store.due_in(second, london);
    assert_eq!(due[0].starts_at, second);
    store.dismiss(due[0].id, due[0].day);
    assert!(store.due_in(second, london).is_empty());
}

#[test]
fn a_hosted_meeting_keeps_its_first_nonempty_organizer() {
    let mut host = Store::open(None);
    let mut guest = Store::open(None);
    let mut plan = draft("Sync", at(2026, 12, 7, 9, 0));
    let id = host.put(None, &plan, " ").unwrap();
    assert!(host.get(id).unwrap().organizer.is_none());

    host.put(Some(id), &plan, "Max").unwrap();
    assert_eq!(
        host.get(id).unwrap().organizer.as_ref().unwrap().name,
        "Max"
    );
    assert_eq!(
        guest
            .import(host.export(id).unwrap().as_bytes())
            .unwrap()
            .added,
        1
    );

    plan.start = plan.start.add_minutes(60);
    host.put(Some(id), &plan, "Max Chen").unwrap();
    assert_eq!(
        guest
            .import(host.export(id).unwrap().as_bytes())
            .unwrap()
            .updated,
        1
    );
    assert_eq!(guest.events[0].start, plan.start);
}

#[test]
fn equal_uids_cannot_replace_an_organizerless_meeting() {
    let ics = |title| {
        format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:shared\r\nDTSTART:20261207T090000\r\nSUMMARY:{title}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    };
    let mut store = Store::open(None);
    assert_eq!(store.import(ics("Original").as_bytes()).unwrap().added, 1);
    let update = store.import(ics("Replacement").as_bytes()).unwrap();
    assert_eq!((update.added, update.updated, update.skipped), (0, 0, 1));
    assert!(update.notes[0].contains("matching organizer"));
    assert_eq!(store.events[0].title, "Original");
}

#[test]
fn empty_attendees_do_not_take_the_place_of_valid_attendees() {
    use mailcraft_model::{Address, Attendee};

    let mut event = Event {
        start: at(2026, 12, 7, 9, 0),
        end: at(2026, 12, 7, 10, 0),
        attendees: vec![Attendee::default(); MAX_PEOPLE],
        ..Event::default()
    };
    event.attendees.extend((0..=MAX_PEOPLE).map(|n| Attendee {
        address: Address::new(format!("Person {n}"), ""),
        ..Attendee::default()
    }));
    let cleaned = store::clean_event(event, zone());
    assert_eq!(cleaned.attendees.len(), MAX_PEOPLE);
    assert_eq!(cleaned.attendees[0].address.name, "Person 0");
}

#[test]
fn today_includes_meetings_in_progress_without_reminders() {
    let mut store = Store::open(None);
    let base = at(2026, 12, 7, 10, 15);
    let today = zone();
    for (title, start) in [("Ended", -60), ("Running", -15), ("Later", 30)] {
        let plan = Draft {
            reminder: None,
            ..draft(title, base.add_minutes(start))
        };
        store.put(None, &plan, "Max").unwrap();
    }
    let now = today.instant(base);
    assert!(store.due(now).is_empty());
    let remaining: Vec<_> = store
        .remaining_today(now, today)
        .map(|(shown, in_progress)| (shown.event.title.as_str(), in_progress))
        .collect();
    assert_eq!(remaining, [("Running", true), ("Later", false)]);
}

#[test]
fn hosted_meetings_keep_their_instant_and_export_zone_after_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(Some(dir.path().into()));
    let london = Zone::named("Europe/London").unwrap();
    let new_york = Zone::named("America/New_York").unwrap();
    let original = at(2026, 12, 7, 1, 30);
    let instant = london.instant(original);
    let id = store
        .put_in(None, &draft("Review", original), "Max", london)
        .unwrap();

    let mut reopened = Store::open(Some(dir.path().into()));
    let local = at(2026, 12, 6, 20, 30);
    assert!(
        reopened
            .between_in(original.date, original.date, new_york)
            .is_empty()
    );
    let shown = reopened.between_in(local.date, local.date, new_york);
    assert_eq!(shown[0].at.start, local);
    assert_eq!(
        reopened.due_in(instant - 300, new_york)[0].starts_at,
        instant
    );
    assert!(
        reopened
            .export_in(id, new_york)
            .unwrap()
            .contains("DTSTART;TZID=Europe/London:20261207T013000")
    );

    reopened
        .put_in(Some(id), &draft("Renamed", local), "Max", new_york)
        .unwrap();
    assert_eq!(reopened.due_in(instant, new_york)[0].starts_at, instant);
    assert!(
        reopened
            .export_in(id, new_york)
            .unwrap()
            .contains("DTSTART;TZID=Europe/London:20261207T013000")
    );
}

#[test]
fn a_counted_daily_series_reaches_the_current_view_and_respects_exceptions() {
    let mut store = Store::open(None);
    let ics = b"BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:historic\r\nDTSTART:19000101T090000Z\r\nDTEND:19000101T100000Z\r\nRRULE:FREQ=DAILY;BYDAY=MO;COUNT=100000\r\nEXDATE:20261214T090000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    store.import_in(ics, Zone::UTC).unwrap();
    let monday = at(2026, 12, 7, 9, 0).date;
    let dates = || {
        store
            .between_in(monday, monday.add_days(14), Zone::UTC)
            .into_iter()
            .map(|s| s.at.day)
            .collect::<Vec<_>>()
    };
    for _ in 0..2 {
        assert_eq!(dates(), [monday, monday.add_days(14)]);
    }
    assert_eq!(
        store.events[0].recurrence.as_ref().unwrap().count,
        Some(100000)
    );
}

#[test]
fn an_import_over_the_event_limit_reports_that_it_was_truncated() {
    use std::fmt::Write as _;
    let mut ics = String::from("BEGIN:VCALENDAR\r\n");
    for n in 0..=MAX_IMPORT {
        write!(
            ics,
            "BEGIN:VEVENT\r\nUID:{n}\r\nDTSTART:20261207T090000Z\r\nEND:VEVENT\r\n"
        )
        .unwrap();
    }
    ics.push_str("END:VCALENDAR\r\n");
    let mut store = Store::open(None);
    let report = store.import_in(ics.as_bytes(), Zone::UTC).unwrap();
    assert_eq!(report.added, MAX_IMPORT);
    assert!(report.notes[0].contains("Only the first 200 meetings"));
}

#[test]
fn an_export_sent_without_a_host_name_can_be_updated() {
    let mut host = Store::open(None);
    let mut guest = Store::open(None);
    let start = at(2026, 12, 7, 9, 0);
    let id = host.put(None, &draft("Initial", start), "").unwrap();
    let first = host.export(id).unwrap();
    assert!(first.contains("@veil.invalid"));
    let legacy = first
        .lines()
        .filter(|line| !line.starts_with("ORGANIZER"))
        .collect::<Vec<_>>()
        .join("\r\n");
    guest.import(legacy.as_bytes()).unwrap();
    host.put(Some(id), &draft("Updated", start.add_minutes(60)), "Max")
        .unwrap();
    assert_eq!(
        guest
            .import(host.export(id).unwrap().as_bytes())
            .unwrap()
            .updated,
        1
    );
    assert_eq!(guest.events[0].title, "Updated");
}

#[test]
fn a_received_alarm_override_survives_reopen_and_imported_updates() {
    let dir = tempfile::tempdir().unwrap();
    let mut guest = Store::open(Some(dir.path().into()));
    let mut host = Store::open(None);
    let start = at(2026, 12, 7, 9, 0);
    let host_id = host.put(None, &draft("Review", start), "Max").unwrap();
    guest
        .import(host.export(host_id).unwrap().as_bytes())
        .unwrap();
    let id = guest.events[0].id;
    guest.set_received_reminder(id, None).unwrap();
    let mut guest = Store::open(Some(dir.path().into()));
    host.put(
        Some(host_id),
        &draft("Rescheduled", start.add_minutes(60)),
        "Max",
    )
    .unwrap();
    assert_eq!(
        guest
            .import(host.export(host_id).unwrap().as_bytes())
            .unwrap()
            .updated,
        1
    );
    let event = guest.get(id).unwrap();
    assert_eq!(event.title, "Rescheduled");
    assert_eq!(event.reminder_minutes, None);
    guest.set_received_reminder(id, Some(0)).unwrap();
    let starts = zone().instant(start.add_minutes(60));
    assert!(guest.due(starts - 1).is_empty());
    assert_eq!(guest.due(starts)[0].id, id);
}

#[test]
fn received_meetings_keep_their_instant_when_the_system_zone_changes() {
    let dir = tempfile::tempdir().unwrap();
    let london = Zone::named("Europe/London").unwrap();
    let new_york = Zone::named("America/New_York").unwrap();
    let mut store = Store::open_in(Some(dir.path().into()), london);
    let ics = concat!(
        "BEGIN:VCALENDAR\r\n",
        "BEGIN:VEVENT\r\n",
        "UID:single-london\r\n",
        "SUMMARY:Single\r\n",
        "DTSTART;TZID=Europe/London:20261207T150000\r\n",
        "DTEND;TZID=Europe/London:20261207T153000\r\n",
        "BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT5M\r\nEND:VALARM\r\n",
        "END:VEVENT\r\n",
        "BEGIN:VEVENT\r\n",
        "UID:floating-weekly\r\n",
        "SUMMARY:Weekly\r\n",
        "DTSTART:20261005T223000\r\n",
        "DTEND:20261005T230000\r\n",
        "RRULE:FREQ=WEEKLY\r\n",
        "EXDATE:20261019T223000\r\n",
        "END:VEVENT\r\n",
        "BEGIN:VEVENT\r\n",
        "UID:all-day\r\n",
        "SUMMARY:Holiday\r\n",
        "DTSTART;VALUE=DATE:20261208\r\n",
        "DTEND;VALUE=DATE:20261209\r\n",
        "END:VEVENT\r\n",
        "END:VCALENDAR\r\n",
    );
    store.import_in(ics.as_bytes(), london).unwrap();
    let single_instant = london.instant(at(2026, 12, 7, 15, 0));

    let mut reopened = Store::open_in(Some(dir.path().into()), new_york);
    let dec7 = at(2026, 12, 7, 0, 0).date;
    let shown = reopened.between_in(dec7, dec7, new_york);
    assert_eq!(
        shown
            .iter()
            .map(|s| (s.event.title.as_str(), s.at.start))
            .collect::<Vec<_>>(),
        [
            ("Single", at(2026, 12, 7, 10, 0)),
            ("Weekly", at(2026, 12, 7, 17, 30)),
        ]
    );
    assert_eq!(
        reopened.due_in(single_instant - 300, new_york)[0].starts_at,
        single_instant
    );
    // The floating weekly series was anchored in London before rebasing and keeps its clock
    // across London's autumn DST transition while preserving its skipped occurrence.
    let oct_starts: Vec<_> = reopened
        .between_in(
            Date::new(2026, 10, 12).unwrap(),
            Date::new(2026, 11, 2).unwrap(),
            new_york,
        )
        .into_iter()
        .map(|s| s.at.start)
        .collect();
    assert_eq!(
        oct_starts,
        [
            at(2026, 10, 12, 17, 30),
            at(2026, 10, 26, 18, 30),
            at(2026, 11, 2, 17, 30),
        ]
    );
    // Whole-day meetings stay on the same calendar date in every zone.
    let dec8 = Date::new(2026, 12, 8).unwrap();
    let holiday = reopened.between_in(dec8, dec8, new_york);
    assert_eq!(holiday.len(), 1);
    assert_eq!(holiday[0].event.title, "Holiday");
}

#[test]
fn a_counted_daily_series_with_extreme_count_and_interval_never_overflows() {
    let mut store = Store::open(None);
    let ics = b"BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:extreme\r\nDTSTART:19000101T090000Z\r\nDTEND:19000101T093000Z\r\nRRULE:FREQ=DAILY;INTERVAL=1000;BYDAY=MO,TU,WE,TH,FR,SA,SU;COUNT=4294967295\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    store.import_in(ics, Zone::UTC).unwrap();
    let from = Date::new(2026, 1, 1).unwrap();
    let to = Date::new(2029, 12, 31).unwrap();
    assert!(!store.between_in(from, to, Zone::UTC).is_empty());
}

#[test]
fn received_meetings_keep_their_instant_when_the_zone_changes_while_open() {
    let dir = tempfile::tempdir().unwrap();
    let london = Zone::named("Europe/London").unwrap();
    let new_york = Zone::named("America/New_York").unwrap();
    let ics = |uid: &str, start: &str, end: &str| {
        format!(
            concat!(
                "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:{uid}\r\n",
                "DTSTART:{start}\r\nDTEND:{end}\r\n",
                "BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT5M\r\nEND:VALARM\r\n",
                "END:VEVENT\r\nEND:VCALENDAR\r\n",
            ),
            uid = uid,
            start = start,
            end = end,
        )
    };
    let starts = |store: &Store, here| {
        store
            .between_in(
                Date::new(2026, 12, 6).unwrap(),
                Date::new(2026, 12, 9).unwrap(),
                here,
            )
            .into_iter()
            .map(|s| (s.event.title.clone(), s.at.start))
            .collect::<Vec<_>>()
    };
    let mut store = Store::open_in(Some(dir.path().into()), london);
    for (uid, start, end) in [
        ("Afternoon", "20261207T150000Z", "20261207T153000Z"),
        ("After midnight", "20261208T020000Z", "20261208T023000Z"),
    ] {
        store
            .import_in(ics(uid, start, end).as_bytes(), london)
            .unwrap();
    }
    let before = starts(&store, london);
    let late = store
        .between_in(
            Date::new(2026, 12, 8).unwrap(),
            Date::new(2026, 12, 8).unwrap(),
            london,
        )
        .remove(0);
    let (late_id, late_day) = (late.event.id, late.at.day);
    let late_start = london.instant(at(2026, 12, 8, 2, 0));
    assert_eq!(store.due_in(late_start - 60, london).len(), 1);
    store.dismiss(late_id, late_day);

    // The laptop lands in New York with Veil still open.
    let moved = store.follow_zone(new_york);
    assert_eq!(moved.get(&late_id), Some(&-1), "it starts the day before");
    assert_eq!(moved.len(), 1);
    let after = [
        (String::from("Afternoon"), at(2026, 12, 7, 10, 0)),
        (String::from("After midnight"), at(2026, 12, 7, 21, 0)),
    ];
    assert_eq!(starts(&store, new_york), after);
    let afternoon = london.instant(at(2026, 12, 7, 15, 0));
    assert_eq!(
        store.due_in(afternoon - 300, new_york)[0].starts_at,
        afternoon
    );
    assert!(
        store.due_in(late_start - 60, new_york).is_empty(),
        "a dismissed reminder stays dismissed on its new day"
    );
    assert!(store.follow_zone(new_york).is_empty());

    // And back, with nothing saved in between.
    store.follow_zone(london);
    assert_eq!(starts(&store, london), before);

    // An import notices the change itself, and the file holds one zone's times.
    store
        .import_in(
            ics("Later", "20261208T160000Z", "20261208T163000Z").as_bytes(),
            new_york,
        )
        .unwrap();
    let expected: Vec<_> = after
        .into_iter()
        .chain([(String::from("Later"), at(2026, 12, 8, 11, 0))])
        .collect();
    assert_eq!(starts(&store, new_york), expected);
    let reopened = Store::open_in(Some(dir.path().into()), new_york);
    assert_eq!(starts(&reopened, new_york), expected);
}
