//! Calendar events (FR-18.01): the upcoming meetings from connected
//! calendars, and the attendees and agenda remembered on meetings recorded
//! during one.

use rusqlite::{params, Row};
use serde::{Deserialize, Serialize};

use crate::{Db, Result};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    /// `<source>:<uid>`, unique across sources.
    pub id: String,
    pub source_id: String,
    pub uid: String,
    pub title: String,
    /// RFC 3339, UTC.
    pub starts_at: String,
    pub ends_at: String,
    pub all_day: bool,
    pub location: Option<String>,
    pub join_url: Option<String>,
    /// JSON array of `{name, email, organizer?}`.
    pub attendees: String,
    pub calendar: String,
    /// The invite's description as plain text (untrusted).
    pub agenda: Option<String>,
}

/// The calendar event a meeting was recorded during, as remembered on it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MeetingInvite {
    pub event_title: Option<String>,
    /// JSON array of `{name, email, organizer?}`.
    pub attendees: String,
    pub agenda: Option<String>,
}

fn row(r: &Row) -> rusqlite::Result<CalendarEvent> {
    Ok(CalendarEvent {
        id: r.get(0)?,
        source_id: r.get(1)?,
        uid: r.get(2)?,
        title: r.get(3)?,
        starts_at: r.get(4)?,
        ends_at: r.get(5)?,
        all_day: r.get::<_, i64>(6)? != 0,
        location: r.get(7)?,
        join_url: r.get(8)?,
        attendees: r.get(9)?,
        calendar: r.get(10)?,
        agenda: r.get(11)?,
    })
}

const COLUMNS: &str = "id, source_id, uid, title, starts_at, ends_at, all_day, location, join_url, attendees, calendar, agenda";

impl Db {
    /// Replaces one source's events with a fresh sync.
    pub fn replace_calendar_events(&self, source_id: &str, events: &[CalendarEvent]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM calendar_events WHERE source_id = ?1", [source_id])?;
        {
            let mut stmt = tx.prepare(&format!("INSERT OR REPLACE INTO calendar_events ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"))?;
            for e in events {
                stmt.execute(params![
                    format!("{source_id}:{}", e.uid),
                    source_id,
                    e.uid,
                    e.title,
                    e.starts_at,
                    e.ends_at,
                    e.all_day as i64,
                    e.location,
                    e.join_url,
                    e.attendees,
                    e.calendar,
                    e.agenda
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_calendar_source(&self, source_id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM calendar_events WHERE source_id = ?1", [source_id])?;
        Ok(())
    }

    /// Events overlapping `[from, to)` (RFC 3339 UTC strings), by start time.
    pub fn calendar_events_between(&self, from: &str, to: &str) -> Result<Vec<CalendarEvent>> {
        let mut stmt = self.conn.prepare(&format!("SELECT {COLUMNS} FROM calendar_events WHERE ends_at > ?1 AND starts_at < ?2 ORDER BY starts_at, title"))?;
        let rows = stmt.query_map([from, to], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn calendar_event(&self, id: &str) -> Result<Option<CalendarEvent>> {
        use rusqlite::OptionalExtension;
        Ok(self.conn.query_row(&format!("SELECT {COLUMNS} FROM calendar_events WHERE id = ?1"), [id], row).optional()?)
    }

    /// Links a meeting to the calendar event it was recorded during.
    pub fn set_meeting_calendar(&self, meeting_id: &str, event_title: &str, attendees_json: &str, agenda: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE meetings SET calendar_event = ?2, calendar_attendees = ?3, calendar_agenda = ?4 WHERE id = ?1",
            params![meeting_id, event_title, attendees_json, agenda],
        )?;
        Ok(())
    }

    /// The calendar event a meeting was recorded during (empty when none).
    pub fn meeting_invite(&self, meeting_id: &str) -> Result<MeetingInvite> {
        Ok(self.conn.query_row(
            "SELECT calendar_event, calendar_attendees, calendar_agenda FROM meetings WHERE id = ?1",
            [meeting_id],
            |r| Ok(MeetingInvite { event_title: r.get(0)?, attendees: r.get(1)?, agenda: r.get(2)? }),
        )?)
    }

    /// The attendees (JSON array) of the event a meeting was recorded during.
    pub fn meeting_calendar_attendees(&self, meeting_id: &str) -> Result<String> {
        Ok(self.conn.query_row("SELECT calendar_attendees FROM meetings WHERE id = ?1", [meeting_id], |r| r.get(0))?)
    }
}
