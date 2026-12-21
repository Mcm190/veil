//! Calendar persistence and meeting edits.

use super::{
    CAPSULE_LEAD, CalendarFile, Draft, FILE, FILE_FORMAT_VERSION, MAX_EVENTS, MAX_FILE,
    MAX_IMPORTED_MINUTES, MAX_MINUTES, MAX_PEOPLE, MAX_REMINDER, MAX_TITLE, Settings, Shown, Store,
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

mod disk;
mod occurrences;

pub(super) use disk::DiskRefresh;
use disk::*;

#[derive(Default)]
pub(super) struct MeetingDaysCache {
    range: Option<(Date, Date, Zone)>,
    days: HashSet<Date>,
}

type Range = (Date, Date, Zone);
type CachedOccurrences = Vec<(usize, Occurrence)>;

#[derive(Default)]
pub(super) struct OccurrenceCache {
    ranges: RefCell<VecDeque<(Range, CachedOccurrences)>>,
    count_ends: RefCell<HashMap<(usize, Date), Option<Date>>>,
}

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
            refresh: Default::default(),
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
    /// one they are written in, so each stays at the same instant. `here` may be the system zone
    /// that has no name ([`Zone::LOCAL`]): its clock is still the computer's, and the calendar
    /// then records no zone. Returns how many days each meeting's occurrences moved by, for
    /// whoever holds a meeting by its day. Nothing is saved: the file names its own zone, and
    /// the next change writes both.
    pub fn follow_zone(&mut self, here: Zone) -> HashMap<Id, i64> {
        let mut moved = HashMap::new();
        if self.stored_zone == here.id() {
            return moved;
        }
        // If the old zone is unknown, keep the wall times and adopt today's zone as
        // the baseline. Future changes can then preserve the meetings' instants.
        if let Some(from) = Zone::named(&self.stored_zone).filter(|z| !z.is_local()) {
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
        self.occurrence_cache.ranges.get_mut().clear();
        self.occurrence_cache.count_ends.get_mut().clear();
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
        // Received alarms belong to set_received_reminder, which also records the override.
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
            event.reminder_minutes = draft.reminder.map(|m| m.min(CAPSULE_LEAD));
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
        self.due_cache = None;
    }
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
        || previous.end != current.end
        || previous.end_zone != current.end_zone
        || previous.end_repeated != current.end_repeated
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
    // Match the pinned iCalendar reader's EXDATE limit for saved calendars too.
    const MAX_EXDATES: usize = 5_000;
    event.exceptions.sort_unstable();
    event.exceptions.dedup();
    event.exceptions.truncate(MAX_EXDATES);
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
