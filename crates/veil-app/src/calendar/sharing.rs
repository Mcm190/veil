//! iCalendar interchange and plain-text invitations.

use super::{
    HOW_TO_JOIN, Imported, MAX_EVENTS, MAX_ICS, MAX_IMPORT, MAX_MINUTES, MAX_PEOPLE, MAX_REMINDER,
    MAX_TITLE, MAX_UID, Store, clean_line, clean_notes, hosting, people, store::new_uid, zone,
};
use mailcraft_model::{Event, Id, zoned};
use mailcraft_time::{Date, DateTime, Timestamp, Zone};

fn offset_at(ts: Timestamp) -> i32 {
    zone().offset_at(ts)
}

impl Store {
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
        if report.added + report.updated > 0 {
            if let Err(why) = self.save() {
                (self.events, self.settings) = before;
                return Err(why);
            }
            self.due_cache = None;
        }
        Ok(report)
    }

    /// A plain invitation to paste into a chat or an email: what, when (the occurrence on
    /// `day`, with the zone), who hosts, and how to join.
    pub fn invitation(&self, id: Id, day: Date) -> Option<String> {
        self.invitation_in(id, day, zone())
    }

    pub(super) fn invitation_in(&self, id: Id, day: Date, zone: Zone) -> Option<String> {
        let event = self.get(id)?;
        let twelve = self.settings.twelve_hour;
        let start = DateTime {
            date: day,
            ..event.start
        };
        let end = event.end.add_days(event.start.date.days_until(day));
        let repeated = day == event.start.date && event.start_repeated;
        let start_ts = zoned::instant_of(start, repeated, &|instant| zone.offset_at(instant));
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
fn zone_label(zone: Zone, offset_minutes: i32) -> String {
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
