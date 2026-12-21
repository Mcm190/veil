//! Your calendar (CAL-01): meetings planned on this device, kept between runs, sent to other
//! people as `.ics` files and brought in from theirs.
//!
//! Purpose: the model is MailCraft's, shared rather than copied: [`mailcraft_model::Event`] for
//! a meeting, `mailcraft-time` for dates, clocks and the system's zone, and `mailcraft-ical` to
//! read and write iCalendar text. [`Settings`] are MailCraft's calendar options under the same
//! names (working days and hours, first day of the week, 12-hour clock, time scale, default
//! reminder). Reminders appear at most five minutes before the start. Veil saves the calendar
//! in `calendar.json` in its folder. The screen is `screens/calendar.rs`.
//!
//! Invariants:
//! - A meeting holds a plan only: never an invite link, key or ticket. Veil invites are signed,
//!   expire and work once, so the host makes a fresh one when the meeting starts and sends it
//!   then. An `.ics` file Veil writes says so in its description. A `veil:` link typed or
//!   imported into notes is replaced with [`INVITE_REMOVED`] before it is kept.
//! - One-off hosted meetings use their original zone. Hosted series use the calendar's
//!   clock. When the device zone changes, [`Store::follow_zone`] rebases received timed
//!   meetings from the saved zone to preserve their instants.
//! - Imported text is hostile: it is capped at [`MAX_ICS`] bytes and [`MAX_IMPORT`] events,
//!   every text field is trimmed to a fixed length, and the reader never panics.
//! - The file is capped at [`MAX_FILE`] and [`MAX_EVENTS`]; a save that would pass the cap is
//!   refused, so a saved file always loads again. One that does not load is set aside as
//!   `calendar.json.bad` (or `.bad-2`, ...), never over an earlier copy; if it cannot be set
//!   aside, nothing is saved over it.
//! - A change is kept only once it is saved. A conflicting write reloads the newer saved
//!   calendar and asks the user to review it before trying again.
//! - Nothing here touches the network.

use std::collections::HashSet;
use std::path::PathBuf;

use mailcraft_model::{Event, Id, Occurrence};
use mailcraft_time::{Date, DateTime, Timestamp, Weekday, Zone};
use serde::{Deserialize, Serialize};

mod reminders;
mod sharing;
mod store;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod review_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod zone_tests;

const FILE: &str = "calendar.json";
// This envelope embeds MailCraft's Event serde layout. Bump this version and add a
// migration when changing the pinned MailCraft revision.
const FILE_FORMAT_VERSION: u32 = 2;
/// Maximum serialized size, independent of the meeting count limit.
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
/// Imported meetings may span up to two weeks.
const MAX_IMPORTED_MINUTES: i64 = 14 * MAX_MINUTES;
/// How long a meeting may be offered as starting after it began, in minutes.
const LATE: i64 = 10;
/// How long before the start a reminder shows, in minutes: the "starting soon" window. Any
/// longer reminder, such as an imported one, shows this long before.
pub const CAPSULE_LEAD: u32 = 5;
/// MailCraft's time scales: the minutes one row of the hours stands for.
pub const TIME_SCALES: [u8; 4] = [60, 30, 15, 10];
/// The reminder choices, in minutes before the start. No more than [`CAPSULE_LEAD`], since that
/// is the earliest a reminder shows.
pub const REMINDERS: [u32; 2] = [0, CAPSULE_LEAD];
/// The meeting lengths offered, in minutes.
pub const LENGTHS: [i64; 7] = [15, 30, 45, 60, 90, 120, 180];
/// Longest meeting ID on disk or in an import. Cutting a UID could merge unrelated meetings.
const MAX_UID: usize = 255;
/// The longest reminder an imported meeting keeps, in minutes: a week.
const MAX_REMINDER: u32 = 7 * 24 * 60;
/// What replaces a Veil invite link found in a meeting's notes.
pub const INVITE_REMOVED: &str =
    "[Veil invite link removed: the host sends a fresh one when the meeting starts]";
/// What a meeting description sent from Veil ends with.
pub const HOW_TO_JOIN: &str = "Join with Veil. The host sends the invite link when the meeting starts; Veil invites expire and work once.";

/// MailCraft's calendar options (`mailcraft_engine::Prefs`) with Veil's reminder window.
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
    /// The Week segment can show just the configured working days.
    pub work_week_only: bool,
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
            default_reminder: Some(CAPSULE_LEAD),
            time_scale: 30,
            week_numbers: false,
            work_week_only: false,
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
        // A longer choice from an earlier version becomes the longest that shows, not none.
        self.default_reminder = self.default_reminder.map(|m| m.min(CAPSULE_LEAD));
        self
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct CalendarFile {
    #[serde(default = "calendar_format_version")]
    format_version: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    zone: String,
    settings: Settings,
    events: Vec<Event>,
    received_reminders: std::collections::BTreeSet<Id>,
}

fn calendar_format_version() -> u32 {
    1 // Files with no version predate the versioned envelope.
}

/// One occurrence of a meeting in a range, with the meeting it is of.
#[derive(Clone, Debug)]
pub struct Shown<'a> {
    pub event: &'a Event,
    pub at: Occurrence,
}

/// A meeting whose reminder is due.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due {
    pub id: Id,
    pub day: Date,
    pub title: String,
    pub start: DateTime,
    pub starts_at: Timestamp,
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
    /// Set when saving could overwrite calendar data we did not load or preserve.
    blocked: Option<String>,
    revision: Option<[u8; 32]>,
    refresh: store::DiskRefresh,
    dir: Option<PathBuf>,
    /// The zone name that non-hosted timed events in `events` are currently written in.
    stored_zone: String,
    pub settings: Settings,
    events: Vec<Event>,
    /// Meetings whose imported alarm the user has changed locally.
    received_reminders: std::collections::BTreeSet<Id>,
    /// Why the file did not load or save; shown on the calendar.
    pub problem: Option<String>,
    /// Reminders dismissed this run, by meeting and day.
    dismissed: HashSet<(Id, Date)>,
    due_cache: Option<reminders::DueCache>,
    meeting_days_cache: store::MeetingDaysCache,
    occurrence_cache: store::OccurrenceCache,
}

/// The displayed dates and times of the selected occurrence.
pub fn occurrence_times(event: &Event, day: Date) -> (DateTime, DateTime) {
    sharing::occurrence_times_in(event, day, zone())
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

/// The same ID rules apply to imported events and saved snapshots, including conflict reloads.
fn valid_uid(uid: &str) -> bool {
    uid.chars().count() <= MAX_UID && !uid.chars().any(char::is_control)
}

fn trim_chars(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

/// `title` without control characters, cut to `max` characters: what any field keeps.
fn clean_line(text: &str, max: usize) -> String {
    redact_text(text, max, false)
}

fn clean_notes(text: &str) -> String {
    redact_text(text, MAX_NOTES, true)
}

fn redact_text(text: &str, max: usize, multiline: bool) -> String {
    let normalized: String = text
        .trim()
        .chars()
        .take(max)
        .map(|c| {
            if (c.is_control() && !(multiline && c == '\n')) || matches!(c, '\u{200b}' | '\u{feff}')
            {
                ' '
            } else {
                c
            }
        })
        .collect();
    trim_chars(&without_invites(&normalized), max)
}

/// Replace Veil URI payloads while preserving surrounding prose and punctuation.
fn without_invites(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let lower = text.to_ascii_lowercase();
    let mut copied = 0;
    for (start, prefix) in lower.match_indices("veil:") {
        let before = &text[..start];
        if start < copied || before.ends_with(|c: char| c.is_alphanumeric()) {
            continue;
        }
        let token_prefix = lower[..start]
            .rsplit(|c: char| c.is_whitespace() || "(<[".contains(c))
            .next()
            .unwrap_or_default();
        if token_prefix.ends_with('/')
            && (token_prefix.starts_with("https://") || token_prefix.starts_with("http://"))
        {
            continue;
        }
        let payload = start + prefix.len();
        let end = text[payload..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '~' | '/')))
            .map_or(text.len(), |n| payload + n);
        if end > payload {
            out.push_str(&text[copied..start]);
            out.push_str(INVITE_REMOVED);
            let opening = before.len() - before.trim_end_matches('_').len();
            let link_body = &text[payload..end];
            let closing = link_body.len() - link_body.trim_end_matches('_').len();
            if opening > 0 && closing >= opening {
                out.push_str(&text[end - opening..end]);
            }
            copied = end;
        }
    }
    out.push_str(&text[copied..]);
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

/// The last day a meeting from `start` to `end` covers: one that ends at midnight, as an
/// all-day meeting does, does not reach the day it ends on.
pub fn last_day(start: DateTime, end: DateTime) -> Date {
    if end > start && end == DateTime::at_midnight(end.date) {
        end.date.add_days(-1)
    } else {
        end.date.max(start.date)
    }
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
