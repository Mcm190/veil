//! Calendar persistence and meeting edits.

use super::{
    CalendarFile, Draft, FILE, FILE_FORMAT_VERSION, MAX_EVENTS, MAX_FILE, MAX_IMPORTED_MINUTES,
    MAX_MINUTES, MAX_PEOPLE, MAX_REMINDER, MAX_TITLE, REMINDERS, Settings, Shown, Store,
    clean_line, clean_notes, hosting, last_day,
    sharing::{hosted_zone, occurrence_instants},
    zone,
};
use crate::json_file::LoadError;
use mailcraft_model::{Address, Attendee, Event, Freq, Id, Occurrence, Recurrence, zoned};
use mailcraft_time::{Date, DateTime, Timestamp, Zone};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct MeetingDaysCache {
    range: Option<(Date, Date, Zone)>,
    days: HashSet<Date>,
}

type Range = (Date, Date, Zone);
type CachedOccurrences = Vec<(usize, Occurrence)>;

#[derive(Default)]
pub(super) struct OccurrenceCache(RefCell<VecDeque<(Range, CachedOccurrences)>>);

enum SaveError {
    Failed(String),
    Changed(Option<Vec<u8>>),
}

impl From<String> for SaveError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

impl Store {
    /// Loads `calendar.json` from `dir`; `None` keeps everything in memory (tests, no folder).
    pub fn open(dir: Option<PathBuf>) -> Self {
        Self::open_in(dir, zone())
    }

    pub(super) fn open_in(dir: Option<PathBuf>, here: Zone) -> Self {
        let mut store = Self {
            blocked: None,
            revision: None,
            dir,
            stored_zone: if here.is_local() {
                String::new()
            } else {
                here.id()
            },
            settings: Settings::default(),
            events: Vec::new(),
            received_reminders: Default::default(),
            problem: None,
            dismissed: HashSet::new(),
            due_cache: None,
            meeting_days_cache: MeetingDaysCache::default(),
            occurrence_cache: OccurrenceCache::default(),
        };
        let Some(dir) = store.dir.clone() else {
            return store;
        };
        // Atomic publication lets readers see a whole file without claiming the writer lock.
        let (mut loaded, mut revision) = read_snapshot(&dir);
        let _recovery_lock = if let Err(LoadError::Invalid(why)) = &loaded {
            let lock = match lock_calendar(&dir) {
                Ok(lock) => lock,
                Err(locked) => {
                    store.block(format!(
                        "Your saved calendar could not be read ({why}) and recovery could not acquire the lock ({locked}). {FILE} was left in place. Restart Veil to retry recovery."
                    ));
                    return store;
                }
            };
            // A writer may have replaced the file between the first read and taking the lock.
            (loaded, revision) = read_snapshot(&dir);
            Some(lock)
        } else {
            None
        };
        match loaded {
            Ok(CalendarLoad::UnsupportedVersion(version)) => store.block(format!(
                "This version of Veil cannot open calendar format {version}. {FILE} was left in place."
            )),
            Ok(CalendarLoad::File(file)) if file.events.len() > MAX_EVENTS => store.block(format!(
                "Your saved calendar holds more than {MAX_EVENTS} meetings. Reduce the count in {FILE} or move the file before restarting Veil."
            )),
            Ok(CalendarLoad::File(file)) => {
                store.load_snapshot_in(file, revision, here);
            }
            Ok(CalendarLoad::Missing) => {}
            Err(LoadError::Io(why)) => store.block(format!(
                "Your saved calendar could not be read ({why}). {FILE} was left in place. Restart Veil to try again."
            )),
            Err(LoadError::Invalid(why)) => {
                crate::log::note(&format!("calendar: {FILE} did not load: {why}"));
                match set_aside(&dir, |path| fs::remove_file(path)) {
                    Ok(kept) => {
                        // A hard-linked backup may exist even if unlinking the source failed.
                        // Only let this store replace the exact bytes it preserved.
                        if dir.join(FILE).exists() {
                            store.revision = revision;
                        }
                        store.problem = Some(format!(
                            "Your saved calendar could not be read ({why}). It was kept as {kept} in Veil's folder."
                        ));
                    }
                    Err(moved) => store.block(format!(
                        "Your saved calendar could not be read ({why}) or set aside ({moved}). Move {FILE} out of Veil's folder, then restart Veil."
                    )),
                }
            }
        }
        store
    }

    fn load_snapshot_in(&mut self, file: CalendarFile, revision: Option<[u8; 32]>, here: Zone) {
        self.revision = revision;
        self.settings = file.settings.cleaned();
        self.stored_zone = file.zone;
        self.events = file.events;
        self.follow_zone(here);
        self.events = std::mem::take(&mut self.events)
            .into_iter()
            .map(|e| clean_event(e, here))
            .collect();
        self.received_reminders = file
            .received_reminders
            .into_iter()
            .filter(|id| self.events.iter().any(|e| e.id == *id && !hosting(e)))
            .collect();
        self.dismissed.clear();
        self.invalidate_caches();
    }

    /// Rewrites received meetings by the clock of `here` when the system zone is no longer the
    /// one they are written in, so each stays at the same instant. Returns how many days each
    /// meeting's occurrences moved by, for whoever holds a meeting by its day. Nothing is saved:
    /// the file names its own zone, and the next change writes both.
    pub fn follow_zone(&mut self, here: Zone) -> HashMap<Id, i64> {
        let mut moved = HashMap::new();
        if here.is_local() || self.stored_zone == here.id() {
            return moved;
        }
        if !self.stored_zone.is_empty() {
            // A zone this version does not know is left for one that does.
            let Some(from) = Zone::named(&self.stored_zone).filter(|z| !z.is_local()) else {
                return moved;
            };
            for event in &mut self.events {
                let days = rebase_received(event, from, here);
                if days != 0 {
                    moved.insert(event.id, days);
                }
            }
            self.dismissed = std::mem::take(&mut self.dismissed)
                .into_iter()
                .map(|(id, day)| (id, day.add_days(moved.get(&id).copied().unwrap_or(0))))
                .collect();
        }
        self.stored_zone = here.id();
        self.invalidate_caches();
        moved
    }

    fn block(&mut self, problem: String) {
        crate::log::note(&format!("calendar: {problem}"));
        self.problem = Some(problem.clone());
        self.blocked = Some(problem);
    }

    /// Writes the calendar. Refused while an unreadable file could not be set aside, and when
    /// the file would be too large to load again.
    fn save(&mut self) -> Result<(), SaveError> {
        if let Some(blocked) = &self.blocked {
            return Err(blocked.clone().into());
        }
        let Some(dir) = &self.dir else {
            return Ok(());
        };
        let text = serde_json::to_string_pretty(&self.snapshot()).map_err(|e| e.to_string())?;
        if text.len() as u64 > MAX_FILE {
            return Err(String::from(
                "Your calendar is full. Delete old meetings or shorten long notes, then try again.",
            )
            .into());
        }
        fs::create_dir_all(dir)
            .map_err(|why| format!("Your calendar could not be saved: {why}"))?;
        let _lock = lock_calendar(dir)
            .map_err(|why| format!("Your calendar could not be locked: {why}"))?;
        let current = read_bytes(dir)
            .map_err(|why| format!("Your saved calendar could not be checked: {why}"))?;
        if current.as_deref().map(hash) != self.revision {
            return Err(SaveError::Changed(current));
        }
        match crate::json_file::write_bytes(dir, FILE, text.as_bytes()) {
            Ok(()) => {
                self.revision = Some(hash(text.as_bytes()));
                self.problem = None;
                Ok(())
            }
            Err(why) => {
                crate::log::note(&format!("calendar: saving failed: {why}"));
                Err(format!("Your calendar could not be saved: {why}").into())
            }
        }
    }

    /// Makes `change`, then saves. On failure restore the saved snapshot or reload a newer one.
    fn commit<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> Result<T, String> {
        let before = self.snapshot();
        let out = change(self);
        self.finish_change(before)?;
        Ok(out)
    }

    pub(super) fn snapshot(&self) -> CalendarFile {
        CalendarFile {
            format_version: FILE_FORMAT_VERSION,
            zone: self.stored_zone.clone(),
            settings: self.settings.clone(),
            events: self.events.clone(),
            received_reminders: self.received_reminders.clone(),
        }
    }

    pub(super) fn finish_change(&mut self, before: CalendarFile) -> Result<(), String> {
        let problem = match self.save() {
            Ok(()) => {
                self.invalidate_caches();
                return Ok(());
            }
            Err(SaveError::Failed(message)) => message,
            Err(SaveError::Changed(bytes)) => {
                let file = match decode_calendar(bytes.as_deref()) {
                    Ok(CalendarLoad::Missing) => Some(CalendarFile::default()),
                    Ok(CalendarLoad::File(file)) if file.events.len() <= MAX_EVENTS => Some(file),
                    _ => None,
                };
                if let Some(file) = file {
                    self.load_snapshot_in(file, bytes.as_deref().map(hash), zone());
                    let message = String::from(
                        "Your calendar changed in another Veil instance. Veil reloaded it. Review the latest calendar before retrying this change.",
                    );
                    self.problem = Some(message.clone());
                    return Err(message);
                }
                String::from(
                    "Your saved calendar changed and could not be reloaded. Restart Veil to check it before saving.",
                )
            }
        };
        self.stored_zone = before.zone;
        self.events = before.events;
        self.settings = before.settings;
        self.received_reminders = before.received_reminders;
        Err(problem)
    }

    pub(super) fn invalidate_caches(&mut self) {
        self.due_cache = None;
        self.meeting_days_cache.range = None;
        self.occurrence_cache.0.get_mut().clear();
    }

    pub fn set_settings(&mut self, settings: Settings) -> Result<(), String> {
        self.commit(|store| store.settings = settings.cleaned())
    }

    pub fn get(&self, id: Id) -> Option<&Event> {
        self.events.iter().find(|e| e.id == id)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub(super) fn next_id(&self) -> Id {
        let max = self.events.iter().map(|e| e.id).max().unwrap_or(0);
        max.checked_add(1)
            .unwrap_or_else(|| (1..).find(|&id| self.get(id).is_none()).unwrap_or_default())
    }

    /// Keeps a new meeting you host, or replaces meeting `id` with the draft. Returns its id.
    pub fn put(&mut self, id: Option<Id>, draft: &Draft, host: &str) -> Result<Id, String> {
        self.put_in(id, draft, host, zone())
    }

    pub(super) fn put_in(
        &mut self,
        id: Option<Id>,
        draft: &Draft,
        host: &str,
        here: Zone,
    ) -> Result<Id, String> {
        self.follow_zone(here);
        let existing = id
            .map(|id| {
                self.get(id)
                    .ok_or_else(|| String::from("That meeting is no longer in your calendar."))
            })
            .transpose()?;
        if existing.is_none_or(hosting) {
            if let Some(problem) = draft.problem() {
                return Err(problem.to_owned());
            }
        } else if draft.title.trim().is_empty() {
            return Err(String::from("Give the meeting a title."));
        }
        if existing.is_none() && self.events.len() >= MAX_EVENTS {
            return Err(format!(
                "Your calendar holds {MAX_EVENTS} meetings. Delete some to add another."
            ));
        }
        let mut event = existing.cloned().unwrap_or_else(|| Event {
            id: self.next_id(),
            uid: new_uid(),
            ..Event::default()
        });
        event.title = draft.title.clone();
        event.description = draft.notes.clone();
        event.reminder_minutes = draft.reminder;
        if hosting(&event) {
            let prior_times = existing.and_then(|e| {
                let original = hosted_zone(e)?;
                Some(e.instants(&|ts| original.offset_at(ts)))
            });
            let (start, end) = prior_times
                .filter(|&(start, end)| {
                    here.wall(start) == draft.start && (end - start) / 60 == draft.minutes
                })
                .unwrap_or_else(|| {
                    let start = here.instant(draft.start);
                    (start, start + draft.minutes * 60)
                });
            let original = hosted_zone(&event).unwrap_or(if here.id().is_empty() {
                Zone::UTC
            } else {
                here
            });
            event.start_zone = original.id().to_owned();
            event.set_instants(start, end, &|ts| original.offset_at(ts));
            event.reminder_minutes = draft.reminder.filter(|m| REMINDERS.contains(m));
            event.attendees = draft
                .people
                .iter()
                .take(MAX_PEOPLE)
                .map(|name| Attendee {
                    address: Address::new(name.as_str(), ""),
                    ..Attendee::default()
                })
                .collect();
            // Name-only organizers are matched on import. Keep the first name available.
            if event.organizer.is_none() && !host.trim().is_empty() {
                event.organizer = Some(Address::new(host, ""));
            }
        }
        let event = clean_event(event, here);
        let id = event.id;
        let moved = existing.is_some_and(|previous| schedule_changed(previous, &event));
        self.commit(|store| match store.events.iter_mut().find(|e| e.id == id) {
            Some(slot) => *slot = event,
            None => store.events.push(event),
        })?;
        if moved {
            self.clear_dismissals(id);
        }
        Ok(id)
    }

    /// Change only the local alarm for a received meeting.
    pub fn set_received_reminder(&mut self, id: Id, reminder: Option<u32>) -> Result<(), String> {
        let index = self
            .events
            .iter()
            .position(|event| event.id == id && !hosting(event))
            .ok_or_else(|| String::from("That meeting is no longer in your calendar."))?;
        let reminder = reminder.filter(|&minutes| minutes <= MAX_REMINDER);
        if reminder != self.events[index].reminder_minutes {
            self.commit(|store| {
                store.events[index].reminder_minutes = reminder;
                store.received_reminders.insert(id);
            })?;
            self.clear_dismissals(id);
        }
        Ok(())
    }

    pub fn duration_minutes(&self, event: &Event) -> i64 {
        hosted_zone(event).map_or_else(
            || event.duration_minutes(),
            |original| {
                let (start, end) = event.instants(&|ts| original.offset_at(ts));
                (end - start) / 60
            },
        )
    }

    pub fn remove(&mut self, id: Id) -> Result<(), String> {
        self.commit(|store| {
            store.events.retain(|e| e.id != id);
            store.received_reminders.remove(&id);
        })?;
        // The id may be given to the next meeting: its dismissals go with this one.
        self.clear_dismissals(id);
        Ok(())
    }

    pub(super) fn clear_dismissals(&mut self, id: Id) {
        self.dismissed.retain(|(dismissed, _)| *dismissed != id);
    }

    /// Every occurrence from `from` to `to` (inclusive), in start order.
    pub fn between(&self, from: Date, to: Date) -> Vec<Shown<'_>> {
        self.between_in(from, to, zone())
    }

    pub(super) fn between_in(&self, from: Date, to: Date, here: Zone) -> Vec<Shown<'_>> {
        let mut shown: Vec<_> = self.occurrences(from, to, here).collect();
        shown.sort_by_key(|s| (s.at.start, s.at.end, s.event.id));
        shown
    }

    /// The days from `from` to `to` with any part of a meeting: one over several days marks
    /// each of them, as the grid draws it on each.
    pub fn days_with_meetings(&mut self, from: Date, to: Date, here: Zone) -> &HashSet<Date> {
        let range = Some((from, to, here));
        if self.meeting_days_cache.range != range {
            let mut days = HashSet::new();
            for shown in self.occurrences(from, to, here) {
                let first = shown.at.start.date.max(from);
                let last = last_day(shown.at.start, shown.at.end).min(to);
                for offset in 0..=first.days_until(last) {
                    days.insert(first.add_days(offset));
                }
            }
            self.meeting_days_cache = MeetingDaysCache { range, days };
        }
        &self.meeting_days_cache.days
    }

    pub fn remaining_today(
        &self,
        now: Timestamp,
        here: Zone,
    ) -> impl Iterator<Item = (Shown<'_>, bool)> {
        let today = here.wall(now).date;
        let mut meetings: Vec<_> = self
            .occurrences(today, today, here)
            .filter_map(|shown| {
                let at = shown.at;
                let (start, end) =
                    occurrence_instants(shown.event, at.day, (at.start, at.end), here);
                (end > now).then_some((start, shown))
            })
            .collect();
        meetings.sort_by_key(|(start, shown)| (*start, shown.event.id));
        meetings
            .into_iter()
            .map(move |(start, shown)| (shown, start <= now))
    }

    pub(super) fn occurrences(
        &self,
        from: Date,
        to: Date,
        here: Zone,
    ) -> impl Iterator<Item = Shown<'_>> {
        let range = (from, to, here);
        let mut entries = self.occurrence_cache.0.borrow_mut();
        let cached = entries
            .iter()
            .position(|(key, _)| *key == range)
            .and_then(|index| entries.remove(index))
            .unwrap_or_else(|| (range, self.expand_occurrences(from, to, here)));
        let shown = cached
            .1
            .iter()
            .map(|&(index, at)| Shown {
                event: &self.events[index],
                at,
            })
            .collect::<Vec<_>>();
        entries.push_front(cached);
        entries.truncate(5); // Today, reminders, grid, upcoming and the mini-month.
        shown.into_iter()
    }

    fn expand_occurrences(&self, from: Date, to: Date, here: Zone) -> CachedOccurrences {
        let mut expanded = Vec::new();
        let window_start = DateTime::at_midnight(from);
        let window_end = DateTime::at_midnight(to).add_days(1);
        let offset_at = |ts| here.offset_at(ts);
        for (index, event) in self.events.iter().enumerate().filter(|(_, e)| !e.cancelled) {
            if let Some(original) = hosted_zone(event) {
                let (start, end) = event.instants(&|ts| original.offset_at(ts));
                let (start, end) = (here.wall(start), here.wall(end));
                if start < window_end && (end > window_start || start >= window_start) {
                    expanded.push((
                        index,
                        Occurrence {
                            event: event.id,
                            start,
                            end,
                            day: event.start.date,
                        },
                    ));
                }
                continue;
            }
            let mut adjusted;
            let event = match event.recurrence.as_ref() {
                Some(rule)
                    if rule.freq == Freq::Daily
                        && !rule.by_day.is_empty()
                        && rule.count.is_some() =>
                {
                    let first = event.zone().map_or(event.start.date, |original| {
                        original.wall(event.instants(&offset_at).0).date
                    });
                    let Some(rule) = counted_daily_rule(rule, first) else {
                        continue;
                    };
                    adjusted = event.clone();
                    adjusted.recurrence = Some(rule);
                    &adjusted
                }
                _ => event,
            };
            expanded.extend(event.occurrences_in(from, to, &offset_at).into_iter().map(
                |mut at| {
                    // MailCraft's non-zoned expansion rounds the length to whole minutes.
                    if event.recurrence.is_none() || event.zone().is_none() {
                        at.end = event.end.add_days(event.start.date.days_until(at.day));
                    }
                    (index, at)
                },
            ));
        }
        expanded
    }
}

/// The weekday filter repeats after seven daily steps. Calculate the last counted
/// occurrence directly so MailCraft can skip to the window. EXDATE still consumes COUNT.
fn counted_daily_rule(rule: &Recurrence, first: Date) -> Option<Recurrence> {
    let last = i64::from(rule.count?.checked_sub(1)?);
    let step = i64::from(rule.interval.clamp(1, 1000));
    let first_weekday = i64::from(first.weekday().index());
    let hits: Vec<_> = (0..7)
        .filter(|n| {
            rule.by_day
                .iter()
                .any(|day| i64::from(day.index()) == (first_weekday + n * step).rem_euclid(7))
        })
        .collect();
    let hits_per_cycle = hits.len() as i64;
    if hits_per_cycle == 0 {
        return None;
    }
    let period = (last / hits_per_cycle)
        .saturating_mul(7)
        .saturating_add(hits[(last % hits_per_cycle) as usize]);
    let last_day = first.add_days(period.saturating_mul(step));
    Some(Recurrence {
        count: None,
        until: Some(rule.until.map_or(last_day, |until| until.min(last_day))),
        ..rule.clone()
    })
}

/// Rebase a received timed event from the zone it is written in into `to`, preserving instants
/// and keeping recurring series anchored to their original clock (matching `Mailbox::rebase`).
/// Returns how many days its occurrences moved by.
fn rebase_received(event: &mut Event, from: Zone, to: Zone) -> i64 {
    if hosting(event) || event.all_day || from == to {
        return 0;
    }
    let (start, end) = event.instants(&|ts| from.offset_at(ts));
    let old_start_date = event.start.date;
    event.set_instants(start, end, &|ts| to.offset_at(ts));
    let moved = old_start_date.days_until(event.start.date).clamp(-3, 3);
    if event.recurrence.is_some() {
        if event.zone().is_none() {
            event.start_zone = from.id();
            event.end_zone.clear();
        }
        if moved != 0 {
            for day in &mut event.exceptions {
                *day = day.add_days(moved);
            }
        }
    }
    moved
}

/// Whether an update changes when a meeting can remind, including cancellation or reactivation.
pub(super) fn schedule_changed(previous: &Event, current: &Event) -> bool {
    previous.start != current.start
        || previous.reminder_minutes != current.reminder_minutes
        || previous.cancelled != current.cancelled
        || previous.start_zone != current.start_zone
        || previous.start_repeated != current.start_repeated
        || previous.all_day != current.all_day
        || previous.recurrence != current.recurrence
        || previous.exceptions != current.exceptions
}

pub(super) fn clean_event(mut event: Event, here: Zone) -> Event {
    if let Some(rule) = &mut event.recurrence {
        rule.by_day.sort_unstable();
        rule.by_day.dedup();
    }
    event.title = clean_line(&event.title, MAX_TITLE);
    if event.title.is_empty() {
        event.title = String::from("Untitled meeting");
    }
    event.description = clean_notes(&event.description);
    event.location = clean_line(&event.location, MAX_TITLE);
    event.online = None;
    const MAX_CATEGORIES: usize = 500; // The pinned iCalendar parser uses the same cap.
    event.categories.truncate(MAX_CATEGORIES);
    for category in &mut event.categories {
        *category = clean_line(category, MAX_TITLE);
    }
    event.categories.retain(|category| !category.is_empty());
    for address in event
        .attendees
        .iter_mut()
        .map(|a| &mut a.address)
        .chain(&mut event.organizer)
    {
        address.name = clean_line(&address.name, veil_call::app_msg::MAX_NAME_CHARS);
        address.email = clean_line(&address.email, 254);
    }
    event
        .attendees
        .retain(|a| !a.address.name.is_empty() || !a.address.email.is_empty());
    event.attendees.truncate(MAX_PEOPLE);
    event.organizer = event
        .organizer
        .filter(|a| !a.name.is_empty() || !a.email.is_empty());
    event.reminder_minutes = event.reminder_minutes.filter(|m| *m <= MAX_REMINDER);

    let limit = if hosting(&event) {
        MAX_MINUTES
    } else {
        MAX_IMPORTED_MINUTES
    };
    if hosting(&event) && !event.all_day && event.recurrence.is_none() && event.zone().is_none() {
        let (start, end) = event.instants(&|ts| here.offset_at(ts));
        let original = if here.id().is_empty() {
            Zone::UTC
        } else {
            here
        };
        event.start_zone = original.id().to_owned();
        event.set_instants(start, end, &|ts| original.offset_at(ts));
    }
    let clock = hosted_zone(&event).unwrap_or(here);
    let offset_at = |ts| clock.offset_at(ts);
    let start = zoned::instant_of(event.start, event.start_repeated, &offset_at);
    let end = zoned::instant_of(event.end, event.end_repeated, &offset_at);
    if event.all_day {
        let days = event
            .start
            .date
            .days_until(event.end.date)
            .clamp(1, limit / (24 * 60));
        event.start = DateTime::at_midnight(event.start.date);
        event.end = event.start.add_days(days);
    } else if end <= start || end - start > limit * 60 {
        let duration = if end <= start { 5 } else { limit };
        (event.end, event.end_repeated) = zoned::wall_of(start + duration * 60, &offset_at);
    }
    event
}

enum CalendarLoad {
    Missing,
    UnsupportedVersion(u64),
    File(CalendarFile),
}

fn read_bytes(dir: &Path) -> Result<Option<Vec<u8>>, LoadError> {
    crate::json_file::read_bytes(dir, FILE, MAX_FILE)
}

fn hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn read_snapshot(dir: &Path) -> (Result<CalendarLoad, LoadError>, Option<[u8; 32]>) {
    match read_bytes(dir) {
        Ok(bytes) => (
            decode_calendar(bytes.as_deref()),
            bytes.as_deref().map(hash),
        ),
        Err(error) => (Err(error), None),
    }
}

/// Inspect the version before deserializing data that can change between formats.
fn decode_calendar(bytes: Option<&[u8]>) -> Result<CalendarLoad, LoadError> {
    let Some(bytes) = bytes else {
        return Ok(CalendarLoad::Missing);
    };
    let envelope: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|why| LoadError::Invalid(why.to_string()))?;
    if let Some(version) = envelope.get("formatVersion") {
        let version = version
            .as_u64()
            .ok_or_else(|| LoadError::Invalid(String::from("invalid calendar format version")))?;
        if !matches!(version, 1) && version != u64::from(FILE_FORMAT_VERSION) {
            return Ok(CalendarLoad::UnsupportedVersion(version));
        }
    }
    serde_json::from_value(envelope)
        .map(CalendarLoad::File)
        .map_err(|why| LoadError::Invalid(why.to_string()))
}

enum CalendarLock {
    Native { _file: File },
    Directory(PathBuf),
}

impl Drop for CalendarLock {
    fn drop(&mut self) {
        if let Self::Directory(path) = self {
            let _ = fs::remove_dir(path);
        }
    }
}

/// The lock file is separate from the live file, whose inode changes on every save.
fn lock_calendar(dir: &Path) -> io::Result<CalendarLock> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("calendar.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(CalendarLock::Native { _file: file }),
        Err(TryLockError::WouldBlock) => Err(io::Error::new(
            ErrorKind::WouldBlock,
            "Another Veil instance is using the calendar. Try again shortly.",
        )),
        Err(TryLockError::Error(why)) if is_lock_unsupported(&why) => lock_directory(dir),
        Err(TryLockError::Error(why)) => Err(why),
    }
}

/// Detect filesystems (such as some NFS, SMB or FUSE mounts) that reject OS file locks.
fn is_lock_unsupported(why: &io::Error) -> bool {
    if why.kind() == ErrorKind::Unsupported {
        return true;
    }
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
    if why.raw_os_error() == Some(37) {
        // ENOLCK on mounts without lockd.
        return true;
    }
    #[cfg(target_os = "macos")]
    if why.raw_os_error() == Some(77) {
        // ENOLCK on network mounts without file locking.
        return true;
    }
    #[cfg(windows)]
    if why.raw_os_error() == Some(1) {
        // ERROR_INVALID_FUNCTION on filesystems that do not support LockFileEx.
        return true;
    }
    false
}

fn lock_directory(dir: &Path) -> io::Result<CalendarLock> {
    let path = dir.join("calendar.writing");
    match fs::create_dir(&path) {
        Ok(()) => Ok(CalendarLock::Directory(path)),
        Err(why) if why.kind() == ErrorKind::AlreadyExists => Err(io::Error::new(
            ErrorKind::WouldBlock,
            "Another Veil instance is using the calendar. If all copies of Veil have closed, remove the empty calendar.writing directory in Veil's folder and try again.",
        )),
        Err(why) => Err(why),
    }
}

/// Preserves the unreadable calendar under the first free backup name.
fn set_aside(
    dir: &Path,
    unlink_source: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<String, String> {
    let source = dir.join(FILE);
    for n in 1..=100 {
        let name = if n == 1 {
            format!("{FILE}.bad")
        } else {
            format!("{FILE}.bad-{n}")
        };
        let to = dir.join(&name);
        // A hard link fails if the destination already exists, including dangling symlinks.
        match fs::hard_link(&source, &to) {
            Ok(()) => {
                // A future atomic save can replace the source while the backup remains intact.
                if let Err(why) = unlink_source(&source) {
                    crate::log::note(&format!(
                        "calendar: backed up {FILE}, but cleanup failed: {why}"
                    ));
                }
                return Ok(name);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => match move_into_backup_dir(&source, &to) {
                Ok(()) => return Ok(format!("{name}/{FILE}")),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            },
        }
    }
    Err(String::from("too many earlier copies"))
}

// Filesystems without hard links can still rename into an exclusively created directory.
fn move_into_backup_dir(source: &Path, backup: &Path) -> io::Result<()> {
    fs::create_dir(backup)?;
    if let Err(why) = fs::rename(source, backup.join(FILE)) {
        let _ = fs::remove_dir(backup);
        return Err(why);
    }
    Ok(())
}

/// A UID no other calendar has: 128 random bits.
pub(super) fn new_uid() -> String {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // A clock-based UID still tells this device's meetings apart.
        let now = mailcraft_time::now().to_le_bytes();
        bytes[..8].copy_from_slice(&now);
    }
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}@veil")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
