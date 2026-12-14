//! Ferrite's extras: listening stats kept on this computer, the timers,
//! the command palette's matching, and the small rules behind them. The
//! drawing and the wiring live in `ui::extras`.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use egui::Color32;
use serde::{Deserialize, Serialize};

/// One song's share of the stats.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackStat {
    pub title: String,
    pub artist: String,
    pub plays: u32,
    pub seconds: u64,
    /// The local day of the first and the latest counted play.
    pub first: String,
    pub last: String,
    /// Times it was left before it counted as played.
    pub skips: u32,
}

/// What was listened to. It is kept in the settings file and never sent
/// anywhere. `history` keeps the last plays for Recents; this keeps totals.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    /// By song URI.
    pub tracks: HashMap<String, TrackStat>,
    /// Seconds by artist name.
    pub artists: HashMap<String, u64>,
    /// Seconds by local day, as "YYYY-MM-DD".
    pub days: BTreeMap<String, u64>,
    /// The songs counted as played on each day, for "on this day".
    pub played_on: BTreeMap<String, Vec<String>>,
}

// shortcut: the maps are trimmed to these sizes, which keeps the settings
// file small; move the stats to a file of their own if longer history is wanted.
const MAX_TRACKS: usize = 1000;
const MAX_ARTISTS: usize = 500;
const MAX_DAYS: usize = 800;
const MAX_DAY_SONGS: usize = 40;
/// Play counts worth a note about the song's story.
pub const MILESTONES: [u32; 5] = [10, 25, 50, 100, 250];
/// A day counts toward the streak after this much listening.
pub const STREAK_SECONDS: u64 = 60;

impl Stats {
    /// Adds `seconds` of `uri` heard on `day`.
    pub fn listen(&mut self, uri: &str, title: &str, artist: &str, day: &str, seconds: u64) {
        let track = self.tracks.entry(uri.to_string()).or_default();
        if track.title != title {
            track.title = title.to_string();
        }
        if track.artist != artist {
            track.artist = artist.to_string();
        }
        track.seconds += seconds;
        if !artist.is_empty() {
            *self.artists.entry(artist.to_string()).or_default() += seconds;
        }
        *self.days.entry(day.to_string()).or_default() += seconds;
        self.trim();
    }

    /// Counts one play of `uri` on `day`, and answers its play count.
    pub fn played(&mut self, uri: &str, day: &str) -> u32 {
        let Some(track) = self.tracks.get_mut(uri) else {
            return 0;
        };
        track.plays += 1;
        if track.first.is_empty() {
            track.first = day.to_string();
        }
        track.last = day.to_string();
        let songs = self.played_on.entry(day.to_string()).or_default();
        if songs.len() < MAX_DAY_SONGS && !songs.iter().any(|song| song == uri) {
            songs.push(uri.to_string());
        }
        track.plays
    }

    /// Counts `uri` as left before it played long enough.
    pub fn skipped(&mut self, uri: &str) {
        if let Some(track) = self.tracks.get_mut(uri) {
            track.skips += 1;
        }
    }

    /// Songs played often that have not been played for a month: the
    /// forgotten favourites, most played first.
    pub fn forgotten(&self, today: jiff::civil::Date, count: usize) -> Vec<String> {
        let Some(cutoff) = days_back(today, 31).last().map(|day| day.to_string()) else {
            return Vec::new();
        };
        let mut tracks: Vec<_> = self
            .tracks
            .iter()
            .filter(|(_, t)| t.plays >= 3 && !t.last.is_empty() && t.last < cutoff)
            .collect();
        tracks.sort_by_key(|(_, track)| std::cmp::Reverse(track.plays));
        tracks.into_iter().take(count).map(|(uri, _)| uri.clone()).collect()
    }

    /// What was played a year before `today`.
    pub fn year_ago(&self, today: jiff::civil::Date) -> Vec<String> {
        today
            .checked_sub(jiff::Span::new().years(1))
            .ok()
            .and_then(|day| self.played_on.get(&day.to_string()))
            .cloned()
            .unwrap_or_default()
    }

    /// Songs skipped at least three times more often than played.
    pub fn often_skipped(&self, count: usize) -> Vec<(&String, &TrackStat)> {
        let mut tracks: Vec<_> =
            self.tracks.iter().filter(|(_, t)| t.skips >= 3 && t.skips > t.plays).collect();
        tracks.sort_by_key(|(uri, track)| (std::cmp::Reverse(track.skips), (*uri).clone()));
        tracks.truncate(count);
        tracks
    }

    fn trim(&mut self) {
        if self.tracks.len() > MAX_TRACKS {
            let keep: std::collections::HashSet<String> = self
                .top_tracks_by_time(MAX_TRACKS * 9 / 10)
                .into_iter()
                .collect();
            self.tracks.retain(|uri, _| keep.contains(uri));
        }
        if self.artists.len() > MAX_ARTISTS {
            let keep: std::collections::HashSet<String> = self
                .top_artists(MAX_ARTISTS * 9 / 10)
                .into_iter()
                .map(|(name, _)| name.clone())
                .collect();
            self.artists.retain(|name, _| keep.contains(name));
        }
        while self.days.len() > MAX_DAYS {
            self.days.pop_first();
        }
        while self.played_on.len() > MAX_DAYS {
            self.played_on.pop_first();
        }
    }

    fn top_tracks_by_time(&self, count: usize) -> Vec<String> {
        let mut tracks: Vec<_> = self.tracks.iter().collect();
        tracks.sort_by_key(|(_, track)| std::cmp::Reverse((track.plays, track.seconds)));
        tracks.into_iter().take(count).map(|(uri, _)| uri.clone()).collect()
    }

    /// The most played songs, most first.
    pub fn top_tracks(&self, count: usize) -> Vec<(&String, &TrackStat)> {
        let mut tracks: Vec<_> = self.tracks.iter().filter(|(_, t)| t.plays > 0).collect();
        tracks.sort_by(|a, b| (b.1.plays, b.1.seconds, a.0).cmp(&(a.1.plays, a.1.seconds, b.0)));
        tracks.truncate(count);
        tracks
    }

    /// The most listened artists, most first.
    pub fn top_artists(&self, count: usize) -> Vec<(&String, u64)> {
        let mut artists: Vec<_> = self.artists.iter().map(|(n, s)| (n, *s)).collect();
        artists.sort_by(|a, b| (b.1, a.0).cmp(&(a.1, b.0)));
        artists.truncate(count);
        artists
    }

    pub fn day(&self, day: jiff::civil::Date) -> u64 {
        self.days.get(&day.to_string()).copied().unwrap_or(0)
    }

    /// Seconds over the seven days that end with `today`.
    pub fn week(&self, today: jiff::civil::Date) -> u64 {
        days_back(today, 7).map(|day| self.day(day)).sum()
    }

    pub fn total(&self) -> u64 {
        self.days.values().sum()
    }

    /// Days in a row with some listening, ending today, or yesterday while
    /// today has none yet.
    pub fn streak(&self, today: jiff::civil::Date) -> u32 {
        let mut count = 0;
        for (index, day) in days_back(today, MAX_DAYS).enumerate() {
            if self.day(day) >= STREAK_SECONDS {
                count += 1;
            } else if index > 0 {
                break;
            }
        }
        count
    }

    /// The day with the most listening.
    pub fn best_day(&self) -> Option<(&String, u64)> {
        self.days
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
            .map(|(day, seconds)| (day, *seconds))
    }
}

/// `count` days going back from `today`, today first.
pub fn days_back(today: jiff::civil::Date, count: usize) -> impl Iterator<Item = jiff::civil::Date> {
    std::iter::successors(Some(today), |day| day.yesterday().ok()).take(count)
}

/// A saved moment in a song or episode.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmark {
    pub uri: String,
    pub title: String,
    pub position_ms: u32,
}

/// A saved queue: the song that was playing, then what was queued.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub name: String,
    pub uris: Vec<String>,
}

/// Bookmarks and snapshots kept at most.
pub const MAX_BOOKMARKS: usize = 50;
pub const MAX_SNAPSHOTS: usize = 10;

/// Adds `item` to the front of `list`, keeping at most `max`.
pub fn push_front<T>(list: &mut Vec<T>, item: T, max: usize) {
    list.insert(0, item);
    list.truncate(max);
}

/// A Spotify link that starts at `position_ms`: the `spotify:` link with a
/// `#m:ss` start, which the Spotify apps open at that second.
pub fn share_uri(uri: &str, position_ms: u32) -> String {
    format!("{uri}#{}", clock(u64::from(position_ms / 1000)))
}

/// Whether an A-B loop at `a`..`b` should jump back to `a` from `position`.
pub fn loop_jump(position_ms: u32, a: u32, b: u32) -> bool {
    b > a && position_ms >= b
}

/// A private note on a song, with its title so the palette can list it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub title: String,
    pub text: String,
}

/// A one-click setup: volume, accent and equalizer, and what to play.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// Percent.
    pub volume: u8,
    pub accent: Option<[u8; 3]>,
    pub eq_on: bool,
    pub eq_preamp_db: f32,
    pub eq_bands_db: [f32; 10],
    /// A Spotify link to play, or empty.
    pub play: String,
}

/// Whether `hour` falls in the night that starts at `from` and ends at 7.
pub fn is_night(hour: u8, from: u8) -> bool {
    if from >= NIGHT_ENDS { hour >= from || hour < NIGHT_ENDS } else { (from..NIGHT_ENDS).contains(&hour) }
}

pub const NIGHT_ENDS: u8 = 7;

/// The Windows accent colour, from the `AccentColor` value Windows keeps as
/// 0xAABBGGRR.
#[cfg(windows)]
pub fn windows_accent() -> Option<[u8; 3]> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let mut value: u32 = 0;
    let mut bytes = size_of::<u32>() as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows_sys::w!("Software\\Microsoft\\Windows\\DWM"),
            windows_sys::w!("AccentColor"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut bytes,
        )
    };
    (read == 0 && bytes == 4).then(|| abgr(value))
}

#[cfg(not(windows))]
pub fn windows_accent() -> Option<[u8; 3]> {
    None
}

fn abgr(value: u32) -> [u8; 3] {
    [(value & 255) as u8, ((value >> 8) & 255) as u8, ((value >> 16) & 255) as u8]
}

/// The desktop wallpaper's path, or `None` where Windows says nothing.
#[cfg(windows)]
pub fn wallpaper() -> Option<String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SystemParametersInfoW};
    let mut path = [0u16; 260];
    let read = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, path.as_mut_ptr().cast(), 0) };
    let end = path.iter().position(|unit| *unit == 0).unwrap_or(path.len());
    (read != 0 && end > 0).then(|| String::from_utf16_lossy(&path[..end]))
}

/// Sets the desktop wallpaper to the image at `path`.
#[cfg(windows)]
pub fn set_wallpaper(path: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW,
    };
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, wide.as_mut_ptr().cast(), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) != 0 }
}

#[cfg(not(windows))]
pub fn wallpaper() -> Option<String> {
    None
}

#[cfg(not(windows))]
pub fn set_wallpaper(_path: &std::path::Path) -> bool {
    false
}

/// The cover at `art`, filling a 1920x1080 frame, blurred and darkened, saved
/// as a PNG at `out`. Run off the UI thread.
pub fn wallpaper_from_cover(art: &std::path::Path, out: &std::path::Path) -> Result<(), String> {
    let image = image::open(art).map_err(|error| error.to_string())?;
    let mut frame = image.resize_to_fill(1920, 1080, image::imageops::FilterType::Triangle).blur(28.0).to_rgb8();
    for pixel in frame.pixels_mut() {
        for channel in &mut pixel.0 {
            *channel = (f32::from(*channel) * 0.7) as u8;
        }
    }
    frame.save(out).map_err(|error| error.to_string())
}

/// Ferrite's sting: two soft notes, a fifth apart, as a WAV file.
pub fn sting_wav() -> Vec<u8> {
    const RATE: u32 = 22_050;
    let notes = [(523.25_f32, 0.0_f32), (783.99, 0.14)];
    let length = (RATE as f32 * 0.7) as usize;
    let mut samples = vec![0f32; length];
    for (frequency, start) in notes {
        let first = (start * RATE as f32) as usize;
        for (index, sample) in samples.iter_mut().enumerate().skip(first) {
            let time = (index - first) as f32 / RATE as f32;
            let envelope = (time * 60.0).min(1.0) * (-time * 6.0).exp();
            *sample += (std::f32::consts::TAU * frequency * time).sin() * envelope * 0.22;
        }
    }
    let data: Vec<u8> = samples.iter().flat_map(|sample| ((sample.clamp(-1.0, 1.0) * 32_000.0) as i16).to_le_bytes()).collect();
    let mut wav = Vec::with_capacity(44 + data.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend_from_slice(&data);
    wav
}

/// Plays the sting without waiting for it.
#[cfg(windows)]
pub fn play_sting() {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    // Windows reads the sound while it plays, so it has to outlive this call.
    static STING: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let wav = STING.get_or_init(sting_wav);
    unsafe { PlaySoundW(wav.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

#[cfg(not(windows))]
pub fn play_sting() {}

/// How well `query` matches `text`: `None` when its letters are not all in
/// `text` in order; higher is better, and word starts and runs count most.
pub fn fuzzy(query: &str, text: &str) -> Option<i32> {
    let query: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if query.is_empty() {
        return Some(0);
    }
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let (mut at, mut score, mut last) = (0, 0, None::<usize>);
    for (index, c) in text.iter().enumerate() {
        if at == query.len() {
            break;
        }
        if *c != query[at] {
            continue;
        }
        score += 1;
        if last.is_some_and(|last| last + 1 == index) {
            score += 3;
        }
        if index == 0 || !text[index - 1].is_alphanumeric() {
            score += 5;
        }
        last = Some(index);
        at += 1;
    }
    (at == query.len()).then(|| score - (text.len() as i32 / 16))
}

/// A time of day typed in the palette: "7", "7:30", "07:30", "7am", "7:30pm",
/// "19:30". Answers the hour and minute on a 24-hour clock.
pub fn parse_time(text: &str) -> Option<(u8, u8)> {
    let text = text.trim().to_lowercase().replace(' ', "");
    let (text, half) = if let Some(rest) = text.strip_suffix("am") {
        (rest.to_string(), Some(false))
    } else if let Some(rest) = text.strip_suffix("pm") {
        (rest.to_string(), Some(true))
    } else {
        (text, None)
    };
    let (hour, minute) = match text.split_once(':') {
        Some((hour, minute)) => (hour.parse::<u8>().ok()?, minute.parse::<u8>().ok()?),
        None => (text.parse::<u8>().ok()?, 0),
    };
    let hour = match half {
        Some(pm) if (1..=12).contains(&hour) => hour % 12 + if pm { 12 } else { 0 },
        Some(_) => return None,
        None => hour,
    };
    (hour < 24 && minute < 60).then_some((hour, minute))
}

/// Minutes typed in the palette: "20", "20m", "20 min", "1h", "1h30".
pub fn parse_minutes(text: &str) -> Option<u32> {
    let text = text.trim().to_lowercase().replace(' ', "");
    let text = text.trim_end_matches("utes").trim_end_matches("ins").trim_end_matches("in");
    let minutes = if let Some((hours, rest)) = text.split_once('h') {
        let rest = rest.trim_end_matches('m');
        hours.parse::<u32>().ok()? * 60 + if rest.is_empty() { 0 } else { rest.parse::<u32>().ok()? }
    } else {
        text.trim_end_matches('m').parse::<u32>().ok()?
    };
    (1..=24 * 60).contains(&minutes).then_some(minutes)
}

/// "12:05", or "1:02:05" past an hour.
pub fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// "42 min", "5 h 2 min", "under a minute".
pub fn long_duration(seconds: u64) -> String {
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    match (hours, minutes) {
        (0, 0) => "under a minute".into(),
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// A volume moving from one level to another, eased at both ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    pub from: u8,
    pub to: u8,
    pub start: Instant,
    pub seconds: f32,
    /// What happens when it ends.
    pub then: AfterFade,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterFade {
    Nothing,
    /// Pause, then put the volume back to `from` so the next play is heard.
    Pause,
}

impl Fade {
    /// The level at `now`, and whether the fade is over.
    pub fn level(&self, now: Instant) -> (u8, bool) {
        let t = (now.saturating_duration_since(self.start).as_secs_f32() / self.seconds.max(0.01)).min(1.0);
        let eased = t * t * (3.0 - 2.0 * t);
        let level = f32::from(self.from) + (f32::from(self.to) - f32::from(self.from)) * eased;
        (level.round().clamp(0.0, 100.0) as u8, t >= 1.0)
    }
}

/// A focus timer's turn: work, then a break, then work again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusPhase {
    Work,
    Break,
}

impl FocusPhase {
    pub fn length(self) -> Duration {
        match self {
            FocusPhase::Work => Duration::from_secs(25 * 60),
            FocusPhase::Break => Duration::from_secs(5 * 60),
        }
    }

    pub fn next(self) -> Self {
        match self {
            FocusPhase::Work => FocusPhase::Break,
            FocusPhase::Break => FocusPhase::Work,
        }
    }
}

/// Up, up, down, down, left, right, left, right, B, A.
pub const KONAMI: [egui::Key; 10] = [
    egui::Key::ArrowUp,
    egui::Key::ArrowUp,
    egui::Key::ArrowDown,
    egui::Key::ArrowDown,
    egui::Key::ArrowLeft,
    egui::Key::ArrowRight,
    egui::Key::ArrowLeft,
    egui::Key::ArrowRight,
    egui::Key::B,
    egui::Key::A,
];

/// How far into [`KONAMI`] the keys have got after `key`.
pub fn konami_step(progress: usize, key: egui::Key) -> usize {
    if KONAMI.get(progress) == Some(&key) {
        progress + 1
    } else if key == KONAMI[0] {
        // A third up keeps the two that count.
        if progress == 2 { 2 } else { 1 }
    } else {
        0
    }
}

/// A palette entry from the quick-play file: a name and what it plays.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct QuickPlay {
    pub name: String,
    /// A Spotify link or URI.
    pub play: String,
    /// Or a playlist search, whose best match plays.
    pub search: String,
}

/// The quick-play file's entries; anything unreadable is left out.
pub fn parse_quickplay(text: &str) -> Vec<QuickPlay> {
    let values: Vec<serde_json::Value> = serde_json::from_str(text).unwrap_or_default();
    values
        .into_iter()
        .filter_map(|value| serde_json::from_value::<QuickPlay>(value).ok())
        .filter(|entry| !entry.name.trim().is_empty() && !(entry.play.is_empty() && entry.search.is_empty()))
        .collect()
}

pub const QUICKPLAY_EXAMPLE: &str = r#"[
  { "name": "Morning coffee", "search": "morning acoustic" },
  { "name": "Deep focus", "search": "deep focus" },
  { "name": "Today's Top Hits", "play": "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M" }
]
"#;

/// Colours the accent can be held at instead of following the art.
pub const ACCENTS: [(&str, [u8; 3]); 6] = [
    ("Rust", [0xce, 0x42, 0x2b]),
    ("Ember", [0xe8, 0x8a, 0x1a]),
    ("Moss", [0x4f, 0x9a, 0x52]),
    ("Tide", [0x2b, 0x86, 0xb8]),
    ("Plum", [0x9b, 0x4f, 0x96]),
    ("Rose", [0xd9, 0x4f, 0x76]),
];

/// `palette` with its accent held at `lock`, when there is one.
pub fn lock_accent(mut palette: crate::theme::Palette, lock: Option<[u8; 3]>) -> crate::theme::Palette {
    let Some([r, g, b]) = lock else {
        return palette;
    };
    let lift = |c: u8| c.saturating_add((f32::from(255 - c) * 0.18) as u8);
    palette.accent = Color32::from_rgb(r, g, b);
    palette.accent_hover = Color32::from_rgb(lift(r), lift(g), lift(b));
    let luma = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    palette.on_accent = if luma > 150.0 { Color32::from_rgb(20, 20, 20) } else { Color32::WHITE };
    palette
}

/// How hard the bass hits in `samples`, 0..=1: a low-pass at about 140 Hz
/// at 44.1 kHz, then the loudness of what gets through.
pub fn bass_level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut low = 0.0f32;
    let mut sum = 0.0f32;
    for sample in samples {
        low += 0.02 * (sample - low);
        sum += low * low;
    }
    ((sum / samples.len() as f32).sqrt() * 4.0).clamp(0.0, 1.0)
}

/// The screens as left, top, width and height in pixels, the main one first.
#[cfg(windows)]
pub fn monitors() -> Vec<[i32; 4]> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    unsafe extern "system" fn found(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> i32 {
        // SAFETY: `data` is the Vec passed below, alive for the whole call.
        let screens = unsafe { &mut *(data as *mut Vec<[i32; 4]>) };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: `info` is a MONITORINFO with its size set.
        if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            let r = info.rcMonitor;
            let screen = [r.left, r.top, r.right - r.left, r.bottom - r.top];
            // MONITORINFOF_PRIMARY.
            if info.dwFlags & 1 != 0 {
                screens.insert(0, screen);
            } else {
                screens.push(screen);
            }
        }
        1
    }
    let mut screens: Vec<[i32; 4]> = Vec::new();
    // SAFETY: the callback only writes to `screens`, which outlives the call.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(found),
            &mut screens as *mut Vec<[i32; 4]> as LPARAM,
        );
    }
    screens
}

#[cfg(not(windows))]
pub fn monitors() -> Vec<[i32; 4]> {
    Vec::new()
}

/// Running on battery, so effects should go easy.
#[cfg(windows)]
pub fn on_battery() -> bool {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    // SAFETY: a zeroed SYSTEM_POWER_STATUS is a valid out-parameter.
    let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    // SAFETY: `status` is a valid out-parameter.
    (unsafe { GetSystemPowerStatus(&mut status) }) != 0 && status.ACLineStatus == 0
}

#[cfg(not(windows))]
pub fn on_battery() -> bool {
    false
}

/// A full-screen game, video or presentation is in front.
#[cfg(windows)]
pub fn fullscreen_app() -> bool {
    use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
    let mut state = 0;
    // SAFETY: `state` is a valid out-parameter.
    let ok = unsafe { SHQueryUserNotificationState(&mut state) } >= 0;
    // QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE.
    ok && matches!(state, 2..=4)
}

#[cfg(not(windows))]
pub fn fullscreen_app() -> bool {
    false
}

static TRAY_COVER: std::sync::Mutex<Option<image::RgbaImage>> = std::sync::Mutex::new(None);
static TRAY_BEAT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Keeps the cover at `art`, small, for the tray icon.
pub fn set_tray_cover(art: &std::path::Path) -> Result<(), String> {
    // Drop the last song's cover first, so a failed decode shows the app icon
    // rather than the wrong album.
    *TRAY_COVER.lock().unwrap_or_else(|p| p.into_inner()) = None;
    let cover = image::open(art).map_err(|error| error.to_string())?;
    let small = cover.resize_to_fill(64, 64, image::imageops::FilterType::Triangle).into_rgba8();
    *TRAY_COVER.lock().unwrap_or_else(|p| p.into_inner()) = Some(small);
    Ok(())
}

/// How bright the tray ring is, 0..=1.
pub fn set_tray_beat(level: f32) {
    TRAY_BEAT.store(level.clamp(0.0, 1.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// The tray icon: the cover in a circle, with a ring as bright as the beat.
/// Draws the app icon until a cover is kept.
pub fn tray_cover_icon(size: usize) -> Vec<u8> {
    let cover = TRAY_COVER.lock().unwrap_or_else(|p| p.into_inner());
    let Some(cover) = cover.as_ref() else {
        return crate::util::app_icon_rgba(size);
    };
    let beat = f32::from_bits(TRAY_BEAT.load(std::sync::atomic::Ordering::Relaxed));
    let small = image::imageops::resize(cover, size as u32, size as u32, image::imageops::FilterType::Triangle);
    let radius = size as f32 / 2.0;
    let ring = (size as f32 / 8.0).max(1.0);
    let mut out = Vec::with_capacity(size * size * 4);
    for (x, y, pixel) in small.enumerate_pixels() {
        let dx = x as f32 + 0.5 - radius;
        let dy = y as f32 + 0.5 - radius;
        let distance = (dx * dx + dy * dy).sqrt();
        let [r, g, b, _] = pixel.0;
        if distance > radius {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else if distance > radius - ring {
            // The ring: white, as strong as the beat, over a dark rim.
            let lift = |c: u8| (f32::from(c) * 0.25 * (1.0 - beat) + 255.0 * beat) as u8;
            out.extend_from_slice(&[lift(r), lift(g), lift(b), 255]);
        } else {
            out.extend_from_slice(&[r, g, b, 255]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_bass_level_hears_low_notes_and_not_high_ones() {
        let tone = |hz: f32| -> Vec<f32> {
            (0..4096).map(|i| 0.5 * (i as f32 * hz * std::f32::consts::TAU / 44_100.0).sin()).collect()
        };
        assert!(bass_level(&tone(60.0)) > 0.8);
        assert!(bass_level(&tone(5_000.0)) < 0.15);
        assert_eq!(bass_level(&[]), 0.0);
    }

    #[test]
    fn the_tray_cover_is_round_and_the_ring_follows_the_beat() {
        let path = std::env::temp_dir().join("spotify-rust-tray-cover-test.png");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 0, 0, 255])).save(&path).unwrap();
        set_tray_cover(&path).unwrap();
        set_tray_beat(1.0);
        let icon = tray_cover_icon(16);
        assert_eq!(icon.len(), 16 * 16 * 4);
        assert_eq!(icon[3], 0, "the corner is outside the circle");
        let middle = (8 * 16 + 8) * 4;
        assert_eq!(&icon[middle..middle + 3], &[200, 0, 0]);
        let rim = (8 * 16 + 1) * 4;
        assert_eq!(&icon[rim..rim + 3], &[255, 255, 255], "a full beat lights the ring white");
        let _ = std::fs::remove_file(path);
    }

    use super::*;

    fn date(text: &str) -> jiff::civil::Date {
        text.parse().unwrap()
    }

    #[test]
    fn stats_count_plays_time_and_days() {
        let mut stats = Stats::default();
        stats.listen("spotify:track:a", "A", "Band", "2026-12-12", 100);
        stats.listen("spotify:track:a", "A", "Band", "2026-12-13", 50);
        stats.listen("spotify:track:b", "B", "Other", "2026-12-13", 30);
        stats.played("spotify:track:a", "2026-12-13");
        stats.played("spotify:track:a", "2026-12-13");
        stats.played("spotify:track:b", "2026-12-13");
        stats.played("spotify:track:missing", "2026-12-13");
        let top = stats.top_tracks(5);
        assert_eq!(top[0].0, "spotify:track:a");
        assert_eq!((top[0].1.plays, top[0].1.seconds), (2, 150));
        assert_eq!(stats.top_artists(1), vec![(&"Band".to_string(), 150)]);
        assert_eq!(stats.day(date("2026-12-13")), 80);
        assert_eq!(stats.week(date("2026-12-13")), 180);
        assert_eq!(stats.total(), 180);
        assert_eq!(stats.best_day(), Some((&"2026-12-12".to_string(), 100)));
    }

    #[test]
    fn forgotten_favourites_skips_and_a_year_ago() {
        let mut stats = Stats::default();
        stats.listen("old", "Old", "Band", "2025-12-13", 60);
        for _ in 0..3 {
            stats.played("old", "2025-12-13");
        }
        stats.listen("new", "New", "Band", "2026-12-13", 60);
        for _ in 0..3 {
            stats.played("new", "2026-12-12");
        }
        assert_eq!(stats.forgotten(date("2026-12-13"), 10), vec!["old".to_string()]);
        assert_eq!(stats.year_ago(date("2026-12-13")), vec!["old".to_string()]);
        assert_eq!(stats.tracks["old"].first, "2025-12-13");
        for _ in 0..2 {
            stats.skipped("new");
        }
        stats.listen("meh", "Meh", "Band", "2026-12-13", 5);
        for _ in 0..3 {
            stats.skipped("meh");
        }
        let skipped: Vec<_> = stats.often_skipped(5).into_iter().map(|(uri, _)| uri.as_str()).collect();
        assert_eq!(skipped, vec!["meh"]);
    }

    #[test]
    fn the_sting_is_a_whole_wav_file() {
        let wav = sting_wav();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize, wav.len() - 8);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize, wav.len() - 44);
    }

    #[test]
    fn night_hours_and_the_windows_colour() {
        assert!(is_night(23, 22) && is_night(3, 22) && !is_night(7, 22) && !is_night(21, 22));
        assert!(is_night(1, 0) && !is_night(8, 0));
        assert_eq!(abgr(0xff31_2e8a), [0x8a, 0x2e, 0x31]);
    }

    #[test]
    fn loops_links_and_capped_lists() {
        assert!(loop_jump(30_000, 10_000, 30_000));
        assert!(!loop_jump(29_999, 10_000, 30_000));
        assert!(!loop_jump(40_000, 30_000, 30_000));
        assert_eq!(share_uri("spotify:track:x", 83_400), "spotify:track:x#1:23");
        let mut list = vec![1, 2];
        push_front(&mut list, 0, 2);
        assert_eq!(list, vec![0, 1]);
    }

    #[test]
    fn a_streak_survives_until_today_ends() {
        let mut stats = Stats::default();
        for day in ["2026-12-10", "2026-12-11", "2026-12-12"] {
            stats.listen("u", "t", "a", day, STREAK_SECONDS);
        }
        // Nothing yet today: yesterday's streak still stands.
        assert_eq!(stats.streak(date("2026-12-13")), 3);
        stats.listen("u", "t", "a", "2026-12-13", STREAK_SECONDS);
        assert_eq!(stats.streak(date("2026-12-13")), 4);
        // A missed day ends it.
        assert_eq!(stats.streak(date("2026-12-15")), 0);
    }

    #[test]
    fn the_stats_stay_small() {
        let mut stats = Stats::default();
        for index in 0..=MAX_TRACKS {
            stats.listen(&format!("u{index}"), "t", &format!("a{index}"), "2026-12-13", 1);
        }
        assert!(stats.tracks.len() <= MAX_TRACKS);
        assert!(stats.artists.len() <= MAX_ARTISTS);
    }

    #[test]
    fn fuzzy_needs_every_letter_in_order_and_prefers_word_starts() {
        assert_eq!(fuzzy("", "anything"), Some(0));
        assert!(fuzzy("slp", "Sleep in 30 minutes").is_some());
        assert!(fuzzy("pls", "Sleep").is_none());
        assert!(fuzzy("tv", "TV mode") > fuzzy("tv", "Start over"));
        assert!(fuzzy("liked", "Liked Songs") > fuzzy("liked", "Play my most liked"));
    }

    #[test]
    fn typed_times_and_minutes() {
        assert_eq!(parse_time("7"), Some((7, 0)));
        assert_eq!(parse_time("07:30"), Some((7, 30)));
        assert_eq!(parse_time("7:30pm"), Some((19, 30)));
        assert_eq!(parse_time("12am"), Some((0, 0)));
        assert_eq!(parse_time("12 pm"), Some((12, 0)));
        assert_eq!(parse_time("19:30"), Some((19, 30)));
        assert_eq!(parse_time("25:00"), None);
        assert_eq!(parse_time("13pm"), None);
        assert_eq!(parse_time("soon"), None);
        assert_eq!(parse_minutes("20"), Some(20));
        assert_eq!(parse_minutes("20 min"), Some(20));
        assert_eq!(parse_minutes("45minutes"), Some(45));
        assert_eq!(parse_minutes("1h"), Some(60));
        assert_eq!(parse_minutes("1h30"), Some(90));
        assert_eq!(parse_minutes("0"), None);
        assert_eq!(parse_minutes("later"), None);
    }

    #[test]
    fn durations_read_plainly() {
        assert_eq!(clock(65), "1:05");
        assert_eq!(clock(3725), "1:02:05");
        assert_eq!(long_duration(20), "under a minute");
        assert_eq!(long_duration(42 * 60), "42 min");
        assert_eq!(long_duration(3600), "1 h");
        assert_eq!(long_duration(5 * 3600 + 120), "5 h 2 min");
    }

    #[test]
    fn a_fade_eases_from_start_to_end() {
        let start = Instant::now();
        let fade = Fade { from: 80, to: 0, start, seconds: 10.0, then: AfterFade::Pause };
        assert_eq!(fade.level(start), (80, false));
        assert_eq!(fade.level(start + Duration::from_secs(5)), (40, false));
        assert_eq!(fade.level(start + Duration::from_secs(11)), (0, true));
    }

    #[test]
    fn the_konami_code_counts_through_and_restarts() {
        let mut progress = 0;
        for key in KONAMI {
            progress = konami_step(progress, key);
        }
        assert_eq!(progress, KONAMI.len());
        // A third up keeps the code going.
        let progress = [egui::Key::ArrowUp; 3].into_iter().fold(0, konami_step);
        assert_eq!(progress, 2);
        assert_eq!(konami_step(5, egui::Key::Q), 0);
    }

    #[test]
    fn quickplay_keeps_only_usable_entries() {
        let entries = parse_quickplay(QUICKPLAY_EXAMPLE);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].search, "morning acoustic");
        let entries = parse_quickplay(r#"[{"name":"x"},{"name":"","play":"y"},5,{"name":"ok","play":"spotify:album:1"}]"#);
        assert_eq!(entries, vec![QuickPlay { name: "ok".into(), play: "spotify:album:1".into(), search: String::new() }]);
        assert!(parse_quickplay("not json").is_empty());
    }

    #[test]
    fn a_held_accent_replaces_the_palettes() {
        let palette = crate::theme::Palette::light();
        assert_eq!(lock_accent(palette, None), palette);
        let held = lock_accent(palette, Some(ACCENTS[0].1));
        assert_eq!(held.accent, Color32::from_rgb(0xce, 0x42, 0x2b));
        assert_eq!(held.on_accent, Color32::WHITE);
    }
}
