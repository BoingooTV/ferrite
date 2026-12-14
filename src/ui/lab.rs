//! Ferrite's newer extras, wired into the palette, the tick and the
//! overlays from `crate::ui::extras`. The rules and kept data are in
//! `crate::lab`.
//!
//! - Practice mode: speed without a change of key, key shift, loop a line
//! - Vocal cut
//! - Per-song volume and equalizer
//! - Tempo and key, worked out from the sound; harmonic next; beat fade
//! - Learned intro skip
//! - Search by a remembered lyric
//! - No-vocals focus
//! - Dynamic Lighting, sunrise alarm, lyric cards, the year in colour
//! - Pause on lock, duck for calls, a daily hearing dose

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Align2, Color32, Id, Key, Modifiers, Rect, RichText, Sense, pos2, vec2};

use crate::app::{App, NowPlaying};
use crate::lab::{self, Facts, LyricIndex, SongMemory};
use crate::model::{Action, Loadable};
use crate::theme;

/// How long the sunrise takes to reach full warmth, and how long it holds.
const SUNRISE: Duration = Duration::from_secs(60);
const SUNRISE_HOLD: Duration = Duration::from_secs(120);
/// How often the lock and the microphone are looked at.
const DESK_EVERY: Duration = Duration::from_secs(3);
/// The beat fade's length in bars, and the fade-in after it.
const FADE_BARS: f32 = 2.0;
const FADE_IN: f32 = 1.5;

type Analysed = Arc<Mutex<Option<(String, Option<(Facts, u32)>)>>>;

#[derive(Default)]
pub struct Lab {
    /// The song seen last tick, where it was and when.
    seen: Option<(String, u32, Instant)>,
    /// A seek of our own is under way; it is not one of yours to learn.
    own_jump_until: Option<Instant>,
    intro_done: Option<String>,
    /// The song whose remembered volume and equalizer are applied, and what
    /// they replaced.
    memory_on: Option<(String, u8, bool, f32, [f32; 10])>,
    memory_checked: Option<String>,
    analysed: Analysed,
    analysis_due: Option<(String, Instant)>,
    analysis_running: bool,
    /// Where a beat fell in the playing song, in its milliseconds.
    beat_at: Option<(String, u32)>,
    fade: Option<BeatFade>,
    harmonic_done: Option<String>,
    vocal_checked: Option<String>,
    index: Option<LyricIndex>,
    indexed: Option<String>,
    lights: Option<crate::desk::Lights>,
    light_sent: Option<(Instant, Option<[u8; 3]>)>,
    pub(crate) sunrise: Option<Instant>,
    desk_at: Option<Instant>,
    paused_for_lock: bool,
    ducked: Option<u8>,
    dose_warned: Option<String>,
    colour_at: Option<Instant>,
    card: Option<Card>,
    card_rect: Option<Rect>,
}

#[derive(Clone, Copy)]
enum BeatFade {
    Out { start: Instant, seconds: f32, from: u8 },
    In { start: Instant, to: u8 },
}

struct Card {
    title: String,
    artist: String,
    line: String,
    art: Option<String>,
    colours: [Color32; 2],
}

#[derive(Clone)]
pub enum Command {
    Speed(f32),
    Semitones(f32),
    PracticeOff,
    VocalCut(bool),
    LoopLine,
    Remember,
    Forget,
    Facts,
    Harmonic(bool),
    BeatFade(bool),
    KeepIntro,
    PlayFound(String),
    FocusInstrumental(bool),
    Lighting(bool),
    Sunrise(bool),
    LockPause(bool),
    CallDuck(bool),
    Card,
    Bar(crate::settings::BarStyle),
    Volume(crate::settings::VolumeStyle),
    Cover(crate::settings::CoverStyle),
    Memory(bool),
    Theme(&'static str),
}

// ---------------------------------------------------------------- palette

/// The lab's palette entries: label, hint, command and boost.
pub fn entries(app: &mut App, query: &str) -> Vec<(String, String, Command, i32)> {
    let mut list = Vec::new();
    let mut add = |label: String, hint: &str, command: Command, boost: i32| list.push((label, hint.to_string(), command, boost));
    let song = app.now_playing();
    let typed = |prefixes: &[&str]| prefixes.iter().find_map(|prefix| query.strip_prefix(prefix).map(str::trim));

    if let Some(percent) = typed(&["speed ", "tempo "]).and_then(|text| text.trim_end_matches('%').parse::<f32>().ok()) {
        let speed = (percent / 100.0).clamp(crate::eq::MIN_SPEED, crate::eq::MAX_SPEED);
        add(format!("Practice: play at {:.0}%", speed * 100.0), "Same key, local playback", Command::Speed(speed), 1000);
    }
    if let Some(steps) = typed(&["key ", "pitch "]).and_then(|text| text.trim_start_matches('+').parse::<f32>().ok()) {
        let steps = steps.clamp(-6.0, 6.0);
        add(format!("Practice: key {steps:+.0} semitones"), "Same speed, local playback", Command::Semitones(steps), 1000);
    }
    if let Some(words) = typed(&["lyric ", "lyrics ", "words "]).filter(|words| words.len() >= 2) {
        let words = words.to_string();
        let found: Vec<(String, String, String, String)> = lyric_index(app)
            .search(&words, 12)
            .into_iter()
            .map(|(uri, song, line)| (uri, song.title.clone(), song.artist.clone(), line))
            .collect();
        if found.is_empty() {
            add(format!("No song you've heard has \"{words}\""), "Lyric search", Command::Facts, 900);
        }
        for (uri, title, artist, line) in found {
            add(format!("{title} \u{2014} {artist}: \u{201c}{line}\u{201d}"), "Lyric search", Command::PlayFound(uri), 1000);
        }
    }

    let speed = app.settings.practice_speed;
    for percent in [50, 75, 90] {
        if (speed * 100.0).round() as i32 != percent {
            add(format!("Practice: play at {percent}%"), "Same key. Type \"speed 80\" for any", Command::Speed(percent as f32 / 100.0), 0);
        }
    }
    add("Practice: key up a semitone".into(), "Type \"key -2\" for any", Command::Semitones(app.settings.practice_semitones + 1.0), 0);
    add("Practice: key down a semitone".into(), "Type \"key +2\" for any", Command::Semitones(app.settings.practice_semitones - 1.0), 0);
    if speed != 1.0 || app.settings.practice_semitones != 0.0 {
        add("Practice off: normal speed and key".into(), "Practice", Command::PracticeOff, 50);
    }
    let cut = app.settings.vocal_cut;
    add(if cut { "Vocal cut off" } else { "Vocal cut on: sing it yourself" }.into(), "Karaoke, local playback", Command::VocalCut(!cut), 0);
    let line = active_line(app).is_some();
    if let Some(song) = song.as_ref() {
        if line {
            add("Loop this lyric line".into(), "Practice", Command::LoopLine, 0);
            add("Lyric card of this line".into(), "Ctrl+Shift+L", Command::Card, 0);
        }
        if app.settings.song_memory.contains_key(&song.uri) {
            add("Forget this song's volume and equalizer".into(), "Per-song memory", Command::Forget, 0);
        }
        add("Remember volume and equalizer for this song".into(), "Per-song memory", Command::Remember, 0);
        let facts = app.settings.song_facts.get(&song.uri);
        add(
            facts.map_or("Song details: listening for the tempo and key".into(), |facts| format!("This song: {}", facts.label())),
            "Worked out from the sound",
            Command::Facts,
            0,
        );
        if app.settings.intro_skips.get(&song.uri).is_some_and(|skip| skip.target().is_some()) {
            add("Keep this song's intro".into(), "Stop skipping it", Command::KeepIntro, 0);
        }
    }
    let toggle = |on: bool, yes: &str, no: &str| if on { no.to_string() } else { yes.to_string() };
    let s = &app.settings;
    let rows = [
        (toggle(s.harmonic_next, "Harmonic next: play the queued song that mixes best", "Harmonic next off"), "Key and tempo", Command::Harmonic(!s.harmonic_next)),
        (toggle(s.beat_fade, "Beat fade: songs end on the bar", "Beat fade off"), "Transitions", Command::BeatFade(!s.beat_fade)),
        (toggle(s.focus_instrumental, "No-vocals focus: skip songs with words while focusing", "No-vocals focus off"), "Focus", Command::FocusInstrumental(!s.focus_instrumental)),
        (toggle(s.dynamic_lighting, "Keyboard and mouse lighting on", "Keyboard and mouse lighting off"), "Windows Dynamic Lighting", Command::Lighting(!s.dynamic_lighting)),
        (toggle(s.sunrise, "Sunrise alarm on", "Sunrise alarm off"), "The alarm brightens the screen edge", Command::Sunrise(!s.sunrise)),
        (toggle(s.lock_pause, "Pause when the screen locks", "Keep playing when the screen locks"), "Away", Command::LockPause(!s.lock_pause)),
        (toggle(s.call_duck, "Turn down for calls", "Stop turning down for calls"), "When another app uses the mic", Command::CallDuck(!s.call_duck)),
    ];
    for (label, hint, command) in rows {
        add(label, hint, command, 0);
    }
    use crate::settings::{BarStyle, CoverStyle, VolumeStyle};
    for (style, name) in [(BarStyle::Line, "Line"), (BarStyle::Wave, "Wave"), (BarStyle::Groove, "Groove"), (BarStyle::Pulse, "Pulse"), (BarStyle::Lyrics, "Lyrics")] {
        if s.bar_style != style {
            add(format!("Progress bar: {name}"), "Style", Command::Bar(style), 0);
        }
    }
    for (style, name) in [(VolumeStyle::Line, "Line"), (VolumeStyle::Steps, "Steps"), (VolumeStyle::Ramp, "Ramp")] {
        if s.volume_style != style {
            add(format!("Volume: {name}"), "Style", Command::Volume(style), 0);
        }
    }
    for (style, name) in [(CoverStyle::Disc, "Disc"), (CoverStyle::Vinyl, "Vinyl"), (CoverStyle::Square, "Square"), (CoverStyle::Pulse, "Pulse")] {
        if s.cover_style != style {
            add(format!("Cover: {name}"), "Style", Command::Cover(style), 0);
        }
    }
    for (file, _) in crate::theme::FERRITE_THEMES {
        if s.custom_theme.as_deref() != Some(file) {
            add(format!("Theme: {}", file.trim_end_matches(".json")), "Ferrite palette", Command::Theme(file), 0);
        }
    }
    add(
        toggle(s.lyric_memory, "Lyrics memory mode: the chorus stays blank until it's sung", "Lyrics memory mode off"),
        "Lyrics",
        Command::Memory(!s.lyric_memory),
        0,
    );
    list
}

pub fn run(app: &mut App, command: Command) {
    match command {
        Command::Speed(speed) => {
            app.settings.practice_speed = speed.clamp(crate::eq::MIN_SPEED, crate::eq::MAX_SPEED);
            app.refresh_eq();
            app.toast(format!("Practice: {:.0}% speed, same key{}", app.settings.practice_speed * 100.0, local_note(app)));
        }
        Command::Semitones(steps) => {
            app.settings.practice_semitones = steps.round().clamp(-6.0, 6.0);
            app.refresh_eq();
            app.toast(format!("Practice: key {:+.0}{}", app.settings.practice_semitones, local_note(app)));
        }
        Command::PracticeOff => {
            app.settings.practice_speed = 1.0;
            app.settings.practice_semitones = 0.0;
            app.refresh_eq();
            app.toast("Practice off");
        }
        Command::VocalCut(on) => {
            app.settings.vocal_cut = on;
            app.refresh_eq();
            app.toast(if on { format!("Vocal cut on{}", local_note(app)) } else { "Vocal cut off".into() });
        }
        Command::LoopLine => {
            if let (Some((start, end)), Some(song)) = (active_line(app), app.now_playing()) {
                app.extras.set_loop(song.uri, start, end);
                app.actions.push(Action::Seek(start));
                app.toast("Looping this line. Backslash ends it");
            }
        }
        Command::Remember => {
            if let Some(song) = app.now_playing() {
                let memory = SongMemory {
                    title: song.title.clone(),
                    volume: song.local.then_some(song.volume_percent),
                    eq_on: app.settings.eq_on,
                    eq_preamp_db: app.settings.eq_preamp_db,
                    eq_bands_db: app.settings.eq_bands_db,
                };
                app.settings.song_memory.insert(song.uri.clone(), memory);
                app.extras.lab.memory_checked = Some(song.uri);
                app.mark_settings_dirty();
                app.toast("This song keeps this volume and equalizer");
            }
        }
        Command::Forget => {
            if let Some(song) = app.now_playing() {
                app.settings.song_memory.remove(&song.uri);
                app.mark_settings_dirty();
                restore_memory(app);
                app.toast("Forgotten");
            }
        }
        Command::Facts => {
            if let Some(song) = app.now_playing() {
                match app.settings.song_facts.get(&song.uri) {
                    Some(facts) => {
                        let text = format!("{}: {}", song.title, facts.label());
                        app.toast(text);
                    }
                    None => app.toast("Still listening: give it fifteen seconds of playback"),
                }
            }
        }
        Command::Harmonic(on) => set_flag(app, on, |s| &mut s.harmonic_next, "Harmonic next on: the queue is read for the best key and tempo", "Harmonic next off"),
        Command::BeatFade(on) => set_flag(app, on, |s| &mut s.beat_fade, "Beat fade on", "Beat fade off"),
        Command::KeepIntro => {
            if let Some(song) = app.now_playing() {
                app.settings.intro_skips.entry(song.uri).or_default().never = true;
                app.mark_settings_dirty();
                app.toast("This intro stays");
            }
        }
        Command::PlayFound(uri) => app.actions.push(Action::PlayUris { uris: vec![uri], index: 0 }),
        Command::FocusInstrumental(on) => set_flag(app, on, |s| &mut s.focus_instrumental, "No-vocals focus on: songs with words are skipped while the focus timer runs", "No-vocals focus off"),
        Command::Lighting(on) => {
            set_flag(app, on, |s| &mut s.dynamic_lighting, "Lighting on. If nothing lights, turn on Dynamic Lighting in Windows Settings", "Lighting off");
            if !on && let Some(lights) = &app.extras.lab.lights {
                lights.set(None);
            }
        }
        Command::Sunrise(on) => set_flag(app, on, |s| &mut s.sunrise, "Sunrise alarm on", "Sunrise alarm off"),
        Command::LockPause(on) => set_flag(app, on, |s| &mut s.lock_pause, "Music pauses when the screen locks", "Music keeps playing when the screen locks"),
        Command::CallDuck(on) => set_flag(app, on, |s| &mut s.call_duck, "Music turns down while another app uses the microphone", "Call ducking off"),
        Command::Card => open_card(app),
        Command::Bar(style) => {
            app.settings.bar_style = style;
            app.mark_settings_dirty();
        }
        Command::Volume(style) => {
            app.settings.volume_style = style;
            app.mark_settings_dirty();
        }
        Command::Cover(style) => {
            app.settings.cover_style = style;
            app.mark_settings_dirty();
        }
        Command::Theme(file) => app.actions.push(Action::SetCustomTheme(file.to_string())),
        Command::Memory(on) => set_flag(app, on, |s| &mut s.lyric_memory, "Memory mode on: sing the chorus from memory", "Memory mode off"),
    }
}

fn set_flag(app: &mut App, on: bool, field: impl Fn(&mut crate::settings::Settings) -> &mut bool, yes: &str, no: &str) {
    *field(&mut app.settings) = on;
    app.mark_settings_dirty();
    app.toast(if on { yes } else { no });
}

fn local_note(app: &App) -> &'static str {
    if app.now_playing().is_some_and(|song| !song.local) { " (when playing on this computer)" } else { "" }
}

/// The lyric line being sung: its start and end.
fn active_line(app: &App) -> Option<(u32, u32)> {
    let song = app.now_playing()?;
    let Loadable::Loaded(Some(lyrics)) = &app.lyrics else {
        return None;
    };
    if app.lyrics_uri.as_deref() != Some(song.uri.as_str()) || !lyrics.synced {
        return None;
    }
    let index = lyrics.active_line(song.position_ms)?;
    Some((lyrics.lines[index].at_ms?, lyrics.line_end(index)?))
}

fn index_file(app: &App) -> std::path::PathBuf {
    app.dirs.settings_file().with_file_name("lyric-index.json")
}

fn lyric_index(app: &mut App) -> &LyricIndex {
    if app.extras.lab.index.is_none() {
        let index = std::fs::read_to_string(index_file(app)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        app.extras.lab.index = Some(index);
    }
    app.extras.lab.index.get_or_insert_default()
}

// ---------------------------------------------------------------- keys

pub fn keys(app: &mut App, ctx: &egui::Context) {
    if ctx.input_mut(|input| input.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::L)) {
        open_card(app);
    }
}

// ---------------------------------------------------------------- tick

pub fn tick(app: &mut App, ctx: &egui::Context, song: Option<&NowPlaying>, now: Instant, dt: f32) {
    // Practice applies to local playback only; the clock goes back to
    // normal when the music is somewhere else.
    if song.is_some_and(|song| !song.local) {
        crate::eq::set_playback_speed(1.0);
    }
    if let Some(song) = song {
        song_memory(app, song);
        intro_skip(app, song, now);
        analysis(app, song, now);
        beat_fade(app, song, now);
        harmonic_next(app, song);
        focus_instrumental(app, song);
        index_lyrics(app, song);
        hearing(app, song, dt);
        day_colour(app, song, now);
    } else {
        app.extras.lab.seen = None;
    }
    lighting(app, song, now);
    desk(app, song, now);
    if app.extras.lab.fade.is_some() || app.extras.lab.sunrise.is_some() {
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

fn song_memory(app: &mut App, song: &NowPlaying) {
    if app.extras.lab.memory_checked.as_deref() == Some(&song.uri) || song.loading {
        return;
    }
    app.extras.lab.memory_checked = Some(song.uri.clone());
    restore_memory(app);
    let Some(memory) = app.settings.song_memory.get(&song.uri).cloned() else {
        return;
    };
    let s = &app.settings;
    app.extras.lab.memory_on = Some((song.uri.clone(), song.volume_percent, s.eq_on, s.eq_preamp_db, s.eq_bands_db));
    apply_sound(app, memory.volume.filter(|_| song.local), memory.eq_on, memory.eq_preamp_db, memory.eq_bands_db);
    app.toast(format!("{}: its own volume and equalizer", memory.title));
}

/// Puts back what a song's memory replaced.
fn restore_memory(app: &mut App) {
    if let Some((_, volume, on, preamp, bands)) = app.extras.lab.memory_on.take() {
        apply_sound(app, Some(volume), on, preamp, bands);
    }
}

fn apply_sound(app: &mut App, volume: Option<u8>, on: bool, preamp: f32, bands: [f32; 10]) {
    if let Some(volume) = volume {
        app.actions.push(Action::SetVolume(volume.min(100)));
    }
    if app.settings.eq_on != on {
        app.actions.push(Action::ToggleEq);
    }
    app.actions.push(Action::SetEqPreamp(preamp));
    for (band, gain) in bands.into_iter().enumerate() {
        app.actions.push(Action::SetEqBand(band, gain));
    }
}

fn intro_skip(app: &mut App, song: &NowPlaying, now: Instant) {
    let lab = &mut app.extras.lab;
    let previous = lab.seen.replace((song.uri.clone(), song.position_ms, now));
    let own = lab.own_jump_until.is_some_and(|until| now < until);
    match previous {
        Some((uri, from, at)) if uri == song.uri => {
            let expected = from + (now.duration_since(at).as_millis() as f32 * crate::eq::playback_speed()) as u32;
            if !own && song.position_ms > expected + 4_000 && lab::is_intro_jump(from, song.position_ms, song.duration_ms) {
                let skip = app.settings.intro_skips.entry(song.uri.clone()).or_default();
                let had = skip.target().is_some();
                skip.record(song.position_ms);
                let target = skip.target();
                app.mark_settings_dirty();
                if let (false, Some(target)) = (had, target) {
                    app.toast(format!("Next time this intro is skipped to {}", crate::extras::clock(u64::from(target / 1000))));
                }
            }
        }
        _ => {}
    }
    // A song just started: skip its intro once, if you always do.
    if app.extras.lab.intro_done.as_deref() != Some(&song.uri)
        && song.position_ms < 5_000
        && !song.loading
        && song.duration_ms > 0
        && let Some(target) = app.settings.intro_skips.get(&song.uri).and_then(|skip| skip.target())
    {
        app.extras.lab.intro_done = Some(song.uri.clone());
        app.extras.lab.own_jump_until = Some(now + Duration::from_secs(3));
        app.actions.push(Action::Seek(target));
        app.toast(format!("Skipped the intro to {}. \"Keep this song's intro\" in Ctrl+K stops it", crate::extras::clock(u64::from(target / 1000))));
    }
}

/// Listens for the tempo and key once per song, fifteen seconds in, on a
/// worker thread.
fn analysis(app: &mut App, song: &NowPlaying, now: Instant) {
    let finished = app.extras.lab.analysed.lock().ok().and_then(|mut slot| slot.take());
    if let Some((uri, found)) = finished {
        app.extras.lab.analysis_running = false;
        if let Some((facts, beat_at)) = found {
            app.settings.song_facts.insert(uri.clone(), facts);
            app.mark_settings_dirty();
            app.extras.lab.beat_at = Some((uri, beat_at));
        }
    }
    let known = app.settings.song_facts.contains_key(&song.uri);
    let has_beat = app.extras.lab.beat_at.as_ref().is_some_and(|(uri, _)| *uri == song.uri);
    let wanted = !(known && (has_beat || !app.settings.beat_fade));
    if !wanted || app.extras.lab.analysis_running || !song.playing || song.is_episode || app.settings.practice_speed != 1.0 {
        return;
    }
    match &app.extras.lab.analysis_due {
        Some((uri, at)) if *uri == song.uri => {
            if now < *at || song.position_ms < 14_000 || !app.visualizer_sounding(Some(song)) {
                return;
            }
        }
        _ => {
            app.extras.lab.analysis_due = Some((song.uri.clone(), now + Duration::from_secs(14)));
            return;
        }
    }
    app.extras.lab.analysis_due = Some((song.uri.clone(), now + Duration::from_secs(30)));
    app.extras.lab.analysis_running = true;
    let samples = app.winamp.tap.recent();
    // The long buffer runs ahead of what is heard by the visualizer's lag,
    // which is counted in full-rate samples.
    let lag_ms = app.visualizer_lag() as f32 * 1000.0 / (crate::vis::LONG_RATE * 4.0);
    let end_ms = song.position_ms as f32 + lag_ms;
    let uri = song.uri.clone();
    let slot = app.extras.lab.analysed.clone();
    std::thread::spawn(move || {
        let rate = crate::vis::LONG_RATE;
        let found = crate::analysis::tempo(&samples, rate).zip(crate::analysis::key(&samples, rate)).map(|((bpm, _, first), (tonic, minor))| {
            let start_ms = end_ms - samples.len() as f32 * 1000.0 / rate;
            (Facts { bpm, tonic, minor }, (start_ms + first * 1000.0).max(0.0) as u32)
        });
        if let Ok(mut slot) = slot.lock() {
            *slot = Some((uri, found));
        }
    });
}

/// Ends a song with a fade over the last two bars before its last eight
/// seconds, on the downbeat, then fades the next one in.
fn beat_fade(app: &mut App, song: &NowPlaying, now: Instant) {
    match app.extras.lab.fade {
        Some(BeatFade::Out { start, seconds, from }) => {
            let t = now.duration_since(start).as_secs_f32() / seconds;
            if t >= 1.0 {
                app.extras.lab.fade = Some(BeatFade::In { start: now, to: from });
                app.actions.push(Action::PreviewVolume(0));
                app.actions.push(Action::Next);
            } else {
                app.actions.push(Action::PreviewVolume((f32::from(from) * (1.0 - t).powi(2)) as u8));
            }
            return;
        }
        Some(BeatFade::In { start, to }) => {
            let t = now.duration_since(start).as_secs_f32() / FADE_IN;
            if t >= 1.0 {
                app.extras.lab.fade = None;
                app.actions.push(Action::SetVolume(to));
            } else if !song.loading {
                app.actions.push(Action::PreviewVolume((f32::from(to) * t) as u8));
            }
            return;
        }
        None => {}
    }
    if !app.settings.beat_fade || !song.playing || !song.local || song.duration_ms < 60_000 {
        return;
    }
    let (Some(facts), Some((uri, beat_at))) = (app.settings.song_facts.get(&song.uri), &app.extras.lab.beat_at) else {
        return;
    };
    if *uri != song.uri {
        return;
    }
    let bar_ms = 4.0 * 60_000.0 / facts.bpm;
    let seconds = (FADE_BARS * bar_ms / 1000.0).clamp(2.0, 6.0);
    let from = song.duration_ms.saturating_sub(8_000 + (seconds * 1000.0) as u32);
    let Some(downbeat) = lab::next_downbeat(from, *beat_at, facts.bpm) else {
        return;
    };
    if song.position_ms >= downbeat && song.position_ms < downbeat + 1_000 {
        app.extras.lab.fade = Some(BeatFade::Out { start: now, seconds, from: song.volume_percent });
    }
}

/// Near the end of a song, plays next whichever of the queued songs mixes
/// best with it: a neighbouring key and a close tempo.
fn harmonic_next(app: &mut App, song: &NowPlaying) {
    if !app.settings.harmonic_next || app.extras.lab.harmonic_done.as_deref() == Some(&song.uri) {
        return;
    }
    if song.duration_ms.saturating_sub(song.position_ms) > 20_000 || song.duration_ms == 0 {
        return;
    }
    app.extras.lab.harmonic_done = Some(song.uri.clone());
    let Some(here) = app.settings.song_facts.get(&song.uri).copied() else {
        return;
    };
    let Some(queue) = app.queue.get() else {
        return;
    };
    let score = |facts: &Facts| {
        let key = i32::from(crate::analysis::keys_mix((here.tonic, here.minor), (facts.tonic, facts.minor))) * 2;
        let ratio = facts.bpm / here.bpm;
        let tempo = i32::from([0.5, 1.0, 2.0].iter().any(|r| (ratio / r - 1.0).abs() < 0.06));
        key + tempo
    };
    let candidates: Vec<(usize, i32)> = queue
        .queue
        .iter()
        .take(25)
        .enumerate()
        .map(|(index, item)| (index, app.settings.song_facts.get(item.uri()).map_or(-1, score)))
        .collect();
    let first = candidates.first().map_or(-1, |c| c.1);
    let best = candidates.iter().max_by_key(|(index, score)| (*score, -(*index as i32))).copied();
    if let Some((index, best)) = best
        && index > 0
        && best > first
        && best >= 2
    {
        let item = queue.queue[index].clone();
        let name = item.name().to_string();
        app.actions.push(Action::PlayNext { items: vec![item] });
        app.toast(format!("Up next: {name}, in a key that mixes"));
    }
}

fn focus_instrumental(app: &mut App, song: &NowPlaying) {
    if !app.settings.focus_instrumental || !app.extras.focus_work() || !song.playing || song.is_episode {
        return;
    }
    if app.extras.lab.vocal_checked.as_deref() == Some(&song.uri) {
        return;
    }
    if app.lyrics_uri.as_deref() != Some(song.uri.as_str()) {
        app.request_lyrics();
        return;
    }
    match &app.lyrics {
        Loadable::Loaded(Some(lyrics)) => {
            app.extras.lab.vocal_checked = Some(song.uri.clone());
            if !lyrics.instrumental && lyrics.lines.iter().any(|line| !line.text.trim().is_empty()) {
                app.actions.push(Action::Next);
                app.toast("Focus: skipped a song with words");
            }
        }
        Loadable::Loaded(None) | Loadable::Failed(_) => app.extras.lab.vocal_checked = Some(song.uri.clone()),
        _ => {}
    }
}

fn index_lyrics(app: &mut App, song: &NowPlaying) {
    if app.extras.lab.indexed.as_deref() == Some(&song.uri) || app.lyrics_uri.as_deref() != Some(song.uri.as_str()) {
        return;
    }
    let Loadable::Loaded(found) = &app.lyrics else {
        return;
    };
    let lines: Option<Vec<String>> = found.as_ref().map(|lyrics| lyrics.lines.iter().map(|line| line.text.clone()).collect());
    app.extras.lab.indexed = Some(song.uri.clone());
    let Some(lines) = lines else {
        return;
    };
    let artist = song.artists.first().map(|artist| artist.name.clone()).unwrap_or_default();
    lyric_index(app);
    let path = index_file(app);
    let Some(index) = app.extras.lab.index.as_mut() else {
        return;
    };
    if index.add(&song.uri, &song.title, &artist, &lines)
        && let Ok(text) = serde_json::to_string(index)
    {
        std::thread::spawn(move || {
            let _ = std::fs::write(path, text);
        });
    }
}

/// The day's sound dose, from the level heard and the volume.
fn hearing(app: &mut App, song: &NowPlaying, dt: f32) {
    if !song.playing || !song.local || dt <= 0.0 || !app.visualizer_sounding(Some(song)) {
        return;
    }
    let samples = app.winamp.tap.window(2048, app.visualizer_lag());
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt();
    let dose = lab::dose_per_second(lab::ear_level_db(rms, song.volume_percent)) * dt;
    if dose <= 0.0 {
        return;
    }
    let today = jiff::Zoned::now().date().to_string();
    let total = app.settings.hearing.entry(today.clone()).or_insert(0.0);
    *total += dose;
    let total = *total;
    if total >= 100.0 && app.extras.lab.dose_warned.as_deref() != Some(&today) {
        app.extras.lab.dose_warned = Some(today);
        app.toast("That's a full day's safe sound. A little quieter keeps your ears");
    }
    // Keep a month.
    while app.settings.hearing.len() > 31 {
        app.settings.hearing.pop_first();
    }
}

/// Moves the day's colour towards the playing cover's, a minute at a time.
fn day_colour(app: &mut App, song: &NowPlaying, now: Instant) {
    if !song.playing || app.extras.lab.colour_at.is_some_and(|at| now.duration_since(at) < Duration::from_secs(60)) {
        return;
    }
    let Some(colour) = app.now_playing_art_colours().first().copied() else {
        return;
    };
    app.extras.lab.colour_at = Some(now);
    let today = jiff::Zoned::now().date();
    let minutes = (app.settings.stats.day(today) / 60).max(1) as f32;
    let entry = app.settings.day_colours.entry(today.to_string()).or_insert(colour);
    for (kept, new) in entry.iter_mut().zip(colour) {
        *kept = (f32::from(*kept) + (f32::from(new) - f32::from(*kept)) / minutes) as u8;
    }
    while app.settings.day_colours.len() > 400 {
        app.settings.day_colours.pop_first();
    }
}

/// The sunrise's colour and strength now, 0..=1, while it runs.
pub fn sunrise(app: &mut App, now: Instant) -> Option<(Color32, f32)> {
    let start = app.extras.lab.sunrise?;
    let elapsed = now.duration_since(start);
    if elapsed > SUNRISE + SUNRISE_HOLD {
        app.extras.lab.sunrise = None;
        return None;
    }
    let t = (elapsed.as_secs_f32() / SUNRISE.as_secs_f32()).min(1.0);
    let ember = Color32::from_rgb(90, 8, 0);
    let dawn = Color32::from_rgb(255, 120, 30);
    let day = Color32::from_rgb(255, 228, 196);
    let colour = if t < 0.6 { ember.lerp_to_gamma(dawn, t / 0.6) } else { dawn.lerp_to_gamma(day, (t - 0.6) / 0.4) };
    Some((colour, 0.15 + 0.85 * t))
}

/// Called when the alarm goes off.
pub fn alarm_fired(app: &mut App) {
    if app.settings.sunrise {
        app.extras.lab.sunrise = Some(Instant::now());
    }
}

fn lighting(app: &mut App, song: Option<&NowPlaying>, now: Instant) {
    let sunrise = sunrise(app, now);
    if !app.settings.dynamic_lighting && sunrise.is_none() {
        return;
    }
    let wanted = if let Some((colour, strength)) = sunrise {
        let c = colour.gamma_multiply(strength);
        Some([c.r(), c.g(), c.b()])
    } else if song.is_some_and(|song| song.playing) {
        let base = crate::ui::verse::colours(app).glow[0];
        let level = 0.25 + 0.75 * app.extras.beat();
        Some([base.r(), base.g(), base.b()].map(|channel| (f32::from(channel) * level) as u8))
    } else {
        None
    };
    let due = app.extras.lab.light_sent.is_none_or(|(at, sent)| sent != wanted && now.duration_since(at) >= Duration::from_millis(50));
    if due {
        app.extras.lab.lights.get_or_insert_with(crate::desk::Lights::start).set(wanted);
        app.extras.lab.light_sent = Some((now, wanted));
    }
}

/// Pause on lock, and turn down while another app has the microphone.
fn desk(app: &mut App, song: Option<&NowPlaying>, now: Instant) {
    if !(app.settings.lock_pause || app.settings.call_duck) || app.extras.lab.desk_at.is_some_and(|at| now.duration_since(at) < DESK_EVERY) {
        return;
    }
    app.extras.lab.desk_at = Some(now);
    let playing = song.is_some_and(|song| song.playing);
    if app.settings.lock_pause {
        let locked = crate::desk::session_locked();
        if locked && playing && !app.extras.lab.paused_for_lock {
            app.extras.lab.paused_for_lock = true;
            app.actions.push(Action::TogglePlay);
        } else if !locked && app.extras.lab.paused_for_lock {
            app.extras.lab.paused_for_lock = false;
            if !playing {
                app.actions.push(Action::TogglePlay);
                app.toast("Welcome back");
            }
        }
    }
    if app.settings.call_duck {
        let mic = crate::desk::microphone_in_use();
        match (mic, app.extras.lab.ducked, song) {
            (true, None, Some(song)) if song.playing && song.local => {
                app.extras.lab.ducked = Some(song.volume_percent);
                app.actions.push(Action::SetVolume(song.volume_percent / 4));
                app.toast("A call: music turned down");
            }
            (false, Some(volume), _) => {
                app.extras.lab.ducked = None;
                app.actions.push(Action::SetVolume(volume));
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- drawn

fn open_card(app: &mut App) {
    let Some(song) = app.now_playing() else {
        return;
    };
    let line = match &app.lyrics {
        Loadable::Loaded(Some(lyrics)) if app.lyrics_uri.as_deref() == Some(song.uri.as_str()) => {
            lyrics.active_line(song.position_ms).and_then(|index| lyrics.lines.get(index)).map(|line| line.text.trim().to_string())
        }
        _ => None,
    };
    let Some(line) = line.filter(|line| !line.is_empty()) else {
        app.toast("No line is being sung right now");
        return;
    };
    let colours = crate::ui::verse::colours(app).glow;
    app.extras.lab.card = Some(Card {
        title: song.title.clone(),
        artist: song.artists.iter().map(|artist| artist.name.as_str()).collect::<Vec<_>>().join(", "),
        line,
        art: song.art_url.clone(),
        colours,
    });
}

pub fn overlays(app: &mut App, ctx: &egui::Context) {
    practice_chip(app, ctx);
    if app.extras.lab.card.is_some() {
        card(app, ctx);
    }
}

/// A small note at the bottom while practice or the vocal cut is on.
fn practice_chip(app: &App, ctx: &egui::Context) {
    let s = &app.settings;
    let mut parts = Vec::new();
    if s.practice_speed != 1.0 {
        parts.push(format!("{:.0}% speed", s.practice_speed * 100.0));
    }
    if s.practice_semitones != 0.0 {
        parts.push(format!("key {:+.0}", s.practice_semitones));
    }
    if s.vocal_cut {
        parts.push("vocal cut".into());
    }
    if parts.is_empty() || app.tv_mode {
        return;
    }
    let palette = app.palette;
    let text = format!("Practice: {}", parts.join(", "));
    let screen = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("spotify-rust-practice")));
    let galley = painter.layout_no_wrap(text, theme::regular(12.0), palette.text);
    let size = galley.size() + vec2(20.0, 10.0);
    let rect = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 112.0), size);
    painter.rect_filled(rect, 12.0, palette.surface);
    painter.galley(rect.min + vec2(10.0, 5.0), galley, palette.text);
}

/// The lyric card: the cover, the line in large type, the song. Saved as a
/// PNG in Pictures.
fn card(app: &mut App, ctx: &egui::Context) {
    let Some(card) = app.extras.lab.card.as_ref() else {
        return;
    };
    let palette = app.palette;
    let mut close = false;
    let mut save = false;
    let mut drawn = None;
    let response = egui::Modal::new(Id::unique("spotify-rust-lyric-card")).frame(egui::Frame::NONE).backdrop_color(Color32::from_black_alpha(160)).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(440.0, 560.0), Sense::hover());
        drawn = Some(rect);
        let painter = ui.painter();
        let [first, second] = card.colours;
        painter.rect_filled(rect, 22.0, first.lerp_to_gamma(Color32::BLACK, 0.55));
        // A soft wash of the second colour across the bottom.
        let wash = Rect::from_min_max(pos2(rect.left(), rect.center().y), rect.max);
        painter.rect_filled(wash, egui::CornerRadius { nw: 0, ne: 0, sw: 22, se: 22 }, second.gamma_multiply(0.22));
        let cover = Rect::from_min_size(rect.min + vec2(32.0, 32.0), vec2(120.0, 120.0));
        crate::ui::widgets::paint_cover_with_thumbnail(
            ui,
            &palette,
            crate::ui::widgets::CoverSources { requested: card.art.as_deref(), ..Default::default() },
            cover,
            14.0,
            theme::Icon::Music,
            Some(app.backend.art()),
        );
        let painter = ui.painter();
        let text_width = rect.width() - 64.0;
        let mut size = 40.0;
        let galley = loop {
            let galley = painter.layout(format!("\u{201c}{}\u{201d}", card.line), theme::medium(size), Color32::WHITE, text_width);
            if galley.size().y <= 250.0 || size <= 20.0 {
                break galley;
            }
            size -= 2.0;
        };
        painter.galley(pos2(rect.left() + 32.0, cover.bottom() + 36.0), galley, Color32::WHITE);
        let clip = painter.with_clip_rect(rect.shrink(32.0));
        clip.text(rect.left_bottom() + vec2(32.0, -64.0), Align2::LEFT_BOTTOM, &card.title, theme::medium(17.0), Color32::WHITE);
        clip.text(rect.left_bottom() + vec2(32.0, -40.0), Align2::LEFT_BOTTOM, &card.artist, theme::regular(14.0), Color32::from_white_alpha(190));
        painter.text(rect.right_bottom() - vec2(32.0, 40.0), Align2::RIGHT_BOTTOM, "Ferrite", theme::regular(11.0), Color32::from_white_alpha(120));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            save = ui.add(egui::Button::new(RichText::new("Save as image").font(theme::medium(13.0)).color(palette.on_accent)).fill(palette.accent).corner_radius(14)).clicked();
            close = ui.add(egui::Button::new(RichText::new("Close").font(theme::medium(13.0)).color(palette.text)).fill(palette.surface).corner_radius(14)).clicked();
        });
    });
    let title = card.title.clone();
    if drawn.is_some() {
        app.extras.lab.card_rect = drawn;
    }
    if save && let Some(rect) = app.extras.lab.card_rect {
        let scale = ctx.pixels_per_point();
        let name: String = title.chars().filter(|c| c.is_alphanumeric() || *c == ' ').take(40).collect();
        let stamp = jiff::Zoned::now().strftime("%Y%m%d-%H%M%S");
        let out = crate::ui::extras::pictures_file(&format!("Ferrite lyric {} {stamp}.png", name.trim()));
        app.toast(format!("Saving {}", out.display()));
        let callback = egui::ScreenshotCallback::new(move |image: Arc<egui::ColorImage>| {
            std::thread::spawn(move || crate::ui::extras::save_card(&image, rect, scale, &out));
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(callback));
    }
    if close || response.should_close() {
        app.extras.lab.card = None;
    }
}

/// The last year's day colours, oldest first; `None` for a quiet day.
pub fn year_colours(app: &App) -> Vec<Option<Color32>> {
    let today = jiff::Zoned::now().date();
    let mut days: Vec<Option<Color32>> = crate::extras::days_back(today, 365)
        .map(|day| app.settings.day_colours.get(&day.to_string()).map(|[r, g, b]| Color32::from_rgb(*r, *g, *b)))
        .collect();
    days.reverse();
    days
}

/// Today's sound dose, in percent of a safe day.
pub fn dose_today(app: &App) -> f32 {
    app.settings.hearing.get(&jiff::Zoned::now().date().to_string()).copied().unwrap_or(0.0)
}

/// The year as a strip, a thin bar a day, in each day's cover colour.
pub fn colour_strip(ui: &mut egui::Ui, palette: &theme::Palette, days: &[Option<Color32>]) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    ui.painter().rect_filled(area, 6.0, palette.surface);
    let width = area.width() / days.len().max(1) as f32;
    for (index, colour) in days.iter().enumerate() {
        if let Some(colour) = colour {
            let x = area.left() + index as f32 * width;
            ui.painter().rect_filled(Rect::from_x_y_ranges(x..=x + width.max(1.0), area.y_range()), 0.0, *colour);
        }
    }
}
