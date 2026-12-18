//! Pure logic that combines recognition, diarization and the two channels.
//! Kept free of model code so it is fully unit-tested.

use crate::diarize::Turn;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attribution {
    pub speaker: Option<i32>,
    /// Another speaker talks over a large part of this line (ML-12).
    pub overlap: bool,
}

fn overlap_ms(a0: i64, a1: i64, b0: i64, b1: i64) -> i64 {
    (a1.min(b1) - a0.max(b0)).max(0)
}

/// The speaker who talks most during `[start, end)`. Lines that fall in a
/// gap between turns take the nearest turn within a second; otherwise no
/// speaker is assigned rather than guessing.
pub fn attribute(start: i64, end: i64, turns: &[Turn]) -> Attribution {
    let mut per: Vec<(i32, i64)> = Vec::new();
    for t in turns {
        let o = overlap_ms(start, end, t.start_ms, t.end_ms);
        if o > 0 {
            match per.iter_mut().find(|(s, _)| *s == t.speaker) {
                Some((_, total)) => *total += o,
                None => per.push((t.speaker, o)),
            }
        }
    }
    per.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    if let Some(&(best, _)) = per.first() {
        let dur = (end - start).max(1);
        let overlap = per.get(1).is_some_and(|&(_, second)| second >= 500 && second * 10 >= dur * 3);
        return Attribution { speaker: Some(best), overlap };
    }
    let mid = (start + end) / 2;
    let nearest = turns
        .iter()
        .map(|t| (t.speaker, if mid < t.start_ms { t.start_ms - mid } else { mid - t.end_ms }))
        .filter(|&(_, d)| d <= 1000)
        .min_by_key(|&(_, d)| d);
    Attribution { speaker: nearest.map(|(s, _)| s), overlap: false }
}

/// Speech recognition sometimes stretches a line's start back over the
/// silence before it. When voice turns show nobody speaking at the start,
/// move the start to where the first voice inside the line begins, so
/// click-to-play lands on the words.
pub fn refine_start(start: i64, end: i64, turns: &[Turn]) -> i64 {
    let first = turns
        .iter()
        .filter(|t| t.start_ms < end && t.end_ms > start)
        .map(|t| t.start_ms)
        .min();
    match first {
        Some(s) if s > start + 500 && s < end => s,
        _ => start,
    }
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Word-set similarity (Jaccard), 0–1. Script-agnostic: works for Tamil,
/// Hindi and mixed text as well as English.
pub fn similarity(a: &str, b: &str) -> f32 {
    let (a, b) = (words(a), words(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.iter().filter(|w| b.contains(w)).count();
    let union = a.len() + b.len() - inter;
    inter as f32 / union.max(1) as f32
}

/// A microphone line that repeats a call line heard at the same time: the
/// mic picked up the speakers (no headphones). Such lines are dropped so the
/// same speech is not attributed twice (FR-03.09).
pub fn is_echo(mic_start: i64, mic_end: i64, mic_text: &str, system: &[(i64, i64, &str)]) -> bool {
    system.iter().any(|&(s0, s1, text)| {
        let shorter = (mic_end - mic_start).min(s1 - s0).max(1);
        // Allow for the acoustic delay between speaker and microphone.
        overlap_ms(mic_start - 300, mic_end + 300, s0, s1) * 2 >= shorter && similarity(mic_text, text) >= 0.6
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(start_ms: i64, end_ms: i64, speaker: i32) -> Turn {
        Turn { start_ms, end_ms, speaker }
    }

    #[test]
    fn picks_the_dominant_speaker() {
        let turns = [t(0, 4000, 0), t(4000, 9000, 1)];
        assert_eq!(attribute(500, 3500, &turns), Attribution { speaker: Some(0), overlap: false });
        assert_eq!(attribute(3500, 8000, &turns).speaker, Some(1));
    }

    #[test]
    fn flags_real_overlap_but_not_boundary_jitter() {
        let crosstalk = [t(0, 5000, 0), t(2000, 5000, 1)];
        assert!(attribute(0, 5000, &crosstalk).overlap);
        let handover = [t(0, 4800, 0), t(4800, 9000, 1)];
        assert!(!attribute(0, 5000, &handover).overlap);
    }

    #[test]
    fn gaps_use_nearby_turn_or_stay_unknown() {
        let turns = [t(0, 2000, 3)];
        assert_eq!(attribute(2200, 2600, &turns).speaker, Some(3));
        assert_eq!(attribute(9000, 9500, &turns).speaker, None);
        assert_eq!(attribute(0, 1000, &[]).speaker, None);
    }

    #[test]
    fn snaps_stretched_starts_to_the_voice() {
        let turns = [t(0, 3000, 0), t(23386, 26423, 0)];
        assert_eq!(refine_start(18200, 26600, &turns), 23386);
        assert_eq!(refine_start(23300, 26600, &turns), 23300, "small differences are left alone");
        assert_eq!(refine_start(100, 2900, &turns), 100);
        assert_eq!(refine_start(5000, 9000, &turns), 5000, "no voice found: unchanged");
    }

    #[test]
    fn similarity_ignores_case_and_punctuation_in_any_script() {
        assert!(similarity("Let's ship it, Friday!", "lets ship it friday") > 0.99);
        assert!(similarity("நாளைக்கு meeting இருக்கு", "நாளைக்கு meeting இருக்கு.") > 0.99);
        assert!(similarity("completely different words", "nothing alike here") < 0.01);
    }

    #[test]
    fn drops_mic_echo_of_call_audio_only() {
        let call = [(1000, 4000, "Priya will update the permission screen")];
        assert!(is_echo(1150, 4100, "priya will update the permission screen", &call));
        assert!(!is_echo(1150, 4100, "I disagree with that plan", &call), "different words are real speech");
        assert!(!is_echo(9000, 12000, "priya will update the permission screen", &call), "same words later are not echo");
    }
}
