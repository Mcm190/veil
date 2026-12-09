use super::{
    blocks::{all_day_band, band_rows, band_times, next_start, pack_columns, span_on, when},
    files::file_name,
    grid::clickable_span,
    header::{next_half_hour, range_title},
    side::week_number,
    *,
};
use crate::calendar::Shown;
use mailcraft_model::{Event, Occurrence};
use mailcraft_time::{DateTime, Weekday};

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::new(y, m, day).unwrap()
}

#[test]
fn titles_name_the_days_in_view_as_mailcraft_does() {
    assert_eq!(
        range_title(d(2026, 12, 7), d(2026, 12, 11)),
        "December 7 – 11, 2026"
    );
    assert_eq!(
        range_title(d(2026, 11, 30), d(2026, 12, 4)),
        "November 30 – December 4, 2026"
    );
    assert_eq!(
        range_title(d(2026, 12, 28), d(2027, 1, 3)),
        "December 28, 2026 – January 3, 2027"
    );
    assert_eq!(
        range_title(d(2026, 12, 7), d(2026, 12, 7)),
        "Monday, December 7, 2026"
    );
}

#[test]
fn the_work_week_is_the_working_days_and_never_empty() {
    let mut settings = Settings::default();
    let days = days_in_view(d(2026, 12, 9), Days::WorkWeek, &settings);
    assert_eq!(days, (7..=11).map(|n| d(2026, 12, n)).collect::<Vec<_>>());
    settings.week_start = Weekday::Sun;
    assert_eq!(
        days_in_view(d(2026, 12, 9), Days::Week, &settings)[0],
        d(2026, 12, 6)
    );
    settings.work_days.clear();
    assert_eq!(
        days_in_view(d(2026, 12, 9), Days::WorkWeek, &settings).len(),
        5
    );
}

#[test]
fn overlapping_meetings_stand_side_by_side() {
    assert_eq!(
        pack_columns(&[(540, 600), (570, 630), (600, 660), (700, 720)]),
        [(0, 2), (1, 2), (0, 2), (0, 1)]
    );
}

#[test]
fn a_short_meeting_stops_at_the_next_block_it_shares_width_with() {
    // 09:00–09:15 then 09:15–10:00, one lane: the first stops at the second.
    let spans = [(540, 555), (555, 600)];
    let packed = pack_columns(&spans);
    assert_eq!(
        next_start(&spans, &packed, (555, packed[0].0, packed[0].1)),
        Some(555)
    );
    // Side by side, a block in the other half does not stop it.
    let spans = [(540, 600), (540, 555), (600, 660)];
    let packed = pack_columns(&spans);
    assert_ne!(packed[0].0, packed[1].0);
    let (column, columns) = packed[1];
    assert_eq!(
        next_start(&spans, &packed, (555, column, columns)),
        Some(600)
    );
    assert_eq!(
        next_start(&spans[..2], &packed[..2], (555, column, columns)),
        None
    );
}

#[test]
fn short_meetings_have_click_targets_beside_adjacent_meetings() {
    let hour_h = 24.0;
    for end in [540, 541] {
        let short = clickable_span((540, end), hour_h);
        let adjacent = clickable_span((541, 570), hour_h);
        assert_eq!(pack_columns(&[short, adjacent]), [(0, 2), (1, 2)]);
        assert!((short.1 - short.0) as f32 * hour_h / 60.0 - 2.0 >= 6.0);
    }
    let late = clickable_span((1439, 1439), hour_h);
    assert_eq!(late, (1439, DAY_MINUTES));
}

#[test]
fn choosing_a_day_the_view_leaves_out_shows_that_day() {
    let settings = Settings::default();
    let mut view = View {
        days: Days::WorkWeek,
        ..View::default()
    };
    go_to(&mut view, d(2026, 12, 9), &settings);
    assert!(
        view.days == Days::WorkWeek,
        "a weekday stays in the work week"
    );
    go_to(&mut view, d(2026, 12, 13), &settings);
    assert!(view.days == Days::Day && view.date == d(2026, 12, 13));
}

#[test]
fn a_work_week_preference_keeps_the_current_week() {
    let settings = Settings {
        week_start: Weekday::Sun,
        work_week_only: true,
        ..Settings::default()
    };
    let sunday = d(2026, 12, 6);
    let mut view = View {
        date: sunday,
        days: Days::Week,
        ..View::default()
    };
    view.apply_week_preference(&settings);
    assert_eq!(view.days, Days::WorkWeek);
    assert_eq!(view.date, sunday.add_days(1));
    let wednesday = d(2026, 12, 9);
    let mut weekday = View {
        date: wednesday,
        days: Days::Week,
        ..View::default()
    };
    weekday.apply_week_preference(&settings);
    assert_eq!((weekday.days, weekday.date), (Days::WorkWeek, wednesday));

    weekday.apply_week_preference(&Settings {
        work_week_only: false,
        ..settings.clone()
    });
    assert_eq!((weekday.days, weekday.date), (Days::Week, wednesday));

    let mut day = View {
        date: sunday,
        days: Days::Day,
        ..View::default()
    };
    day.apply_week_preference(&settings);
    assert_eq!((day.days, day.date), (Days::Day, sunday));

    go_to(&mut view, sunday, &settings);
    assert_eq!(view.days, Days::Day);
}

#[test]
fn a_file_name_keeps_only_safe_characters() {
    assert_eq!(
        file_name("Q4 review: plan/../x"),
        "Q4 review_ plan____x.ics"
    );
    assert_eq!(file_name("..."), "Meeting.ics");
    for title in ["con", "NUL", "Aux", "COM9", "Lpt2", "LPT²"] {
        assert_eq!(file_name(title), "Meeting.ics");
    }
    assert_eq!(file_name("COM10"), "COM10.ics");
}

#[test]
fn a_new_meeting_starts_at_the_next_half_hour() {
    let at = |h, m| DateTime::new(d(2026, 12, 7), h, m, 0).unwrap();
    assert_eq!(next_half_hour(at(9, 10)), at(9, 30));
    assert_eq!(next_half_hour(at(9, 30)), at(10, 0));
    assert_eq!(next_half_hour(at(23, 45)).date, d(2026, 12, 8));
}

fn at(day: u8, h: u8, m: u8) -> DateTime {
    DateTime::new(d(2026, 12, day), h, m, 0).unwrap()
}

fn event(all_day: bool) -> Event {
    Event {
        all_day,
        ..Event::default()
    }
}

fn shown(event: &Event, start: DateTime, end: DateTime) -> Shown<'_> {
    Shown {
        event,
        at: Occurrence {
            event: event.id,
            start,
            end,
            day: start.date,
        },
    }
}

#[test]
fn a_meeting_is_clipped_to_each_day_it_touches() {
    let timed = event(false);
    let today = d(2026, 12, 7);
    let span = |start, end| span_on(&shown(&timed, start, end), today);
    assert_eq!(
        span(at(6, 22, 0), at(7, 2, 0)),
        Some((0, 120)),
        "from yesterday"
    );
    assert_eq!(
        span(at(7, 23, 0), at(8, 1, 0)),
        Some((1380, DAY_MINUTES)),
        "into tomorrow"
    );
    assert_eq!(
        span(at(6, 9, 0), at(9, 9, 0)),
        Some((0, DAY_MINUTES)),
        "the middle day"
    );
    assert_eq!(span(at(7, 9, 0), at(7, 9, 30)), Some((540, 570)));
    assert_eq!(span(at(6, 22, 0), at(7, 0, 0)), None, "ends at midnight");
    assert_eq!(
        span(at(6, 23, 59), at(6, 23, 59)),
        None,
        "empty, the day before"
    );
    assert_eq!(
        span(at(7, 0, 0), at(7, 0, 0)),
        Some((0, 0)),
        "empty, at midnight"
    );
    assert_eq!(span(at(8, 0, 0), at(8, 1, 0)), None, "tomorrow");
}

#[test]
fn all_day_and_day_long_meetings_go_in_the_band() {
    let timed = event(false);
    let all_day = event(true);
    assert!(all_day_band(&shown(&all_day, at(7, 0, 0), at(8, 0, 0))));
    assert!(all_day_band(&shown(&timed, at(7, 9, 0), at(8, 9, 0))));
    assert!(!all_day_band(&shown(&timed, at(7, 9, 0), at(8, 8, 59))));
    assert!(!all_day_band(&shown(&timed, at(7, 23, 0), at(8, 1, 0))));
}

#[test]
fn band_rows_keep_meetings_on_the_same_days_apart() {
    // A week-long meeting, then shorter ones fitted around each other below it.
    assert_eq!(
        band_rows(&[(0, 6), (0, 0), (1, 2), (2, 4), (5, 5)]),
        [0, 1, 1, 2, 1]
    );
    assert_eq!(band_rows(&[]), Vec::<usize>::new());
}

#[test]
fn timed_band_blocks_label_both_dates_and_times() {
    let start = at(31, 23, 30);
    let end = start.add_minutes(DAY_MINUTES + 180);
    assert_eq!(
        band_times(start, end, false),
        ["23:30 · Dec 31", "02:30 · Jan 2"]
    );
    assert_eq!(
        band_times(start, end, true),
        ["11:30 PM · Dec 31", "2:30 AM · Jan 2"]
    );
}

#[test]
fn a_meetings_times_name_the_end_day_when_it_is_another() {
    assert_eq!(
        when(at(7, 9, 0), at(7, 10, 0), false, false),
        "Monday, December 7, 2026, 09:00 – 10:00"
    );
    assert_eq!(
        when(at(7, 23, 30), at(8, 2, 30), false, true),
        "Monday, December 7, 2026, 11:30 PM – Tuesday, December 8, 2026, 2:30 AM"
    );
    assert_eq!(
        when(at(7, 0, 0), at(8, 0, 0), true, false),
        "Monday, December 7, 2026, all day"
    );
    assert_eq!(
        when(at(7, 0, 0), at(9, 0, 0), true, false),
        "December 7 – 8, 2026, all day"
    );
}

#[test]
fn week_numbers_match_the_iso_week_whatever_the_first_day() {
    // ISO week 49 of 2026 runs Monday, November 30 to Sunday, December 6.
    assert_eq!(week_number(d(2026, 11, 30)), 49, "Monday start");
    assert_eq!(week_number(d(2026, 11, 29)), 49, "Sunday start");
    assert_eq!(week_number(d(2026, 11, 28)), 49, "Saturday start");
    assert_eq!(week_number(d(2026, 12, 4)), 50, "Friday start");
    assert_eq!(week_number(d(2026, 12, 28)), 53, "2026 has 53 weeks");
    assert_eq!(week_number(d(2027, 1, 3)), 1, "Sunday start, the new year");
}

#[test]
fn a_free_calendar_slot_can_be_opened_with_the_keyboard() {
    let ctx = egui::Context::default();
    let day = d(2026, 12, 7);
    let settings = Settings::default();
    let mut view = View::default();
    let mut selection = None;
    let mut frame = |key: Vec<egui::Key>| {
        let events = key
            .into_iter()
            .map(|key| egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
            .collect();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(640.0, 480.0))),
                events,
                ..Default::default()
            },
            |ui| {
                selection = grid::show(&mut view, &settings, ui, &[day], &[]).or(selection.take());
            },
        );
        output.textures_delta.clear();
    };
    frame(Vec::new());
    frame(vec![egui::Key::Tab]);
    frame(vec![egui::Key::Enter]);
    assert!(matches!(selection, Some(grid::Selection::Slot(start)) if start.date == day));
}
