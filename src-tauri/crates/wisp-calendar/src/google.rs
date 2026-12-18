//! Google Calendar (read-only): the calendars shown in the user's Google
//! Calendar, expanded into single events.

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use serde::Deserialize;

use crate::oauth::Provider;
use crate::{clean, find_join_url, Attendee, CalendarError, Event, Result};

const API: &str = "https://www.googleapis.com/calendar/v3";

pub fn provider(client_id: String, client_secret: Option<String>) -> Provider {
    Provider {
        name: "Google",
        authorize_url: "https://accounts.google.com/o/oauth2/v2/auth",
        token_url: "https://oauth2.googleapis.com/token",
        client_id,
        client_secret,
        scopes: "https://www.googleapis.com/auth/calendar.readonly",
        extra: &[("access_type", "offline"), ("prompt", "consent")],
        redirect_host: "127.0.0.1",
    }
}

fn get<T: serde::de::DeserializeOwned>(token: &str, url: &str, query: &[(&str, &str)]) -> Result<T> {
    let mut req = crate::agent().get(url).header("Authorization", &format!("Bearer {token}"));
    for (k, v) in query {
        req = req.query(k, v);
    }
    let mut resp = req.call().map_err(crate::http_err)?;
    match resp.status().as_u16() {
        200 => resp.body_mut().read_json().map_err(|e| CalendarError::Parse(format!("Google Calendar sent something unexpected: {e}"))),
        401 => Err(CalendarError::Unauthorized),
        403 => Err(CalendarError::Http("Google didn't allow reading this calendar. Connect it again and allow calendar access.".into())),
        s => Err(CalendarError::Http(format!("Google Calendar answered {s}."))),
    }
}

#[derive(Deserialize)]
struct Primary {
    id: String,
}

/// The signed-in account (its primary calendar's id is the email).
pub fn account(token: &str) -> Result<String> {
    Ok(get::<Primary>(token, &format!("{API}/calendars/primary"), &[])?.id)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CalendarList {
    #[serde(default)]
    items: Vec<CalendarEntry>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CalendarEntry {
    id: String,
    summary: Option<String>,
    summary_override: Option<String>,
    #[serde(default)]
    selected: bool,
    #[serde(default)]
    primary: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct When {
    date_time: Option<String>,
    date: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Person {
    email: Option<String>,
    display_name: Option<String>,
    #[serde(default, rename = "self")]
    is_self: bool,
    #[serde(default)]
    resource: bool,
    response_status: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EntryPoint {
    entry_point_type: Option<String>,
    uri: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Conference {
    #[serde(default)]
    entry_points: Vec<EntryPoint>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GEvent {
    id: String,
    status: Option<String>,
    summary: Option<String>,
    #[serde(default)]
    start: When,
    #[serde(default)]
    end: When,
    location: Option<String>,
    description: Option<String>,
    hangout_link: Option<String>,
    conference_data: Option<Conference>,
    #[serde(default)]
    attendees: Vec<Person>,
    organizer: Option<Person>,
    event_type: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Events {
    #[serde(default)]
    items: Vec<GEvent>,
    next_page_token: Option<String>,
}

fn when(w: &When) -> Option<(DateTime<Utc>, bool)> {
    if let Some(dt) = &w.date_time {
        return DateTime::parse_from_rfc3339(dt).ok().map(|d| (d.with_timezone(&Utc), false));
    }
    let d = NaiveDate::parse_from_str(w.date.as_deref()?, "%Y-%m-%d").ok()?;
    chrono::Local.from_local_datetime(&d.and_hms_opt(0, 0, 0)?).earliest().map(|t| (t.with_timezone(&Utc), true))
}

fn convert(e: GEvent, calendar: &str) -> Option<Event> {
    if e.status.as_deref() == Some("cancelled") {
        return None;
    }
    // Working location, out of office and focus time aren't meetings.
    if e.event_type.as_deref().is_some_and(|t| t != "default") {
        return None;
    }
    if e.attendees.iter().any(|a| a.is_self && a.response_status.as_deref() == Some("declined")) {
        return None;
    }
    let (start, all_day) = when(&e.start)?;
    let end = when(&e.end).map(|w| w.0).unwrap_or(start);
    let video = e.conference_data.as_ref().and_then(|c| c.entry_points.iter().find(|p| p.entry_point_type.as_deref() == Some("video")).and_then(|p| p.uri.clone()));
    let join_url = video
        .filter(|u| u.starts_with("https://"))
        .or(e.hangout_link.filter(|u| u.starts_with("https://")))
        .or_else(|| e.location.as_deref().and_then(find_join_url))
        .or_else(|| e.description.as_deref().and_then(find_join_url));
    let mut attendees: Vec<Attendee> = Vec::new();
    for p in e.organizer.iter().chain(e.attendees.iter()) {
        if p.resource {
            continue;
        }
        let email = p.email.as_deref().map(|m| clean(m, 200).to_lowercase()).filter(|m| m.contains('@') && !m.ends_with("calendar.google.com"));
        let a = Attendee { name: p.display_name.as_deref().map(|n| clean(n, 120)).filter(|n| !n.is_empty()), email };
        if a.label().is_some() && !attendees.iter().any(|o| o.email.is_some() && o.email == a.email) {
            attendees.push(a);
        }
    }
    attendees.truncate(100);
    Some(Event {
        uid: e.id,
        title: e.summary.map(|s| clean(&s, 200)).filter(|s| !s.is_empty()).unwrap_or_else(|| "Untitled event".into()),
        start,
        end,
        all_day,
        location: e.location.map(|l| clean(&l, 200)).filter(|l| !l.is_empty()),
        join_url,
        attendees,
        calendar: calendar.to_string(),
    })
}

/// Events in `[from, to)` from every calendar the user shows in Google Calendar.
pub fn events(token: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<Event>> {
    let mut calendars = Vec::new();
    let mut page: Option<String> = None;
    loop {
        let mut q = vec![("minAccessRole", "reader"), ("maxResults", "250")];
        if let Some(p) = &page {
            q.push(("pageToken", p));
        }
        let list: CalendarList = get(token, &format!("{API}/users/me/calendarList"), &q)?;
        calendars.extend(list.items.into_iter().filter(|c| c.selected || c.primary));
        match list.next_page_token {
            Some(t) if calendars.len() < 100 => page = Some(t),
            _ => break,
        }
    }
    let (min, max) = (from.to_rfc3339(), to.to_rfc3339());
    let mut out = Vec::new();
    for c in calendars.iter().take(25) {
        let name = clean(c.summary_override.as_deref().or(c.summary.as_deref()).unwrap_or("Google Calendar"), 80);
        let url = format!("{API}/calendars/{}/events", url::form_urlencoded::byte_serialize(c.id.as_bytes()).collect::<String>());
        let mut page: Option<String> = None;
        for _ in 0..8 {
            let mut q = vec![("timeMin", min.as_str()), ("timeMax", max.as_str()), ("singleEvents", "true"), ("orderBy", "startTime"), ("maxResults", "250")];
            if let Some(p) = &page {
                q.push(("pageToken", p));
            }
            let ev: Events = get(token, &url, &q)?;
            out.extend(ev.items.into_iter().filter_map(|e| convert(e, &name)));
            match ev.next_page_token {
                Some(t) => page = Some(t),
                None => break,
            }
        }
    }
    Ok(crate::tidy(out, from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_meetings_and_skips_the_rest() {
        let items: Events = serde_json::from_str(r#"{"items":[
          {"id":"a","summary":"Design review","start":{"dateTime":"2026-12-18T15:00:00+05:30"},"end":{"dateTime":"2026-12-18T16:00:00+05:30"},
           "hangoutLink":"https://meet.google.com/abc-defg-hij",
           "organizer":{"email":"Priya@example.com","displayName":"Priya Raman"},
           "attendees":[{"email":"priya@example.com","displayName":"Priya Raman"},{"email":"me@example.com","self":true,"responseStatus":"accepted"},{"email":"room@resource.calendar.google.com","resource":true}]},
          {"id":"b","summary":"Skipped","start":{"dateTime":"2026-12-18T10:00:00Z"},"end":{"dateTime":"2026-12-18T11:00:00Z"},
           "attendees":[{"email":"me@example.com","self":true,"responseStatus":"declined"}]},
          {"id":"c","eventType":"outOfOffice","start":{"date":"2026-12-19"},"end":{"date":"2026-12-20"}},
          {"id":"d","status":"cancelled"}
        ]}"#).unwrap();
        let ev: Vec<Event> = items.items.into_iter().filter_map(|e| convert(e, "Work")).collect();
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].start.to_rfc3339(), "2026-12-18T09:30:00+00:00");
        assert_eq!(ev[0].join_url.as_deref(), Some("https://meet.google.com/abc-defg-hij"));
        let emails: Vec<_> = ev[0].attendees.iter().filter_map(|a| a.email.as_deref()).collect();
        assert_eq!(emails, ["priya@example.com", "me@example.com"]);
    }
}
