//! Power source, for battery-aware AI processing (FR-08.06). Read-only, no
//! network; `None` when the platform does not say.

/// `Some(true)` when running on battery.
pub fn on_battery() -> Option<bool> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("/usr/bin/pmset").args(["-g", "batt"]).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        if text.contains("'Battery Power'") {
            return Some(true);
        }
        if text.contains("'AC Power'") {
            return Some(false);
        }
        None
    }
    #[cfg(target_os = "linux")]
    {
        let mut has_battery = false;
        for e in std::fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
            let p = e.path();
            let kind = std::fs::read_to_string(p.join("type")).unwrap_or_default();
            match kind.trim() {
                "Mains" | "USB" => {
                    if std::fs::read_to_string(p.join("online")).map(|s| s.trim() == "1").unwrap_or(false) {
                        return Some(false);
                    }
                }
                "Battery" => has_battery = true,
                _ => {}
            }
        }
        has_battery.then_some(true)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        None
    }
}
