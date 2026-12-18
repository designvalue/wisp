//! A small iCalendar (RFC 5545) reader for calendar links: VEVENTs with
//! their times, repeats (RRULE, RDATE, EXDATE, moved or cancelled
//! occurrences), attendees and a join link. Everything else is ignored.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;

use crate::{clean, find_join_url, Attendee, CalendarError, Event, Result};

/// Most occurrences of one repeating event kept in a window.
const MAX_OCCURRENCES: u16 = 400;
/// Larger calendars are refused rather than parsed.
pub const MAX_BYTES: u64 = 20 * 1024 * 1024;

/// Downloads an ICS link. `webcal://` is treated as `https://`; plain
/// `http://` is refused, since the link itself is the password.
pub fn fetch(url: &str) -> Result<String> {
    let url = normalize_url(url)?;
    let resp = crate::agent().get(&url).call().map_err(crate::http_err)?;
    match resp.status().as_u16() {
        200 => {}
        401 | 403 | 404 => return Err(CalendarError::Http("The calendar link no longer works. Copy it again from your calendar's settings.".into())),
        s => return Err(CalendarError::Http(format!("The calendar server answered {s}."))),
    }
    resp.into_body()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_string()
        .map_err(|e| CalendarError::Http(format!("The calendar couldn't be read: {e}")))
}

pub fn normalize_url(url: &str) -> Result<String> {
    let url = url.trim();
    let url = url.strip_prefix("webcal://").map(|r| format!("https://{r}")).unwrap_or_else(|| url.to_string());
    let parsed = url::Url::parse(&url).map_err(|_| CalendarError::Parse("That isn't a calendar link.".into()))?;
    if parsed.scheme() != "https" || parsed.host_str().is_none() {
        return Err(CalendarError::Parse("Use the https:// (or webcal://) link from your calendar's settings.".into()));
    }
    Ok(parsed.to_string())
}

#[derive(Debug, Clone)]
struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

impl Prop {
    fn param(&self, name: &str) -> Option<&str> {
        self.params.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix([' ', '\t']) {
            if let Some(last) = lines.last_mut() {
                last.push_str(rest);
                continue;
            }
        }
        if !line.is_empty() {
            lines.push(line.to_string());
        }
    }
    lines
}

/// `NAME;P1=a;P2="b:c":value`, with quoted parameter values.
fn parse_prop(line: &str) -> Option<Prop> {
    let mut in_quotes = false;
    let mut colon = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_quotes = !in_quotes,
            ':' if !in_quotes => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let colon = colon?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut q = false;
    for c in head.chars() {
        match c {
            '"' => q = !q,
            ';' if !q => parts.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    parts.push(cur);
    let name = parts.first()?.to_ascii_uppercase();
    let params = parts[1..].iter().filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_ascii_uppercase(), v.to_string())).collect();
    Some(Prop { name, params, value: value.to_string() })
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Windows time zone names used by Outlook, mapped to IANA zones.
fn windows_zone(name: &str) -> Option<Tz> {
    let iana = match name {
        "UTC" | "Coordinated Universal Time" | "GMT Standard Time" => "Europe/London",
        "Greenwich Standard Time" => "Atlantic/Reykjavik",
        "W. Europe Standard Time" => "Europe/Berlin",
        "Romance Standard Time" => "Europe/Paris",
        "Central Europe Standard Time" => "Europe/Budapest",
        "Central European Standard Time" => "Europe/Warsaw",
        "E. Europe Standard Time" => "Europe/Chisinau",
        "FLE Standard Time" => "Europe/Kiev",
        "GTB Standard Time" => "Europe/Bucharest",
        "Russian Standard Time" => "Europe/Moscow",
        "Turkey Standard Time" => "Europe/Istanbul",
        "Israel Standard Time" => "Asia/Jerusalem",
        "Egypt Standard Time" => "Africa/Cairo",
        "South Africa Standard Time" => "Africa/Johannesburg",
        "Arabian Standard Time" => "Asia/Dubai",
        "Arab Standard Time" => "Asia/Riyadh",
        "Iran Standard Time" => "Asia/Tehran",
        "Pakistan Standard Time" => "Asia/Karachi",
        "India Standard Time" => "Asia/Kolkata",
        "Sri Lanka Standard Time" => "Asia/Colombo",
        "Nepal Standard Time" => "Asia/Kathmandu",
        "Bangladesh Standard Time" => "Asia/Dhaka",
        "SE Asia Standard Time" => "Asia/Bangkok",
        "Singapore Standard Time" => "Asia/Singapore",
        "China Standard Time" => "Asia/Shanghai",
        "Taipei Standard Time" => "Asia/Taipei",
        "Tokyo Standard Time" => "Asia/Tokyo",
        "Korea Standard Time" => "Asia/Seoul",
        "W. Australia Standard Time" => "Australia/Perth",
        "Cen. Australia Standard Time" => "Australia/Adelaide",
        "AUS Eastern Standard Time" => "Australia/Sydney",
        "E. Australia Standard Time" => "Australia/Brisbane",
        "New Zealand Standard Time" => "Pacific/Auckland",
        "Hawaiian Standard Time" => "Pacific/Honolulu",
        "Alaskan Standard Time" => "America/Anchorage",
        "Pacific Standard Time" => "America/Los_Angeles",
        "US Mountain Standard Time" => "America/Phoenix",
        "Mountain Standard Time" => "America/Denver",
        "Central Standard Time" => "America/Chicago",
        "Central America Standard Time" => "America/Guatemala",
        "Central Standard Time (Mexico)" => "America/Mexico_City",
        "Eastern Standard Time" => "America/New_York",
        "Canada Central Standard Time" => "America/Regina",
        "Atlantic Standard Time" => "America/Halifax",
        "Newfoundland Standard Time" => "America/St_Johns",
        "SA Pacific Standard Time" => "America/Bogota",
        "SA Western Standard Time" => "America/La_Paz",
        "Pacific SA Standard Time" => "America/Santiago",
        "Argentina Standard Time" => "America/Buenos_Aires",
        "E. South America Standard Time" => "America/Sao_Paulo",
        "W. Central Africa Standard Time" => "Africa/Lagos",
        "E. Africa Standard Time" => "Africa/Nairobi",
        _ => return None,
    };
    iana.parse().ok()
}

/// How a time in the file is meant: a zone, UTC, or the reader's local time.
#[derive(Debug, Clone, Copy)]
enum Zone {
    Utc,
    Named(Tz),
    Local,
}

fn zone_for(tzid: Option<&str>, value: &str, custom: &HashMap<String, Tz>) -> Zone {
    if value.ends_with('Z') {
        return Zone::Utc;
    }
    match tzid.map(|t| t.trim_matches('"').trim_start_matches('/')) {
        None => Zone::Local,
        Some(t) => t.parse::<Tz>().ok().or_else(|| windows_zone(t)).or_else(|| custom.get(t).copied()).map(Zone::Named).unwrap_or(Zone::Local),
    }
}

/// A DATE or DATE-TIME as UTC, plus whether it was a date (all day) and the
/// zone it was written in (repeats are computed in that zone).
fn parse_time(value: &str, tzid: Option<&str>, custom: &HashMap<String, Tz>) -> Option<(DateTime<Utc>, bool, Zone)> {
    let v = value.trim();
    if v.len() == 8 {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").ok()?;
        let local = chrono::Local.from_local_datetime(&d.and_hms_opt(0, 0, 0)?).earliest()?;
        return Some((local.with_timezone(&Utc), true, Zone::Local));
    }
    let naive = NaiveDateTime::parse_from_str(v.trim_end_matches('Z'), "%Y%m%dT%H%M%S").ok()?;
    let zone = zone_for(tzid, v, custom);
    let utc = match zone {
        Zone::Utc => Utc.from_utc_datetime(&naive),
        Zone::Named(tz) => tz.from_local_datetime(&naive).earliest()?.with_timezone(&Utc),
        Zone::Local => chrono::Local.from_local_datetime(&naive).earliest()?.with_timezone(&Utc),
    };
    Some((utc, false, zone))
}

/// `P1DT2H30M`, `PT45M`, `P1W`.
fn parse_duration(s: &str) -> Option<Duration> {
    let s = s.trim();
    let (neg, s) = s.strip_prefix('-').map(|r| (true, r)).unwrap_or((false, s.strip_prefix('+').unwrap_or(s)));
    let s = s.strip_prefix('P')?;
    let mut total = Duration::zero();
    let mut num = String::new();
    let mut in_time = false;
    for c in s.chars() {
        match c {
            'T' => in_time = true,
            '0'..='9' => num.push(c),
            unit => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                total += match (unit, in_time) {
                    ('W', _) => Duration::weeks(n),
                    ('D', _) => Duration::days(n),
                    ('H', true) => Duration::hours(n),
                    ('M', true) => Duration::minutes(n),
                    ('S', true) => Duration::seconds(n),
                    _ => return None,
                };
            }
        }
    }
    Some(if neg { -total } else { total })
}

#[derive(Debug, Default)]
struct Raw {
    props: Vec<Prop>,
}

impl Raw {
    fn get(&self, name: &str) -> Option<&Prop> {
        self.props.iter().find(|p| p.name == name)
    }
    fn all(&self, name: &str) -> impl Iterator<Item = &Prop> {
        let name = name.to_string();
        self.props.iter().filter(move |p| p.name == name)
    }
}

/// Fixed-offset zones from VTIMEZONE blocks we don't otherwise know (their
/// standard offset; daylight time is ignored for these rare zones).
fn custom_zones(lines: &[String]) -> HashMap<String, Tz> {
    let mut out = HashMap::new();
    let mut tzid: Option<String> = None;
    let mut in_standard = false;
    for line in lines {
        let Some(p) = parse_prop(line) else { continue };
        match (p.name.as_str(), p.value.as_str()) {
            ("BEGIN", "VTIMEZONE") => tzid = None,
            ("TZID", _) => tzid = Some(p.value.clone()),
            ("BEGIN", "STANDARD") => in_standard = true,
            ("END", "STANDARD") => in_standard = false,
            ("TZOFFSETTO", v) if in_standard => {
                if let (Some(id), Some(tz)) = (tzid.clone(), etc_zone(v)) {
                    out.entry(id).or_insert(tz);
                }
            }
            _ => {}
        }
    }
    out
}

/// `+0530` → nothing (no whole-hour Etc zone), `-0800` → `Etc/GMT+8`.
fn etc_zone(offset: &str) -> Option<Tz> {
    let (sign, rest) = offset.split_at_checked(1)?;
    let hours: i32 = rest.get(0..2)?.parse().ok()?;
    let minutes: i32 = rest.get(2..4).unwrap_or("00").parse().ok()?;
    if minutes != 0 || hours > 14 {
        return None;
    }
    let name = match (sign, hours) {
        (_, 0) => "Etc/GMT".to_string(),
        ("+", h) => format!("Etc/GMT-{h}"),
        ("-", h) => format!("Etc/GMT+{h}"),
        _ => return None,
    };
    name.parse().ok()
}

fn attendees(raw: &Raw) -> Vec<Attendee> {
    let mut out: Vec<Attendee> = Vec::new();
    for p in raw.all("ORGANIZER").chain(raw.all("ATTENDEE")) {
        if p.param("CUTYPE").is_some_and(|c| c.eq_ignore_ascii_case("ROOM") || c.eq_ignore_ascii_case("RESOURCE")) {
            continue;
        }
        let email = p.value.strip_prefix("mailto:").or_else(|| p.value.strip_prefix("MAILTO:")).map(|e| clean(e, 200).to_lowercase()).filter(|e| e.contains('@'));
        let name = p.param("CN").map(|n| clean(n.trim_matches('"'), 120)).filter(|n| !n.is_empty());
        let a = Attendee { name, email };
        if a.label().is_some() && !out.iter().any(|o| o.email.is_some() && o.email == a.email) {
            out.push(a);
        }
    }
    out.truncate(100);
    out
}

/// Events from an ICS document that overlap `[from, to)`.
pub fn parse(text: &str, from: DateTime<Utc>, to: DateTime<Utc>, calendar: &str) -> Result<Vec<Event>> {
    let lines = unfold(text);
    if !lines.iter().any(|l| l.eq_ignore_ascii_case("BEGIN:VCALENDAR")) {
        return Err(CalendarError::Parse("That link didn't return a calendar (ICS) file.".into()));
    }
    let zones = custom_zones(&lines);
    let mut raws: Vec<Raw> = Vec::new();
    let mut cur: Option<Raw> = None;
    let mut depth = 0usize;
    for line in &lines {
        let Some(p) = parse_prop(line) else { continue };
        match (p.name.as_str(), p.value.to_ascii_uppercase().as_str()) {
            ("BEGIN", "VEVENT") => {
                cur = Some(Raw::default());
                depth = 0;
            }
            ("END", "VEVENT") => {
                if let Some(r) = cur.take() {
                    raws.push(r);
                }
            }
            ("BEGIN", _) if cur.is_some() => depth += 1, // VALARM and the like
            ("END", _) if cur.is_some() => depth = depth.saturating_sub(1),
            _ => {
                if let (Some(r), 0) = (cur.as_mut(), depth) {
                    r.props.push(p);
                }
            }
        }
    }

    // Moved or cancelled occurrences, by UID and original start.
    let mut overrides: HashMap<(String, DateTime<Utc>), Option<Event>> = HashMap::new();
    let mut events = Vec::new();
    for raw in &raws {
        let uid = raw.get("UID").map(|p| p.value.clone()).unwrap_or_default();
        let cancelled = raw.get("STATUS").is_some_and(|p| p.value.eq_ignore_ascii_case("CANCELLED"));
        let Some(start_p) = raw.get("DTSTART") else { continue };
        let Some((start, all_day, zone)) = parse_time(&start_p.value, start_p.param("TZID"), &zones) else { continue };
        let end = raw
            .get("DTEND")
            .and_then(|p| parse_time(&p.value, p.param("TZID"), &zones))
            .map(|t| t.0)
            .or_else(|| raw.get("DURATION").and_then(|p| parse_duration(&p.value)).map(|d| start + d))
            .unwrap_or(if all_day { start + Duration::days(1) } else { start });
        let title = raw.get("SUMMARY").map(|p| clean(&unescape(&p.value), 200)).filter(|t| !t.is_empty()).unwrap_or_else(|| "Untitled event".into());
        let location = raw.get("LOCATION").map(|p| clean(&unescape(&p.value), 200)).filter(|l| !l.is_empty());
        let join_url = ["X-GOOGLE-CONFERENCE", "URL", "LOCATION", "DESCRIPTION"]
            .iter()
            .filter_map(|n| raw.get(n))
            .find_map(|p| find_join_url(&unescape(&p.value)));
        let base = Event {
            uid: uid.clone(),
            title,
            start,
            end,
            all_day,
            location,
            join_url,
            attendees: attendees(raw),
            calendar: calendar.to_string(),
        };

        if let Some(rid) = raw.get("RECURRENCE-ID") {
            if let Some((orig, _, _)) = parse_time(&rid.value, rid.param("TZID"), &zones) {
                overrides.insert((uid, orig), (!cancelled).then_some(base));
            }
            continue;
        }
        if cancelled {
            continue;
        }
        match raw.get("RRULE") {
            None => events.push(base),
            Some(rule) => {
                let length = end - start;
                for occ in expand(raw, &rule.value, &start_p.value, zone, all_day, &zones, from - length, to)? {
                    events.push(Event { start: occ, end: occ + length, ..base.clone() });
                }
            }
        }
    }
    // Apply overrides: drop the original occurrence, add the moved one.
    events.retain(|e| !overrides.contains_key(&(e.uid.clone(), e.start)));
    events.extend(overrides.into_values().flatten());
    for e in &mut events {
        e.uid = format!("{}@{}", e.uid, e.start.timestamp());
    }
    Ok(crate::tidy(events, from, to))
}

/// Occurrence starts of a repeating event within `[from, to)`, in UTC.
#[allow(clippy::too_many_arguments)]
fn expand(raw: &Raw, rule: &str, dtstart: &str, zone: Zone, all_day: bool, zones: &HashMap<String, Tz>, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<DateTime<Utc>>> {
    let tz = match zone {
        Zone::Utc => rrule::Tz::UTC,
        Zone::Named(t) => rrule::Tz::Tz(t),
        Zone::Local => rrule::Tz::LOCAL,
    };
    // The start as written, in its own zone (repeats keep local wall time across DST).
    let naive = if all_day {
        NaiveDate::parse_from_str(dtstart.trim(), "%Y%m%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0))
    } else {
        NaiveDateTime::parse_from_str(dtstart.trim().trim_end_matches('Z'), "%Y%m%dT%H%M%S").ok()
    };
    let Some(start) = naive.and_then(|n| tz.from_local_datetime(&n).earliest()) else { return Ok(Vec::new()) };
    let Ok(parsed) = rule.parse::<rrule::RRule<rrule::Unvalidated>>() else { return Ok(Vec::new()) };
    let Ok(mut set) = parsed.build(start) else { return Ok(Vec::new()) };
    for (name, add) in [("EXDATE", false), ("RDATE", true)] {
        for p in raw.all(name) {
            for v in p.value.split(',') {
                if let Some((t, _, _)) = parse_time(v, p.param("TZID"), zones) {
                    let t = t.with_timezone(&tz);
                    set = if add { set.rdate(t) } else { set.exdate(t) };
                }
            }
        }
    }
    let after = from.with_timezone(&tz);
    let before = to.with_timezone(&tz);
    let result = set.after(after).before(before).all(MAX_OCCURRENCES);
    Ok(result.dates.into_iter().map(|d| d.with_timezone(&Utc)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    const SAMPLE: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:one\r\nSUMMARY:Design review\\, Q1\r\nDTSTART;TZID=Asia/Kolkata:20261218T150000\r\nDTEND;TZID=Asia/Kolkata:20261218T160000\r\nLOCATION:https://meet.google.com/abc-defg-hij\r\nORGANIZER;CN=\"Priya Raman\":mailto:Priya@Example.com\r\nATTENDEE;CN=Arun;PARTSTAT=ACCEPTED:mailto:arun@example.com\r\nATTENDEE;CUTYPE=ROOM;CN=Room 4B:mailto:room4b@example.com\r\nBEGIN:VALARM\r\nTRIGGER:-PT10M\r\nSUMMARY:not the title\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:standup\r\nSUMMARY:Standup\r\nDTSTART;TZID=India Standard Time:20261214T093000\r\nDURATION:PT15M\r\nRRULE:FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR\r\nEXDATE;TZID=India Standard Time:20261216T093000\r\nDESCRIPTION:Join https://teams.microsoft.com/l/meetup-join/19%3a\r\n abc/0\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:standup\r\nRECURRENCE-ID;TZID=India Standard Time:20261217T093000\r\nSUMMARY:Standup (moved)\r\nDTSTART;TZID=India Standard Time:20261217T110000\r\nDTEND;TZID=India Standard Time:20261217T111500\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:gone\r\nSUMMARY:Cancelled\r\nSTATUS:CANCELLED\r\nDTSTART:20261218T100000Z\r\nDTEND:20261218T110000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    #[test]
    fn reads_events_attendees_and_links() {
        let ev = parse(SAMPLE, utc("2026-12-18T00:00:00Z"), utc("2026-12-19T00:00:00Z"), "Work").unwrap();
        let review = ev.iter().find(|e| e.title == "Design review, Q1").unwrap();
        assert_eq!(review.start, utc("2026-12-18T09:30:00Z"));
        assert_eq!(review.end, utc("2026-12-18T10:30:00Z"));
        assert_eq!(review.join_url.as_deref(), Some("https://meet.google.com/abc-defg-hij"));
        assert_eq!(review.calendar, "Work");
        let names: Vec<_> = review.attendees.iter().filter_map(|a| a.label()).collect();
        assert_eq!(names, ["Priya Raman", "Arun"], "rooms are not people");
        assert_eq!(review.attendees[0].email.as_deref(), Some("priya@example.com"));
        assert!(!ev.iter().any(|e| e.title == "Cancelled"));
    }

    #[test]
    fn expands_repeats_with_exceptions_and_moves() {
        let ev = parse(SAMPLE, utc("2026-12-14T00:00:00Z"), utc("2026-12-21T00:00:00Z"), "Work").unwrap();
        let standups: Vec<_> = ev.iter().filter(|e| e.title.starts_with("Standup")).collect();
        let starts: Vec<String> = standups.iter().map(|e| e.start.to_rfc3339()).collect();
        assert_eq!(
            starts,
            [
                "2026-12-14T04:00:00+00:00", // Mon 09:30 IST
                "2026-12-15T04:00:00+00:00",
                // Wed excluded
                "2026-12-17T05:30:00+00:00", // Thu moved to 11:00
                "2026-12-18T04:00:00+00:00"
            ]
        );
        assert_eq!(standups[2].title, "Standup (moved)");
        assert_eq!(standups[0].end - standups[0].start, Duration::minutes(15));
        assert!(standups[0].join_url.as_deref().unwrap().starts_with("https://teams.microsoft.com/l/meetup-join/19%3aabc/0"));
        // Occurrence ids differ.
        assert_ne!(standups[0].uid, standups[1].uid);
    }

    #[test]
    fn all_day_and_durations() {
        let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:h\nSUMMARY:Holiday\nDTSTART;VALUE=DATE:20261225\nEND:VEVENT\nEND:VCALENDAR\n";
        let ev = parse(text, utc("2026-12-20T00:00:00Z"), utc("2026-12-31T00:00:00Z"), "").unwrap();
        assert!(ev[0].all_day);
        assert_eq!(ev[0].end - ev[0].start, Duration::days(1));
        assert_eq!(parse_duration("P1DT2H30M"), Some(Duration::minutes(24 * 60 + 150)));
        assert_eq!(parse_duration("-PT5M"), Some(Duration::minutes(-5)));
        assert_eq!(parse_duration("garbage"), None);
    }

    #[test]
    fn refuses_what_isnt_a_calendar_or_a_safe_link() {
        assert!(parse("<html>login</html>", utc("2026-12-20T00:00:00Z"), utc("2026-12-21T00:00:00Z"), "").is_err());
        assert_eq!(normalize_url("webcal://calendar.example.com/a.ics").unwrap(), "https://calendar.example.com/a.ics");
        assert!(normalize_url("http://calendar.example.com/a.ics").is_err());
        assert!(normalize_url("file:///etc/passwd").is_err());
    }

    #[test]
    fn fixed_offset_fallback_zones() {
        assert_eq!(etc_zone("-0800").map(|z| z.name()), Some("Etc/GMT+8"));
        assert_eq!(etc_zone("+0100").map(|z| z.name()), Some("Etc/GMT-1"));
        assert_eq!(etc_zone("+0530"), None);
    }
}
