//! The macOS calendar store (EventKit): every account the user added to the
//! Calendar app (Google, Exchange/Microsoft 365, iCloud, CalDAV). Read
//! locally; Wisp makes no network request for it. macOS asks the user once
//! for calendar access.

use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use chrono::{DateTime, TimeZone, Utc};
use objc2::runtime::Bool;
use objc2_event_kit::{EKAuthorizationStatus, EKEntityType, EKEventStatus, EKEventStore, EKParticipant, EKParticipantStatus, EKParticipantType};
use objc2_foundation::{NSDate, NSError};

use crate::{clean, find_join_url, Attendee, CalendarError, Event, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Granted,
    NotAsked,
    Denied,
}

pub fn access() -> Access {
    let status = unsafe { EKEventStore::authorizationStatusForEntityType(EKEntityType::Event) };
    match status {
        EKAuthorizationStatus::FullAccess => Access::Granted,
        EKAuthorizationStatus::NotDetermined => Access::NotAsked,
        _ => Access::Denied,
    }
}

/// Shows the macOS permission prompt (once); true when access is granted.
pub fn request_access() -> bool {
    if access() == Access::Granted {
        return true;
    }
    let store = unsafe { EKEventStore::new() };
    let (tx, rx) = mpsc::channel::<bool>();
    let block = RcBlock::new(move |granted: Bool, _err: *mut NSError| {
        let _ = tx.send(granted.as_bool());
    });
    unsafe {
        if objc2::available!(macos = 14.0) {
            store.requestFullAccessToEventsWithCompletion(RcBlock::as_ptr(&block));
        } else {
            #[allow(deprecated)]
            store.requestAccessToEntityType_completion(EKEntityType::Event, RcBlock::as_ptr(&block));
        }
    }
    rx.recv_timeout(Duration::from_secs(300)).unwrap_or(false)
}

fn to_utc(d: &NSDate) -> DateTime<Utc> {
    let secs = d.timeIntervalSince1970();
    Utc.timestamp_opt(secs.floor() as i64, 0).single().unwrap_or_default()
}

fn ns_date(t: DateTime<Utc>) -> objc2::rc::Retained<NSDate> {
    NSDate::dateWithTimeIntervalSince1970(t.timestamp() as f64)
}

/// Events in `[from, to)` from every calendar on this Mac.
pub fn events(from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<Event>> {
    if access() != Access::Granted {
        return Err(CalendarError::Other("Wisp doesn't have access to your calendars. Allow it in System Settings → Privacy & Security → Calendars.".into()));
    }
    let mut out = Vec::new();
    unsafe {
        let store = EKEventStore::new();
        let predicate = store.predicateForEventsWithStartDate_endDate_calendars(&ns_date(from), &ns_date(to), None);
        let found = store.eventsMatchingPredicate(&predicate);
        for ev in found.iter() {
            if ev.status() == EKEventStatus::Canceled {
                continue;
            }
            let mut declined = false;
            let mut person = |p: &EKParticipant| -> Option<Attendee> {
                let kind = p.participantType();
                if kind == EKParticipantType::Room || kind == EKParticipantType::Resource {
                    return None;
                }
                if p.isCurrentUser() && p.participantStatus() == EKParticipantStatus::Declined {
                    declined = true;
                }
                let url = p.URL().absoluteString().map(|s| s.to_string()).unwrap_or_default();
                let email = url.strip_prefix("mailto:").map(|e| clean(e, 200).to_lowercase()).filter(|e| e.contains('@'));
                Some(Attendee { name: p.name().map(|n| clean(&n.to_string(), 120)).filter(|n| !n.is_empty()), email, organizer: false })
            };
            let organizer = ev.organizer().and_then(|o| person(&o));
            let invited: Vec<Attendee> = ev.attendees().map(|a| a.to_vec()).unwrap_or_default().iter().filter_map(|p| person(p)).collect();
            if declined {
                continue;
            }
            let attendees = crate::people(organizer, invited);
            let start = to_utc(&ev.startDate());
            let end = to_utc(&ev.endDate());
            let location = ev.location().map(|l| clean(&l.to_string(), 200)).filter(|l| !l.is_empty());
            let notes = ev.notes().map(|n| n.to_string());
            let join_url = ev
                .URL()
                .and_then(|u| u.absoluteString())
                .and_then(|u| find_join_url(&u.to_string()))
                .or_else(|| location.as_deref().and_then(find_join_url))
                .or_else(|| notes.as_deref().and_then(find_join_url));
            let id = ev.calendarItemExternalIdentifier().map(|s| s.to_string()).or_else(|| ev.eventIdentifier().map(|s| s.to_string())).unwrap_or_default();
            out.push(Event {
                uid: format!("{id}@{}", start.timestamp()),
                title: clean(&ev.title().to_string(), 200),
                start,
                end,
                all_day: ev.isAllDay(),
                location,
                join_url,
                attendees,
                calendar: ev.calendar().map(|c| clean(&c.title().to_string(), 80)).unwrap_or_default(),
                agenda: notes.as_deref().and_then(crate::agenda),
            });
        }
    }
    for e in &mut out {
        if e.title.is_empty() {
            e.title = "Untitled event".into();
        }
    }
    Ok(crate::tidy(out, from, to))
}
