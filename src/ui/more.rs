//! Ferrite's third batch of extras, wired in from `crate::ui::extras` like
//! `crate::ui::lab`:
//!
//! - Jump to the chorus, loop the chorus, skip to the drop
//! - Previous lyric line, a random line to drill, copy the line
//! - Copy a link to this moment
//! - Preview mode: a taste of each song in turn
//! - End trim: skips silence and long fade-outs at a song's end
//! - Ear guard: music back after a long pause comes in quietly
//! - Speed ramp: each pass of a loop plays a little faster, with a counter
//! - Tap tempo, stop after a number of songs, when the queue ends
//! - Back to the song you skipped, where you left it
//! - Tempo lock: keeps to songs near this tempo
//! - A toast for a song on repeat, the day's first song, the longest
//!   session, an hourly recap, song stats

use std::time::{Duration, Instant};

use egui::{Key, Modifiers};

use crate::app::{App, NowPlaying};
use crate::model::{Action, Loadable};

/// How much of each song preview mode plays, and where it starts.
const PREVIEW_SECONDS: u64 = 15;
const PREVIEW_AT: f32 = 0.4;
/// A pause this long makes the music come back quietly.
const EAR_GUARD_PAUSE: Duration = Duration::from_secs(20 * 60);
const EAR_GUARD_RAMP: f32 = 6.0;

#[derive(Default)]
pub struct More {
    /// The song seen last tick: uri, title, where, its length.
    seen: Option<(String, String, u32, u32)>,
    preview: bool,
    preview_started: Option<(String, Instant)>,
    /// When the sound fell quiet near a song's end.
    quiet_since: Option<Instant>,
    paused_since: Option<Instant>,
    ramp: Option<(Instant, u8)>,
    loops: u32,
    taps: Vec<Instant>,
    stop_after: Option<u32>,
    /// The last song skipped part way: uri, title, where.
    skipped: Option<(String, String, u32)>,
    pending_seek: Option<(String, u32)>,
    plays_today: std::collections::HashMap<String, u32>,
    session: Option<Instant>,
    recap_at: Option<Instant>,
    recap_songs: Vec<String>,
    locked_bpm: Option<f32>,
    /// A song we already moved on from, so one skip is pressed once.
    moved_on: Option<String>,
}

#[derive(Clone)]
pub enum Command {
    Chorus,
    LoopChorus,
    Drop,
    PreviousLine,
    RandomLine,
    CopyLine,
    CopyMoment,
    Preview(bool),
    EndTrim(bool),
    EarGuard(bool),
    SpeedRamp(bool),
    StopAfter(Option<u32>),
    QueueEnds,
    Unskip,
    TempoLock(bool),
    SongStats,
}

pub fn entries(app: &App) -> Vec<(String, String, Command, i32)> {
    let mut list = Vec::new();
    let mut add = |label: String, hint: &str, command: Command| list.push((label, hint.to_string(), command, 0));
    let s = &app.settings;
    let more = &app.extras.more;
    if let Some(song) = app.now_playing() {
        if synced_lines(app).is_some() {
            add("Jump to the chorus".into(), "Lyrics", Command::Chorus);
            add("Loop the chorus".into(), "Earworm", Command::LoopChorus);
            add("Back one lyric line".into(), "Alt+Left", Command::PreviousLine);
            add("Drill a random lyric line".into(), "Practice", Command::RandomLine);
            add("Copy this lyric line".into(), "Lyrics", Command::CopyLine);
        }
        if crate::ui::style::loudest_ms(app, &song).is_some() {
            add("Skip to the drop".into(), "The loudest part heard so far", Command::Drop);
        }
        add("Copy a link to this moment".into(), "Share", Command::CopyMoment);
        add("Song stats".into(), "Lines, words, energy, tempo", Command::SongStats);
    }
    add(
        if more.preview { "Preview mode off".into() } else { "Preview mode: a taste of each song".into() },
        "15 seconds each",
        Command::Preview(!more.preview),
    );
    let toggle = |on: bool, yes: &str, no: &str| if on { no.to_string() } else { yes.to_string() };
    add(toggle(s.end_trim, "Trim silence and long fade-outs at song ends", "Stop trimming song ends"), "Local playback", Command::EndTrim(!s.end_trim));
    add(toggle(s.ear_guard, "Ear guard: come back quietly after a long pause", "Ear guard off"), "Volume", Command::EarGuard(!s.ear_guard));
    add(toggle(s.speed_ramp, "Speed ramp: each pass of a loop plays faster", "Speed ramp off"), "Practice", Command::SpeedRamp(!s.speed_ramp));
    add(toggle(s.tempo_lock, "Tempo lock: keep to songs near this tempo", "Tempo lock off"), "Tempo", Command::TempoLock(!s.tempo_lock));
    for count in [1, 3, 5] {
        let label = if count == 1 { "Stop after this song".to_string() } else { format!("Stop after {count} songs") };
        add(label, "Sleep", Command::StopAfter(Some(count)));
    }
    if more.stop_after.is_some() {
        add("Keep playing: cancel the stop".into(), "Sleep", Command::StopAfter(None));
    }
    add("When does the queue end?".into(), "Queue", Command::QueueEnds);
    if let Some((_, title, at)) = &more.skipped {
        add(format!("Back to {title} at {}", crate::extras::clock(u64::from(*at / 1000))), "Undo skip", Command::Unskip);
    }
    list
}

pub fn run(app: &mut App, command: Command) {
    let song = app.now_playing();
    match command {
        Command::Chorus | Command::LoopChorus => {
            let Some((lines, song)) = synced_lines(app).zip(song) else {
                return;
            };
            match crate::lab::chorus(&lines) {
                Some((start, end)) => {
                    if matches!(command, Command::LoopChorus) {
                        app.extras.set_loop(song.uri.clone(), start, end);
                        app.toast("Looping the chorus. Backslash ends it");
                    }
                    app.actions.push(Action::Seek(start));
                }
                None => app.toast("No line comes back in this song"),
            }
        }
        Command::Drop => {
            if let Some(at) = song.as_ref().and_then(|song| crate::ui::style::loudest_ms(app, song)) {
                app.actions.push(Action::Seek(at.saturating_sub(2_000)));
            }
        }
        Command::PreviousLine => previous_line(app),
        Command::RandomLine => {
            if let Some(lines) = synced_lines(app) {
                let starts: Vec<u32> = lines.iter().filter(|(_, text)| !text.trim().is_empty()).map(|(at, _)| *at).collect();
                if !starts.is_empty() {
                    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
                    app.actions.push(Action::Seek(starts[nanos as usize % starts.len()]));
                }
            }
        }
        Command::CopyLine => {
            if let Some(line) = current_line(app) {
                app.actions.push(Action::CopyText(line));
                app.toast("Copied the line");
            }
        }
        Command::CopyMoment => {
            if let Some(song) = song
                && let Some(url) = crate::util::open_spotify_url(&song.uri)
            {
                let seconds = u64::from(song.position_ms / 1000);
                app.actions.push(Action::CopyText(format!("{url}#t={}", crate::extras::clock(seconds))));
                app.toast(format!("Copied a link to {} at {}", song.title, crate::extras::clock(seconds)));
            }
        }
        Command::Preview(on) => {
            app.extras.more.preview = on;
            app.extras.more.preview_started = None;
            app.toast(if on { "Preview mode: 15 seconds of each song, from the middle" } else { "Preview mode off" });
        }
        Command::EndTrim(on) => flag(app, on, |s| &mut s.end_trim, "Silence and long fade-outs at song ends are skipped", "Song ends play out"),
        Command::EarGuard(on) => flag(app, on, |s| &mut s.ear_guard, "After a long pause the music comes back quietly", "Ear guard off"),
        Command::SpeedRamp(on) => flag(app, on, |s| &mut s.speed_ramp, "Each pass of an A-B loop plays 5% faster, up to full speed", "Speed ramp off"),
        Command::TempoLock(on) => {
            app.extras.more.locked_bpm = song.as_ref().and_then(|song| app.settings.song_facts.get(&song.uri)).map(|facts| facts.bpm);
            if on && app.extras.more.locked_bpm.is_none() {
                app.toast("Tempo lock needs this song's tempo first: give it fifteen seconds");
                return;
            }
            flag(app, on, |s| &mut s.tempo_lock, "Tempo lock on: songs far from this tempo are skipped once heard", "Tempo lock off");
        }
        Command::StopAfter(count) => {
            app.extras.more.stop_after = count;
            app.toast(match count {
                None => "Playing on".to_string(),
                Some(1) => "Stopping after this song".to_string(),
                Some(count) => format!("Stopping after {count} songs"),
            });
        }
        Command::QueueEnds => {
            let left = song.as_ref().map_or(0, |song| u64::from(song.duration_ms.saturating_sub(song.position_ms)));
            let (songs, queued) = app.queue.get().map_or((0, 0), |queue| {
                (queue.queue.len(), queue.queue.iter().map(|item| u64::from(item.duration_ms())).sum::<u64>())
            });
            let seconds = ((left + queued) / 1000) as i64;
            match jiff::Zoned::now().checked_add(jiff::SignedDuration::from_secs(seconds)) {
                Ok(end) => app.toast(format!("{songs} songs queued; the queue ends at {}", end.strftime("%H:%M"))),
                Err(_) => app.toast("The queue's length isn't known"),
            }
        }
        Command::Unskip => {
            if let Some((uri, _, at)) = app.extras.more.skipped.take() {
                app.extras.more.pending_seek = Some((uri.clone(), at));
                app.actions.push(Action::PlayUris { uris: vec![uri], index: 0 });
            }
        }
        Command::SongStats => song_stats(app),
    }
}

fn flag(app: &mut App, on: bool, field: impl Fn(&mut crate::settings::Settings) -> &mut bool, yes: &str, no: &str) {
    *field(&mut app.settings) = on;
    app.mark_settings_dirty();
    app.toast(if on { yes } else { no });
}

/// The playing song's timed lyric lines, as (start, text).
fn synced_lines(app: &App) -> Option<Vec<(u32, String)>> {
    let song = app.now_playing()?;
    let Loadable::Loaded(Some(lyrics)) = &app.lyrics else {
        return None;
    };
    if app.lyrics_uri.as_deref() != Some(song.uri.as_str()) || !lyrics.synced {
        return None;
    }
    let lines: Vec<(u32, String)> = lyrics.lines.iter().filter_map(|line| Some((line.at_ms?, line.text.clone()))).collect();
    (!lines.is_empty()).then_some(lines)
}

fn current_line(app: &App) -> Option<String> {
    let song = app.now_playing()?;
    let Loadable::Loaded(Some(lyrics)) = &app.lyrics else {
        return None;
    };
    if app.lyrics_uri.as_deref() != Some(song.uri.as_str()) {
        return None;
    }
    let index = lyrics.active_line(song.position_ms)?;
    lyrics.lines.get(index).map(|line| line.text.trim().to_string()).filter(|line| !line.is_empty())
}

fn previous_line(app: &mut App) {
    let (Some(song), Some(lines)) = (app.now_playing(), synced_lines(app)) else {
        return;
    };
    // The line before the one being sung, or this one's start if it is
    // more than a moment in.
    let current = lines.iter().rposition(|(at, _)| *at <= song.position_ms);
    let target = match current {
        Some(index) if song.position_ms.saturating_sub(lines[index].0) > 1_500 => lines[index].0,
        Some(index) if index > 0 => lines[index - 1].0,
        _ => 0,
    };
    app.actions.push(Action::Seek(target));
}

fn song_stats(app: &mut App) {
    let Some(song) = app.now_playing() else {
        return;
    };
    let mut parts = Vec::new();
    if let Loadable::Loaded(Some(lyrics)) = &app.lyrics
        && app.lyrics_uri.as_deref() == Some(song.uri.as_str())
    {
        let sung: Vec<&str> = lyrics.lines.iter().map(|line| line.text.trim()).filter(|text| !text.is_empty()).collect();
        let words: Vec<String> = sung.iter().flat_map(|line| line.split_whitespace()).map(crate::lab::fold).filter(|word| !word.is_empty()).collect();
        let unique = words.iter().collect::<std::collections::HashSet<_>>().len();
        parts.push(format!("{} lines, {} words, {unique} different", sung.len(), words.len()));
    }
    if let Some(energy) = crate::ui::style::energy(app, &song) {
        parts.push(energy.to_string());
    }
    if let Some(facts) = app.settings.song_facts.get(&song.uri) {
        parts.push(facts.label());
    }
    if parts.is_empty() {
        app.toast("Nothing known about this song yet");
    } else {
        app.toast(format!("{}: {}", song.title, parts.join(" \u{b7} ")));
    }
}

pub fn keys(app: &mut App, ctx: &egui::Context) {
    if ctx.input_mut(|input| input.consume_key(Modifiers::ALT, Key::ArrowLeft)) {
        previous_line(app);
    }
    // Tap tempo: Alt+T on the beat, four times or more.
    if ctx.input_mut(|input| input.consume_key(Modifiers::ALT, Key::T)) {
        let now = Instant::now();
        let taps = &mut app.extras.more.taps;
        if taps.last().is_some_and(|last| now.duration_since(*last) > Duration::from_secs(2)) {
            taps.clear();
        }
        taps.push(now);
        if taps.len() > 8 {
            taps.remove(0);
        }
        match crate::lab::tapped_bpm(taps) {
            Some(bpm) => app.toast(format!("Tapped {bpm:.0} BPM")),
            None => app.toast("Keep tapping Alt+T on the beat"),
        }
    }
}

// ---------------------------------------------------------------- tick

pub fn tick(app: &mut App, song: Option<&NowPlaying>, now: Instant) {
    ear_guard(app, song, now);
    let Some(song) = song else {
        return;
    };
    let previous = app.extras.more.seen.replace((song.uri.clone(), song.title.clone(), song.position_ms, song.duration_ms));
    match previous {
        Some((uri, _, at, _)) if uri == song.uri => loop_pass(app, song, at),
        Some((uri, title, at, duration)) => song_changed(app, song, Some((uri, title, at, duration))),
        None => song_changed(app, song, None),
    }
    if let Some((uri, at)) = app.extras.more.pending_seek.clone()
        && uri == song.uri
        && !song.loading
    {
        app.extras.more.pending_seek = None;
        app.actions.push(Action::Seek(at));
    }
    preview(app, song, now);
    end_trim(app, song, now);
    tempo_lock(app, song);
    session(app, song, now);
}

/// Moves on from the playing song, once.
fn move_on(app: &mut App, song: &NowPlaying) -> bool {
    if app.extras.more.moved_on.as_deref() == Some(song.uri.as_str()) {
        return false;
    }
    app.extras.more.moved_on = Some(song.uri.clone());
    app.actions.push(Action::Next);
    true
}

fn song_changed(app: &mut App, song: &NowPlaying, old: Option<(String, String, u32, u32)>) {
    let more = &mut app.extras.more;
    more.loops = 0;
    more.quiet_since = None;
    more.preview_started = None;
    if let Some((uri, title, at, duration)) = old {
        // Left part way, not near its end: offer to go back.
        if at > 5_000 && duration > 0 && at + 15_000 < duration {
            more.skipped = Some((uri, title, at));
        }
        if let Some(left) = more.stop_after {
            if left <= 1 {
                more.stop_after = None;
                if song.playing {
                    app.actions.push(Action::TogglePlay);
                }
                app.toast("Stopped, as asked");
            } else {
                more.stop_after = Some(left - 1);
            }
        }
    }
    let more = &mut app.extras.more;
    let plays = more.plays_today.entry(song.uri.clone()).or_default();
    *plays += 1;
    let third = *plays == 3;
    more.recap_songs.push(song.uri.clone());
    if third {
        app.toast(format!("{} again: third time today", song.title));
    }
    let today = jiff::Zoned::now().date().to_string();
    if !app.settings.first_songs.contains_key(&today) {
        let artist = song.artists.first().map(|artist| artist.name.as_str()).unwrap_or_default();
        app.settings.first_songs.insert(today, format!("{} \u{2014} {artist}", song.title));
        while app.settings.first_songs.len() > 366 {
            app.settings.first_songs.pop_first();
        }
        app.mark_settings_dirty();
    }
}

/// A jump back to the loop's start is one pass: count it, and with the speed
/// ramp on, play the next pass a little faster.
fn loop_pass(app: &mut App, song: &NowPlaying, before: u32) {
    let Some((uri, a)) = app.extras.ab_loop() else {
        return;
    };
    if uri != song.uri || before < song.position_ms + 1_000 || song.position_ms > a + 1_500 {
        return;
    }
    app.extras.more.loops += 1;
    let loops = app.extras.more.loops;
    if app.settings.speed_ramp && app.settings.practice_speed < 1.0 {
        app.settings.practice_speed = (app.settings.practice_speed + 0.05).min(1.0);
        app.refresh_eq();
        app.toast(format!("Pass {loops}: {:.0}% speed", app.settings.practice_speed * 100.0));
    } else if loops % 5 == 0 {
        app.toast(format!("Pass {loops}"));
    }
}

fn preview(app: &mut App, song: &NowPlaying, now: Instant) {
    if !app.extras.more.preview || song.loading || !song.playing || song.duration_ms == 0 {
        return;
    }
    match &app.extras.more.preview_started {
        Some((uri, at)) if *uri == song.uri => {
            if now.duration_since(*at) >= Duration::from_secs(PREVIEW_SECONDS) {
                move_on(app, song);
            }
        }
        _ => {
            app.extras.more.preview_started = Some((song.uri.clone(), now));
            app.actions.push(Action::Seek((song.duration_ms as f32 * PREVIEW_AT) as u32));
        }
    }
}

/// Skips a song's end once it falls silent for a few seconds after its
/// middle, or near-silent in its last 25 seconds.
fn end_trim(app: &mut App, song: &NowPlaying, now: Instant) {
    if !app.settings.end_trim || !song.playing || !song.local || song.loading || song.duration_ms < 60_000 {
        app.extras.more.quiet_since = None;
        return;
    }
    let samples = app.winamp.tap.window(2048, app.visualizer_lag());
    if samples.is_empty() {
        return;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    let left = song.duration_ms.saturating_sub(song.position_ms);
    let silent = song.position_ms > song.duration_ms / 2 && rms < 0.002;
    let fading = left < 25_000 && rms < 0.012;
    if !(silent || fading) {
        app.extras.more.quiet_since = None;
        return;
    }
    let since = *app.extras.more.quiet_since.get_or_insert(now);
    let needed = Duration::from_secs(if silent { 3 } else { 4 });
    if now.duration_since(since) >= needed && left > 2_000 && move_on(app, song) {
        app.toast("Trimmed the quiet end");
    }
}

fn ear_guard(app: &mut App, song: Option<&NowPlaying>, now: Instant) {
    let playing = song.is_some_and(|song| song.playing);
    if let Some((start, to)) = app.extras.more.ramp {
        let t = now.duration_since(start).as_secs_f32() / EAR_GUARD_RAMP;
        if t >= 1.0 || !playing {
            app.extras.more.ramp = None;
            app.actions.push(Action::SetVolume(to));
        } else {
            app.actions.push(Action::PreviewVolume((f32::from(to) * (0.35 + 0.65 * t)) as u8));
        }
        return;
    }
    if !playing {
        if song.is_some() && app.extras.more.paused_since.is_none() {
            app.extras.more.paused_since = Some(now);
        }
        return;
    }
    if let (Some(since), Some(song)) = (app.extras.more.paused_since.take(), song)
        && app.settings.ear_guard
        && song.local
        && song.volume_percent > 30
        && now.duration_since(since) >= EAR_GUARD_PAUSE
    {
        app.extras.more.ramp = Some((now, song.volume_percent));
        app.actions.push(Action::PreviewVolume((f32::from(song.volume_percent) * 0.35) as u8));
    }
}

fn tempo_lock(app: &mut App, song: &NowPlaying) {
    if !app.settings.tempo_lock || song.loading || song.position_ms > 60_000 {
        return;
    }
    let (Some(locked), Some(facts)) = (app.extras.more.locked_bpm, app.settings.song_facts.get(&song.uri)) else {
        return;
    };
    let bpm = facts.bpm;
    let ratio = bpm / locked;
    let near = [0.5, 1.0, 2.0].iter().any(|r| (ratio / r - 1.0).abs() < 0.08);
    if !near && move_on(app, song) {
        app.toast(format!("Tempo lock: skipped {bpm:.0} BPM"));
    }
}

/// Keeps the longest unbroken listening, and once an hour sums it up.
fn session(app: &mut App, song: &NowPlaying, now: Instant) {
    if !song.playing {
        if app.extras.more.paused_since.is_some_and(|since| now.duration_since(since) > Duration::from_secs(10 * 60)) {
            app.extras.more.session = None;
            app.extras.more.recap_at = None;
            app.extras.more.recap_songs.clear();
        }
        return;
    }
    let start = *app.extras.more.session.get_or_insert(now);
    let seconds = now.duration_since(start).as_secs();
    if seconds > app.settings.longest_session + 60 {
        let first = app.settings.longest_session < 30 * 60 && seconds >= 30 * 60;
        app.settings.longest_session = seconds;
        app.mark_settings_dirty();
        if first {
            app.toast("Your longest listening session yet");
        }
    }
    let due = *app.extras.more.recap_at.get_or_insert(now + Duration::from_secs(3600));
    if now < due {
        return;
    }
    app.extras.more.recap_at = Some(now + Duration::from_secs(3600));
    let songs = std::mem::take(&mut app.extras.more.recap_songs);
    let facts: Vec<_> = songs.iter().filter_map(|uri| app.settings.song_facts.get(uri)).collect();
    let mut text = format!("The last hour: {} songs", songs.len());
    if !facts.is_empty() {
        let bpm = facts.iter().map(|facts| facts.bpm).sum::<f32>() / facts.len() as f32;
        text.push_str(&format!(", around {bpm:.0} BPM"));
        let mut keys = std::collections::HashMap::new();
        for facts in &facts {
            *keys.entry(facts.key_name()).or_insert(0) += 1;
        }
        if let Some((key, _)) = keys.into_iter().max_by_key(|(_, count)| *count) {
            text.push_str(&format!(", mostly {key}"));
        }
    }
    app.toast(text);
}

/// Lines for the stats window.
pub fn stats_lines(app: &App) -> Vec<String> {
    let mut lines = Vec::new();
    if app.settings.longest_session >= 60 {
        lines.push(format!("Longest session: {}", crate::extras::long_duration(app.settings.longest_session)));
    }
    if let Some((day, song)) = app.settings.first_songs.iter().next_back() {
        lines.push(format!("First song of {day}: {song}"));
    }
    lines
}
