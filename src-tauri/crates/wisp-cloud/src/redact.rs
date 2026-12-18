//! Optional redaction before text leaves the device: email addresses, phone
//! numbers and the names the caller lists become placeholders like
//! `[email 1]`, and the answer gets the real values back.

use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Default, Clone)]
pub struct Redactor {
    /// (placeholder, original), longest originals first.
    pairs: Vec<(String, String)>,
    emails: bool,
    phones: bool,
    names: Vec<String>,
}

fn email_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").unwrap())
}

fn phone_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // 8+ digits with optional +, spaces, dots, dashes and brackets.
    RE.get_or_init(|| Regex::new(r"\+?\(?\d[\d\s().-]{6,}\d").unwrap())
}

impl Redactor {
    pub fn new(emails: bool, phones: bool, names: Vec<String>) -> Self {
        let mut names: Vec<String> = names.into_iter().map(|n| n.trim().to_string()).filter(|n| n.chars().count() >= 2).collect();
        names.sort_by_key(|n| std::cmp::Reverse(n.len()));
        names.dedup();
        Redactor { pairs: Vec::new(), emails, phones, names }
    }

    pub fn is_active(&self) -> bool {
        self.emails || self.phones || !self.names.is_empty()
    }

    fn placeholder(&mut self, kind: &str, original: &str) -> String {
        if let Some((p, _)) = self.pairs.iter().find(|(_, o)| o == original) {
            return p.clone();
        }
        let n = self.pairs.iter().filter(|(p, _)| p.starts_with(&format!("[{kind} "))).count() + 1;
        let p = format!("[{kind} {n}]");
        self.pairs.push((p.clone(), original.to_string()));
        p
    }

    /// Replaces what should stay private in `text`.
    pub fn redact(&mut self, text: &str) -> String {
        let mut out = text.to_string();
        if self.emails {
            let found: Vec<String> = email_re().find_iter(&out).map(|m| m.as_str().to_string()).collect();
            for f in found {
                let p = self.placeholder("email", &f);
                out = out.replace(&f, &p);
            }
        }
        if self.phones {
            let found: Vec<String> = phone_re()
                .find_iter(&out)
                .map(|m| m.as_str().to_string())
                .filter(|m| m.chars().filter(char::is_ascii_digit).count() >= 8)
                .collect();
            for f in found {
                let p = self.placeholder("phone", &f);
                out = out.replace(&f, &p);
            }
        }
        for name in self.names.clone() {
            if out.contains(&name) {
                let p = self.placeholder("person", &name);
                out = out.replace(&name, &p);
            }
        }
        out
    }

    /// Puts the originals back into an answer.
    pub fn restore(&self, text: &str) -> String {
        let mut out = text.to_string();
        // "[person 12]" before "[person 1]".
        let mut pairs = self.pairs.clone();
        pairs.sort_by_key(|(p, _)| std::cmp::Reverse(p.len()));
        for (p, o) in pairs {
            // Inside JSON strings the original must stay valid JSON.
            let escaped = serde_json::to_string(&o).unwrap_or_default();
            out = out.replace(&p, &escaped[1..escaped.len() - 1]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_and_restores() {
        let mut r = Redactor::new(true, true, vec!["Priya Raman".into(), "Priya".into()]);
        let sent = r.redact("Priya Raman (priya@example.com, +1 415 555 0134) said Priya will call. Budget 2026.");
        assert!(!sent.contains("Priya") && !sent.contains("example.com") && !sent.contains("555"), "{sent}");
        assert!(sent.contains("Budget 2026"), "short numbers stay: {sent}");
        let answer = sent.replace("said", "says");
        assert_eq!(r.restore(&answer), "Priya Raman (priya@example.com, +1 415 555 0134) says Priya will call. Budget 2026.");
    }

    #[test]
    fn restored_names_keep_json_valid() {
        let mut r = Redactor::new(false, false, vec!["Robert \"Bob\" Li".into()]);
        let sent = r.redact("Robert \"Bob\" Li will send it");
        let answer = format!("{{\"owner\": \"{}\"}}", sent.split(" will").next().unwrap());
        let v: serde_json::Value = serde_json::from_str(&r.restore(&answer)).unwrap();
        assert_eq!(v["owner"], "Robert \"Bob\" Li");
    }

    #[test]
    fn same_value_same_placeholder() {
        let mut r = Redactor::new(true, false, vec![]);
        assert_eq!(r.redact("a@b.co"), "[email 1]");
        assert_eq!(r.redact("again a@b.co and c@d.io"), "again [email 1] and [email 2]");
    }

    #[test]
    fn off_by_default() {
        let mut r = Redactor::default();
        assert!(!r.is_active());
        assert_eq!(r.redact("x@y.com"), "x@y.com");
    }
}
