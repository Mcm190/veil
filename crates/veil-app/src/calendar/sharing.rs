//! iCalendar interchange and plain-text invitations.

use super::{
    HOW_TO_JOIN, Imported, MAX_EVENTS, MAX_ICS, MAX_IMPORT, Store, hosting, people,
    store::{clean_event, new_uid, schedule_changed},
    valid_uid, zone,
};
use mailcraft_model::{Event, Id, zoned};
use mailcraft_time::{Date, DateTime, Timestamp, Zone};
use std::collections::HashSet;

impl Store {
    /// The meeting as an `.ics` file with its original zone when known and joining instructions.
    pub fn export(&self, id: Id) -> Option<String> {
        self.export_in(id, zone())
    }

    pub(super) fn export_in(&self, id: Id, here: Zone) -> Option<String> {
        let mut event = self.get(id)?.clone();
        let clock = hosted_zone(&event).unwrap_or(here);
        if hosting(&event)
            && let Some(address) = veil_organizer_address(&event.uid)
        {
            let organizer = event.organizer.get_or_insert_with(Default::default);
            organizer.email = address;
        }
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
        Some(mailcraft_ical::write_in(&[&event], &[], &opts, Some(clock)))
    }

    /// Only replace a received meeting when both UID and organizer match. A UID alone
    /// cannot establish that an organizerless file is an update from the same source.
    pub fn import(&mut self, bytes: &[u8]) -> Result<Imported, String> {
        self.import_in(bytes, zone())
    }

    pub(super) fn import_in(&mut self, bytes: &[u8], here: Zone) -> Result<Imported, String> {
        if bytes.len() > MAX_ICS {
            return Err(String::from("That file is too large for a calendar file."));
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| String::from("That file is not a calendar (.ics) file."))?;
        let file = mailcraft_ical::parse_events(text, &|ts| here.offset_at(ts), MAX_IMPORT + 1);
        if file.events.is_empty() {
            return Err(String::from("That file has no meetings in it."));
        }
        let mut report = Imported {
            notes: file.notes,
            ..Imported::default()
        };
        let truncated = file.events.len() > MAX_IMPORT;
        let mut before = None;
        let mut moved = HashSet::new();
        let mut full = false;
        let mut unmatched_organizer = false;
        for mut incoming in file.events.into_iter().take(MAX_IMPORT) {
            let uid = incoming.uid.trim();
            if !valid_uid(uid) {
                // Cut or cleaned, it could match a different meeting: leave it out.
                report.skipped += 1;
                let note =
                    String::from("A meeting with an over-long or malformed ID was left out.");
                if !report.notes.contains(&note) {
                    report.notes.push(note);
                }
                continue;
            }
            incoming.uid = uid.to_owned();
            incoming.imported = String::from("ics");
            let mut incoming = clean_event(incoming, here);
            let uid = incoming.uid.clone();
            let same = (!uid.is_empty())
                .then(|| self.events.iter().position(|e| e.uid == uid))
                .flatten();
            if let Some(index) = same {
                if hosting(&self.events[index]) {
                    report.skipped += 1;
                    continue;
                }
                if !same_organizer(&self.events[index], &incoming) {
                    unmatched_organizer = true;
                    report.skipped += 1;
                    continue;
                }
            } else if self.events.len() >= MAX_EVENTS {
                full = true;
                report.skipped += 1;
                continue;
            }

            // Only the first accepted meeting needs to bring both schedules onto the same clock.
            before.get_or_insert_with(|| {
                self.follow_zone(here);
                self.snapshot()
            });
            if let Some(index) = same {
                let previous = &self.events[index];
                let id = previous.id;
                if self.received_reminders.contains(&id) {
                    incoming.reminder_minutes = previous.reminder_minutes;
                }
                if schedule_changed(previous, &incoming) {
                    moved.insert(id);
                }
                self.events[index] = Event { id, ..incoming };
                report.updated += 1;
            } else {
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
        if unmatched_organizer {
            report.notes.insert(
                0,
                String::from(
                    "An update was skipped because it has no matching organizer. A meeting ID alone cannot confirm which meeting to replace.",
                ),
            );
        }
        if full {
            report.notes.insert(
                0,
                format!("Your calendar holds {MAX_EVENTS} meetings. Delete some to add the rest."),
            );
        }
        if truncated {
            report.notes.insert(0, format!(
                "Only the first {MAX_IMPORT} meetings were read. Split the file to import the rest."
            ));
        }
        if let Some(before) = before {
            self.finish_change(before)?;
            // Update dismissals only after the changes are saved.
            for id in moved {
                self.clear_dismissals(id);
            }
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
        let (start, end) = occurrence_times_in(event, day, zone);
        let (start_ts, _) = occurrence_instants(event, day, (start, end), zone);
        let offset = zone.offset_at(start_ts);
        let end_label = if end.date == start.date {
            end.time_short(twelve)
        } else {
            format!("{}, {}", end.date.long(), end.time_short(twelve))
        };
        let mut text = format!(
            "{}\n{}, {} – {end_label} ({})\n",
            event.title,
            start.date.long(),
            start.time_short(twelve),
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

/// A stable, non-deliverable organizer address for Veil-generated meeting UIDs.
fn veil_organizer_address(uid: &str) -> Option<String> {
    let id = uid.strip_suffix("@veil")?;
    (id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit()))
        .then(|| format!("{id}@veil.invalid"))
}

/// Compare organizer metadata to prevent accidental UID collisions across organizers.
fn same_organizer(previous: &Event, incoming: &Event) -> bool {
    match (&previous.organizer, &incoming.organizer) {
        // Existing exports lacked the stable address. Take it when the old organizer
        // name matches, or when the original Veil meeting was sent without a name.
        (old, Some(new))
            if old
                .as_ref()
                .is_none_or(|a| a.email.is_empty() && a.name == new.name)
                && veil_organizer_address(&previous.uid).as_ref() == Some(&new.email) =>
        {
            true
        }
        (Some(a), Some(b)) if a.email.is_empty() && b.email.is_empty() => a.name == b.name,
        (Some(a), Some(b)) => a.email.eq_ignore_ascii_case(&b.email),
        _ => false,
    }
}

/// Veil's own single meetings keep their wall times in the original zone.
pub(super) fn hosted_zone(event: &Event) -> Option<Zone> {
    if hosting(event) && event.recurrence.is_none() {
        event.zone()
    } else {
        None
    }
}

pub(super) fn occurrence_times_in(event: &Event, day: Date, here: Zone) -> (DateTime, DateTime) {
    if let Some(original) = hosted_zone(event) {
        let (start, end) = event.instants(&|ts| original.offset_at(ts));
        (here.wall(start), here.wall(end))
    } else if event.recurrence.is_some() && event.zone().is_some() {
        event.occurrence_times(day, &|ts| here.offset_at(ts))
    } else {
        let days = event.start.date.days_until(day);
        (event.start.add_days(days), event.end.add_days(days))
    }
}

/// Resolve an occurrence's local times to actual instants, including the repeated clock hour.
pub(super) fn occurrence_instants(
    event: &Event,
    day: Date,
    (start, end): (DateTime, DateTime),
    here: Zone,
) -> (Timestamp, Timestamp) {
    let offset_at = |instant| here.offset_at(instant);
    if let Some(original) = hosted_zone(event) {
        event.instants(&|ts| original.offset_at(ts))
    } else if event.recurrence.is_some() && event.zone().is_some() {
        let start = event.occurrence_instant(day, &offset_at);
        let (first_start, first_end) = event.instants(&offset_at);
        (start, start + (first_end - first_start))
    } else {
        let first = day == event.start.date;
        (
            zoned::instant_of(start, first && event.start_repeated, &offset_at),
            zoned::instant_of(end, first && event.end_repeated, &offset_at),
        )
    }
}
