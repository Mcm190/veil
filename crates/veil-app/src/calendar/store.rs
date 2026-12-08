//! Calendar persistence and meeting edits.

use super::{
    CalendarFile, Draft, FILE, FILE_FORMAT_VERSION, MAX_EVENTS, MAX_FILE, MAX_IMPORTED_MINUTES,
    MAX_MINUTES, MAX_PEOPLE, MAX_REMINDER, MAX_TITLE, REMINDERS, Settings, Shown, Store,
    clean_line, clean_notes, hosting, last_day, sharing::occurrence_instants, zone,
};
use crate::json_file::LoadError;
use mailcraft_model::{Address, Attendee, Event, Id, zoned};
use mailcraft_time::{Date, DateTime, Timestamp, Zone};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct MeetingDaysCache {
    range: Option<(Date, Date, Zone)>,
    days: HashSet<Date>,
}

impl Store {
    /// Loads `calendar.json` from `dir`; `None` keeps everything in memory (tests, no folder).
    pub fn open(dir: Option<PathBuf>) -> Self {
        let mut store = Self {
            blocked: None,
            dir,
            settings: Settings::default(),
            events: Vec::new(),
            problem: None,
            dismissed: HashSet::new(),
            due_cache: None,
            meeting_days_cache: MeetingDaysCache::default(),
        };
        let Some(dir) = store.dir.clone() else {
            return store;
        };
        // Atomic publication lets readers see a whole file without claiming the writer lock.
        let mut loaded = read_calendar(&dir);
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
            loaded = read_calendar(&dir);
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
                store.settings = file.settings.cleaned();
                let here = zone();
                store.events = file.events.into_iter().map(|e| clean_event(e, here)).collect();
            }
            Ok(CalendarLoad::Missing) => {}
            Err(LoadError::Io(why)) => store.block(format!(
                "Your saved calendar could not be read ({why}). {FILE} was left in place. Restart Veil to try again."
            )),
            Err(LoadError::Invalid(why)) => {
                crate::log::note(&format!("calendar: {FILE} did not load: {why}"));
                match set_aside(&dir, |path| fs::remove_file(path)) {
                    Ok(kept) => {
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

    fn block(&mut self, problem: String) {
        crate::log::note(&format!("calendar: {problem}"));
        self.problem = Some(problem.clone());
        self.blocked = Some(problem);
    }

    /// Writes the calendar. Refused while an unreadable file could not be set aside, and when
    /// the file would be too large to load again.
    pub(super) fn save(&mut self) -> Result<(), String> {
        if let Some(blocked) = &self.blocked {
            return Err(blocked.clone());
        }
        let Some(dir) = &self.dir else {
            return Ok(());
        };
        let file = CalendarFile {
            format_version: FILE_FORMAT_VERSION,
            settings: self.settings.clone(),
            events: self.events.clone(),
        };
        let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
        if text.len() as u64 > MAX_FILE {
            return Err(String::from(
                "Your calendar is full. Delete old meetings or shorten long notes, then try again.",
            ));
        }
        fs::create_dir_all(dir)
            .map_err(|why| format!("Your calendar could not be saved: {why}"))?;
        let _lock = lock_calendar(dir)
            .map_err(|why| format!("Your calendar could not be locked: {why}"))?;
        match crate::json_file::write_bytes(dir, FILE, text.as_bytes()) {
            Ok(()) => {
                self.problem = None;
                Ok(())
            }
            Err(why) => {
                crate::log::note(&format!("calendar: saving failed: {why}"));
                Err(format!("Your calendar could not be saved: {why}"))
            }
        }
    }

    /// Makes `change`, then saves. If saving fails, the meetings and settings go back to what
    /// they were, so nothing shows as kept that is not on disk.
    fn commit<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> Result<T, String> {
        let events = self.events.clone();
        let settings = self.settings.clone();
        let out = change(self);
        if let Err(why) = self.save() {
            self.events = events;
            self.settings = settings;
            return Err(why);
        }
        self.invalidate_caches();
        Ok(out)
    }

    pub(super) fn invalidate_caches(&mut self) {
        self.due_cache = None;
        self.meeting_days_cache.range = None;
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
        let existing = id.and_then(|id| self.get(id));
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
            event.start = draft.start;
            event.end = draft.start.add_minutes(draft.minutes);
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
        let event = clean_event(event, zone());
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

    pub fn remove(&mut self, id: Id) -> Result<(), String> {
        self.commit(|store| store.events.retain(|e| e.id != id))?;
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
        self.events
            .iter()
            .filter(|event| !event.cancelled)
            .flat_map(move |event| {
                event
                    .occurrences_in(from, to, &|ts| here.offset_at(ts))
                    .into_iter()
                    .map(move |mut at| {
                        // MailCraft's non-zoned expansion rounds the length to whole minutes.
                        if event.recurrence.is_none() || event.zone().is_none() {
                            at.end = event.end.add_days(event.start.date.days_until(at.day));
                        }
                        Shown { event, at }
                    })
            })
    }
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
    let offset_at = |ts| here.offset_at(ts);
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

/// Inspect the version before deserializing data that can change between formats.
fn read_calendar(dir: &Path) -> Result<CalendarLoad, LoadError> {
    let Some(envelope) = crate::json_file::load_checked::<serde_json::Value>(dir, FILE, MAX_FILE)?
    else {
        return Ok(CalendarLoad::Missing);
    };
    if let Some(version) = envelope.get("formatVersion") {
        let version = version
            .as_u64()
            .ok_or_else(|| LoadError::Invalid(String::from("invalid calendar format version")))?;
        if version != u64::from(FILE_FORMAT_VERSION) {
            return Ok(CalendarLoad::UnsupportedVersion(version));
        }
    }
    serde_json::from_value(envelope)
        .map(CalendarLoad::File)
        .map_err(|why| LoadError::Invalid(why.to_string()))
}

/// The lock file is separate from the live file, whose inode changes on every save.
/// Its existence does not imply a lock: the OS releases the lock when the handle closes.
fn lock_calendar(dir: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("calendar.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(io::Error::new(
            ErrorKind::WouldBlock,
            "Another Veil instance is using the calendar. Try again shortly.",
        )),
        Err(TryLockError::Error(why)) => Err(why),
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
