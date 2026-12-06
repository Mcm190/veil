//! Calendar persistence and meeting edits.

use super::{
    CalendarFile, Draft, FILE, MAX_EVENTS, MAX_FILE, MAX_TITLE, Settings, Shown, Store, clean_line,
    clean_notes, hosting,
};
use mailcraft_model::{Address, Attendee, Event, Id, Occurrence};
use mailcraft_time::{Date, DateTime};
use std::collections::HashSet;
use std::path::PathBuf;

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
        };
        let Some(dir) = store.dir.clone() else {
            return store;
        };
        match crate::json_file::load::<CalendarFile>(&dir, FILE, MAX_FILE) {
            Ok(Some(file)) => {
                store.settings = file.settings.cleaned();
                store.events = file.events.into_iter().take(MAX_EVENTS).collect();
            }
            Ok(None) => {}
            Err(why) => {
                crate::log::note(&format!("calendar: {FILE} did not load: {why}"));
                // Keep the old file for the person to recover, out of the way of the next save.
                match set_aside(&dir) {
                    Ok(kept) => {
                        store.problem = Some(format!(
                            "Your saved calendar could not be read ({why}). It was kept as {kept} in Veil's folder."
                        ));
                    }
                    Err(moved) => {
                        crate::log::note(&format!(
                            "calendar: setting {FILE} aside failed: {moved}"
                        ));
                        let blocked = format!(
                            "Your saved calendar could not be read ({why}) or set aside ({moved}). Veil will not save over it: move {FILE} out of Veil's folder, then restart Veil."
                        );
                        store.problem = Some(blocked.clone());
                        store.blocked = Some(blocked);
                    }
                }
            }
        }
        store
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
            settings: self.settings.clone(),
            events: self.events.clone(),
        };
        let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
        if text.len() as u64 > MAX_FILE {
            return Err(String::from(
                "Your calendar is full. Delete old meetings or shorten long notes, then try again.",
            ));
        }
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
        self.due_cache = None;
        Ok(out)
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
        self.events.iter().map(|e| e.id).max().unwrap_or(0) + 1
    }

    /// Keeps a new meeting you host, or replaces meeting `id` with the draft. Returns its id.
    pub fn put(&mut self, id: Option<Id>, draft: &Draft, host: &str) -> Result<Id, String> {
        if let Some(problem) = draft.problem() {
            return Err(problem.to_owned());
        }
        let existing = id.and_then(|id| self.get(id).cloned());
        if existing.is_none() && self.events.len() >= MAX_EVENTS {
            return Err(format!(
                "Your calendar holds {MAX_EVENTS} meetings. Delete some to add another."
            ));
        }
        let mut event = existing.unwrap_or_else(|| Event {
            id: self.next_id(),
            uid: new_uid(),
            ..Event::default()
        });
        event.title = clean_line(&draft.title, MAX_TITLE);
        event.description = clean_notes(&draft.notes);
        event.start = draft.start;
        event.end = draft.start.add_minutes(draft.minutes);
        event.all_day = false;
        event.reminder_minutes = draft.reminder;
        event.attendees = draft
            .people
            .iter()
            .map(|name| Attendee {
                address: Address::new(name.as_str(), ""),
                ..Attendee::default()
            })
            .collect();
        if hosting(&event) {
            let host = clean_line(host, veil_call::app_msg::MAX_NAME_CHARS);
            event.organizer = (!host.is_empty()).then(|| Address::new(host, ""));
        }
        let id = event.id;
        self.commit(|store| match store.events.iter_mut().find(|e| e.id == id) {
            Some(slot) => *slot = event,
            None => store.events.push(event),
        })?;
        Ok(id)
    }

    pub fn remove(&mut self, id: Id) -> Result<(), String> {
        self.commit(|store| store.events.retain(|e| e.id != id))?;
        // The id may be given to the next meeting: its dismissals go with this one.
        self.dismissed.retain(|(dismissed, _)| *dismissed != id);
        Ok(())
    }

    /// Every occurrence from `from` to `to` (inclusive), in start order.
    pub fn between(&self, from: Date, to: Date) -> Vec<Shown> {
        self.occurrences(from, to)
            .into_iter()
            .map(|(event, at)| Shown {
                event: event.clone(),
                at,
            })
            .collect()
    }

    pub fn upcoming_today(&self, now: DateTime, limit: usize) -> Vec<Shown> {
        self.occurrences(now.date, now.date)
            .into_iter()
            .filter(|(_, at)| at.start.date == now.date && at.start >= now)
            .take(limit)
            .map(|(event, at)| Shown {
                event: event.clone(),
                at,
            })
            .collect()
    }

    fn occurrences(&self, from: Date, to: Date) -> Vec<(&Event, Occurrence)> {
        let mut occurrences: Vec<_> = self
            .events
            .iter()
            .filter(|event| !event.cancelled)
            .flat_map(|event| {
                event
                    .occurrences(from, to)
                    .into_iter()
                    .map(move |at| (event, at))
            })
            .collect();
        occurrences.sort_by_key(|(event, at)| (at.start, at.end, event.id));
        occurrences
    }
}

/// Moves the unreadable `calendar.json` to the first free `calendar.json.bad`,
/// `calendar.json.bad-2`, ... name, never over an earlier copy. Returns the name it got.
fn set_aside(dir: &std::path::Path) -> Result<String, String> {
    for n in 1..=100 {
        let name = if n == 1 {
            format!("{FILE}.bad")
        } else {
            format!("{FILE}.bad-{n}")
        };
        let to = dir.join(&name);
        if to.exists() {
            continue;
        }
        // A hard link fails if `to` exists, so even a copy made since the check is kept.
        return match std::fs::hard_link(dir.join(FILE), &to) {
            Ok(()) => std::fs::remove_file(dir.join(FILE))
                .map(|()| name)
                .map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            // Some file systems have no hard links: a rename, just checked to be free.
            Err(_) => std::fs::rename(dir.join(FILE), &to)
                .map(|()| name)
                .map_err(|e| e.to_string()),
        };
    }
    Err(String::from("too many earlier copies"))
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
