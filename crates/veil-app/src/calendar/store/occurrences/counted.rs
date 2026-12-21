//! Find the end date of counted fifth-weekday rules without walking from DTSTART for
//! each view range. MailCraft can jump to the query window once the rule has an end date.

use super::*;

/// A Gregorian calendar repeats every 400 years. Stepping by the rule's interval
/// visits at most one cycle of fifth-weekday patterns, even for an ancient DTSTART.
pub(super) fn fifth_weekday_end(rule: &Recurrence, first: Date) -> Option<Date> {
    const CYCLE_MONTHS: i32 = 400 * 12;
    let last_index = i64::from(rule.count?.checked_sub(1)?);
    let step =
        (rule.interval.clamp(1, 1000) as i32) * if rule.freq == Freq::Yearly { 12 } else { 1 };
    let first = Date::new(first.year, first.month, first.day)?;
    let first_month = first.year * 12 + i32::from(first.month) - 1;
    let last_month = 9999 * 12 + 11;
    let cycle_periods = (1..=CYCLE_MONTHS).find(|p| (p * step) % CYCLE_MONTHS == 0)?;
    let default_days = [first.weekday()];
    let weekdays = if rule.by_day.is_empty() {
        &default_days
    } else {
        rule.by_day.as_slice()
    };

    // Count every matching day, even excluded occurrences. By construction the only
    // days before DTSTART are in period zero; they are skipped only in the first cycle.
    let mut hits = Vec::new();
    let mut index = last_index;
    'cycle: for period in 0..cycle_periods {
        let month = (first_month + period * step).rem_euclid(CYCLE_MONTHS);
        let month = Date {
            year: 2000 + month / 12,
            month: (month % 12 + 1) as u8,
            day: 1,
        };
        let weekday = month.weekday().index();
        for day in 29..=month.end_of_month().day {
            if weekdays
                .iter()
                .any(|d| d.index() == (weekday + day - 29) % 7)
            {
                hits.push((period, day));
                if period == 0 && day < first.day {
                    index += 1;
                }
                if hits.len() as i64 > index {
                    break 'cycle;
                }
            }
        }
    }
    if hits.is_empty() {
        return None;
    }

    let cycles = index / hits.len() as i64;
    let (period, day) = hits[(index % hits.len() as i64) as usize];
    let last = i64::from(first_month)
        + (cycles * i64::from(cycle_periods) + i64::from(period)) * i64::from(step);
    let end = if last <= i64::from(last_month) {
        Date {
            year: (last / 12) as i32,
            month: (last % 12 + 1) as u8,
            day,
        }
    } else {
        // Stop at the final real interval: MailCraft clamps dates beyond year 9999.
        let last_period = (last_month - first_month) / step;
        first
            .start_of_month()
            .add_months(last_period * step)
            .end_of_month()
    };
    Some(rule.until.map_or(end, |until| until.min(end)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use mailcraft_time::Weekday;

    #[test]
    fn count_end_matches_mailcraft_for_monthly_and_yearly_rules() {
        let first = Date::new(2000, 1, 30).unwrap();
        let to = Date::new(2200, 1, 1).unwrap();
        for freq in [Freq::Monthly, Freq::Yearly] {
            for interval in [1, 2, 7, 12] {
                for by_day in [vec![], vec![Weekday::Sat, Weekday::Sun, Weekday::Sat]] {
                    let rule = Recurrence {
                        freq,
                        interval,
                        by_day,
                        nth: Some(5),
                        count: Some(8),
                        until: None,
                    };
                    let Some(until) = fifth_weekday_end(&rule, first) else {
                        assert!(rule.dates(first, first, to, &[]).is_empty());
                        continue;
                    };
                    let dates = rule.dates(first, first, to, &[]);
                    let excluded = dates.first().copied().into_iter().collect::<Vec<_>>();
                    let bounded = Recurrence {
                        count: None,
                        until: Some(until),
                        ..rule.clone()
                    };
                    assert_eq!(
                        bounded.dates(first, first, to, &excluded),
                        rule.dates(first, first, to, &excluded),
                        "{rule:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn an_ancient_monthly_series_still_reaches_a_late_view() {
        let first = Date::new(1, 1, 1).unwrap();
        let focus = Date::new(2026, 1, 30).unwrap();
        let rule = Recurrence {
            freq: Freq::Monthly,
            by_day: vec![Weekday::Fri],
            nth: Some(5),
            count: Some(15_000),
            ..Recurrence::every(Freq::Monthly)
        };
        let end = fifth_weekday_end(&rule, first).unwrap();
        assert!(end > focus);
        let mut store = Store::open(None);
        store.events.push(Event {
            id: 1,
            start: DateTime::at_midnight(first),
            end: DateTime::at_midnight(first).add_minutes(30),
            recurrence: Some(rule),
            ..Event::default()
        });
        assert_eq!(store.between_in(focus, focus, Zone::UTC).len(), 1);
        assert!(
            store
                .between_in(end.add_days(1), end.add_days(2), Zone::UTC)
                .is_empty()
        );
        assert_eq!(store.occurrence_cache.count_ends.borrow().len(), 1);
    }
}
