use super::{
    blocks::{next_start, pack_columns},
    files::file_name,
    grid::clickable_span,
    header::{next_half_hour, range_title},
    *,
};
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
