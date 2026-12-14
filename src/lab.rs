//! Ferrite's newer extras, the rules and the kept data. Drawn and
//! wired in `crate::ui::lab`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The volume and equalizer remembered for one song.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SongMemory {
    pub title: String,
    pub volume: Option<u8>,
    pub eq_on: bool,
    pub eq_preamp_db: f32,
    pub eq_bands_db: [f32; 10],
}

/// What was worked out about a song from its sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    pub bpm: f32,
    /// Pitch class from C, 0..12.
    pub tonic: u8,
    pub minor: bool,
}

impl Facts {
    pub fn key_name(&self) -> String {
        crate::analysis::key_name(self.tonic, self.minor)
    }

    pub fn label(&self) -> String {
        let (wheel, major) = crate::analysis::camelot(self.tonic, self.minor);
        format!("{:.0} BPM \u{00b7} {} ({wheel}{})", self.bpm, self.key_name(), if major { "B" } else { "A" })
    }
}

/// Where you jump to soon after a song starts, remembered so the intro can
/// be skipped for you.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IntroSkip {
    /// The last few places jumped to, in milliseconds.
    pub jumps: Vec<u32>,
    /// Turned off for this song by hand.
    pub never: bool,
}

/// A jump counts as skipping the intro when it starts in the first five
/// seconds and lands between ten seconds and half the song.
pub fn is_intro_jump(from_ms: u32, to_ms: u32, duration_ms: u32) -> bool {
    from_ms <= 5_000 && to_ms >= 10_000 && to_ms <= duration_ms / 2 && to_ms > from_ms + 5_000
}

impl IntroSkip {
    pub fn record(&mut self, to_ms: u32) {
        self.jumps.push(to_ms);
        if self.jumps.len() > 4 {
            self.jumps.remove(0);
        }
    }

    /// Where to skip to: twice to within three seconds of the same place.
    pub fn target(&self) -> Option<u32> {
        if self.never {
            return None;
        }
        let last = *self.jumps.last()?;
        let near: Vec<u32> = self.jumps.iter().copied().filter(|jump| jump.abs_diff(last) <= 3_000).collect();
        (near.len() >= 2).then(|| near.iter().sum::<u32>() / near.len() as u32)
    }
}

/// The lyric index: songs whose lyrics were shown, searchable by a line.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LyricIndex {
    pub songs: BTreeMap<String, IndexedSong>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexedSong {
    pub title: String,
    pub artist: String,
    /// The words, lowercase, one line per line.
    pub text: String,
}

/// Lowercase letters and digits only, spaces between words: so "Don't stop"
/// finds "dont stop" and the other way round.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = true;
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
            space = false;
        } else if c == '\'' || c == '\u{2019}' {
            continue;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    out.trim_end().to_string()
}

impl LyricIndex {
    pub fn add(&mut self, uri: &str, title: &str, artist: &str, lines: &[String]) -> bool {
        let text = lines.iter().map(|line| fold(line)).filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n");
        if text.is_empty() || self.songs.get(uri).is_some_and(|song| song.text == text) {
            return false;
        }
        self.songs.insert(uri.to_string(), IndexedSong { title: title.into(), artist: artist.into(), text });
        true
    }

    /// Songs with a line holding every word of `query`, with that line.
    pub fn search(&self, query: &str, limit: usize) -> Vec<(String, &IndexedSong, String)> {
        let words: Vec<String> = fold(query).split(' ').filter(|word| !word.is_empty()).map(str::to_string).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let phrase = words.join(" ");
        let mut found: Vec<(u8, String, &IndexedSong, String)> = Vec::new();
        for (uri, song) in &self.songs {
            // A line holding the phrase beats one holding the words apart.
            let best = song.text.lines().filter_map(|line| {
                if line.contains(&phrase) {
                    Some((0, line))
                } else if words.iter().all(|word| line.split(' ').any(|have| have.starts_with(word.as_str()))) {
                    Some((1, line))
                } else {
                    None
                }
            }).min_by_key(|(rank, _)| *rank);
            if let Some((rank, line)) = best {
                found.push((rank, uri.clone(), song, line.to_string()));
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.title.cmp(&b.2.title)));
        found.into_iter().take(limit).map(|(_, uri, song, line)| (uri, song, line)).collect()
    }
}

/// Hearing: a day's sound dose, after the WHO's 80 dB for 40 hours a week,
/// which is 100% of a safe day at about 5.7 hours at 80 dB. Each 3 dB louder
/// halves the safe time.
pub fn dose_per_second(level_db: f32) -> f32 {
    const SAFE_SECONDS_AT_80: f32 = 40.0 * 3600.0 / 7.0;
    if level_db < 60.0 {
        return 0.0;
    }
    100.0 / SAFE_SECONDS_AT_80 * 2f32.powf((level_db - 80.0) / 3.0)
}

/// A rough sound level at the ear: full scale at full volume taken as
/// about 100 dB on ordinary headphones.
pub fn ear_level_db(rms: f32, volume_percent: u8) -> f32 {
    let volume = (f32::from(volume_percent.min(100)) / 100.0).powi(3).max(1e-6);
    let level = (rms * volume).max(1e-9);
    100.0 + 20.0 * level.log10() + 3.0
}

/// The beat nearest after `position_ms` that starts a bar of four, given
/// where one beat fell and the tempo.
pub fn next_downbeat(position_ms: u32, beat_at_ms: u32, bpm: f32) -> Option<u32> {
    if !(40.0..=240.0).contains(&bpm) {
        return None;
    }
    let bar = 4.0 * 60_000.0 / bpm;
    let since = position_ms as f32 - beat_at_ms as f32;
    let bars = (since / bar).ceil();
    Some((beat_at_ms as f32 + bars * bar).max(position_ms as f32) as u32)
}

/// A lyric line with its letters hidden and its spaces and punctuation
/// kept, for memory mode: "Hold on, love" becomes "____ __, ____".
pub fn blanked(text: &str) -> String {
    text.chars().map(|c| if c.is_alphanumeric() { '_' } else { c }).collect()
}

/// The chorus: the first line that comes back later in the song, from its
/// start to where the run of lines around it ends. Lines are (start, text).
/// Returns the start and end in milliseconds.
pub fn chorus(lines: &[(u32, String)]) -> Option<(u32, u32)> {
    let key = |text: &str| fold(text);
    let mut counts = std::collections::HashMap::new();
    for (_, text) in lines {
        let text = key(text);
        if !text.is_empty() {
            *counts.entry(text).or_insert(0u32) += 1;
        }
    }
    let first = lines.iter().position(|(_, text)| counts.get(&key(text)).copied().unwrap_or(0) > 1)?;
    // The chorus runs on while its lines keep coming back.
    let mut last = first;
    while last + 1 < lines.len() && counts.get(&key(&lines[last + 1].1)).copied().unwrap_or(0) > 1 {
        last += 1;
    }
    let end = lines.get(last + 1).map_or(lines[last].0 + 5_000, |(at, _)| *at);
    Some((lines[first].0, end))
}

/// The tempo of taps on the beat, from four taps on.
pub fn tapped_bpm(taps: &[std::time::Instant]) -> Option<f32> {
    if taps.len() < 4 {
        return None;
    }
    let span = taps.last()?.duration_since(*taps.first()?).as_secs_f32();
    (span > 0.0).then(|| 60.0 * (taps.len() - 1) as f32 / span)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_chorus_is_the_first_run_of_lines_that_comes_back() {
        let lines: Vec<(u32, String)> = [
            (0, "verse one"),
            (5_000, "here we go"),
            (9_000, "all night"),
            (13_000, "second verse"),
            (20_000, "Here we go!"),
            (24_000, "all night"),
        ]
        .into_iter()
        .map(|(at, text)| (at, text.to_string()))
        .collect();
        assert_eq!(super::chorus(&lines), Some((5_000, 13_000)));
        assert_eq!(super::chorus(&lines[..1]), None);
    }

    #[test]
    fn taps_a_half_second_apart_are_120_bpm() {
        let start = std::time::Instant::now();
        let taps: Vec<_> = (0..5).map(|i| start + std::time::Duration::from_millis(500 * i)).collect();
        assert!((super::tapped_bpm(&taps).unwrap() - 120.0).abs() < 0.5);
        assert_eq!(super::tapped_bpm(&taps[..3]), None);
    }

    #[test]
    fn memory_mode_hides_letters_and_keeps_the_shape() {
        assert_eq!(super::blanked("Hold on, love"), "____ __, ____");
    }

    use super::*;

    #[test]
    fn two_jumps_to_the_same_place_make_an_intro_skip() {
        assert!(is_intro_jump(1_000, 42_000, 200_000));
        assert!(!is_intro_jump(30_000, 42_000, 200_000));
        assert!(!is_intro_jump(1_000, 150_000, 200_000));
        let mut skip = IntroSkip::default();
        skip.record(42_000);
        assert_eq!(skip.target(), None);
        skip.record(43_000);
        assert_eq!(skip.target(), Some(42_500));
        skip.record(90_000);
        assert_eq!(skip.target(), None);
        skip.never = true;
        skip.record(90_500);
        assert_eq!(skip.target(), None);
    }

    #[test]
    fn a_remembered_line_finds_its_song() {
        let mut index = LyricIndex::default();
        assert!(index.add("spotify:track:a", "Song A", "X", &["Don't stop me now".into(), "I'm having such a good time".into()]));
        index.add("spotify:track:b", "Song B", "Y", &["Stop and stare".into()]);
        let found = index.search("dont stop", 5);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "spotify:track:a");
        assert_eq!(found[0].2, "dont stop me now");
        assert_eq!(index.search("stop", 5).len(), 2);
        assert!(index.search("  ", 5).is_empty());
        assert!(!index.add("spotify:track:b", "Song B", "Y", &["Stop and stare".into()]));
    }

    #[test]
    fn the_dose_doubles_every_three_decibels() {
        let at_80 = dose_per_second(80.0);
        assert!((dose_per_second(83.0) / at_80 - 2.0).abs() < 0.01);
        assert!((at_80 * 40.0 * 3600.0 / 7.0 - 100.0).abs() < 0.01);
        assert_eq!(dose_per_second(50.0), 0.0);
        assert!(ear_level_db(0.1, 100) > ear_level_db(0.1, 50));
    }

    #[test]
    fn the_downbeat_comes_on_the_bar() {
        // 120 BPM: a bar is two seconds.
        assert_eq!(next_downbeat(5_000, 1_000, 120.0), Some(5_000));
        assert_eq!(next_downbeat(5_100, 1_000, 120.0), Some(7_000));
        assert_eq!(next_downbeat(5_100, 1_000, 10.0), None);
    }
}
