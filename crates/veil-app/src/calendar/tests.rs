use super::*;

pub(super) fn at(y: i32, m: u8, d: u8, h: u8, min: u8) -> DateTime {
    DateTime::new(Date::new(y, m, d).unwrap(), h, min, 0).unwrap()
}

pub(super) fn draft(title: &str, start: DateTime) -> Draft {
    Draft {
        title: title.into(),
        start,
        minutes: 30,
        people: vec!["Ada".into(), "Grace".into()],
        notes: "Agenda".into(),
        reminder: Some(15),
    }
}

#[test]
fn a_meeting_is_kept_and_listed_in_its_week() {
    let mut store = Store::open(None);
    let id = store
        .put(None, &draft("Standup", at(2026, 12, 7, 9, 0)), "Max")
        .unwrap();
    let week = store.between(
        Date::new(2026, 12, 7).unwrap(),
        Date::new(2026, 12, 13).unwrap(),
    );
    assert_eq!(week.len(), 1);
    assert_eq!(week[0].event.id, id);
    assert_eq!(week[0].at.end, at(2026, 12, 7, 9, 30));
    assert!(hosting(store.get(id).unwrap()));
    assert_eq!(people(store.get(id).unwrap()), ["Ada", "Grace"]);
    assert_eq!(
        store.get(id).unwrap().organizer.as_ref().unwrap().name,
        "Max"
    );
}

#[test]
fn a_draft_without_a_title_or_length_is_refused() {
    let mut store = Store::open(None);
    let mut bad = draft("  ", at(2026, 12, 7, 9, 0));
    assert!(store.put(None, &bad, "Max").is_err());
    bad.title = "x".into();
    bad.minutes = 0;
    assert!(store.put(None, &bad, "Max").is_err());
    assert_eq!(store.len(), 0);
}

#[test]
fn the_reminder_shows_from_its_time_until_shortly_after_the_start() {
    let mut store = Store::open(None);
    let id = store
        .put(None, &draft("Review", at(2026, 12, 7, 10, 0)), "Max")
        .unwrap();
    assert!(store.due(zone().instant(at(2026, 12, 7, 9, 54))).is_empty());
    let due = store.due(zone().instant(at(2026, 12, 7, 9, 55)));
    assert_eq!(due.len(), 1);
    assert_eq!((due[0].id, due[0].hosting), (id, true));
    assert_eq!(store.due(zone().instant(at(2026, 12, 7, 10, 10))).len(), 1);
    assert!(
        store
            .due(zone().instant(at(2026, 12, 7, 10, 11)))
            .is_empty()
    );
    store.dismiss(id, Date::new(2026, 12, 7).unwrap());
    assert!(store.due(zone().instant(at(2026, 12, 7, 9, 57))).is_empty());
}

#[test]
fn reminders_change_within_a_cached_minute_and_after_an_edit() {
    let mut store = Store::open(None);
    let start = DateTime {
        second: 30,
        ..at(2026, 12, 7, 10, 0)
    };
    let meeting = Draft {
        reminder: Some(0),
        ..draft("Standup", start)
    };
    let id = store.put(None, &meeting, "Max").unwrap();
    let before = at(2026, 12, 7, 10, 0);
    assert!(store.due(zone().instant(before)).is_empty());
    let due = DateTime {
        second: 30,
        ..before
    };
    assert_eq!(store.due(zone().instant(due))[0].title, "Standup");

    let updated = Draft {
        title: "Renamed".into(),
        ..meeting
    };
    store.put(Some(id), &updated, "Max").unwrap();
    assert_eq!(store.due(zone().instant(due))[0].title, "Renamed");
    store.dismiss(id, start.date);
    assert!(store.due(zone().instant(due)).is_empty());
}

#[test]
fn an_exported_meeting_comes_back_as_someone_elses_without_any_invite() {
    let mut host = Store::open(None);
    let id = host
        .put(None, &draft("Planning", at(2026, 12, 8, 14, 30)), "Max")
        .unwrap();
    let ics = host.export(id).unwrap();
    assert!(ics.contains("BEGIN:VEVENT") && ics.contains("SUMMARY:Planning"));
    assert!(
        !ics.contains("veil:"),
        "an exported meeting carries no invite link"
    );

    let mut guest = Store::open(None);
    let report = guest.import(ics.as_bytes()).unwrap();
    assert_eq!((report.added, report.updated), (1, 0));
    let theirs = guest.between(
        Date::new(2026, 12, 8).unwrap(),
        Date::new(2026, 12, 8).unwrap(),
    );
    assert_eq!(theirs.len(), 1);
    let event = theirs[0].event;
    assert!(!hosting(event));
    assert_eq!(event.title, "Planning");
    assert_eq!(event.start, at(2026, 12, 8, 14, 30));
    assert_eq!(event.uid, host.get(id).unwrap().uid);

    // Sent again (the host moved it): updated, not doubled.
    let report = guest.import(ics.as_bytes()).unwrap();
    assert_eq!((report.added, report.updated), (0, 1));
    assert_eq!(guest.len(), 1);

    // The host's own copy is never replaced by an import.
    let report = host.import(ics.as_bytes()).unwrap();
    assert_eq!((report.added, report.skipped), (0, 1));
}

#[test]
fn hostile_files_are_refused_or_cut_to_size() {
    let mut store = Store::open(None);
    assert!(store.import(&vec![b'A'; MAX_ICS + 1]).is_err());
    assert!(store.import(&[0xFF, 0xFE, 0x00]).is_err());
    assert!(store.import(b"not a calendar").is_err());
    let long = "x".repeat(10_000);
    let ics = format!(
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nDTSTART:20261207T090000\r\nDTEND:20261207T100000\r\nSUMMARY:{long}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    );
    let report = store.import(ics.as_bytes()).unwrap();
    assert_eq!(report.added, 1);
    let day = Date::new(2026, 12, 7).unwrap();
    let event = store.between(day, day)[0].event;
    assert!(event.title.chars().count() <= MAX_TITLE);
    // Arbitrary bytes never panic.
    let mut seed = 0x9E37_79B9_u32;
    for _ in 0..200 {
        let bytes: Vec<u8> = (0..512)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let pool = b"BEGIN:VEVENT\r\nDTSTART:2026120T;=:\\,\n ";
                pool[seed as usize % pool.len()]
            })
            .collect();
        let _ = store.import(&bytes);
    }
}

pub(super) fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("veil-cal-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn invite_links_never_stay_in_notes() {
    let mut store = Store::open(None);
    let mut plan = draft("Sync", at(2026, 12, 9, 16, 0));
    plan.notes =
        "Agenda\tveil:~AbC123\nRead https://example.org/docs/veil:calendar or (VEIL://join/x)"
            .into();
    let id = store.put(None, &plan, "Max").unwrap();
    let notes = &store.get(id).unwrap().description;
    assert!(notes.contains("https://example.org/docs/veil:calendar"));
    assert!(
        !notes.contains("AbC123") && !notes.contains("join/x"),
        "{notes}"
    );
    assert_eq!(notes.matches(INVITE_REMOVED).count(), 2);
    assert!(
        !store
            .invitation(id, plan.start.date)
            .unwrap()
            .contains("veil:~")
    );
    // A word that only ends in "veil:" is not a link.
    assert_eq!(without_invites("unveil: the plan"), "unveil: the plan");

    let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:b\r\nDTSTART:20261207T090000\r\nDTEND:20261207T100000\r\nSUMMARY:x\r\nDESCRIPTION:Use\tveil:~secret\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    store.import(ics.as_bytes()).unwrap();
    let day = Date::new(2026, 12, 7).unwrap();
    let imported = store.between(day, day)[0].event;
    assert!(!imported.description.contains("veil:"));
}

#[test]
fn a_long_uid_is_skipped_not_cut_and_a_repeat_still_updates() {
    let mut store = Store::open(None);
    let event = |uid: &str, title: &str| {
        format!(
            "BEGIN:VEVENT\r\nUID:{uid}\r\nORGANIZER:mailto:host@example.org\r\nDTSTART:20261207T090000\r\nDTEND:20261207T100000\r\nSUMMARY:{title}\r\nEND:VEVENT\r\n"
        )
    };
    let long = "u".repeat(MAX_UID);
    let ics = format!(
        "BEGIN:VCALENDAR\r\n{}{}{}END:VCALENDAR\r\n",
        event(&format!("{long}a"), "One"),
        event(&format!("{long}b"), "Two"),
        event(&long, "Three"),
    );
    let report = store.import(ics.as_bytes()).unwrap();
    assert_eq!((report.added, report.skipped), (1, 2));
    assert!(!report.notes.is_empty(), "says why");
    let again = format!(
        "BEGIN:VCALENDAR\r\n{}END:VCALENDAR\r\n",
        event(&long, "Moved")
    );
    let report = store.import(again.as_bytes()).unwrap();
    assert_eq!((report.added, report.updated), (0, 1));
    assert_eq!(store.len(), 1);
}

#[test]
fn a_change_that_cannot_be_saved_is_not_kept() {
    // A file where the folder should be: every save fails.
    let dir = temp_dir("unsaved");
    let blocker = dir.join("not-a-folder");
    std::fs::write(&blocker, b"x").unwrap();
    let mut store = Store::open(None);
    store.dir = Some(blocker);
    assert!(
        store
            .put(None, &draft("Lost", at(2026, 12, 7, 9, 0)), "Max")
            .is_err()
    );
    assert_eq!(store.len(), 0);
    let mut settings = store.settings.clone();
    settings.twelve_hour = true;
    assert!(store.set_settings(settings).is_err());
    assert!(!store.settings.twelve_hour);
    // An in-memory store holds one, then fails to delete it once saving breaks.
    store.dir = None;
    let id = store
        .put(None, &draft("Kept", at(2026, 12, 7, 9, 0)), "Max")
        .unwrap();
    store.dir = Some(dir.join("not-a-folder"));
    assert!(store.remove(id).is_err());
    assert!(store.get(id).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_calendar_too_large_to_load_again_is_not_saved() {
    let dir = temp_dir("full");
    let mut store = Store::open(Some(dir.clone()));
    let notes = "n".repeat(MAX_NOTES);
    store.events = (1..=1100)
        .map(|id| Event {
            id,
            description: notes.clone(),
            ..Event::default()
        })
        .collect();
    let refused = store.put(None, &draft("One more", at(2026, 12, 7, 9, 0)), "Max");
    assert!(refused.unwrap_err().contains("full"));
    assert_eq!(store.len(), 1100);
    assert!(!dir.join(FILE).exists(), "nothing written");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unreadable_file_is_set_aside_beside_earlier_copies() {
    let dir = temp_dir("bad");
    std::fs::write(dir.join(FILE), b"{ not json").unwrap();
    std::fs::write(dir.join(format!("{FILE}.bad")), b"older").unwrap();
    let mut store = Store::open(Some(dir.clone()));
    assert!(
        store
            .problem
            .as_deref()
            .unwrap_or_default()
            .contains(".bad-2")
    );
    assert_eq!(
        std::fs::read(dir.join(format!("{FILE}.bad"))).unwrap(),
        b"older"
    );
    assert_eq!(
        std::fs::read(dir.join(format!("{FILE}.bad-2"))).unwrap(),
        b"{ not json"
    );
    assert!(
        store
            .put(None, &draft("New", at(2026, 12, 7, 9, 0)), "Max")
            .is_ok()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nothing_is_saved_over_a_file_that_could_not_be_set_aside() {
    let mut store = Store::open(None);
    store.blocked = Some(String::from("blocked"));
    assert!(
        store
            .put(None, &draft("x", at(2026, 12, 7, 9, 0)), "Max")
            .is_err()
    );
    assert_eq!(store.len(), 0);
}

#[test]
fn a_deleted_meetings_dismissals_do_not_pass_to_the_next() {
    let mut store = Store::open(None);
    let start = at(2026, 12, 7, 10, 0);
    let id = store.put(None, &draft("First", start), "Max").unwrap();
    store.dismiss(id, start.date);
    store.remove(id).unwrap();
    let again = store.put(None, &draft("Second", start), "Max").unwrap();
    assert_eq!(again, id, "the id is given again");
    assert_eq!(store.due(zone().instant(at(2026, 12, 7, 9, 57))).len(), 1);
}

#[test]
fn an_imported_alarm_days_ahead_only_displays_near_the_meeting() {
    let mut store = Store::open(None);
    let ics = b"BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:offsite\r\nDTSTART:20261210T090000Z\r\nDTEND:20261210T093000Z\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-P1D\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    store.import_in(ics, Zone::UTC).unwrap();
    let start = Zone::UTC.instant(at(2026, 12, 10, 9, 0));
    assert_eq!(store.events[0].reminder_minutes, Some(1440));
    assert!(store.due_in(start - 24 * 60 * 60, Zone::UTC).is_empty());
    assert!(store.due_in(start - 301, Zone::UTC).is_empty());
    assert_eq!(
        store.due_in(start - 300, Zone::UTC)[0].id,
        store.events[0].id
    );
}

#[test]
fn the_invitation_gives_the_occurrence_chosen() {
    let mut store = Store::open(None);
    let ics = b"BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:weekly\r\nDTSTART:20261207T090030\r\nDTEND:20261207T093000\r\nRRULE:FREQ=WEEKLY\r\nSUMMARY:Weekly\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    store.import(ics).unwrap();
    let id = store.events[0].id;
    let text = store
        .invitation(id, Date::new(2026, 12, 14).unwrap())
        .unwrap();
    assert!(text.contains("December 14, 2026, 09:00 – 09:30"), "{text}");
}

#[test]
fn settings_out_of_range_are_put_back_in_range() {
    let settings = Settings {
        work_start: 30,
        work_end: 2,
        time_scale: 7,
        work_days: vec![Weekday::Mon, Weekday::Mon],
        default_reminder: Some(999),
        ..Settings::default()
    }
    .cleaned();
    assert_eq!((settings.work_start, settings.work_end), (23, 24));
    assert_eq!(settings.time_scale, 30);
    assert_eq!(settings.work_days, [Weekday::Mon]);
    // A longer reminder becomes the longest that shows, not none.
    assert_eq!(settings.default_reminder, Some(CAPSULE_LEAD));
}

#[test]
fn people_are_split_trimmed_and_not_repeated() {
    assert_eq!(
        parse_people(" Ada, grace;\nAda ,, Grace\u{7}"),
        ["Ada", "grace"]
    );
}

#[test]
fn the_invitation_names_the_zone_and_how_to_join() {
    let mut store = Store::open(None);
    let id = store
        .put(None, &draft("Sync", at(2026, 12, 9, 16, 0)), "Max")
        .unwrap();
    let text = store
        .invitation(id, Date::new(2026, 12, 9).unwrap())
        .unwrap();
    assert!(text.starts_with("Sync\nWednesday, December 9, 2026, 16:00 – 16:30 ("));
    assert!(text.lines().nth(1).is_some_and(|when| when.contains("UTC")));
    assert!(text.contains("Host: Max") && text.contains("With: Ada, Grace"));
    assert!(text.ends_with(HOW_TO_JOIN));
}

#[test]
fn the_invitation_uses_the_occurrence_on_a_clock_time_repeated_in_autumn() {
    let mut store = Store::open(None);
    let london = Zone::named("Europe/London").unwrap();
    let start = at(2026, 10, 25, 1, 30);
    let id = store
        .put_in(
            None,
            &draft("Before the clocks change", start),
            "Max",
            london,
        )
        .unwrap();
    let on_change = store.invitation_in(id, start.date, london).unwrap();
    assert!(on_change.contains("Europe/London, UTC+01:00"));

    let second = Zone::UTC.instant(start);
    store.events[0].set_instants(second, second + 30 * 60, &|ts| london.offset_at(ts));
    let second_occurrence = store.invitation_in(id, start.date, london).unwrap();
    assert!(second_occurrence.contains("Europe/London, UTC+00:00"));

    let same_meeting = store.invitation_in(id, start.date, Zone::UTC).unwrap();
    assert!(same_meeting.contains("01:30 – 02:00 (UTC+00:00)"));
}

#[test]
fn a_changed_reminder_lead_time_brings_a_dismissed_reminder_back() {
    let mut store = Store::open(None);
    let start = at(2026, 12, 7, 10, 0);
    let meeting = Draft {
        reminder: Some(5),
        ..draft("Review", start)
    };
    let id = store.put(None, &meeting, "Max").unwrap();
    store.dismiss(id, start.date);
    let earlier = zone().instant(at(2026, 12, 7, 9, 55));
    assert!(store.due(earlier).is_empty());

    let same_lead = Draft {
        title: "Review notes".into(),
        ..meeting.clone()
    };
    store.put(Some(id), &same_lead, "Max").unwrap();
    assert!(
        store.due(zone().instant(at(2026, 12, 7, 9, 57))).is_empty(),
        "a title change keeps the dismissal"
    );

    let at_start = Draft {
        reminder: Some(0),
        ..same_lead
    };
    store.put(Some(id), &at_start, "Max").unwrap();
    assert_eq!(store.due(zone().instant(start)).len(), 1);
}

#[test]
fn every_day_a_meeting_covers_has_a_meeting() {
    let mut store = Store::open(None);
    let late = Draft {
        minutes: 180,
        ..draft("Late", at(2026, 12, 7, 23, 0))
    };
    store.put(None, &late, "Max").unwrap();
    let to_midnight = Draft {
        minutes: 120,
        ..draft("Evening", at(2026, 12, 10, 22, 0))
    };
    store.put(None, &to_midnight, "Max").unwrap();
    let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:holiday\r\nDTSTART;VALUE=DATE:20261230\r\nDTEND;VALUE=DATE:20270102\r\nSUMMARY:Away\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    store.import(ics.as_bytes()).unwrap();

    let day = |y, m, d| Date::new(y, m, d).unwrap();
    let mut busy: Vec<_> = store
        .days_with_meetings(day(2026, 12, 1), day(2026, 12, 31), zone())
        .iter()
        .copied()
        .collect();
    busy.sort();
    assert_eq!(
        busy,
        [
            day(2026, 12, 7),
            day(2026, 12, 8),
            day(2026, 12, 10),
            day(2026, 12, 30),
            day(2026, 12, 31)
        ],
        "past midnight marks the next day, to midnight does not, and the range clips"
    );
    assert!(
        store
            .days_with_meetings(day(2027, 1, 1), day(2027, 1, 31), zone())
            .contains(&day(2027, 1, 1))
    );
    assert!(
        !store
            .days_with_meetings(day(2027, 1, 1), day(2027, 1, 31), zone())
            .contains(&day(2027, 1, 2)),
        "an all-day meeting ends at the start of the day after its last"
    );
}

#[test]
fn the_mini_month_refreshes_for_local_edits_and_removals() {
    let mut store = Store::open(None);
    let here = zone();
    let start = at(2026, 12, 7, 9, 0);
    let next = start.add_days(1);
    let (from, to) = (start.date, next.date);
    assert!(store.days_with_meetings(from, to, here).is_empty());

    let mut meeting = draft("Review", start);
    let id = store.put(None, &meeting, "Max").unwrap();
    assert_eq!(
        store.days_with_meetings(from, to, here),
        &HashSet::from([from])
    );

    meeting.start = next;
    store.put(Some(id), &meeting, "Max").unwrap();
    assert_eq!(
        store.days_with_meetings(from, to, here),
        &HashSet::from([to])
    );

    store.remove(id).unwrap();
    assert!(store.days_with_meetings(from, to, here).is_empty());
}

#[test]
fn the_mini_month_refreshes_for_a_new_zone() {
    let mut store = Store::open(None);
    let london = Zone::named("Europe/London").unwrap();
    let ics = b"BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:weekly\r\nDTSTART;TZID=America/New_York:20260302T193000\r\nDTEND;TZID=America/New_York:20260302T200000\r\nRRULE:FREQ=WEEKLY\r\nSUMMARY:Review\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    store.import_in(ics, london).unwrap();

    // London and UTC agreed when the series began. On this date the occurrence is
    // Monday 23:30–00:00 in UTC and Tuesday 00:30–01:00 in London.
    let monday = at(2026, 3, 30, 0, 0).date;
    let tuesday = monday.add_days(1);
    assert_eq!(
        store.days_with_meetings(monday, tuesday, london),
        &HashSet::from([tuesday])
    );
    assert_eq!(
        store.days_with_meetings(monday, tuesday, Zone::UTC),
        &HashSet::from([monday])
    );
}

#[test]
fn the_last_day_of_a_meeting_ending_at_midnight_is_the_day_before() {
    assert_eq!(
        last_day(at(2026, 12, 7, 0, 0), at(2026, 12, 9, 0, 0)),
        Date::new(2026, 12, 8).unwrap()
    );
    assert_eq!(
        last_day(at(2026, 12, 7, 23, 0), at(2026, 12, 8, 2, 0)),
        Date::new(2026, 12, 8).unwrap()
    );
    assert_eq!(
        last_day(at(2026, 12, 7, 0, 0), at(2026, 12, 7, 0, 0)),
        Date::new(2026, 12, 7).unwrap(),
        "an empty meeting at midnight is on its own day"
    );
}
