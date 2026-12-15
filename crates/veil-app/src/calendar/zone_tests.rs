//! Meetings keep their instant when the zone changes: between runs, while open, and into
//! the system zone that has no name.

use super::tests::{at, draft};
use super::*;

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

#[test]
fn received_meetings_rebase_into_a_system_zone_without_a_name() {
    let london = Zone::named("Europe/London").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open_in(Some(dir.path().into()), london);
    store
        .import_in(
            concat!(
                "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nSUMMARY:A\r\n",
                "DTSTART:20261207T150000Z\r\nDTEND:20261207T153000Z\r\n",
                "END:VEVENT\r\nEND:VCALENDAR\r\n",
            )
            .as_bytes(),
            london,
        )
        .unwrap();
    let start = london.instant(at(2026, 12, 7, 15, 0));

    // The system stops naming its zone: the meeting is rewritten by that zone's clock.
    store.follow_zone(Zone::LOCAL);
    assert_eq!(store.stored_zone, "");
    let local = Zone::LOCAL.wall(start);
    let shown = store.between_in(local.date, local.date, Zone::LOCAL);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].at.start, local);
    assert!(store.follow_zone(Zone::LOCAL).is_empty());
}

#[test]
fn rejected_imports_leave_the_calendar_in_its_original_zone() {
    let mut store = Store::open_in(None, Zone::UTC);
    let other = Zone::named("America/New_York").unwrap();
    for bytes in [b"\xff".as_slice(), b"BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n"] {
        assert!(store.import_in(bytes, other).is_err());
        assert_eq!(store.stored_zone, Zone::UTC.id());
    }
}

#[test]
fn skipped_meetings_do_not_rebase_the_calendar() {
    let mut store = Store::open_in(None, Zone::UTC);
    let other = Zone::named("America/New_York").unwrap();
    let meeting = |uid: &str, host: &str| {
        format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:{uid}\r\nORGANIZER:mailto:{host}@example.org\r\n\
             DTSTART:20261207T020000Z\r\nDTEND:20261207T023000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    };
    store
        .import_in(meeting("review", "alice").as_bytes(), Zone::UTC)
        .unwrap();
    let original = store.events.clone();
    for file in [
        meeting("review", "bob"),
        meeting(&"x".repeat(MAX_UID + 1), "alice"),
    ] {
        let report = store.import_in(file.as_bytes(), other).unwrap();
        assert_eq!((report.added, report.updated, report.skipped), (0, 0, 1));
        assert_eq!(store.stored_zone, Zone::UTC.id());
        assert_eq!(store.events, original);
    }
}

#[test]
fn an_unknown_saved_zone_keeps_wall_times_then_tracks_known_zones() {
    let mut store = Store::open_in(None, Zone::UTC);
    let start = at(2026, 12, 7, 2, 0);
    store.events.push(Event {
        imported: "ics".into(),
        start,
        end: start.add_minutes(30),
        ..Event::default()
    });
    store.stored_zone = "Unknown/Zone".into();
    assert!(store.follow_zone(Zone::UTC).is_empty());
    assert_eq!(store.stored_zone, Zone::UTC.id());
    assert_eq!(store.events[0].start, start);
    let other = Zone::named("America/New_York").unwrap();
    store.follow_zone(other);
    assert_eq!(store.events[0].start, other.wall(Zone::UTC.instant(start)));
}
