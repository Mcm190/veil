//! Your calendar (CAL-01): meetings planned on this device, kept between runs, sent to other
//! people as `.ics` files and brought in from theirs.
//!
//! Purpose: the model is MailCraft's, shared rather than copied: [`mailcraft_model::Event`] for
//! a meeting, `mailcraft-time` for dates, clocks and the system's zone, and `mailcraft-ical` to
//! read and write iCalendar text. [`Settings`] are MailCraft's calendar options under the same
//! names and defaults (working days and hours, first day of the week, 12-hour clock, time
//! scale, default reminder), so both apps behave alike. Saved to `calendar.json` in Veil's
//! folder. The screen is `screens/calendar.rs`.
//!
//! Invariants:
//! - A meeting holds a plan only: never an invite link, key or ticket. Veil invites are signed,
//!   expire and work once, so the host makes a fresh one when the meeting starts and sends it
//!   then. An `.ics` file Veil writes says so in its description. A `veil:` link typed or
//!   imported into notes is replaced with [`INVITE_REMOVED`] before it is kept.
//! - Times are wall-clock times in this device's zone, as MailCraft keeps a local calendar.
//! - Imported text is hostile: it is capped at [`MAX_ICS`] bytes and [`MAX_IMPORT`] events,
//!   every text field is trimmed to a fixed length, and the reader never panics.
//! - The file is capped at [`MAX_FILE`] and [`MAX_EVENTS`]; a save that would pass the cap is
//!   refused, so a saved file always loads again. One that does not load is set aside as
//!   `calendar.json.bad` (or `.bad-2`, ...), never over an earlier copy; if it cannot be set
//!   aside, nothing is saved over it.
//! - A change is kept only once it is saved: when saving fails, the store goes back to what it
//!   held and the caller gets the reason.
//! - Nothing here touches the network.

use std::collections::HashSet;
use std::path::PathBuf;

use mailcraft_model::{Address, Attendee, Event, Id, Occurrence};
use mailcraft_time::{Date, DateTime, Timestamp, Weekday, Zone};
use serde::{Deserialize, Serialize};

const FILE: &str = "calendar.json";
/// Room for [`MAX_EVENTS`] meetings with notes.
const MAX_FILE: u64 = 4 * 1024 * 1024;
/// Most meetings kept.
pub const MAX_EVENTS: usize = 2000;
/// Largest `.ics` file read, and most events taken from one.
pub const MAX_ICS: usize = 1024 * 1024;
pub const MAX_IMPORT: usize = 200;
/// Longest title and notes, in characters.
pub const MAX_TITLE: usize = 200;
pub const MAX_NOTES: usize = 4000;
/// Most people named on one meeting.
pub const MAX_PEOPLE: usize = 50;
/// Longest meeting, in minutes: a full day.
pub const MAX_MINUTES: i64 = 24 * 60;
/// How long a meeting may be offered as starting after it began, in minutes.
const LATE: i64 = 10;
/// MailCraft's time scales: the minutes one row of the hours stands for.
pub const TIME_SCALES: [u8; 4] = [60, 30, 15, 10];
/// The reminder choices, in minutes before the start.
pub const REMINDERS: [u32; 6] = [0, 5, 10, 15, 30, 60];
/// The meeting lengths offered, in minutes.
pub const LENGTHS: [i64; 7] = [15, 30, 45, 60, 90, 120, 180];
/// Longest UID matched on import; a longer one is skipped rather than cut, so two meetings
/// never become one.
const MAX_UID: usize = 255;
/// The longest reminder an imported meeting keeps, in minutes: a week.
const MAX_REMINDER: u32 = 7 * 24 * 60;
/// What replaces a Veil invite link found in a meeting's notes.
pub const INVITE_REMOVED: &str =
    "[Veil invite link removed: the host sends a fresh one when the meeting starts]";
/// What a meeting description sent from Veil ends with.
pub const HOW_TO_JOIN: &str = "Join with Veil. The host sends the invite link when the meeting starts; Veil invites expire and work once.";

/// MailCraft's calendar options (`mailcraft_engine::Prefs`), under its names and defaults.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// `3:05 PM` rather than `15:05`.
    pub twelve_hour: bool,
    pub week_start: Weekday,
    pub work_days: Vec<Weekday>,
    /// Working hours, for the grid's shading (0–24).
    pub work_start: u8,
    pub work_end: u8,
    /// Reminder a new meeting gets, in minutes before it starts.
    pub default_reminder: Option<u32>,
    /// The minutes one row of the hours stands for ([`TIME_SCALES`]).
    pub time_scale: u8,
    /// The date navigator says which week of the year a week is.
    pub week_numbers: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            twelve_hour: false,
            week_start: Weekday::Mon,
            work_days: vec![
                Weekday::Mon,
                Weekday::Tue,
                Weekday::Wed,
                Weekday::Thu,
                Weekday::Fri,
            ],
            work_start: 8,
            work_end: 17,
            default_reminder: Some(15),
            time_scale: 30,
            week_numbers: false,
        }
    }
}

impl Settings {
    /// The same settings with every value in range, for a file edited by hand.
    pub fn cleaned(mut self) -> Self {
        self.work_start = self.work_start.min(23);
        self.work_end = self.work_end.clamp(self.work_start + 1, 24);
        if !TIME_SCALES.contains(&self.time_scale) {
            self.time_scale = Settings::default().time_scale;
        }
        let mut seen = HashSet::new();
        self.work_days.retain(|day| seen.insert(*day));
        self.default_reminder = self.default_reminder.filter(|m| REMINDERS.contains(m));
        self
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct CalendarFile {
    settings: Settings,
    events: Vec<Event>,
}

/// One occurrence of a meeting in a range, with the meeting it is of.
#[derive(Clone, Debug)]
pub struct Shown {
    pub event: Event,
    pub at: Occurrence,
}

/// A meeting about to start or under way, for the reminder banner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due {
    pub id: Id,
    pub day: Date,
    pub title: String,
    /// Minutes until it starts; zero or less once it has.
    pub minutes: i64,
    pub hosting: bool,
}

/// What an import brought in.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    /// The reader's notes (a zone it did not know).
    pub notes: Vec<String>,
}

pub struct Store {
    /// Set when an unreadable file could not be set aside: nothing is saved over it.
    blocked: Option<String>,
    dir: Option<PathBuf>,
    pub settings: Settings,
    events: Vec<Event>,
    /// Why the file did not load or save; shown on the calendar.
    pub problem: Option<String>,
    /// Reminders dismissed this run, by meeting and day.
    dismissed: HashSet<(Id, Date)>,
}

/// The system's zone now, MailCraft's way (named when the system names it).
pub fn zone() -> Zone {
    Zone::system()
}

/// The time now on this device's clock.
pub fn local_now() -> DateTime {
    zone().wall(mailcraft_time::now())
}

/// Today on this device's clock.
pub fn today() -> Date {
    local_now().date
}

fn offset_at(ts: Timestamp) -> i32 {
    zone().offset_at(ts)
}

fn trim_chars(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

/// `title` without control characters, cut to `max` characters: what any field keeps.
fn clean_line(text: &str, max: usize) -> String {
    trim_chars(
        &text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect::<String>(),
        max,
    )
}

fn clean_notes(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect();
    // Cut before and after: the replacement is longer than a short link.
    trim_chars(&without_invites(&trim_chars(&kept, MAX_NOTES)), MAX_NOTES)
}

/// `text` with every word that starts `veil:` (any case), which is how every Veil invite
/// starts, replaced by [`INVITE_REMOVED`]. Other links stay.
fn without_invites(text: &str) -> String {
    const PREFIX: &str = "veil:";
    // ASCII lowercasing keeps every byte where it was, so offsets match `text`.
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    let mut from = 0;
    while let Some(found) = lower[from..].find(PREFIX) {
        let at = from + found;
        let word_start = text[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        if !word_start {
            from = at + PREFIX.len();
            continue;
        }
        let end = text[at..]
            .find(char::is_whitespace)
            .map_or(text.len(), |n| at + n);
        out.push_str(&text[done..at]);
        out.push_str(INVITE_REMOVED);
        done = end;
        from = end;
    }
    out.push_str(&text[done..]);
    out
}

/// The people named in `text`, separated by commas, semicolons or lines.
pub fn parse_people(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    text.split([',', ';', '\n'])
        .map(|name| clean_line(name, veil_call::app_msg::MAX_NAME_CHARS))
        .filter(|name| !name.is_empty() && seen.insert(name.to_lowercase()))
        .take(MAX_PEOPLE)
        .collect()
}

/// The people on a meeting, by the names they go by.
pub fn people(event: &Event) -> Vec<String> {
    event
        .attendees
        .iter()
        .map(|a| {
            let name = a.address.name.trim();
            if name.is_empty() {
                a.address.email.trim().to_owned()
            } else {
                name.to_owned()
            }
        })
        .filter(|name| !name.is_empty())
        .collect()
}

/// A meeting made on this device, which you host; one brought in from a file is someone
/// else's.
pub fn hosting(event: &Event) -> bool {
    event.imported.is_empty()
}

/// What a meeting needs before it is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub title: String,
    pub start: DateTime,
    pub minutes: i64,
    pub people: Vec<String>,
    pub notes: String,
    pub reminder: Option<u32>,
}

impl Draft {
    /// The draft's problem, in a sentence, or `None` when it can be saved.
    pub fn problem(&self) -> Option<&'static str> {
        if self.title.trim().is_empty() {
            Some("Give the meeting a title.")
        } else if !(5..=MAX_MINUTES).contains(&self.minutes) {
            Some("A meeting lasts from 5 minutes to a day.")
        } else {
            None
        }
    }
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
    fn save(&mut self) -> Result<(), String> {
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

    fn next_id(&self) -> Id {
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
        let mut shown: Vec<Shown> = self
            .events
            .iter()
            .filter(|e| !e.cancelled)
            .flat_map(|e| {
                e.occurrences(from, to).into_iter().map(|at| Shown {
                    event: e.clone(),
                    at,
                })
            })
            .collect();
        shown.sort_by(|a, b| {
            (a.at.start, a.at.end, a.event.id).cmp(&(b.at.start, b.at.end, b.event.id))
        });
        shown
    }

    /// Meetings whose reminder time has come and that have not ended (or are no more than
    /// [`LATE`] minutes in), not dismissed, soonest first.
    pub fn due(&self, now: DateTime) -> Vec<Due> {
        let from = now.date.add_days(-1);
        // Far enough ahead for the longest reminder a meeting keeps.
        let to = now.date.add_days(i64::from(MAX_REMINDER / (24 * 60)) + 1);
        // Read in place: notes and people are not copied every frame.
        let mut due: Vec<Due> = self
            .events
            .iter()
            .filter(|e| !e.cancelled)
            .filter_map(|e| Some((e, i64::from(e.reminder_minutes?))))
            .flat_map(|(event, reminder)| {
                let late = -(LATE.min(event.duration_minutes()));
                event
                    .occurrences(from, to)
                    .into_iter()
                    .filter_map(move |at| {
                        let minutes = now.minutes_until(at.start);
                        let wanted = minutes <= reminder && minutes >= late;
                        (wanted && !self.dismissed.contains(&(event.id, at.day))).then(|| Due {
                            id: event.id,
                            day: at.day,
                            title: event.title.clone(),
                            minutes,
                            hosting: hosting(event),
                        })
                    })
            })
            .collect();
        due.sort_by_key(|d| (d.minutes, d.id));
        due
    }

    pub fn dismiss(&mut self, id: Id, day: Date) {
        self.dismissed.insert((id, day));
    }

    /// The meeting as an `.ics` file other calendars read: in this device's named zone when
    /// there is one, with how to join at the end of its description.
    pub fn export(&self, id: Id) -> Option<String> {
        let mut event = self.get(id)?.clone();
        if !event.description.contains(HOW_TO_JOIN) {
            if !event.description.is_empty() {
                event.description.push_str("\n\n");
            }
            event.description.push_str(HOW_TO_JOIN);
        }
        let opts = mailcraft_ical::WriteOptions {
            method: String::from("PUBLISH"),
            now: mailcraft_time::now(),
        };
        Some(mailcraft_ical::write_in(
            &[&event],
            &[],
            &opts,
            Some(zone()),
        ))
    }

    /// Reads `bytes` as an `.ics` file. A meeting whose UID is already here is updated, unless
    /// you host it; a new one is added as someone else's.
    pub fn import(&mut self, bytes: &[u8]) -> Result<Imported, String> {
        if bytes.len() > MAX_ICS {
            return Err(String::from("That file is too large for a calendar file."));
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| String::from("That file is not a calendar (.ics) file."))?;
        let file = mailcraft_ical::parse_events(text, &offset_at, MAX_IMPORT);
        if file.events.is_empty() {
            return Err(String::from("That file has no meetings in it."));
        }
        let mut report = Imported {
            notes: file.notes.clone(),
            ..Imported::default()
        };
        let before = (self.events.clone(), self.settings.clone());
        for incoming in file.events {
            let uid = incoming.uid.trim();
            if uid.chars().count() > MAX_UID || uid.chars().any(char::is_control) {
                // Cut or cleaned, it could match a different meeting: leave it out.
                report.skipped += 1;
                let note =
                    String::from("A meeting with an over-long or malformed ID was left out.");
                if !report.notes.contains(&note) {
                    report.notes.push(note);
                }
                continue;
            }
            let incoming = cleaned_import(incoming);
            let uid = incoming.uid.clone();
            let same = (!uid.is_empty())
                .then(|| self.events.iter().position(|e| e.uid == uid))
                .flatten();
            match same {
                Some(index) if hosting(&self.events[index]) => report.skipped += 1,
                Some(index) => {
                    let id = self.events[index].id;
                    self.events[index] = Event { id, ..incoming };
                    report.updated += 1;
                }
                None if self.events.len() >= MAX_EVENTS => report.skipped += 1,
                None => {
                    let id = self.next_id();
                    let uid = if uid.is_empty() { new_uid() } else { uid };
                    self.events.push(Event {
                        id,
                        uid,
                        ..incoming
                    });
                    report.added += 1;
                }
            }
        }
        if report.added + report.updated > 0
            && let Err(why) = self.save()
        {
            (self.events, self.settings) = before;
            return Err(why);
        }
        Ok(report)
    }

    /// A plain invitation to paste into a chat or an email: what, when (the occurrence on
    /// `day`, with the zone), who hosts, and how to join.
    pub fn invitation(&self, id: Id, day: Date) -> Option<String> {
        let event = self.get(id)?;
        let twelve = self.settings.twelve_hour;
        let zone = zone();
        let start = DateTime {
            date: day,
            ..event.start
        };
        let end = start.add_minutes(event.duration_minutes());
        let start_ts = start.to_timestamp(zone.offset_at(mailcraft_time::now()));
        let offset = zone.offset_at(start_ts);
        let mut text = format!(
            "{}\n{}, {} – {} ({})\n",
            event.title,
            start.date.long(),
            start.time_short(twelve),
            end.time_short(twelve),
            zone_label(zone, offset),
        );
        if let Some(host) = &event.organizer
            && !host.name.is_empty()
        {
            text.push_str(&format!("Host: {}\n", host.name));
        }
        let people = people(event);
        if !people.is_empty() {
            text.push_str(&format!("With: {}\n", people.join(", ")));
        }
        if !event.description.trim().is_empty() {
            text.push('\n');
            text.push_str(event.description.trim());
            text.push('\n');
        }
        text.push('\n');
        text.push_str(HOW_TO_JOIN);
        Some(text)
    }
}

/// `Europe/London, UTC+01:00`, or just the offset when the zone has no name.
pub fn zone_label(zone: Zone, offset_minutes: i32) -> String {
    let sign = if offset_minutes < 0 { '-' } else { '+' };
    let abs = offset_minutes.unsigned_abs();
    let offset = format!("UTC{sign}{:02}:{:02}", abs / 60, abs % 60);
    let name = zone.id();
    if name.is_empty() || name == "UTC" {
        offset
    } else {
        format!("{name}, {offset}")
    }
}

/// An imported event with every field Veil shows cut to size, and marked as someone else's.
fn cleaned_import(mut event: Event) -> Event {
    event.title = clean_line(&event.title, MAX_TITLE);
    if event.title.is_empty() {
        event.title = String::from("Untitled meeting");
    }
    event.description = clean_notes(&event.description);
    event.location = clean_line(&event.location, MAX_TITLE);
    // Checked by the caller: at most MAX_UID characters and no control characters.
    event.uid = event.uid.trim().to_owned();
    event.attendees.truncate(MAX_PEOPLE);
    for person in &mut event.attendees {
        person.address.name = clean_line(&person.address.name, veil_call::app_msg::MAX_NAME_CHARS);
        person.address.email = clean_line(&person.address.email, 254);
    }
    if let Some(host) = &mut event.organizer {
        host.name = clean_line(&host.name, veil_call::app_msg::MAX_NAME_CHARS);
        host.email = clean_line(&host.email, 254);
    }
    if event.start.minutes_until(event.end) > MAX_MINUTES * 14 {
        event.end = event.start.add_minutes(MAX_MINUTES * 14);
    }
    event.reminder_minutes = event.reminder_minutes.filter(|m| *m <= MAX_REMINDER);
    event.imported = String::from("ics");
    event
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
fn new_uid() -> String {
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
mod tests {
    use super::*;

    fn at(y: i32, m: u8, d: u8, h: u8, min: u8) -> DateTime {
        DateTime::new(Date::new(y, m, d).unwrap(), h, min, 0).unwrap()
    }

    fn draft(title: &str, start: DateTime) -> Draft {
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
        assert!(store.due(at(2026, 12, 7, 9, 44)).is_empty());
        let due = store.due(at(2026, 12, 7, 9, 45));
        assert_eq!(due.len(), 1);
        assert_eq!((due[0].id, due[0].minutes, due[0].hosting), (id, 15, true));
        assert_eq!(store.due(at(2026, 12, 7, 10, 10)).len(), 1);
        assert!(store.due(at(2026, 12, 7, 10, 11)).is_empty());
        store.dismiss(id, Date::new(2026, 12, 7).unwrap());
        assert!(store.due(at(2026, 12, 7, 9, 50)).is_empty());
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
        let event = &theirs[0].event;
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
        if let Ok(report) = store.import(ics.as_bytes()) {
            assert_eq!(report.added, 1);
            let event = &store.between(
                Date::new(2026, 12, 7).unwrap(),
                Date::new(2026, 12, 7).unwrap(),
            )[0]
            .event;
            assert!(event.title.chars().count() <= MAX_TITLE);
        }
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

    fn temp_dir(name: &str) -> PathBuf {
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
            "Agenda https://example.org/doc\nJoin: veil:~AbC123 or (VEIL://join/x) ok".into();
        let id = store.put(None, &plan, "Max").unwrap();
        let notes = &store.get(id).unwrap().description;
        assert!(!notes.to_lowercase().contains("veil:"), "{notes}");
        assert!(
            notes.contains("https://example.org/doc"),
            "other links stay"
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

        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:b\r\nDTSTART:20261207T090000\r\nDTEND:20261207T100000\r\nSUMMARY:x\r\nDESCRIPTION:Use veil:~secret\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        store.import(ics.as_bytes()).unwrap();
        let day = Date::new(2026, 12, 7).unwrap();
        let imported = &store.between(day, day)[0].event;
        assert!(!imported.description.contains("veil:"));
    }

    #[test]
    fn a_long_uid_is_skipped_not_cut_and_a_repeat_still_updates() {
        let mut store = Store::open(None);
        let event = |uid: &str, title: &str| {
            format!(
                "BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTART:20261207T090000\r\nDTEND:20261207T100000\r\nSUMMARY:{title}\r\nEND:VEVENT\r\n"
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
        assert_eq!(store.due(at(2026, 12, 7, 9, 50)).len(), 1);
    }

    #[test]
    fn a_reminder_days_ahead_comes_due() {
        let mut store = Store::open(None);
        let mut plan = draft("Offsite", at(2026, 12, 10, 9, 0));
        plan.reminder = None;
        let id = store.put(None, &plan, "Max").unwrap();
        store.events[0].reminder_minutes = Some(3 * 24 * 60);
        let due = store.due(at(2026, 12, 7, 9, 0));
        assert_eq!(due.len(), 1);
        assert_eq!((due[0].id, due[0].minutes), (id, 3 * 24 * 60));
    }

    #[test]
    fn the_invitation_gives_the_occurrence_chosen() {
        let mut store = Store::open(None);
        let id = store
            .put(None, &draft("Weekly", at(2026, 12, 7, 9, 0)), "Max")
            .unwrap();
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
        assert_eq!(settings.default_reminder, None);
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
}
