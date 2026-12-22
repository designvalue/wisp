//! Microsoft 365 and Outlook.com calendars (read-only) through Microsoft Graph.

use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use serde::Deserialize;

use crate::oauth::Provider;
use crate::{clean, find_join_url, Attendee, CalendarError, Event, Result};

const GRAPH: &str = "https://graph.microsoft.com/v1.0";

pub fn provider(client_id: String) -> Provider {
    Provider {
        name: "Microsoft",
        authorize_url: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        token_url: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
        client_id,
        client_secret: None,
        scopes: "offline_access User.Read Calendars.Read",
        extra: &[("prompt", "select_account"), ("response_mode", "query")],
        redirect_host: "localhost",
    }
}

fn get<T: serde::de::DeserializeOwned>(token: &str, url: &str) -> Result<T> {
    let mut resp = crate::agent()
        .get(url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Prefer", "outlook.timezone=\"UTC\", outlook.body-content-type=\"text\"")
        .call()
        .map_err(crate::http_err)?;
    match resp.status().as_u16() {
        200 => resp.body_mut().read_json().map_err(|e| CalendarError::Parse(format!("Microsoft sent something unexpected: {e}"))),
        401 => Err(CalendarError::Unauthorized),
        403 => Err(CalendarError::Http("Microsoft didn't allow reading this calendar. Your organization may need to approve Wisp.".into())),
        s => Err(CalendarError::Http(format!("Microsoft Graph answered {s}."))),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Me {
    mail: Option<String>,
    user_principal_name: Option<String>,
}

pub fn account(token: &str) -> Result<String> {
    let me: Me = get(token, &format!("{GRAPH}/me?$select=mail,userPrincipalName"))?;
    me.mail.or(me.user_principal_name).ok_or_else(|| CalendarError::Parse("Microsoft didn't say which account this is.".into()))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct When {
    date_time: Option<String>,
}

#[derive(Deserialize, Default)]
struct EmailAddress {
    name: Option<String>,
    address: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Person {
    #[serde(default)]
    email_address: EmailAddress,
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Location {
    display_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OnlineMeeting {
    join_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Response {
    response: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MEvent {
    id: String,
    subject: Option<String>,
    #[serde(default)]
    start: When,
    #[serde(default)]
    end: When,
    #[serde(default)]
    is_all_day: bool,
    #[serde(default)]
    is_cancelled: bool,
    location: Option<Location>,
    #[serde(default)]
    attendees: Vec<Person>,
    organizer: Option<Person>,
    online_meeting: Option<OnlineMeeting>,
    response_status: Option<Response>,
    body_preview: Option<String>,
    body: Option<Body>,
}

#[derive(Deserialize)]
struct Body {
    content: Option<String>,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    value: Vec<MEvent>,
    #[serde(rename = "@odata.nextLink")]
    next: Option<String>,
}

/// Graph times are local to `Prefer: outlook.timezone`, here UTC.
fn when(w: &When) -> Option<DateTime<Utc>> {
    let s = w.date_time.as_deref()?;
    let s = s.split('.').next().unwrap_or(s);
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok().map(|n| Utc.from_utc_datetime(&n))
}

fn convert(e: MEvent) -> Option<Event> {
    if e.is_cancelled || e.response_status.as_ref().and_then(|r| r.response.as_deref()) == Some("declined") {
        return None;
    }
    let mut start = when(&e.start)?;
    let mut end = when(&e.end).unwrap_or(start);
    if e.is_all_day {
        // All-day events come as UTC midnights; show them on the local date.
        let to_local = |t: DateTime<Utc>| chrono::Local.from_local_datetime(&t.naive_utc()).earliest().map(|l| l.with_timezone(&Utc)).unwrap_or(t);
        start = to_local(start);
        end = to_local(end);
    }
    let location = e.location.and_then(|l| l.display_name).map(|l| clean(&l, 200)).filter(|l| !l.is_empty());
    let join_url = e
        .online_meeting
        .and_then(|m| m.join_url)
        .filter(|u| u.starts_with("https://"))
        .or_else(|| location.as_deref().and_then(find_join_url))
        .or_else(|| e.body_preview.as_deref().and_then(find_join_url));
    let person = |p: &Person| -> Option<Attendee> {
        if p.kind.as_deref() == Some("resource") {
            return None;
        }
        let email = p.email_address.address.as_deref().map(|m| clean(m, 200).to_lowercase()).filter(|m| m.contains('@'));
        Some(Attendee { name: p.email_address.name.as_deref().map(|n| clean(n, 120)).filter(|n| !n.is_empty()), email, organizer: false })
    };
    let attendees = crate::people(e.organizer.as_ref().and_then(person), e.attendees.iter().filter_map(person));
    let agenda = e.body.and_then(|b| b.content).or(e.body_preview).and_then(|t| crate::agenda(&t));
    Some(Event {
        uid: e.id,
        title: e.subject.map(|s| clean(&s, 200)).filter(|s| !s.is_empty()).unwrap_or_else(|| "Untitled event".into()),
        start,
        end,
        all_day: e.is_all_day,
        location,
        join_url,
        attendees,
        calendar: "Outlook".into(),
        agenda,
    })
}

pub fn events(token: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<Event>> {
    let fmt = |t: DateTime<Utc>| t.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let mut url = Some(format!(
        "{GRAPH}/me/calendarView?startDateTime={}&endDateTime={}&$top=100&$select=id,subject,start,end,isAllDay,isCancelled,location,attendees,organizer,onlineMeeting,responseStatus,bodyPreview,body",
        fmt(from),
        fmt(to)
    ));
    let mut out = Vec::new();
    let mut pages = 0;
    while let Some(u) = url.take() {
        // Only follow Graph's own paging links.
        if !u.starts_with(GRAPH) || pages >= 20 {
            break;
        }
        let page: Page = get(token, &u)?;
        out.extend(page.value.into_iter().filter_map(convert));
        url = page.next;
        pages += 1;
    }
    Ok(crate::tidy(out, from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_graph_events() {
        let page: Page = serde_json::from_str(r#"{"value":[
          {"id":"a","subject":"Weekly sync","start":{"dateTime":"2026-12-18T09:30:00.0000000","timeZone":"UTC"},"end":{"dateTime":"2026-12-18T10:00:00.0000000","timeZone":"UTC"},
           "onlineMeeting":{"joinUrl":"https://teams.microsoft.com/l/meetup-join/19%3ax/0"},
           "organizer":{"emailAddress":{"name":"Arun","address":"Arun@contoso.com"}},
           "attendees":[{"type":"required","emailAddress":{"name":"Priya Raman","address":"priya@contoso.com"}},{"type":"resource","emailAddress":{"name":"Room 4B","address":"room@contoso.com"}}]},
          {"id":"b","subject":"Declined","start":{"dateTime":"2026-12-18T11:00:00"},"end":{"dateTime":"2026-12-18T12:00:00"},"responseStatus":{"response":"declined"}},
          {"id":"c","subject":"Off","isCancelled":true,"start":{"dateTime":"2026-12-18T11:00:00"},"end":{"dateTime":"2026-12-18T12:00:00"}}
        ],"@odata.nextLink":"https://evil.example/next"}"#).unwrap();
        let ev: Vec<Event> = page.value.into_iter().filter_map(convert).collect();
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].start.to_rfc3339(), "2026-12-18T09:30:00+00:00");
        assert!(ev[0].join_url.as_deref().unwrap().starts_with("https://teams.microsoft.com/"));
        let names: Vec<_> = ev[0].attendees.iter().filter_map(|a| a.label()).collect();
        assert_eq!(names, ["Arun", "Priya Raman"]);
    }
}
