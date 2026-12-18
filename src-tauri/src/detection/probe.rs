//! Which supported call apps are capturing the microphone right now.
//! Read-only OS queries; nothing is recorded or sent anywhere.
//!
//! - macOS 14+: Core Audio process objects (`kAudioProcessPropertyIsRunningInput`).
//! - Linux: PulseAudio / PipeWire source outputs (`pactl -f json list source-outputs`).
//! - Windows: the microphone privacy store (an app in use has `LastUsedTimeStop` = 0).
//!
//! Only known call apps and browsers count, so dictation, Siri or a voice
//! recorder never look like a meeting.

use super::machine::CallApp;

pub enum Probe {
    Apps(Vec<CallApp>),
    Unsupported(String),
}

struct Known {
    key: &'static str,
    name: &'static str,
    browser: bool,
    /// Lower-case app bundle names (macOS), executable names (Windows/Linux)
    /// or package-name prefixes (Windows Store apps).
    matches: &'static [&'static str],
}

const KNOWN: &[Known] = &[
    Known { key: "zoom", name: "Zoom", browser: false, matches: &["zoom.us", "zoom", "zoom.exe", "zoomwebview"] },
    Known {
        key: "teams",
        name: "Microsoft Teams",
        browser: false,
        matches: &["microsoft teams", "microsoft teams classic", "microsoft teams (work or school)", "ms-teams.exe", "teams.exe", "teams", "msteams_", "msteams"],
    },
    Known { key: "slack", name: "Slack", browser: false, matches: &["slack", "slack.exe"] },
    Known {
        key: "webex",
        name: "Webex",
        browser: false,
        matches: &["webex", "cisco webex meetings", "webex.exe", "ciscocollabhost.exe", "atmgr.exe", "webexmta.exe", "ciscowebexstart.exe"],
    },
    Known { key: "discord", name: "Discord", browser: false, matches: &["discord", "discord.exe"] },
    Known { key: "whatsapp", name: "WhatsApp", browser: false, matches: &["whatsapp", "whatsapp.exe", "5319275a.whatsappdesktop_"] },
    // FaceTime's media runs in the avconferenced daemon.
    Known { key: "facetime", name: "FaceTime", browser: false, matches: &["facetime", "avconferenced"] },
    Known { key: "skype", name: "Skype", browser: false, matches: &["skype", "skype.exe", "microsoft.skypeapp_"] },
    Known { key: "chrome", name: "Google Chrome", browser: true, matches: &["google chrome", "chrome.exe", "chrome", "google-chrome"] },
    // Safari (and other web views) capture through WebKit's GPU process.
    Known { key: "safari", name: "Safari", browser: true, matches: &["safari", "com.apple.webkit.gpu"] },
    Known { key: "edge", name: "Microsoft Edge", browser: true, matches: &["microsoft edge", "msedge.exe", "msedge", "microsoft-edge"] },
    Known { key: "firefox", name: "Firefox", browser: true, matches: &["firefox", "firefox.exe", "firefox-bin"] },
    Known { key: "arc", name: "Arc", browser: true, matches: &["arc"] },
    Known { key: "brave", name: "Brave", browser: true, matches: &["brave browser", "brave.exe", "brave"] },
    Known { key: "chromium", name: "Chromium", browser: true, matches: &["chromium", "chromium-browser"] },
    Known { key: "opera", name: "Opera", browser: true, matches: &["opera", "opera.exe"] },
    Known { key: "vivaldi", name: "Vivaldi", browser: true, matches: &["vivaldi", "vivaldi.exe", "vivaldi-bin"] },
];

/// Every app Wisp can detect, for Settings (key, name, browser).
pub fn known_apps() -> Vec<CallApp> {
    KNOWN.iter().map(|k| CallApp { key: k.key.into(), name: k.name.into(), browser: k.browser }).collect()
}

/// Maps an app name, executable or package name to a known call app.
pub fn identify(raw: &str) -> Option<CallApp> {
    let n = raw.trim().to_lowercase();
    let n = n.strip_suffix(".app").unwrap_or(&n);
    KNOWN
        .iter()
        .find(|k| k.matches.iter().any(|m| if m.ends_with('_') { n.starts_with(m) } else { n == *m }))
        .map(|k| CallApp { key: k.key.into(), name: k.name.into(), browser: k.browser })
}

fn dedupe(mut v: Vec<CallApp>) -> Vec<CallApp> {
    let mut seen = std::collections::HashSet::new();
    v.retain(|a| seen.insert(a.key.clone()));
    v
}

// ---- macOS -------------------------------------------------------------------

/// The outermost `.app` in an executable path ("Google Chrome" for a Chrome
/// helper), else the executable name ("avconferenced", "com.apple.WebKit.GPU").
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn mac_app_name(path: &str) -> String {
    if let Some(app) = path.split('/').find(|c| c.ends_with(".app")) {
        return app.trim_end_matches(".app").to_string();
    }
    let exe = path.rsplit('/').next().unwrap_or(path);
    // XPC services: ".../com.apple.WebKit.GPU.xpc/Contents/MacOS/com.apple.WebKit.GPU"
    exe.to_string()
}

/// (pid, executable path) of every other process capturing an input now.
#[cfg(target_os = "macos")]
pub fn mac_inputs() -> Result<Vec<(i32, String)>, String> {
    use objc2_core_audio::{
        kAudioHardwarePropertyProcessObjectList, kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
        kAudioObjectSystemObject, kAudioProcessPropertyIsRunningInput, kAudioProcessPropertyPID, AudioObjectGetPropertyData,
        AudioObjectGetPropertyDataSize, AudioObjectID, AudioObjectPropertyAddress,
    };
    use std::ffi::c_void;
    use std::ptr::NonNull;

    fn addr(sel: u32) -> AudioObjectPropertyAddress {
        AudioObjectPropertyAddress { mSelector: sel, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain }
    }
    /// Reads a fixed-size property; None if the object doesn't have it.
    unsafe fn read<T: Copy + Default>(obj: AudioObjectID, sel: u32) -> Option<T> {
        let mut a = addr(sel);
        let mut v = T::default();
        let mut size = std::mem::size_of::<T>() as u32;
        let st = AudioObjectGetPropertyData(
            obj,
            NonNull::from(&mut a),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::new_unchecked(&mut v as *mut T as *mut c_void),
        );
        (st == 0).then_some(v)
    }

    let own = std::process::id() as i32;
    // SAFETY: plain Core Audio property reads into buffers of the reported size.
    let processes: Vec<AudioObjectID> = unsafe {
        let mut a = addr(kAudioHardwarePropertyProcessObjectList);
        let mut size = 0u32;
        let sys = kAudioObjectSystemObject as AudioObjectID;
        if AudioObjectGetPropertyDataSize(sys, NonNull::from(&mut a), 0, std::ptr::null(), NonNull::from(&mut size)) != 0 {
            return Err("Automatic meeting detection needs macOS 14 or later.".into());
        }
        let n = size as usize / std::mem::size_of::<AudioObjectID>();
        let mut ids = vec![0 as AudioObjectID; n];
        if n > 0
            && AudioObjectGetPropertyData(
                sys,
                NonNull::from(&mut a),
                0,
                std::ptr::null(),
                NonNull::from(&mut size),
                NonNull::new_unchecked(ids.as_mut_ptr() as *mut c_void),
            ) != 0
        {
            return Ok(Vec::new());
        }
        ids.truncate(size as usize / std::mem::size_of::<AudioObjectID>());
        ids
    };
    let mut out = Vec::new();
    for id in processes {
        let running: u32 = unsafe { read(id, kAudioProcessPropertyIsRunningInput) }.unwrap_or(0);
        if running == 0 {
            continue;
        }
        let Some(pid) = (unsafe { read::<i32>(id, kAudioProcessPropertyPID) }) else { continue };
        if pid == own || pid <= 0 {
            continue;
        }
        let mut buf = vec![0u8; 4096];
        // SAFETY: buffer and its length are passed together.
        let n = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr() as *mut c_void, buf.len() as u32) };
        if n > 0 {
            out.push((pid, String::from_utf8_lossy(&buf[..n as usize]).to_string()));
        }
    }
    Ok(out)
}

#[cfg(target_os = "macos")]
pub fn probe() -> Probe {
    match mac_inputs() {
        Ok(v) => Probe::Apps(dedupe(v.iter().filter_map(|(_, path)| identify(&mac_app_name(path))).collect())),
        Err(why) => Probe::Unsupported(why),
    }
}

// ---- Linux -------------------------------------------------------------------

#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
fn parse_pactl(json: &str, own_pid: u32) -> Vec<CallApp> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let mut out = Vec::new();
    for o in v.as_array().into_iter().flatten() {
        if o.get("corked").and_then(|c| c.as_bool()).unwrap_or(false) {
            continue;
        }
        let p = &o["properties"];
        let pid = p["application.process.id"].as_str().and_then(|s| s.parse::<u32>().ok());
        if pid == Some(own_pid) {
            continue;
        }
        let found = ["application.process.binary", "application.name", "application.id"]
            .iter()
            .filter_map(|k| p[*k].as_str())
            .find_map(identify);
        out.extend(found);
    }
    dedupe(out)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn probe() -> Probe {
    match std::process::Command::new("pactl").args(["-f", "json", "list", "source-outputs"]).output() {
        Ok(o) if o.status.success() => Probe::Apps(parse_pactl(&String::from_utf8_lossy(&o.stdout), std::process::id())),
        _ => Probe::Unsupported("Automatic meeting detection needs PulseAudio or PipeWire (pactl).".into()),
    }
}

// ---- Windows -----------------------------------------------------------------

/// Parses `reg query …\ConsentStore\microphone /s`: an app is using the
/// microphone when its `LastUsedTimeStop` is 0.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_consent_store(out: &str, own_exe: &str) -> Vec<CallApp> {
    let mut apps = Vec::new();
    let mut key: Option<String> = None;
    for line in out.lines() {
        let t = line.trim();
        if t.starts_with("HKEY_") {
            key = t.rsplit('\\').next().map(str::to_string);
        } else if t.starts_with("LastUsedTimeStop") && t.split_whitespace().last() == Some("0x0") {
            let Some(k) = &key else { continue };
            // Desktop apps: "C:#Program Files#Zoom#bin#Zoom.exe"; Store apps: package family name.
            let name = k.rsplit('#').next().unwrap_or(k);
            if name.eq_ignore_ascii_case(own_exe) {
                continue;
            }
            apps.extend(identify(name));
        }
    }
    dedupe(apps)
}

#[cfg(windows)]
pub fn probe() -> Probe {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let own = std::env::current_exe().ok().and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string())).unwrap_or_default();
    match std::process::Command::new("reg")
        .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone", "/s"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(o) if o.status.success() => Probe::Apps(parse_consent_store(&String::from_utf8_lossy(&o.stdout), &own)),
        _ => Probe::Unsupported("Windows didn't report which apps use the microphone.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Manual check: `cargo test --lib live_microphone_users -- --ignored --nocapture`
    /// while something records from the microphone.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn live_microphone_users() {
        let v = mac_inputs().expect("process list");
        for (pid, path) in &v {
            println!("{pid}\t{}\t{:?}", mac_app_name(path), identify(&mac_app_name(path)).map(|a| a.name));
        }
    }

    #[test]
    fn identifies_call_apps_and_browsers_only() {
        assert_eq!(identify("zoom.us").unwrap().key, "zoom");
        assert_eq!(identify("Microsoft Teams.app").unwrap().name, "Microsoft Teams");
        assert_eq!(identify("MSTeams_8wekyb3d8bbwe").unwrap().key, "teams");
        assert!(identify("Google Chrome").unwrap().browser);
        assert_eq!(identify("com.apple.WebKit.GPU").unwrap().key, "safari");
        assert_eq!(identify("avconferenced").unwrap().key, "facetime");
        for other in ["corespeechd", "Voice Memos", "QuickTime Player", "assistantd", "Audacity", "", "wisp"] {
            assert!(identify(other).is_none(), "{other}");
        }
    }

    #[test]
    fn mac_paths_map_to_the_outer_app() {
        assert_eq!(
            mac_app_name("/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Versions/1/Helpers/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper"),
            "Google Chrome"
        );
        assert_eq!(mac_app_name("/Applications/zoom.us.app/Contents/MacOS/zoom.us"), "zoom.us");
        assert_eq!(mac_app_name("/usr/libexec/avconferenced"), "avconferenced");
        assert_eq!(
            mac_app_name("/System/Library/Frameworks/WebKit.framework/Versions/A/XPCServices/com.apple.WebKit.GPU.xpc/Contents/MacOS/com.apple.WebKit.GPU"),
            "com.apple.WebKit.GPU"
        );
    }

    #[test]
    fn pactl_output_is_parsed() {
        let json = r#"[
          {"corked":false,"properties":{"application.name":"Google Chrome","application.process.binary":"chrome","application.process.id":"4242"}},
          {"corked":true,"properties":{"application.process.binary":"zoom","application.process.id":"10"}},
          {"corked":false,"properties":{"application.process.binary":"wisp","application.process.id":"77"}},
          {"corked":false,"properties":{"application.process.binary":"arecord","application.process.id":"11"}}
        ]"#;
        let apps = parse_pactl(json, 77);
        assert_eq!(apps.iter().map(|a| a.key.as_str()).collect::<Vec<_>>(), vec!["chrome"], "paused streams, Wisp and unknown apps are ignored");
        assert!(parse_pactl("not json", 1).is_empty());
    }

    #[test]
    fn windows_consent_store_is_parsed() {
        let out = r"
HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone
    Value    REG_SZ    Allow

HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone\MSTeams_8wekyb3d8bbwe
    LastUsedTimeStart    REG_QWORD    0x1db4f1e2a3b4c5d
    LastUsedTimeStop    REG_QWORD    0x0

HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone\NonPackaged\C:#Program Files#Zoom#bin#Zoom.exe
    LastUsedTimeStart    REG_QWORD    0x1db4f1e2a3b4c5d
    LastUsedTimeStop    REG_QWORD    0x1db4f1e2a3b4c9a

HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone\NonPackaged\C:#Program Files#Wisp#Wisp.exe
    LastUsedTimeStop    REG_QWORD    0x0
";
        let apps = parse_consent_store(out, "Wisp.exe");
        assert_eq!(apps.iter().map(|a| a.key.as_str()).collect::<Vec<_>>(), vec!["teams"]);
    }
}
