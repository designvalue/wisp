//! The person using Wisp: name, role, team, email and a photo. Kept only in
//! the encrypted database on this computer; nothing is sent anywhere.
//!
//! The name replaces "You" for the microphone channel (transcripts, exports,
//! Wisp AI), so Wisp AI can name you as the owner of your own action items.
//! Role and team help summaries focus; they are never treated as facts about
//! the meeting.

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

const SETTINGS_KEY: &str = "user.profile";
/// Label for your own lines when no name is set.
pub const DEFAULT_SELF: &str = "You";
/// A resized photo is ~20–60 KB; this leaves room without bloating the DB.
const MAX_AVATAR_BYTES: usize = 400 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UserProfile {
    pub name: String,
    pub role: String,
    pub team: String,
    pub email: String,
    /// A `data:image/...;base64,` URL, already resized by the app.
    pub avatar: Option<String>,
    /// Set once the person has seen the profile step (filled in or skipped).
    pub asked: bool,
}

pub fn load(db: &wisp_storage::Db) -> UserProfile {
    db.get_setting(SETTINGS_KEY).ok().flatten().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

pub fn get(state: &AppState) -> UserProfile {
    state.db().map(|db| load(&db)).unwrap_or_default()
}

/// Your own lines' label, read from an open database.
pub fn self_label_in(db: &wisp_storage::Db) -> String {
    let name = load(db).name;
    if name.is_empty() { DEFAULT_SELF.into() } else { name }
}

fn one_line(s: &str, max: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(max).collect()
}

/// Cleans and checks a profile before it is saved.
pub fn normalize(mut p: UserProfile) -> AppResult<UserProfile> {
    p.name = one_line(&p.name, 60);
    p.role = one_line(&p.role, 80);
    p.team = one_line(&p.team, 80);
    p.email = one_line(&p.email, 120);
    if !p.email.is_empty() {
        let ok = p.email.split_once('@').is_some_and(|(u, d)| !u.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.'))
            && !p.email.contains(' ');
        if !ok {
            return Err(AppError::msg("That email address doesn't look right"));
        }
    }
    if p.name.eq_ignore_ascii_case("call") || p.name.eq_ignore_ascii_case("mixed") {
        return Err(AppError::msg("Choose a name other than “Call” or “Mixed”; Wisp uses those for audio channels"));
    }
    if let Some(a) = &p.avatar {
        let ok_kind = ["data:image/png;base64,", "data:image/jpeg;base64,", "data:image/webp;base64,"].iter().any(|k| a.starts_with(k));
        if !ok_kind {
            return Err(AppError::msg("Use a PNG, JPEG or WebP picture"));
        }
        if a.len() > MAX_AVATAR_BYTES {
            return Err(AppError::msg("That picture is too large"));
        }
        let b64 = &a[a.find(',').map_or(0, |i| i + 1)..];
        if !b64.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'=') {
            return Err(AppError::msg("That picture couldn't be read"));
        }
    }
    Ok(p)
}

pub fn save(state: &AppState, p: UserProfile) -> AppResult<UserProfile> {
    let p = normalize(p)?;
    state.db()?.set_setting(SETTINGS_KEY, &serde_json::to_value(&p).map_err(|e| AppError::msg(e.to_string()))?)?;
    Ok(p)
}

/// How your own (microphone) lines are labelled: your name, or "You".
pub fn self_label(state: &AppState) -> String {
    state.db().map(|db| self_label_in(&db)).unwrap_or_else(|_| DEFAULT_SELF.into())
}

/// Context for Wisp AI: who the notes are for. `None` without a name.
pub fn reader(state: &AppState) -> Option<String> {
    let p = get(state);
    if p.name.is_empty() {
        return None;
    }
    let mut who = p.name.clone();
    let extra: Vec<&str> = [p.role.as_str(), p.team.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
    if !extra.is_empty() {
        who = format!("{who} ({})", extra.join(", "));
    }
    Some(who)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_trimmed_and_checked() {
        let p = normalize(UserProfile { name: "  Priya \n Raman ".into(), email: "priya@example.com".into(), ..Default::default() }).unwrap();
        assert_eq!(p.name, "Priya Raman");
        assert!(normalize(UserProfile { email: "not-an-email".into(), ..Default::default() }).is_err());
        assert!(normalize(UserProfile { email: "a@b".into(), ..Default::default() }).is_err());
        assert!(normalize(UserProfile { name: "Call".into(), ..Default::default() }).is_err());
        assert_eq!(normalize(UserProfile { name: "x".repeat(100), ..Default::default() }).unwrap().name.len(), 60);
    }

    #[test]
    fn only_small_pictures_in_image_formats() {
        let ok = UserProfile { avatar: Some("data:image/png;base64,iVBORw0KGgo=".into()), ..Default::default() };
        assert!(normalize(ok).is_ok());
        let svg = UserProfile { avatar: Some("data:image/svg+xml;base64,PHN2Zz4=".into()), ..Default::default() };
        assert!(normalize(svg).is_err(), "SVG can carry scripts");
        let big = UserProfile { avatar: Some(format!("data:image/jpeg;base64,{}", "A".repeat(MAX_AVATAR_BYTES))), ..Default::default() };
        assert!(normalize(big).is_err());
        let odd = UserProfile { avatar: Some("data:image/png;base64,<script>".into()), ..Default::default() };
        assert!(normalize(odd).is_err());
    }
}
