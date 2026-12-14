//! Ferrite's extras, drawn and wired: the command palette (Ctrl+K), the
//! sleep, focus and alarm timers, the listening stats, the speed dial, the
//! screensaver, and the small touches round the player. The rules behind
//! them are in `crate::extras`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Align2, Color32, Frame, Id, Key, Modifiers, Rect, RichText, Sense, Stroke, pos2, vec2};

use crate::app::{App, NowPlaying};
use crate::extras::{self, AfterFade, Fade, FocusPhase};
use crate::model::{Action, Dialog, Page};
use crate::theme;

/// Idle time while playing before the window slips into TV mode.
const SCREENSAVER_AFTER: Duration = Duration::from_secs(5 * 60);
const PARTY: Duration = Duration::from_secs(12);
const BURST: Duration = Duration::from_millis(1100);
/// How long before a song ends the next one is announced.
const UP_NEXT_MS: u32 = 10_000;
const SLEEP_FADE: f32 = 30.0;
const HAND_FADE: f32 = 3.0;
const ALARM_FADE: f32 = 30.0;
const DIGITS: [Key; 10] = [
    Key::Num0,
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];

/// The extras' own state; nothing here outlives the run except through
/// `Settings`.
#[derive(Default)]
pub struct Extras {
    recap_open: bool,
    /// Where the recap card was drawn, for cutting it out of a screenshot.
    recap_rect: Option<Rect>,
    /// Discord's status thread, for the client id it was started with.
    discord: Option<(String, crate::presence::Discord)>,
    /// The song and play state Discord was last told.
    discord_sent: Option<(String, bool)>,
    lastfm_replies: crate::presence::Replies,
    lastfm_token: Option<String>,
    /// The song Last.fm was last told is playing.
    lastfm_now: Option<String>,
    /// The tray tooltip last set.
    tooltip: String,
    /// The cover the wallpaper was last made from.
    wallpaper_art: Option<String>,
    started: bool,
    /// The song whose note was last shown.
    noted_uri: Option<String>,
    /// When the Windows accent and night mode were last checked.
    checked_at: Option<Instant>,
    /// The night night mode last lowered the volume, as "YYYY-MM-DD".
    night_done: String,
    /// A-B loop: the song and its two points.
    ab: Option<(String, u32, Option<u32>)>,
    /// A bookmark's song and second, sought once that song plays.
    pending_seek: Option<(String, u32)>,
    /// The last song skipped by "skip always", so it is skipped once.
    skipped_uri: Option<String>,
    /// When playback last stopped, for the fade-in after a long break.
    stopped_at: Option<Instant>,
    was_playing: bool,
    /// How hard the bass hits now, 0..=1, rising fast and falling slowly.
    beat: f32,
    /// The edge light's brightness, fading in on play and out on pause.
    edge_alpha: f32,
    /// The screens, read again with the power state.
    screens: Vec<[i32; 4]>,
    /// On battery: effects go easy.
    low_power: bool,
    /// A full-screen app is in front: the edge light steps aside.
    hide_edge: bool,
    power_at: Option<Instant>,
    /// The cover in the tray, when it was asked for, and the beat it shows.
    tray_art: Option<(String, Instant)>,
    tray_beat: f32,
    tray_shown: bool,
    last_tray: Option<Instant>,
    /// The edge light's own screen scale, read from its window once open;
    /// it differs from the main window's when the screens scale differently.
    edge_scale: Option<f32>,
    palette_open: bool,
    palette_query: String,
    palette_pick: usize,
    palette_focus: bool,
    palette_enter: bool,
    palette_moved: bool,
    stats_open: bool,
    sleep_at: Option<Instant>,
    /// Sleep when this song ends.
    sleep_after: Option<String>,
    alarm: Option<(u8, u8)>,
    /// The focus timer's turn and when it ends.
    focus: Option<(FocusPhase, Instant)>,
    fade: Option<Fade>,
    fade_last: Option<u8>,
    /// Put the volume back once the pause after a fade has landed.
    restore: Option<(Instant, u8)>,
    listening: Option<Listening>,
    last_tick: Option<Instant>,
    streak_shown: Option<String>,
    konami: usize,
    party_until: Option<Instant>,
    liked: Option<(String, bool)>,
    burst_at: Option<Instant>,
    cover: Option<Rect>,
    hover_since: Option<Instant>,
    last_input: Option<Instant>,
    auto_tv: bool,
    quickplay: Arc<Mutex<Option<Vec<extras::QuickPlay>>>>,
    session_seconds: f32,
    /// The newer extras: practice, lights, desk and the rest.
    pub(crate) lab: crate::ui::lab::Lab,
    pub(crate) more: crate::ui::more::More,
    /// The Wave progress bar's song shapes.
    pub(crate) shapes: crate::ui::style::Shapes,
}

struct Listening {
    uri: String,
    heard: f32,
    unsaved: f32,
    counted: bool,
}

enum Command {
    Act(Vec<Action>),
    Sleep(u32),
    SleepAfterSong,
    SleepCancel,
    Alarm(u8, u8),
    AlarmCancel,
    Focus,
    FocusCancel,
    Surprise,
    TopTracks,
    Forgotten,
    YearAgo,
    Stats,
    Fade,
    Copy,
    Party,
    Screensaver(bool),
    Accent(Option<[u8; 3]>),
    Plugin(extras::QuickPlay),
    EditPlugins,
    LoopA,
    LoopB,
    LoopOff,
    Bookmark,
    GoTo(extras::Bookmark),
    SaveQueue,
    RestoreQueue(Vec<String>),
    ShareMoment,
    Note(String),
    NoteClear,
    PlayNoted(String),
    SaveProfile(String),
    Profile(extras::Profile),
    AccentWindows,
    Night(Option<u8>),
    Wallpaper(bool),
    WallpaperRestore,
    StartupSound(bool),
    Recap,
    SingAlong,
    Vinyl(bool),
    Widget(bool),
    Verse(Option<crate::settings::VerseStyle>),
    EdgeLight(bool),
    EdgeScreen(u8),
    TrayCover(bool),
    LastFmConnect,
    LastFmFinish,
    LastFmDisconnect,
    EditSettings,
    Lab(crate::ui::lab::Command),
    More(crate::ui::more::Command),
}

struct Entry {
    label: String,
    hint: String,
    /// Typed commands ("sleep 20") go to the top.
    boost: i32,
    command: Command,
}

impl Entry {
    fn new(label: impl Into<String>, hint: impl Into<String>, command: Command) -> Self {
        Self { label: label.into(), hint: hint.into(), boost: 0, command }
    }
}

// ---------------------------------------------------------------- keys

/// The extras' keys, read before the app's own so Shift+Space, the digits and
/// the palette's keys are not taken as play/pause or typing.
pub fn keys(app: &mut App, ctx: &egui::Context) {
    let now = Instant::now();
    let active = ctx.input(|input| {
        input.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Key { .. }
                    | egui::Event::Text(_)
                    | egui::Event::PointerButton { .. }
                    | egui::Event::PointerMoved(_)
            )
        })
    });
    if active || app.extras.last_input.is_none() {
        app.extras.last_input = Some(now);
    }
    // The screensaver ends with the first touch, which does nothing else.
    if active && app.extras.auto_tv && app.tv_mode {
        app.extras.auto_tv = false;
        app.actions.push(Action::SetTvMode(false));
        ctx.input_mut(|input| {
            input
                .events
                .retain(|event| !matches!(event, egui::Event::Key { .. } | egui::Event::Text(_)))
        });
        return;
    }
    if !app.tv_mode {
        app.extras.auto_tv = false;
    }
    if app.tv_mode {
        return;
    }
    // Ctrl+Shift+K is MilkDrop's, and egui would match it as Ctrl+K.
    let toggle = ctx.input_mut(|input| {
        (!input.modifiers.shift && input.consume_key(Modifiers::COMMAND, Key::K))
            || input.consume_key(Modifiers::COMMAND, Key::P)
    });
    if toggle {
        if app.extras.palette_open {
            app.extras.palette_open = false;
        } else {
            open_palette(app, ctx);
        }
    }
    if app.extras.palette_open {
        ctx.input_mut(|input| {
            if input.consume_key(Modifiers::NONE, Key::Escape) {
                app.extras.palette_open = false;
            }
            if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                app.extras.palette_pick += 1;
                app.extras.palette_moved = true;
            }
            if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                app.extras.palette_pick = app.extras.palette_pick.saturating_sub(1);
                app.extras.palette_moved = true;
            }
            if input.consume_key(Modifiers::NONE, Key::Enter) {
                app.extras.palette_enter = true;
            }
        });
        return;
    }
    if app.extras.stats_open || ctx.text_edit_focused() || app.dialog.is_some() {
        return;
    }
    crate::ui::lab::keys(app, ctx);
    crate::ui::more::keys(app, ctx);
    konami(app, ctx);
    let (mut fade, mut seek, mut dial, mut ab) = (false, None, None, None);
    ctx.input_mut(|input| {
        fade = input.consume_key(Modifiers::SHIFT, Key::Space);
        if input.consume_key(Modifiers::NONE, Key::OpenBracket) {
            ab = Some(Command::LoopA);
        } else if input.consume_key(Modifiers::NONE, Key::CloseBracket) {
            ab = Some(Command::LoopB);
        } else if input.consume_key(Modifiers::NONE, Key::Backslash) {
            ab = Some(Command::LoopOff);
        }
        for (number, key) in DIGITS.iter().enumerate() {
            if number > 0 && input.consume_key(Modifiers::COMMAND, *key) {
                dial = Some(number - 1);
            } else if input.consume_key(Modifiers::NONE, *key) {
                seek = Some(number as u32);
            }
        }
    });
    if fade {
        hand_fade(app);
    }
    if let (Some(tenths), Some(now)) = (seek, app.now_playing()) {
        app.actions.push(Action::Seek(now.duration_ms / 10 * tenths));
    }
    if let Some(index) = dial {
        speed_dial(app, index);
    }
    if let Some(command) = ab {
        run(app, command);
    }
}

fn konami(app: &mut App, ctx: &egui::Context) {
    let mut done = false;
    ctx.input_mut(|input| {
        let mut eat_b = false;
        for event in &input.events {
            if let egui::Event::Key { key, pressed: true, repeat: false, .. } = event {
                let before = app.extras.konami;
                app.extras.konami = extras::konami_step(before, *key);
                // The code's B must not also like the song.
                eat_b |= *key == Key::B && before == extras::KONAMI.len() - 2;
                if app.extras.konami == extras::KONAMI.len() {
                    app.extras.konami = 0;
                    done = true;
                }
            }
        }
        if eat_b {
            input
                .events
                .retain(|event| !matches!(event, egui::Event::Key { key: Key::B, .. }));
        }
    });
    if done {
        party(app);
    }
}

/// Ctrl+1 to Ctrl+9 play the library's first nine playlists.
fn speed_dial(app: &mut App, index: usize) {
    let Some(playlist) = app.library.playlists.get().and_then(|list| list.get(index)) else {
        return;
    };
    let (uri, name) = (playlist.uri.clone(), playlist.name.clone());
    app.actions.push(play(uri));
    app.toast(format!("Speed dial {}: {name}", index + 1));
}

fn play(uri: String) -> Action {
    if uri.contains(":track:") {
        Action::PlayUris { uris: vec![uri], index: 0 }
    } else {
        Action::PlayContext { uri, offset_uri: None, offset_index: None }
    }
}

// ---------------------------------------------------------------- tick

/// The extras' logic, run with or without a window so the timers and the
/// stats keep going while the window is minimised or in the tray.
impl Extras {
    /// How hard the bass hits now, 0..=1.
    pub fn beat(&self) -> f32 {
        self.beat
    }

    /// Whether the focus timer is in a work turn.
    pub(crate) fn focus_work(&self) -> bool {
        matches!(self.focus, Some((FocusPhase::Work, _)))
    }

    /// Loops `uri` from `a` to `b`, as the A-B loop does.
    pub(crate) fn set_loop(&mut self, uri: String, a: u32, b: u32) {
        self.ab = Some((uri, a, Some(b)));
    }

    /// The A-B loop's song and start, while one runs.
    pub(crate) fn ab_loop(&self) -> Option<(&str, u32)> {
        match &self.ab {
            Some((uri, a, Some(_))) => Some((uri.as_str(), *a)),
            _ => None,
        }
    }
}

pub fn tick(app: &mut App, ctx: &egui::Context) {
    let now = Instant::now();
    let dt = app.extras.last_tick.map_or(0.0, |last| now.duration_since(last).as_secs_f32().min(5.0));
    app.extras.last_tick = Some(now);
    let playing = app.now_playing();
    light_extras(app, playing.as_ref(), now, dt);
    crate::ui::lab::tick(app, ctx, playing.as_ref(), now, dt);
    crate::ui::more::tick(app, playing.as_ref(), now);
    if let Some(song) = playing.as_ref() {
        listen(app, song, dt);
        notice_like(app, song, now);
        playback_extras(app, song, now);
        show_note(app, song);
    }
    if !std::mem::replace(&mut app.extras.started, true) && app.settings.startup_sound {
        extras::play_sting();
    }
    tray_countdown(app, playing.as_ref());
    presence(app, playing.as_ref());
    if app.settings.wallpaper_follows {
        make_wallpaper(app);
    }
    if app.extras.checked_at.is_none_or(|at| now.duration_since(at) >= Duration::from_secs(60)) {
        app.extras.checked_at = Some(now);
        follow_windows_accent(app);
        night_volume(app, playing.as_ref());
    }
    run_fade(app, playing.as_ref(), now);
    run_timers(app, playing.as_ref(), now);
    screensaver(app, ctx, playing.as_ref(), now);

    let animating = app.extras.fade.is_some()
        || app.extras.party_until.is_some_and(|until| until > now)
        || app.extras.burst_at.is_some_and(|at| now.duration_since(at) < BURST);
    let timing = app.extras.sleep_at.is_some()
        || app.extras.sleep_after.is_some()
        || app.extras.alarm.is_some()
        || app.extras.focus.is_some()
        || app.extras.restore.is_some();
    let lighting = app.extras.edge_alpha > 0.0
        || (app.settings.tray_cover && playing.as_ref().is_some_and(|song| song.playing));
    if animating {
        ctx.request_repaint();
    } else if lighting {
        let frame = if app.extras.low_power { 66 } else { 33 };
        ctx.request_repaint_after(Duration::from_millis(frame));
    } else if timing {
        ctx.request_repaint_after(Duration::from_secs(1));
    }
}

fn listen(app: &mut App, song: &NowPlaying, dt: f32) {
    if !song.playing || song.loading || song.is_episode || song.resuming {
        return;
    }
    app.extras.session_seconds += dt;
    // A song left after a few seconds but before it counted was skipped.
    if let Some(left) = app.extras.listening.as_ref().filter(|state| state.uri != song.uri)
        && !left.counted
        && left.heard >= 3.0
    {
        let uri = left.uri.clone();
        app.settings.stats.skipped(&uri);
    }
    let state = match &mut app.extras.listening {
        Some(state) if state.uri == song.uri => state,
        slot => slot.insert(Listening { uri: song.uri.clone(), heard: 0.0, unsaved: 0.0, counted: false }),
    };
    state.heard += dt;
    state.unsaved += dt;
    let heard = state.heard;
    let whole = state.unsaved.floor();
    let count = !state.counted
        && Duration::from_secs_f32(state.heard) >= crate::history::counts_after(song.duration_ms);
    if count {
        state.counted = true;
    }
    if whole < 1.0 && !count {
        return;
    }
    state.unsaved -= whole;
    let today = jiff::Zoned::now().date();
    let artist = song.artists.first().map_or("", |artist| artist.name.as_str());
    let stats = &mut app.settings.stats;
    stats.listen(&song.uri, &song.title, artist, &today.to_string(), whole as u64);
    if !count {
        return;
    }
    let day = today.to_string();
    let plays = stats.played(&song.uri, &day);
    let first = stats.tracks.get(&song.uri).map(|track| track.first.clone()).unwrap_or_default();
    let streak = stats.streak(today);
    app.mark_settings_dirty();
    if let Some((keys, session)) = lastfm_session(app) {
        let started = jiff::Timestamp::now().as_second() - heard as i64;
        crate::presence::lastfm_scrobble(keys, session, lastfm_track(song), started);
    }
    // Song stories: a note at the 10th, 25th, 50th... play.
    if extras::MILESTONES.contains(&plays) {
        let since = first
            .parse::<jiff::civil::Date>()
            .map(|day| format!(", first played {}", day.strftime("%b %-d, %Y")))
            .unwrap_or_default();
        app.toast(format!("Play {plays} of {}{since}", song.title));
    }
    if streak >= 2 && app.extras.streak_shown.as_deref() != Some(day.as_str()) {
        app.extras.streak_shown = Some(day);
        app.toast(format!("{streak}-day listening streak"));
    }
}

fn notice_like(app: &mut App, song: &NowPlaying, now: Instant) {
    let saved = app.is_saved(&song.uri) == Some(true);
    match &mut app.extras.liked {
        Some((uri, was)) if *uri == song.uri => {
            if saved && !*was {
                app.extras.burst_at = Some(now);
            }
            *was = saved;
        }
        slot => *slot = Some((song.uri.clone(), saved)),
    }
}

fn run_fade(app: &mut App, playing: Option<&NowPlaying>, now: Instant) {
    if let Some((at, volume)) = app.extras.restore
        && now >= at
    {
        app.extras.restore = None;
        app.actions.push(Action::SetVolume(volume));
    }
    let Some(fade) = app.extras.fade else {
        return;
    };
    let (level, done) = fade.level(now);
    if !done {
        if app.extras.fade_last != Some(level) {
            app.extras.fade_last = Some(level);
            app.actions.push(Action::PreviewVolume(level));
        }
        return;
    }
    app.extras.fade = None;
    app.extras.fade_last = None;
    match fade.then {
        AfterFade::Nothing => app.actions.push(Action::SetVolume(fade.to)),
        AfterFade::Pause => {
            if playing.is_some_and(|song| song.playing) {
                app.actions.push(Action::TogglePlay);
            }
            app.extras.restore = Some((now + Duration::from_millis(1500), fade.from));
        }
    }
}

/// Fades the playing song out and pauses, or plays and fades it in.
/// How far through the song is, for the taskbar button, and whether it plays.
pub fn taskbar_progress(app: &App) -> Option<(f32, bool)> {
    let song = app.now_playing()?;
    (song.duration_ms > 0).then(|| (song.position_ms as f32 / song.duration_ms as f32, song.playing))
}

/// After this long without music, playing again fades in.
const RESUME_BREAK: Duration = Duration::from_secs(2 * 60 * 60);

/// The A-B loop, bookmark seeks, "skip always" and the fade-in after a break.
fn playback_extras(app: &mut App, song: &NowPlaying, now: Instant) {
    if app.settings.skip_always.contains(&song.uri) {
        if app.extras.skipped_uri.as_deref() != Some(&song.uri) {
            app.extras.skipped_uri = Some(song.uri.clone());
            app.actions.push(Action::Next);
        }
        return;
    }
    app.extras.skipped_uri = None;
    if let Some((uri, ms)) = &app.extras.pending_seek
        && *uri == song.uri
        && !song.loading
        && song.duration_ms > 0
    {
        let ms = *ms;
        app.extras.pending_seek = None;
        app.actions.push(Action::Seek(ms));
    }
    match &app.extras.ab {
        Some((uri, a, Some(b))) if *uri == song.uri => {
            if song.playing && extras::loop_jump(song.position_ms, *a, *b) {
                let a = *a;
                app.actions.push(Action::Seek(a));
            }
        }
        Some((uri, ..)) if *uri != song.uri => app.extras.ab = None,
        _ => {}
    }
    // Smart resume: the first play of the run, or after two quiet hours, fades in.
    if song.playing && !app.extras.was_playing {
        // Music already playing when the app opened has no break to end.
        let long_break = app.extras.stopped_at.is_some_and(|at| now.duration_since(at) >= RESUME_BREAK);
        if long_break && app.extras.fade.is_none() && song.local {
            let to = song.volume_percent.max(20);
            app.actions.push(Action::PreviewVolume(0));
            app.extras.fade = Some(Fade { from: 0, to, start: now, seconds: 4.0, then: AfterFade::Nothing });
        }
    }
    if !song.playing && app.extras.was_playing {
        app.extras.stopped_at = Some(now);
    } else if !song.playing && app.extras.stopped_at.is_none() {
        // Opened paused: the first play counts as after a long break.
        app.extras.stopped_at = now.checked_sub(RESUME_BREAK);
    }
    app.extras.was_playing = song.playing;
}

fn lastfm_keys(app: &App) -> Option<crate::presence::LastFmKeys> {
    let settings = &app.settings;
    (!settings.lastfm_api_key.is_empty() && !settings.lastfm_signing_key.is_empty()).then(|| crate::presence::LastFmKeys {
        api_key: settings.lastfm_api_key.clone(),
        secret: settings.lastfm_signing_key.clone(),
    })
}

fn lastfm_session(app: &App) -> Option<(crate::presence::LastFmKeys, String)> {
    let session = app.settings.lastfm_session.clone();
    lastfm_keys(app).filter(|_| !session.is_empty()).map(|keys| (keys, session))
}

fn lastfm_track(song: &NowPlaying) -> crate::presence::Track {
    crate::presence::Track {
        artist: song.artists.first().map(|artist| artist.name.clone()).unwrap_or_default(),
        title: song.title.clone(),
        album: song.album_name.clone(),
        duration_s: song.duration_ms / 1000,
    }
}

/// Discord's status, Last.fm's "now playing" and its sign-in replies.
fn presence(app: &mut App, playing: Option<&NowPlaying>) {
    let replies: Vec<_> = app.extras.lastfm_replies.lock().map(|mut list| std::mem::take(&mut *list)).unwrap_or_default();
    for reply in replies {
        match reply {
            crate::presence::LastFmReply::Approve { token, url } => {
                app.extras.lastfm_token = Some(token);
                std::thread::spawn(move || {
                    let _ = crate::opener::open(&url);
                });
                app.toast("Approve Ferrite in the browser, then choose \"Finish connecting Last.fm\"");
            }
            crate::presence::LastFmReply::Session(key) => {
                app.settings.lastfm_session = key;
                app.mark_settings_dirty();
                app.toast("Last.fm connected: plays are scrobbled");
            }
            crate::presence::LastFmReply::Failed(error) => app.toast_error(format!("Last.fm: {error}")),
        }
    }
    let song = playing.filter(|song| !song.is_episode);
    if let Some(song) = song.filter(|song| song.playing)
        && app.extras.lastfm_now.as_deref() != Some(&song.uri)
        && let Some((keys, session)) = lastfm_session(app)
    {
        app.extras.lastfm_now = Some(song.uri.clone());
        crate::presence::lastfm_now_playing(keys, session, lastfm_track(song));
    }

    let client_id = app.settings.discord_client_id.trim().to_string();
    if client_id.is_empty() {
        if app.extras.discord.take().is_some() {
            app.extras.discord_sent = None;
        }
        return;
    }
    if app.extras.discord.as_ref().is_none_or(|(id, _)| *id != client_id) {
        app.extras.discord = Some((client_id.clone(), crate::presence::Discord::start(client_id)));
        app.extras.discord_sent = None;
    }
    let wanted = song.map(|song| (song.uri.clone(), song.playing));
    if app.extras.discord_sent == wanted {
        return;
    }
    let activity = song.filter(|song| song.playing).map(|song| {
        let now = jiff::Timestamp::now().as_millisecond();
        let start = now - i64::from(song.position_ms);
        crate::presence::Activity {
            title: song.title.clone(),
            artist: song.artists.iter().map(|artist| artist.name.as_str()).collect::<Vec<_>>().join(", "),
            album: song.album_name.clone(),
            art_url: song.art_url.clone(),
            start_ms: start,
            end_ms: start + i64::from(song.duration_ms),
        }
    });
    if let Some((_, discord)) = &app.extras.discord {
        discord.set(activity);
    }
    app.extras.discord_sent = wanted;
}

/// The tray tooltip: the song and the time left in it.
fn tray_countdown(app: &mut App, playing: Option<&NowPlaying>) {
    let text = match playing {
        Some(song) if song.duration_ms > 0 => {
            let left = u64::from(song.duration_ms.saturating_sub(song.position_ms) / 1000);
            let state = if song.playing { format!("{} left", extras::clock(left)) } else { "Paused".into() };
            format!("{} \u{2014} {}\n{state}", song.title, song.subtitle)
        }
        _ => "Ferrite".into(),
    };
    if app.extras.tooltip != text {
        app.set_tray_tooltip(&text);
        app.extras.tooltip = text;
    }
}

/// Makes the wallpaper from the cover once its file is cached, in a thread.
/// The beat, the power state, the edge light's fade and the tray cover.
fn light_extras(app: &mut App, song: Option<&NowPlaying>, now: Instant, dt: f32) {
    let wanted = app.settings.verse.is_some()
        || app.settings.edge_light
        || app.settings.tray_cover
        || app.settings.dynamic_lighting
        || app.extras.lab.sunrise.is_some();
    if !wanted {
        app.extras.beat = 0.0;
        app.extras.edge_alpha = 0.0;
        if std::mem::take(&mut app.extras.tray_shown) {
            app.tray_cover(false);
        }
        return;
    }
    let playing = song.is_some_and(|song| song.playing);
    let level = if playing && app.visualizer_sounding(song) {
        let samples = app.winamp.tap.window(2048, app.visualizer_lag());
        extras::bass_level(&samples)
    } else {
        0.0
    };
    // Rises with each hit at once, then falls away over about a third of a
    // second, at any frame rate.
    app.extras.beat = level.max(app.extras.beat * (-dt * 6.0).exp());

    if app.extras.power_at.is_none_or(|at| now.duration_since(at) >= Duration::from_secs(5)) {
        app.extras.power_at = Some(now);
        app.extras.low_power = extras::on_battery();
        app.extras.hide_edge = extras::fullscreen_app();
        app.extras.screens = extras::monitors();
    }
    // The edge light fades in over half a second and out over one.
    let lit = (app.settings.edge_light && playing && !app.extras.hide_edge) || app.extras.lab.sunrise.is_some();
    app.extras.edge_alpha = if lit {
        (app.extras.edge_alpha + dt * 2.0).min(1.0)
    } else {
        (app.extras.edge_alpha - dt).max(0.0)
    };
    tray_cover(app, song, now);
}

/// The cover in the tray while a song plays, its ring redrawn when the beat
/// moves, at most about eight times a second (four on battery).
fn tray_cover(app: &mut App, song: Option<&NowPlaying>, now: Instant) {
    let Some(song) = song.filter(|song| app.settings.tray_cover && song.playing) else {
        if std::mem::take(&mut app.extras.tray_shown) {
            app.tray_cover(false);
        }
        return;
    };
    if let Some(url) = song.art_small.clone().or_else(|| song.art_url.clone())
        && app.extras.tray_art.as_ref().is_none_or(|(art, _)| *art != url)
        && let Some(path) = app.backend.art().cached_file(&url)
    {
        app.extras.tray_art = Some((url, now));
        std::thread::spawn(move || {
            if let Err(error) = extras::set_tray_cover(&path) {
                log::debug!("no tray cover: {error}");
            }
        });
    }
    let every = Duration::from_millis(if app.extras.low_power { 250 } else { 120 });
    let fresh = app.extras.tray_art.as_ref().is_some_and(|(_, at)| now.duration_since(*at) < Duration::from_secs(2));
    let moved = (app.extras.beat - app.extras.tray_beat).abs() > 0.05;
    let due = !app.extras.tray_shown || fresh || moved;
    if due && app.extras.last_tray.is_none_or(|at| now.duration_since(at) >= every) {
        app.extras.last_tray = Some(now);
        app.extras.tray_beat = app.extras.beat;
        extras::set_tray_beat(app.extras.beat);
        app.tray_cover(true);
        app.extras.tray_shown = true;
    }
}

/// A click-through, always-on-top glow around the edges of one screen,
/// in the cover's colours, swelling with the bass. Closed while it is dark.
fn edge_light(app: &mut App, ctx: &egui::Context) {
    let alpha = app.extras.edge_alpha;
    if alpha <= 0.0 {
        return;
    }
    let screens = &app.extras.screens;
    let Some([x, y, width, height]) = screens.get(usize::from(app.settings.edge_screen)).or(screens.first()).copied()
    else {
        return;
    };
    // Until the light's window reports its own scale, guess the main one's.
    let scale = app.extras.edge_scale.or(ctx.native_pixels_per_point()).unwrap_or(1.0);
    let builder = egui::ViewportBuilder::default()
        .with_title("Ferrite edge light")
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_mouse_passthrough(true)
        .with_active(false)
        .with_position(pos2(x as f32 / scale, y as f32 / scale))
        .with_inner_size([width as f32 / scale, height as f32 / scale]);
    let colours = crate::ui::verse::colours(app);
    let mut glow = colours.glow.map(|colour| colour.gamma_multiply(alpha));
    let low = app.extras.low_power;
    let mut strength = if low { 0.6 } else { 1.0 } * (0.2 + 0.8 * app.extras.beat);
    // The sunrise alarm takes the light over while it runs.
    if let Some((colour, level)) = crate::ui::lab::sunrise(app, Instant::now()) {
        glow = [colour.gamma_multiply(alpha); 2];
        strength = level;
    }
    let reduced = crate::motion::reduced(ctx);
    let mut own_scale = None;
    ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("spotify-rust-edge-light"), builder, |ui, _class| {
        own_scale = ui.ctx().native_pixels_per_point();
        let rect = ui.ctx().content_rect();
        let painter = ui.ctx().layer_painter(egui::LayerId::background());
        let time = if reduced { 0.0 } else { ui.input(|input| input.time) };
        crate::ui::verse::paint_edge_glow(&painter, rect, glow, if reduced { 0.3 } else { strength }, time);
        ui.ctx().request_repaint_after(Duration::from_millis(if low { 66 } else { 33 }));
    });
    // A new scale moves and resizes the light on the next frame.
    if own_scale.is_some_and(|own| app.extras.edge_scale.is_none_or(|known| (known - own).abs() > 0.01)) {
        app.extras.edge_scale = own_scale;
    }
}

fn make_wallpaper(app: &mut App) {
    let Some(url) = app.now_playing().and_then(|song| song.art_url) else {
        return;
    };
    if app.extras.wallpaper_art.as_deref() == Some(url.as_str()) {
        return;
    }
    let Some(art) = app.backend.art().cached_file(&url) else {
        return;
    };
    app.extras.wallpaper_art = Some(url);
    let out = app.dirs.settings_file().with_file_name("wallpaper.png");
    std::thread::spawn(move || match extras::wallpaper_from_cover(&art, &out) {
        Ok(()) => {
            extras::set_wallpaper(&out);
        }
        Err(error) => log::debug!("no wallpaper from the cover: {error}"),
    });
}

fn show_note(app: &mut App, song: &NowPlaying) {
    if app.extras.noted_uri.as_deref() == Some(&song.uri) {
        return;
    }
    app.extras.noted_uri = Some(song.uri.clone());
    if let Some(note) = app.settings.notes.get(&song.uri) {
        let text = format!("Note: {}", note.text);
        app.toast(text);
    }
}

fn follow_windows_accent(app: &mut App) {
    if app.settings.accent_windows
        && let Some(colour) = extras::windows_accent()
        && app.settings.accent_lock != Some(colour)
    {
        app.settings.accent_lock = Some(colour);
        app.actions.push(Action::SettingsChanged);
    }
}

fn is_night_now(app: &App) -> bool {
    app.settings.night_from.is_some_and(|from| extras::is_night(jiff::Zoned::now().hour() as u8, from))
}

/// Lowers a loud volume once a night; turning it back up is left alone.
fn night_volume(app: &mut App, playing: Option<&NowPlaying>) {
    if !is_night_now(app) {
        return;
    }
    let night = jiff::Zoned::now().date().to_string();
    if let Some(song) = playing
        && song.local
        && app.extras.night_done != night
    {
        app.extras.night_done = night;
        if song.volume_percent > app.settings.night_volume {
            app.actions.push(Action::SetVolume(app.settings.night_volume));
            app.toast(format!("Night mode: volume {}%", app.settings.night_volume));
        }
    }
}

fn hand_fade(app: &mut App) {
    let Some(song) = app.now_playing() else {
        return;
    };
    if song.playing {
        fade_out(app, song.volume_percent, HAND_FADE);
    } else {
        fade_in(app, song.volume_percent, HAND_FADE);
    }
}

fn fade_out(app: &mut App, volume: u8, seconds: f32) {
    let from = app.extras.restore.take().map_or(volume, |(_, volume)| volume);
    app.extras.fade = Some(Fade { from, to: 0, start: Instant::now(), seconds, then: AfterFade::Pause });
}

fn fade_in(app: &mut App, volume: u8, seconds: f32) {
    let to = app.extras.restore.take().map_or(volume, |(_, volume)| volume).max(20);
    app.actions.push(Action::PreviewVolume(0));
    if !app.now_playing().is_some_and(|song| song.playing) {
        app.actions.push(Action::TogglePlay);
    }
    app.extras.fade = Some(Fade { from: 0, to, start: Instant::now(), seconds, then: AfterFade::Nothing });
}

fn run_timers(app: &mut App, playing: Option<&NowPlaying>, now: Instant) {
    let volume = playing.map_or(50, |song| song.volume_percent);
    let is_playing = playing.is_some_and(|song| song.playing);
    if let Some(at) = app.extras.sleep_at
        && now + Duration::from_secs_f32(SLEEP_FADE) >= at
    {
        app.extras.sleep_at = None;
        if is_playing {
            fade_out(app, volume, SLEEP_FADE);
            app.toast("Sleep timer: fading out");
        }
    }
    if let Some(uri) = &app.extras.sleep_after {
        let ending = playing.is_none_or(|song| {
            song.uri != *uri || song.duration_ms.saturating_sub(song.position_ms) <= 6_000
        });
        if ending {
            app.extras.sleep_after = None;
            if is_playing {
                fade_out(app, volume, 5.0);
            }
        }
    }
    if let Some((hour, minute)) = app.extras.alarm {
        let clock = jiff::Zoned::now();
        if clock.hour() as u8 == hour && clock.minute() as u8 == minute {
            app.extras.alarm = None;
            crate::ui::lab::alarm_fired(app);
            fade_in(app, volume.max(40), ALARM_FADE);
            app.toast("Alarm: fading in");
        }
    }
    if let Some((phase, ends)) = app.extras.focus
        && now >= ends
    {
        let next = phase.next();
        app.extras.focus = Some((next, now + next.length()));
        match next {
            FocusPhase::Break => {
                app.toast("Break time: 5 minutes");
                if is_playing {
                    fade_out(app, volume, HAND_FADE);
                }
            }
            FocusPhase::Work => {
                app.toast("Back to focus: 25 minutes");
                if !is_playing {
                    fade_in(app, volume, HAND_FADE);
                }
            }
        }
    }
}

fn screensaver(app: &mut App, ctx: &egui::Context, playing: Option<&NowPlaying>, now: Instant) {
    let idle = app.extras.last_input.is_some_and(|last| now.duration_since(last) >= SCREENSAVER_AFTER);
    let calm = !app.tv_mode
        && app.lyrics_fullscreen.is_none()
        && !app.show_lyrics_panel
        && app.dialog.is_none()
        && !app.extras.palette_open
        && !app.extras.stats_open;
    if app.settings.screensaver
        && idle
        && calm
        && playing.is_some_and(|song| song.playing)
        && ctx.input(|input| input.focused)
    {
        app.extras.auto_tv = true;
        app.actions.push(Action::SetTvMode(true));
    }
}

fn party(app: &mut App) {
    app.extras.party_until = Some(Instant::now() + PARTY);
    app.toast("Party mode");
}

// ---------------------------------------------------------------- palette

fn open_palette(app: &mut App, ctx: &egui::Context) {
    app.extras.palette_open = true;
    app.extras.palette_query.clear();
    app.extras.palette_pick = 0;
    app.extras.palette_focus = true;
    // Read the quick-play file fresh each time, so edits show at once.
    let path = quickplay_file(app);
    let slot = app.extras.quickplay.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let entries = std::fs::read_to_string(&path)
            .map(|text| extras::parse_quickplay(&text))
            .unwrap_or_default();
        if let Ok(mut slot) = slot.lock() {
            *slot = Some(entries);
        }
        ctx.request_repaint();
    });
}

fn quickplay_file(app: &App) -> std::path::PathBuf {
    app.dirs.settings_file().with_file_name("quickplay.json")
}

fn entries(app: &App) -> Vec<Entry> {
    let query = app.extras.palette_query.trim().to_lowercase();
    let mut list = Vec::new();
    let typed = |prefixes: &[&str]| {
        prefixes.iter().find_map(|prefix| query.strip_prefix(prefix).map(str::trim))
    };
    if let Some(minutes) = typed(&["sleep ", "sleep in "]).and_then(extras::parse_minutes) {
        let mut entry = Entry::new(format!("Sleep in {minutes} min"), "Timer", Command::Sleep(minutes));
        entry.boost = 1000;
        list.push(entry);
    }
    if let Some((hour, minute)) = typed(&["alarm ", "wake ", "wake me at "]).and_then(extras::parse_time) {
        let mut entry = Entry::new(format!("Set alarm for {hour:02}:{minute:02}"), "Alarm", Command::Alarm(hour, minute));
        entry.boost = 1000;
        list.push(entry);
    }

    // The original casing, for notes and names.
    let raw = app.extras.palette_query.trim();
    let raw_after = |prefix: &str| raw.get(prefix.len()..).map(str::trim).unwrap_or_default().to_string();
    if app.now_playing().is_some() {
        for prefix in ["note ", "tag "] {
            if query.starts_with(prefix) && !raw_after(prefix).is_empty() {
                let text = raw_after(prefix);
                let text = if prefix == "tag " { format!("#{text}") } else { text };
                let mut entry = Entry::new(format!("Note on this song: {text}"), "Notes", Command::Note(text));
                entry.boost = 1000;
                list.push(entry);
            }
        }
    }
    if query.starts_with("profile ") && !raw_after("profile ").is_empty() {
        let name = raw_after("profile ");
        let mut entry = Entry::new(format!("Save profile \"{name}\""), "Volume, accent and equalizer", Command::SaveProfile(name));
        entry.boost = 1000;
        list.push(entry);
    }
    if let Some(hour) = typed(&["night "]).and_then(|hour| hour.trim_end_matches(":00").parse::<u8>().ok()).filter(|hour| *hour < 24) {
        let mut entry = Entry::new(format!("Night mode from {hour:02}:00 to 07:00"), "Quieter and dimmer", Command::Night(Some(hour)));
        entry.boost = 1000;
        list.push(entry);
    }

    let song = app.now_playing();
    let playing = song.as_ref().is_some_and(|song| song.playing);
    if let Some(song) = song.as_ref()
        && app.settings.notes.contains_key(&song.uri)
    {
        list.push(Entry::new("Remove this song's note", "Notes", Command::NoteClear));
    }
    for (uri, note) in &app.settings.notes {
        list.push(Entry::new(format!("{} \u{2014} {}", note.text, note.title), "Noted song", Command::PlayNoted(uri.clone())));
    }
    for profile in &app.settings.profiles {
        list.push(Entry::new(format!("Profile: {}", profile.name), "Volume, accent and equalizer", Command::Profile(profile.clone())));
    }
    if song.is_some() {
        list.push(Entry::new("Set the cover as wallpaper", "Desktop", Command::Wallpaper(false)));
    }
    if app.settings.wallpaper_follows {
        list.push(Entry::new("Stop the wallpaper following the song", "Desktop", Command::WallpaperRestore));
    } else {
        list.push(Entry::new("Wallpaper follows the song", "Desktop", Command::Wallpaper(true)));
    }
    if app.settings.wallpaper_before.is_some() {
        list.push(Entry::new("Restore my wallpaper", "Desktop", Command::WallpaperRestore));
    }
    list.push(Entry::new("Monthly recap", "A card to save and share", Command::Recap));
    if song.is_some() {
        list.push(Entry::new("Sing-along", "Lyrics in big type", Command::SingAlong));
    }
    let vinyl = app.settings.vinyl;
    list.push(Entry::new(if vinyl { "Vinyl mode off" } else { "Vinyl mode on" }, "Crackle and warmth", Command::Vinyl(!vinyl)));
    let widget = app.settings.widget;
    list.push(Entry::new(
        if widget { "Hide the desktop widget" } else { "Show the desktop widget" },
        "Always on top, with lyrics",
        Command::Widget(!widget),
    ));
    for style in crate::settings::VerseStyle::ALL {
        if app.settings.verse != Some(style) {
            let name = format!("Verse lyrics: {}", style.name());
            list.push(Entry::new(&name, "Full-screen lyrics, word by word", Command::Verse(Some(style))));
        }
    }
    if app.settings.verse.is_some() {
        list.push(Entry::new("Verse lyrics off", "Back to scrolling lyrics", Command::Verse(None)));
    }
    let edge = app.settings.edge_light;
    list.push(Entry::new(
        if edge { "Edge light off" } else { "Edge light on" },
        "A glow around the screen that moves with the music",
        Command::EdgeLight(!edge),
    ));
    if edge && app.extras.screens.len() > 1 {
        let next = (usize::from(app.settings.edge_screen) + 1) % app.extras.screens.len();
        let name = format!("Edge light on screen {}", next + 1);
        list.push(Entry::new(&name, "Move the glow", Command::EdgeScreen(next as u8)));
    }
    let cover = app.settings.tray_cover;
    list.push(Entry::new(
        if cover { "Tray cover off" } else { "Tray cover on" },
        "The cover in the tray, with a ring that beats",
        Command::TrayCover(!cover),
    ));
    if !app.settings.lastfm_session.is_empty() {
        list.push(Entry::new("Disconnect Last.fm", "Scrobbling", Command::LastFmDisconnect));
    } else if app.extras.lastfm_token.is_some() {
        list.push(Entry::new("Finish connecting Last.fm", "After approving it in the browser", Command::LastFmFinish));
    } else {
        list.push(Entry::new("Connect Last.fm", "Needs your API key in settings.json", Command::LastFmConnect));
    }
    list.push(Entry::new("Open settings.json", "Discord id, Last.fm keys, profiles", Command::EditSettings));
    let sound = app.settings.startup_sound;
    list.push(Entry::new(
        if sound { "Turn the startup sound off" } else { "Turn the startup sound on" },
        "Sound",
        Command::StartupSound(!sound),
    ));
    if !app.settings.accent_windows {
        list.push(Entry::new("Accent: follow Windows", "Colour", Command::AccentWindows));
    }
    match app.settings.night_from {
        Some(hour) => list.push(Entry::new(format!("Turn night mode off (from {hour:02}:00)"), "Night", Command::Night(None))),
        None => list.push(Entry::new("Night mode: type \"night 22\"", "Quieter and dimmer after that hour", Command::Act(Vec::new()))),
    }
    for minutes in [15, 30, 45, 60, 90] {
        list.push(Entry::new(format!("Sleep in {minutes} min"), "Timer", Command::Sleep(minutes)));
    }
    if song.is_some() {
        list.push(Entry::new("Sleep when this song ends", "Timer", Command::SleepAfterSong));
    }
    if app.extras.sleep_at.is_some() || app.extras.sleep_after.is_some() {
        list.push(Entry::new("Cancel sleep timer", "Timer", Command::SleepCancel));
    }
    if let Some((hour, minute)) = app.extras.alarm {
        list.push(Entry::new(format!("Cancel alarm ({hour:02}:{minute:02})"), "Alarm", Command::AlarmCancel));
    } else {
        list.push(Entry::new("Set an alarm: type \"alarm 7:30\"", "Alarm", Command::Act(Vec::new())));
    }
    if app.extras.focus.is_some() {
        list.push(Entry::new("Stop focus timer", "Focus", Command::FocusCancel));
    } else {
        list.push(Entry::new("Start focus timer (25 min work, 5 min break)", "Focus", Command::Focus));
    }
    list.push(Entry::new("Surprise me", "A random playlist or album", Command::Surprise));
    if !app.settings.stats.top_tracks(1).is_empty() {
        list.push(Entry::new("Play my top tracks", "From your stats", Command::TopTracks));
    }
    let today = jiff::Zoned::now().date();
    if !app.settings.stats.forgotten(today, 1).is_empty() {
        list.push(Entry::new("Forgotten favourites", "Loved once, not played this month", Command::Forgotten));
    }
    if !app.settings.stats.year_ago(today).is_empty() {
        list.push(Entry::new("On this day, a year ago", "What you played", Command::YearAgo));
    }
    list.push(Entry::new("Listening stats", "Kept on this computer", Command::Stats));
    if song.is_some() {
        let label = if playing { "Fade out and pause" } else { "Fade in and play" };
        list.push(Entry::new(label, "Shift+Space", Command::Fade));
        list.push(Entry::new("Copy song and link", "Clipboard", Command::Copy));
    }
    if let Some(song) = song.as_ref() {
        match &app.extras.ab {
            Some((uri, a, None)) if *uri == song.uri => list.push(Entry::new(
                format!("Loop: set B here (A at {})", extras::clock(u64::from(*a / 1000))),
                "A-B loop  ]",
                Command::LoopB,
            )),
            Some((uri, _, Some(_))) if *uri == song.uri => {
                list.push(Entry::new("Loop off", "A-B loop  \\", Command::LoopOff));
            }
            _ => list.push(Entry::new("Loop: set A here", "A-B loop  [", Command::LoopA)),
        }
        list.push(Entry::new("Bookmark this moment", "Bookmarks", Command::Bookmark));
        list.push(Entry::new("Copy link at this second", "Share", Command::ShareMoment));
    }
    for bookmark in &app.settings.bookmarks {
        list.push(Entry::new(
            format!("Go to {} at {}", bookmark.title, extras::clock(u64::from(bookmark.position_ms / 1000))),
            "Bookmark",
            Command::GoTo(bookmark.clone()),
        ));
    }
    if !app.queue.get().is_none_or(|queue| queue.queue.is_empty()) {
        list.push(Entry::new("Save the queue", "Snapshot", Command::SaveQueue));
    }
    for snapshot in &app.settings.queue_snapshots {
        list.push(Entry::new(
            format!("Restore queue: {}", snapshot.name),
            format!("{} songs", snapshot.uris.len()),
            Command::RestoreQueue(snapshot.uris.clone()),
        ));
    }
    list.push(Entry::new("Party mode", "Confetti", Command::Party));
    let screensaver = app.settings.screensaver;
    list.push(Entry::new(
        if screensaver { "Turn the screensaver off" } else { "Turn the screensaver on" },
        "TV mode after 5 idle minutes",
        Command::Screensaver(!screensaver),
    ));
    list.push(Entry::new("Accent: follow the art", "Colour", Command::Accent(None)));
    for (name, colour) in extras::ACCENTS {
        list.push(Entry::new(format!("Accent: {name}"), "Colour", Command::Accent(Some(colour))));
    }
    list.push(Entry::new("Edit quick-play plugins", "quickplay.json", Command::EditPlugins));

    let go = |label: &str, hint: &str, actions: Vec<Action>| Entry::new(label, hint, Command::Act(actions));
    list.extend([
        go("Play or pause", "Space", vec![Action::TogglePlay]),
        go("Next song", "Ctrl+Right", vec![Action::Next]),
        go("Previous song", "Ctrl+Left", vec![Action::Previous]),
        go("Shuffle on or off", "S", vec![Action::ToggleShuffle]),
        go("Repeat", "R", vec![Action::CycleRepeat]),
        go("Mute", "M", vec![Action::ToggleMute]),
        go("Search", "/", vec![Action::FocusSearch]),
        go("Go to Home", "Page", vec![Action::Open(Page::Home)]),
        go("Go to Liked Songs", "Page", vec![Action::Open(Page::LikedSongs)]),
        go("Go to Albums", "Page", vec![Action::Open(Page::Albums)]),
        go("Go to Artists", "Page", vec![Action::Open(Page::Artists)]),
        go("Go to Podcasts", "Page", vec![Action::Open(Page::Podcasts)]),
        go("Go to Settings", "Page", vec![Action::Open(Page::Settings)]),
        go("Queue", "Q", vec![Action::ToggleQueuePanel]),
        go("Lyrics", "L", vec![Action::ToggleLyricsPanel]),
        go("Full-screen lyrics", "F", vec![Action::SetLyricsFullscreen(true)]),
        go("TV mode", "T", vec![Action::SetTvMode(true)]),
        go("Keyboard shortcuts", "?", vec![Action::ShowDialog(Dialog::Shortcuts)]),
    ]);

    let plugins = app.extras.quickplay.lock().ok().and_then(|slot| slot.clone()).unwrap_or_default();
    for plugin in plugins {
        list.push(Entry::new(plugin.name.clone(), "Quick-play", Command::Plugin(plugin)));
    }
    if let Some(playlists) = app.library.playlists.get() {
        for (index, playlist) in playlists.iter().enumerate() {
            let hint = if index < 9 { format!("Playlist  Ctrl+{}", index + 1) } else { "Playlist".into() };
            list.push(Entry::new(playlist.name.clone(), hint, Command::Act(vec![play(playlist.uri.clone())])));
        }
    }
    for saved in &app.library.albums.items {
        list.push(Entry::new(saved.album.name.clone(), "Album", Command::Act(vec![play(saved.album.uri.clone())])));
    }
    list
}

fn run(app: &mut App, command: Command) {
    let now = Instant::now();
    match command {
        Command::Act(actions) => app.actions.extend(actions),
        Command::Sleep(minutes) => {
            app.extras.sleep_at = Some(now + Duration::from_secs(u64::from(minutes) * 60));
            app.extras.sleep_after = None;
            app.toast(format!("Sleeping in {minutes} min"));
        }
        Command::SleepAfterSong => {
            app.extras.sleep_after = app.now_playing().map(|song| song.uri);
            app.extras.sleep_at = None;
            app.toast("Sleeping when this song ends");
        }
        Command::SleepCancel => {
            app.extras.sleep_at = None;
            app.extras.sleep_after = None;
            app.toast("Sleep timer off");
        }
        Command::Alarm(hour, minute) => {
            app.extras.alarm = Some((hour, minute));
            app.toast(format!("Alarm set for {hour:02}:{minute:02}, keep Ferrite open"));
        }
        Command::AlarmCancel => {
            app.extras.alarm = None;
            app.toast("Alarm off");
        }
        Command::Focus => {
            app.extras.focus = Some((FocusPhase::Work, now + FocusPhase::Work.length()));
            app.toast("Focus: 25 minutes");
        }
        Command::FocusCancel => {
            app.extras.focus = None;
            app.toast("Focus timer off");
        }
        Command::Surprise => surprise(app),
        Command::TopTracks => {
            let uris: Vec<String> =
                app.settings.stats.top_tracks(50).into_iter().map(|(uri, _)| uri.clone()).collect();
            app.actions.push(Action::PlayUris { uris, index: 0 });
        }
        Command::Forgotten => {
            let uris = app.settings.stats.forgotten(jiff::Zoned::now().date(), 50);
            app.actions.push(Action::SetShuffle(true));
            app.actions.push(Action::PlayUris { uris, index: 0 });
        }
        Command::YearAgo => {
            let uris = app.settings.stats.year_ago(jiff::Zoned::now().date());
            app.actions.push(Action::PlayUris { uris, index: 0 });
        }
        Command::Stats => app.extras.stats_open = true,
        Command::Fade => hand_fade(app),
        Command::Copy => {
            if let Some(song) = app.now_playing() {
                let artists: Vec<&str> = song.artists.iter().map(|artist| artist.name.as_str()).collect();
                let link = crate::util::open_spotify_url(&song.uri).unwrap_or_default();
                app.actions.push(Action::CopyText(format!("{} \u{2014} {}\n{link}", song.title, artists.join(", "))));
            }
        }
        Command::Party => party(app),
        Command::Screensaver(on) => {
            app.settings.screensaver = on;
            app.actions.push(Action::SettingsChanged);
            app.toast(if on { "Screensaver on" } else { "Screensaver off" });
        }
        Command::Accent(colour) => {
            app.settings.accent_windows = false;
            app.settings.accent_lock = colour;
            app.actions.push(Action::SettingsChanged);
        }
        Command::Plugin(plugin) => {
            if let Some(uri) = crate::link::parse(&plugin.play) {
                app.actions.push(play(uri));
            } else if !plugin.search.is_empty() {
                app.actions.push(Action::PlaySearch { kind: "playlist".into(), query: plugin.search });
            } else {
                app.toast_error(format!("Quick-play \"{}\" has no link Ferrite can play", plugin.name));
            }
        }
        Command::LoopA => {
            if let Some(song) = app.now_playing() {
                app.extras.ab = Some((song.uri, song.position_ms, None));
                app.toast("Loop: A set. Set B with ]");
            }
        }
        Command::LoopB => {
            let position = app.now_playing().map(|song| song.position_ms);
            if let (Some((_, a, b)), Some(position)) = (app.extras.ab.as_mut(), position) {
                if position > *a + 500 {
                    *b = Some(position);
                    let a = *a;
                    app.actions.push(Action::Seek(a));
                    app.toast("Looping A to B");
                } else {
                    app.toast_error("B has to come after A");
                }
            }
        }
        Command::LoopOff => {
            app.extras.ab = None;
            app.toast("Loop off");
        }
        Command::Bookmark => {
            if let Some(song) = app.now_playing() {
                let at = extras::clock(u64::from(song.position_ms / 1000));
                let bookmark = extras::Bookmark { uri: song.uri, title: song.title, position_ms: song.position_ms };
                extras::push_front(&mut app.settings.bookmarks, bookmark, extras::MAX_BOOKMARKS);
                app.mark_settings_dirty();
                app.toast(format!("Bookmarked at {at}"));
            }
        }
        Command::GoTo(bookmark) => {
            app.extras.pending_seek = Some((bookmark.uri.clone(), bookmark.position_ms));
            app.actions.push(play(bookmark.uri));
        }
        Command::SaveQueue => {
            let mut uris: Vec<String> = app.now_playing().map(|song| song.uri).into_iter().collect();
            if let Some(queue) = app.queue.get() {
                uris.extend(queue.queue.iter().map(|item| item.uri().to_string()));
            }
            let name = jiff::Zoned::now().strftime("%b %-d, %H:%M").to_string();
            let count = uris.len();
            extras::push_front(&mut app.settings.queue_snapshots, extras::Snapshot { name, uris }, extras::MAX_SNAPSHOTS);
            app.mark_settings_dirty();
            app.toast(format!("Saved {count} songs"));
        }
        Command::RestoreQueue(uris) => app.actions.push(Action::PlayUris { uris, index: 0 }),
        Command::ShareMoment => {
            if let Some(song) = app.now_playing() {
                let link = crate::util::open_spotify_url(&song.uri).unwrap_or_default();
                let at = extras::share_uri(&song.uri, song.position_ms);
                app.actions.push(Action::CopyText(format!("{} \u{2014} {link}\n{at}", song.title)));
                app.toast("Copied. The spotify: link opens at this second");
            }
        }
        Command::Note(text) => {
            if let Some(song) = app.now_playing() {
                app.settings.notes.insert(song.uri.clone(), extras::Note { title: song.title, text });
                app.extras.noted_uri = Some(song.uri);
                app.mark_settings_dirty();
                app.toast("Note saved");
            }
        }
        Command::NoteClear => {
            if let Some(song) = app.now_playing() {
                app.settings.notes.remove(&song.uri);
                app.mark_settings_dirty();
            }
        }
        Command::PlayNoted(uri) => app.actions.push(play(uri)),
        Command::SaveProfile(name) => {
            let settings = &app.settings;
            let profile = extras::Profile {
                name: name.clone(),
                volume: app.now_playing().map_or(50, |song| song.volume_percent),
                accent: settings.accent_lock,
                eq_on: settings.eq_on,
                eq_preamp_db: settings.eq_preamp_db,
                eq_bands_db: settings.eq_bands_db,
                play: String::new(),
            };
            app.settings.profiles.retain(|old| !old.name.eq_ignore_ascii_case(&name));
            app.settings.profiles.push(profile);
            app.mark_settings_dirty();
            app.toast(format!("Saved profile \"{name}\". Add a \"play\" link to it in settings.json"));
        }
        Command::Profile(profile) => {
            app.actions.push(Action::SetVolume(profile.volume.min(100)));
            app.settings.accent_windows = false;
            app.settings.accent_lock = profile.accent;
            app.actions.push(Action::SettingsChanged);
            if app.settings.eq_on != profile.eq_on {
                app.actions.push(Action::ToggleEq);
            }
            app.actions.push(Action::SetEqPreamp(profile.eq_preamp_db));
            for (band, gain) in profile.eq_bands_db.into_iter().enumerate() {
                app.actions.push(Action::SetEqBand(band, gain));
            }
            if let Some(uri) = crate::link::parse(&profile.play) {
                app.actions.push(play(uri));
            }
            app.toast(format!("Profile: {}", profile.name));
        }
        Command::AccentWindows => {
            if let Some(colour) = extras::windows_accent() {
                app.settings.accent_windows = true;
                app.settings.accent_lock = Some(colour);
                app.actions.push(Action::SettingsChanged);
            } else {
                app.toast_error("Windows did not say its accent colour");
            }
        }
        Command::Night(from) => {
            app.settings.night_from = from;
            app.extras.night_done.clear();
            app.mark_settings_dirty();
            app.toast(match from {
                Some(hour) => format!("Night mode from {hour:02}:00: volume at most {}%", app.settings.night_volume),
                None => "Night mode off".into(),
            });
        }
        Command::Wallpaper(follow) => {
            if app.settings.wallpaper_before.is_none() {
                app.settings.wallpaper_before = extras::wallpaper();
            }
            app.settings.wallpaper_follows = follow;
            app.extras.wallpaper_art = None;
            app.mark_settings_dirty();
            make_wallpaper(app);
        }
        Command::WallpaperRestore => {
            app.settings.wallpaper_follows = false;
            if let Some(before) = app.settings.wallpaper_before.take() {
                std::thread::spawn(move || extras::set_wallpaper(std::path::Path::new(&before)));
            }
            app.mark_settings_dirty();
            app.toast("Wallpaper restored");
        }
        Command::StartupSound(on) => {
            app.settings.startup_sound = on;
            app.mark_settings_dirty();
            if on {
                extras::play_sting();
            }
        }
        Command::Recap => app.extras.recap_open = true,
        Command::SingAlong => app.actions.push(Action::SetLyricsFullscreen(true)),
        Command::Vinyl(on) => {
            app.settings.vinyl = on;
            app.refresh_eq();
            app.toast(if on { "Vinyl mode on" } else { "Vinyl mode off" });
        }
        Command::Widget(on) => {
            app.settings.widget = on;
            app.mark_settings_dirty();
        }
        Command::Verse(style) => {
            app.settings.verse = style;
            app.mark_settings_dirty();
            if style.is_some() {
                app.actions.push(Action::SetLyricsFullscreen(true));
            }
        }
        Command::EdgeLight(on) => {
            app.settings.edge_light = on;
            app.extras.power_at = None;
            app.mark_settings_dirty();
        }
        Command::EdgeScreen(screen) => {
            app.settings.edge_screen = screen;
            app.mark_settings_dirty();
        }
        Command::TrayCover(on) => {
            app.settings.tray_cover = on;
            app.mark_settings_dirty();
        }
        Command::LastFmConnect => match lastfm_keys(app) {
            Some(keys) => crate::presence::lastfm_begin(keys, app.extras.lastfm_replies.clone()),
            None => {
                app.toast_error("Add lastfm_api_key and lastfm_signing_key (the shared secret) to settings.json first");
                run(app, Command::EditSettings);
            }
        },
        Command::LastFmFinish => {
            if let (Some(keys), Some(token)) = (lastfm_keys(app), app.extras.lastfm_token.take()) {
                crate::presence::lastfm_finish(keys, token, app.extras.lastfm_replies.clone());
            }
        }
        Command::LastFmDisconnect => {
            app.settings.lastfm_session.clear();
            app.mark_settings_dirty();
            app.toast("Last.fm disconnected");
        }
        Command::EditSettings => {
            let path = app.dirs.settings_file();
            std::thread::spawn(move || {
                let _ = crate::opener::open(&path);
            });
        }
        Command::Lab(command) => crate::ui::lab::run(app, command),
        Command::More(command) => crate::ui::more::run(app, command),
        Command::EditPlugins => {
            let path = quickplay_file(app);
            std::thread::spawn(move || {
                if !path.exists() {
                    let _ = std::fs::write(&path, extras::QUICKPLAY_EXAMPLE);
                }
                let _ = crate::opener::open(&path);
            });
        }
    }
}

fn surprise(app: &mut App) {
    let mut picks: Vec<(String, String)> = app
        .library
        .playlists
        .get()
        .map(|list| list.iter().map(|p| (p.uri.clone(), p.name.clone())).collect())
        .unwrap_or_default();
    picks.extend(app.library.albums.items.iter().map(|s| (s.album.uri.clone(), s.album.name.clone())));
    if picks.is_empty() {
        app.toast("Nothing in your library to pick from yet");
        return;
    }
    let (uri, name) = picks.swap_remove(rand::random_range(0..picks.len()));
    app.actions.push(Action::SetShuffle(true));
    app.actions.push(play(uri));
    app.toast(format!("Surprise: {name}"));
}

fn palette_window(app: &mut App, ctx: &egui::Context) {
    let palette = app.palette;
    let mut list = entries(app);
    let query = app.extras.palette_query.trim().to_lowercase();
    list.extend(crate::ui::lab::entries(app, &query).into_iter().map(|(label, hint, command, boost)| {
        let mut entry = Entry::new(label, hint, Command::Lab(command));
        entry.boost = boost;
        entry
    }));
    list.extend(crate::ui::more::entries(app).into_iter().map(|(label, hint, command, boost)| {
        let mut entry = Entry::new(label, hint, Command::More(command));
        entry.boost = boost;
        entry
    }));
    let mut shown: Vec<(i32, usize)> = list
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            extras::fuzzy(&app.extras.palette_query, &entry.label).map(|score| (score + entry.boost, index))
        })
        .collect();
    shown.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    shown.truncate(80);
    app.extras.palette_pick = app.extras.palette_pick.min(shown.len().saturating_sub(1));
    let pick = app.extras.palette_pick;
    let moved = std::mem::take(&mut app.extras.palette_moved);
    let mut chosen = std::mem::take(&mut app.extras.palette_enter).then_some(pick);

    let response = egui::Modal::new(Id::unique("spotify-rust-palette"))
        .frame(dialog_frame(&palette))
        .backdrop_color(Color32::from_black_alpha(110))
        .show(ctx, |ui| {
            ui.set_width(560.0);
            let field = ui.add(
                egui::TextEdit::singleline(&mut app.extras.palette_query)
                    .id(Id::unique("spotify-rust-palette-field"))
                    .hint_text(
                        RichText::new("Type a command or a playlist. Try \"sleep 20\" or \"alarm 7:30\"")
                            .color(palette.dim),
                    )
                    .font(theme::regular(17.0))
                    .frame(Frame::NONE)
                    .desired_width(f32::INFINITY),
            );
            if std::mem::take(&mut app.extras.palette_focus) {
                field.request_focus();
            }
            if field.changed() {
                app.extras.palette_pick = 0;
            }
            ui.add_space(6.0);
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().rect_filled(line, 0.0, palette.outline);
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .max_height(380.0)
                .min_scrolled_height(380.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if shown.is_empty() {
                        ui.add_space(12.0);
                        ui.label(RichText::new("Nothing matches").font(theme::regular(14.0)).color(palette.dim));
                    }
                    for (row, (_, index)) in shown.iter().enumerate() {
                        let entry = &list[*index];
                        let (rect, row_response) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
                        let selected = row == pick;
                        if selected || row_response.hovered() {
                            let fill = if selected { palette.surface_hover } else { palette.surface };
                            ui.painter().rect_filled(rect, 8.0, fill);
                        }
                        if selected {
                            let bar = Rect::from_min_size(rect.left_top() + vec2(0.0, 8.0), vec2(3.0, 20.0));
                            ui.painter().rect_filled(bar, 2.0, palette.accent);
                        }
                        let painter = ui.painter().with_clip_rect(rect.shrink2(vec2(10.0, 0.0)));
                        let hint = painter.text(
                            rect.right_center() - vec2(12.0, 0.0),
                            Align2::RIGHT_CENTER,
                            &entry.hint,
                            theme::regular(12.0),
                            palette.dim,
                        );
                        painter
                            .with_clip_rect(Rect::from_x_y_ranges(rect.left()..=hint.left() - 12.0, rect.y_range()))
                            .text(
                                rect.left_center() + vec2(16.0, 0.0),
                                Align2::LEFT_CENTER,
                                &entry.label,
                                theme::regular(14.5),
                                palette.text,
                            );
                        if selected && moved {
                            row_response.scroll_to_me(None);
                        }
                        if row_response.clicked() {
                            chosen = Some(row);
                        }
                    }
                });
            ui.add_space(6.0);
            ui.label(
                RichText::new("\u{2191} \u{2193} choose    Enter run    Esc close    Ctrl+K open")
                    .font(theme::regular(11.5))
                    .color(palette.dim),
            );
        });
    if response.should_close() {
        app.extras.palette_open = false;
    }
    if let Some(&(_, index)) = chosen.and_then(|row| shown.get(row)) {
        app.extras.palette_open = false;
        let command = list.swap_remove(index).command;
        run(app, command);
    }
}

fn dialog_frame(palette: &theme::Palette) -> Frame {
    Frame::new()
        .fill(if palette.dark { Color32::from_rgb(24, 22, 24) } else { palette.window })
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(18)
        .inner_margin(16)
        .shadow(egui::epaint::Shadow { offset: [0, 12], blur: 40, spread: 0, color: palette.shadow })
}

// ---------------------------------------------------------------- stats

fn stats_window(app: &mut App, ctx: &egui::Context) {
    let palette = app.palette;
    let today = jiff::Zoned::now().date();
    let stats = &app.settings.stats;
    let tiles = [
        ("Today", extras::long_duration(stats.day(today))),
        ("This week", extras::long_duration(stats.week(today))),
        ("All time", extras::long_duration(stats.total())),
        ("Streak", format!("{} days", stats.streak(today))),
    ];
    // Listening calendar: 26 weeks of days, newest last.
    let days: Vec<u64> = extras::days_back(today, CALENDAR_DAYS).map(|day| stats.day(day)).collect();
    let skipped: Vec<(String, String, u32)> = stats
        .often_skipped(4)
        .into_iter()
        .filter(|(uri, _)| !app.settings.skip_always.contains(uri))
        .map(|(uri, track)| (uri.clone(), format!("{} \u{2014} {}", track.title, track.artist), track.skips))
        .collect();
    let year_ago = stats.year_ago(today).len();
    let tracks: Vec<(String, String, u32)> = stats
        .top_tracks(5)
        .into_iter()
        .map(|(uri, track)| (uri.clone(), format!("{} \u{2014} {}", track.title, track.artist), track.plays))
        .collect();
    let artists: Vec<(String, u64)> =
        stats.top_artists(5).into_iter().map(|(name, seconds)| (name.clone(), seconds)).collect();
    let best = stats.best_day().map(|(day, seconds)| {
        let day = day.parse::<jiff::civil::Date>().map_or(day.clone(), |day| day.strftime("%b %-d").to_string());
        format!("Best day: {day}, {}", extras::long_duration(seconds))
    });
    let session = extras::long_duration(app.extras.session_seconds as u64);
    let year = crate::ui::lab::year_colours(app);
    let dose = crate::ui::lab::dose_today(app);
    let more_lines = crate::ui::more::stats_lines(app);

    let mut play_uris = None;
    let mut skip_always = None;
    let mut close = false;
    let response = egui::Modal::new(Id::unique("spotify-rust-stats"))
        .frame(dialog_frame(&palette))
        .backdrop_color(Color32::from_black_alpha(130))
        .show(ctx, |ui| {
            ui.set_width(540.0);
            ui.label(RichText::new("Your listening").font(theme::medium(24.0)).color(palette.text));
            ui.label(
                RichText::new("Counted on this computer, never sent anywhere")
                    .font(theme::regular(12.5))
                    .color(palette.dim),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 3.0 * 8.0) / 4.0;
                for (label, value) in &tiles {
                    let (rect, _) = ui.allocate_exact_size(vec2(width, 64.0), Sense::hover());
                    ui.painter().rect_filled(rect, 12.0, palette.surface);
                    ui.painter().text(
                        rect.left_top() + vec2(12.0, 12.0),
                        Align2::LEFT_TOP,
                        value,
                        theme::medium(18.0),
                        palette.text,
                    );
                    ui.painter().text(
                        rect.left_bottom() + vec2(12.0, -10.0),
                        Align2::LEFT_BOTTOM,
                        *label,
                        theme::regular(12.0),
                        palette.secondary,
                    );
                }
            });
            ui.add_space(14.0);
            calendar(ui, &palette, &days);
            ui.label(RichText::new("Last 26 weeks").font(theme::regular(11.5)).color(palette.dim));
            ui.add_space(8.0);
            crate::ui::lab::colour_strip(ui, &palette, &year);
            ui.label(RichText::new("Your year in colour: each day, the covers you played").font(theme::regular(11.5)).color(palette.dim));
            for line in &more_lines {
                ui.label(RichText::new(line).font(theme::regular(11.5)).color(palette.dim));
            }
            if dose > 0.0 {
                ui.label(
                    RichText::new(format!("Hearing today: {dose:.0}% of a safe day's sound (WHO guide, rough)"))
                        .font(theme::regular(11.5))
                        .color(if dose >= 100.0 { palette.accent } else { palette.dim }),
                );
            }
            ui.add_space(10.0);
            ui.columns(2, |columns| {
                columns[0].label(RichText::new("Top songs").font(theme::medium(14.0)).color(palette.text));
                if tracks.is_empty() {
                    columns[0].label(
                        RichText::new("Play a few songs and they show up here")
                            .font(theme::regular(12.5))
                            .color(palette.dim),
                    );
                }
                let most = tracks.first().map_or(1, |track| track.2.max(1)) as f32;
                for (uri, label, plays) in &tracks {
                    if ranked_row(&mut columns[0], &palette, label, &format!("{plays}\u{00d7}"), *plays as f32 / most)
                        .clicked()
                    {
                        play_uris = Some(vec![uri.clone()]);
                    }
                }
                columns[1].label(RichText::new("Top artists").font(theme::medium(14.0)).color(palette.text));
                let most = artists.first().map_or(1, |artist| artist.1.max(1)) as f32;
                for (name, seconds) in &artists {
                    ranked_row(
                        &mut columns[1],
                        &palette,
                        name,
                        &extras::long_duration(*seconds),
                        *seconds as f32 / most,
                    );
                }
            });
            ui.add_space(10.0);
            let mut footer = format!("This session: {session}");
            if let Some(best) = &best {
                footer = format!("{best}    {footer}");
            }
            if year_ago > 0 {
                footer = format!("{footer}    {year_ago} songs on this day a year ago");
            }
            ui.label(RichText::new(footer).font(theme::regular(12.0)).color(palette.secondary));
            if !skipped.is_empty() {
                ui.add_space(10.0);
                ui.label(RichText::new("Often skipped").font(theme::medium(14.0)).color(palette.text));
                for (uri, label, skips) in &skipped {
                    if ranked_row(ui, &palette, label, &format!("skipped {skips}\u{00d7}, click to skip always"), 0.0)
                        .clicked()
                    {
                        skip_always = Some(uri.clone());
                    }
                }
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if !tracks.is_empty()
                    && ui
                        .add(
                            egui::Button::new(
                                RichText::new("Play my top tracks").font(theme::medium(13.0)).color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(14),
                        )
                        .clicked()
                {
                    play_uris = Some(Vec::new());
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("Close").font(theme::medium(13.0)).color(palette.text))
                            .fill(palette.surface)
                            .corner_radius(14),
                    )
                    .clicked()
                {
                    close = true;
                }
            });
        });
    if response.should_close() || close {
        app.extras.stats_open = false;
    }
    if let Some(uri) = skip_always {
        app.settings.skip_always.push(uri);
        app.mark_settings_dirty();
        app.toast("Skipped from now on. Remove it from settings.json to undo");
    }
    match play_uris {
        Some(uris) if uris.is_empty() => run(app, Command::TopTracks),
        Some(uris) => app.actions.push(Action::PlayUris { uris, index: 0 }),
        None => {}
    }
}

const CALENDAR_DAYS: usize = 26 * 7;

// ---------------------------------------------------------------- desktop widget

/// A small card on the desktop, above other windows: the cover, the song and
/// the line being sung. A click plays or pauses; dragging moves it.
fn desktop_widget(app: &mut App, ctx: &egui::Context) {
    let builder = egui::ViewportBuilder::default()
        .with_title("Ferrite")
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_inner_size([380.0, 96.0]);
    ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("spotify-rust-widget"), builder, |ui, _class| {
        let palette = app.palette;
        let rect = ui.max_rect();
        let response = ui.interact(rect, Id::unique("spotify-rust-widget-card"), Sense::click_and_drag());
        if response.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if response.clicked() {
            app.actions.push(Action::TogglePlay);
        }
        if ui.input(|input| input.viewport().close_requested()) {
            app.settings.widget = false;
            app.mark_settings_dirty();
        }
        let painter = ui.painter();
        painter.rect_filled(rect, 16.0, palette.surface.gamma_multiply(0.94));
        painter.rect_stroke(rect.shrink(0.5), 16.0, Stroke::new(1.0, palette.outline), egui::StrokeKind::Inside);
        let Some(song) = app.now_playing() else {
            painter.text(rect.center(), Align2::CENTER_CENTER, "Nothing playing", theme::regular(13.0), palette.secondary);
            return;
        };
        let cover = Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(72.0, 72.0));
        crate::ui::widgets::paint_cover_with_thumbnail(
            ui,
            &palette,
            crate::ui::widgets::CoverSources { requested: song.art_url.as_deref(), ..Default::default() },
            cover,
            10.0,
            theme::Icon::Music,
            Some(app.backend.art()),
        );
        let left = cover.right() + 12.0;
        let text = Rect::from_x_y_ranges(left..=rect.right() - 12.0, rect.y_range());
        let painter = ui.painter().with_clip_rect(text);
        painter.text(pos2(left, rect.top() + 16.0), Align2::LEFT_TOP, &song.title, theme::medium(14.0), palette.text);
        let line = sung_line(app, &song).unwrap_or_else(|| song.subtitle.clone());
        painter.text(pos2(left, rect.top() + 38.0), Align2::LEFT_TOP, line, theme::regular(12.5), palette.secondary);
        // Progress along the bottom.
        let bar = Rect::from_min_size(pos2(left, rect.bottom() - 20.0), vec2(text.width(), 3.0));
        painter.rect_filled(bar, 2.0, palette.outline);
        let done = if song.duration_ms > 0 { song.position_ms as f32 / song.duration_ms as f32 } else { 0.0 };
        painter.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * done.clamp(0.0, 1.0), 3.0)), 2.0, palette.accent);
        ui.ctx().request_repaint_after(Duration::from_millis(500));
    });
}

/// The lyric line being sung now, when synced lyrics are loaded.
fn sung_line(app: &App, song: &NowPlaying) -> Option<String> {
    let crate::model::Loadable::Loaded(Some(lyrics)) = &app.lyrics else {
        return None;
    };
    let active = lyrics.active_line(song.position_ms).filter(|_| lyrics.synced)?;
    let text = lyrics.lines.get(active)?.text.trim();
    Some(if text.is_empty() { "\u{266a}".into() } else { text.to_string() })
}

// ---------------------------------------------------------------- recap

/// This month's listening as a card, which can be saved as a PNG.
fn recap(app: &mut App, ctx: &egui::Context) {
    let palette = app.palette;
    let today = jiff::Zoned::now().date();
    let stats = &app.settings.stats;
    let month = today.strftime("%Y-%m").to_string();
    let month_seconds: u64 = stats.days.iter().filter(|(day, _)| day.starts_with(&month)).map(|(_, seconds)| seconds).sum();
    let tracks: Vec<String> = stats.top_tracks(5).into_iter().map(|(_, track)| format!("{} \u{2014} {}", track.title, track.artist)).collect();
    let artists: Vec<String> = stats.top_artists(3).into_iter().map(|(name, _)| name.clone()).collect();
    let title = today.strftime("%B %Y").to_string();

    let mut close = false;
    let mut save = false;
    let response = egui::Modal::new(Id::unique("spotify-rust-recap"))
        .frame(Frame::NONE)
        .backdrop_color(Color32::from_black_alpha(150))
        .show(ctx, |ui| {
            let (card, _) = ui.allocate_exact_size(vec2(420.0, 520.0), Sense::hover());
            app.extras.recap_rect = Some(card);
            let painter = ui.painter();
            painter.rect_filled(card, 20.0, palette.surface);
            painter.rect_filled(Rect::from_min_size(card.min, vec2(card.width(), 6.0)), egui::CornerRadius { nw: 20, ne: 20, sw: 0, se: 0 }, palette.accent);
            let mut y = card.top() + 32.0;
            let x = card.left() + 28.0;
            painter.text(pos2(x, y), Align2::LEFT_TOP, "Ferrite", theme::medium(13.0), palette.accent);
            y += 22.0;
            painter.text(pos2(x, y), Align2::LEFT_TOP, &title, theme::medium(28.0), palette.text);
            y += 52.0;
            painter.text(pos2(x, y), Align2::LEFT_TOP, extras::long_duration(month_seconds), theme::medium(40.0), palette.text);
            y += 48.0;
            painter.text(pos2(x, y), Align2::LEFT_TOP, "listened this month", theme::regular(13.0), palette.secondary);
            y += 40.0;
            painter.text(pos2(x, y), Align2::LEFT_TOP, "Top songs", theme::medium(14.0), palette.text);
            y += 24.0;
            let clip = painter.with_clip_rect(Rect::from_x_y_ranges(x..=card.right() - 28.0, card.y_range()));
            for (index, track) in tracks.iter().enumerate() {
                clip.text(pos2(x, y), Align2::LEFT_TOP, format!("{}  {track}", index + 1), theme::regular(13.0), palette.text);
                y += 22.0;
            }
            y += 18.0;
            painter.text(pos2(x, y), Align2::LEFT_TOP, "Top artists", theme::medium(14.0), palette.text);
            y += 24.0;
            clip.text(pos2(x, y), Align2::LEFT_TOP, artists.join(", "), theme::regular(13.0), palette.text);
            painter.text(card.left_bottom() + vec2(28.0, -24.0), Align2::LEFT_BOTTOM, "Top songs and artists are all time", theme::regular(11.0), palette.dim);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                save = ui.add(egui::Button::new(RichText::new("Save as image").font(theme::medium(13.0)).color(palette.on_accent)).fill(palette.accent).corner_radius(14)).clicked();
                close = ui.add(egui::Button::new(RichText::new("Close").font(theme::medium(13.0)).color(palette.text)).fill(palette.surface).corner_radius(14)).clicked();
            });
        });
    if save && let Some(card) = app.extras.recap_rect {
        let scale = ctx.pixels_per_point();
        let out = recap_file(&month);
        app.toast(format!("Saving {}", out.display()));
        let callback = egui::ScreenshotCallback::new(move |image: std::sync::Arc<egui::ColorImage>| {
            std::thread::spawn(move || save_card(&image, card, scale, &out));
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(callback));
    }
    if response.should_close() || close {
        app.extras.recap_open = false;
    }
}

fn recap_file(month: &str) -> std::path::PathBuf {
    pictures_file(&format!("Ferrite recap {month}.png"))
}

/// A file in Pictures, or in the temporary folder without one.
pub(crate) fn pictures_file(name: &str) -> std::path::PathBuf {
    let pictures = std::env::var_os("USERPROFILE").map(|home| std::path::PathBuf::from(home).join("Pictures"));
    pictures.filter(|dir| dir.is_dir()).unwrap_or_else(std::env::temp_dir).join(name)
}

pub(crate) fn save_card(image: &egui::ColorImage, card: Rect, scale: f32, out: &std::path::Path) {
    let [width, height] = image.resolution();
    let left = ((card.left() * scale) as usize).min(width);
    let top = ((card.top() * scale) as usize).min(height);
    let right = ((card.right() * scale) as usize).min(width);
    let bottom = ((card.bottom() * scale) as usize).min(height);
    let mut cut = image::RgbaImage::new((right - left) as u32, (bottom - top) as u32);
    for (x, y, pixel) in cut.enumerate_pixels_mut() {
        let colour = image.pixels()[(top + y as usize) * width + left + x as usize];
        *pixel = image::Rgba(colour.to_srgba_unmultiplied());
    }
    if let Err(error) = cut.save(out) {
        log::warn!("the recap card was not saved: {error}");
    } else {
        let _ = crate::opener::open(out);
    }
}

/// A grid of days, a column per week, darker for days with less listening.
fn calendar(ui: &mut egui::Ui, palette: &theme::Palette, days: &[u64]) {
    let gap = 3.0;
    let weeks = days.len().div_ceil(7);
    let cell = ((ui.available_width() - gap * (weeks as f32 - 1.0)) / weeks as f32).min(14.0);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), cell * 7.0 + gap * 6.0), Sense::hover());
    let most = days.iter().copied().max().unwrap_or(0).max(60) as f32;
    // days[0] is today: it sits at the bottom of the last column.
    for (back, seconds) in days.iter().enumerate() {
        let index = days.len() - 1 - back;
        let (week, weekday) = (index / 7, index % 7);
        let min = area.left_top() + vec2(week as f32 * (cell + gap), weekday as f32 * (cell + gap));
        let rect = Rect::from_min_size(min, vec2(cell, cell));
        let colour = if *seconds == 0 {
            palette.surface
        } else {
            palette.accent.gamma_multiply(0.25 + 0.75 * (*seconds as f32 / most).sqrt())
        };
        ui.painter().rect_filled(rect, 3.0, colour);
    }
}

fn ranked_row(ui: &mut egui::Ui, palette: &theme::Palette, label: &str, value: &str, share: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let fill = Rect::from_min_size(rect.min, vec2(rect.width() * share.clamp(0.04, 1.0), rect.height()));
    ui.painter().rect_filled(fill, 6.0, palette.accent.gamma_multiply(if response.hovered() { 0.3 } else { 0.16 }));
    let painter = ui.painter().with_clip_rect(rect);
    let value = painter.text(rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, value, theme::regular(11.5), palette.secondary);
    painter
        .with_clip_rect(Rect::from_x_y_ranges(rect.left()..=value.left() - 6.0, rect.y_range()))
        .text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, label, theme::regular(12.5), palette.text);
    response
}

// ---------------------------------------------------------------- drawn round the app

/// The palette, the stats, the timers, the up-next note, confetti and the
/// like burst, over everything else.
pub fn overlays(app: &mut App, ctx: &egui::Context) {
    let now = Instant::now();
    if is_night_now(app) {
        // Night mode dims the whole window a little.
        ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("spotify-rust-night-dim")))
            .rect_filled(ctx.content_rect(), 0.0, Color32::from_black_alpha(46));
    }
    timer_chips(app, ctx, now);
    edge_light(app, ctx);
    if app.settings.widget {
        desktop_widget(app, ctx);
    }
    if app.extras.recap_open {
        recap(app, ctx);
    }
    up_next(app, ctx);
    if let Some(until) = app.extras.party_until {
        if until > now {
            confetti(app, ctx, until, now);
        } else {
            app.extras.party_until = None;
        }
    }
    if let (Some(at), Some(cover)) = (app.extras.burst_at, app.extras.cover)
        && now.duration_since(at) < BURST
    {
        hearts(app, ctx, cover, now.duration_since(at).as_secs_f32() / BURST.as_secs_f32());
    }
    if app.extras.palette_open {
        palette_window(app, ctx);
    }
    if app.extras.stats_open {
        stats_window(app, ctx);
    }
    crate::ui::lab::overlays(app, ctx);
}

fn timer_chips(app: &mut App, ctx: &egui::Context, now: Instant) {
    let mut chips = Vec::new();
    if let Some(at) = app.extras.sleep_at {
        chips.push(format!("Sleep {}", extras::clock(at.saturating_duration_since(now).as_secs())));
    }
    if app.extras.sleep_after.is_some() {
        chips.push("Sleep after this song".to_string());
    }
    if let Some((phase, ends)) = app.extras.focus {
        let name = if phase == FocusPhase::Work { "Focus" } else { "Break" };
        chips.push(format!("{name} {}", extras::clock(ends.saturating_duration_since(now).as_secs())));
    }
    if let Some((hour, minute)) = app.extras.alarm {
        chips.push(format!("Alarm {hour:02}:{minute:02}"));
    }
    if chips.is_empty() || app.tv_mode {
        return;
    }
    let palette = app.palette;
    let top = theme::top_bar_height() + theme::titlebar_inset(ctx) + 8.0;
    let clicked = egui::Area::new(Id::unique("spotify-rust-timers"))
        .order(egui::Order::Foreground)
        .anchor(Align2::RIGHT_TOP, vec2(-18.0, top))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let mut clicked = false;
                for chip in &chips {
                    let galley = ui.painter().layout_no_wrap(chip.clone(), theme::medium(12.5), palette.text);
                    let (rect, response) =
                        ui.allocate_exact_size(galley.size() + vec2(28.0, 12.0), Sense::click());
                    let fill = if response.hovered() { palette.surface_hover } else { palette.surface_active };
                    ui.painter().rect(rect, rect.height() / 2.0, fill, Stroke::new(1.0, palette.outline), egui::StrokeKind::Inside);
                    ui.painter().circle_filled(rect.left_center() + vec2(10.0, 0.0), 3.0, palette.accent);
                    ui.painter().galley(rect.left_top() + vec2(18.0, 6.0), galley, palette.text);
                    clicked |= response.on_hover_text("Open the command palette").clicked();
                }
                clicked
            })
            .inner
        })
        .inner;
    if clicked {
        open_palette(app, ctx);
    }
}

fn up_next(app: &App, ctx: &egui::Context) {
    if app.tv_mode || app.lyrics_fullscreen.is_some() {
        return;
    }
    let Some(song) = app.now_playing().filter(|song| song.playing && song.duration_ms > UP_NEXT_MS * 3) else {
        return;
    };
    let left = song.duration_ms.saturating_sub(song.position_ms);
    if left > UP_NEXT_MS || left == 0 {
        return;
    }
    let Some(next) = app.queue.get().and_then(|queue| queue.queue.first()) else {
        return;
    };
    let palette = app.palette;
    let text = format!("Up next   {}  \u{00b7}  {}", next.name(), next.subtitle());
    let shown = (1.0 - left as f32 / UP_NEXT_MS as f32).min(1.0) * 4.0;
    egui::Area::new(Id::unique("spotify-rust-up-next"))
        .order(egui::Order::Foreground)
        .interactable(false)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -(theme::PLAYER_BAR_HEIGHT + 14.0)))
        .show(ctx, |ui| {
            let galley = ui.painter().layout_no_wrap(text, theme::medium(13.0), palette.text);
            let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(32.0, 16.0), Sense::hover());
            let alpha = shown.min(1.0);
            ui.painter().rect(
                rect,
                rect.height() / 2.0,
                palette.surface_active.gamma_multiply(alpha),
                Stroke::new(1.0, palette.outline.gamma_multiply(alpha)),
                egui::StrokeKind::Inside,
            );
            ui.painter().galley(rect.left_top() + vec2(16.0, 8.0), galley, palette.text.gamma_multiply(alpha));
        });
    theme::repaint_after(ctx, Duration::from_millis(250));
}

/// Cheap repeatable noise in 0..1 for particle `n`.
fn noise(n: u32) -> f32 {
    (n.wrapping_mul(2_654_435_761).rotate_right(13).wrapping_mul(2_246_822_519) >> 8) as f32 / 16_777_215.0
}

fn confetti(app: &App, ctx: &egui::Context, until: Instant, now: Instant) {
    let screen = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("spotify-rust-confetti")));
    let left = until.saturating_duration_since(now).as_secs_f32();
    let elapsed = PARTY.as_secs_f32() - left;
    let alpha = left.min(2.0) / 2.0;
    let mut colours: Vec<Color32> = extras::ACCENTS.iter().map(|(_, [r, g, b])| Color32::from_rgb(*r, *g, *b)).collect();
    colours.push(app.palette.accent);
    for index in 0..110u32 {
        let x = screen.left() + noise(index * 5 + 1) * screen.width();
        let speed = 90.0 + noise(index * 5 + 2) * 210.0;
        let start = noise(index * 5 + 3) * (screen.height() + 40.0);
        let y = screen.top() - 20.0 + (start + elapsed * speed) % (screen.height() + 40.0);
        let sway = (elapsed * (1.5 + noise(index * 5 + 4) * 2.0) + index as f32).sin() * 14.0;
        let turn = elapsed * (2.0 + noise(index * 5 + 5) * 5.0) + index as f32;
        let (sin, cos) = turn.sin_cos();
        let centre = pos2(x + sway, y);
        let (w, h) = (4.0, 7.0 * cos.abs().max(0.25));
        let corners = [(-w, -h), (w, -h), (w, h), (-w, h)]
            .map(|(dx, dy)| centre + vec2(dx * cos - dy * sin, dx * sin + dy * cos));
        let colour = colours[index as usize % colours.len()].gamma_multiply(alpha);
        painter.add(egui::Shape::convex_polygon(corners.to_vec(), colour, Stroke::NONE));
    }
}

fn hearts(app: &App, ctx: &egui::Context, cover: Rect, t: f32) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("spotify-rust-hearts")));
    let eased = 1.0 - (1.0 - t).powi(3);
    for index in 0..9u32 {
        let angle = -std::f32::consts::FRAC_PI_2 + (index as f32 - 4.0) * 0.28;
        let reach = 50.0 + noise(index + 40) * 50.0;
        let centre = cover.center() + vec2(angle.cos(), angle.sin()) * reach * eased;
        let size = (6.0 + noise(index + 80) * 6.0) * (0.6 + 0.4 * eased);
        heart(&painter, centre, size, app.palette.accent.gamma_multiply(1.0 - t));
    }
}

fn heart(painter: &egui::Painter, centre: egui::Pos2, size: f32, colour: Color32) {
    let lobe = size * 0.5;
    painter.circle_filled(centre + vec2(-lobe * 0.9, -lobe * 0.3), lobe, colour);
    painter.circle_filled(centre + vec2(lobe * 0.9, -lobe * 0.3), lobe, colour);
    painter.add(egui::Shape::convex_polygon(
        vec![centre + vec2(-size * 0.95, -lobe * 0.05), centre + vec2(size * 0.95, -lobe * 0.05), centre + vec2(0.0, size)],
        colour,
        Stroke::NONE,
    ));
}

/// The player bar's cover: remembers where it is for the like burst, fades
/// a new song's art up, and shows the art large after a moment's hover.
pub fn cover(app: &mut App, ui: &egui::Ui, rect: Rect, response: &egui::Response, song: &NowPlaying) {
    app.extras.cover = Some(rect);
    let arrived = crate::motion::entrance(ui.ctx(), Id::unique("spotify-rust-cover-fade"), Id::unique(&song.uri).value(), 0.45);
    if arrived < 1.0 {
        ui.painter().circle_filled(
            rect.center(),
            rect.width().min(rect.height()) / 2.0,
            Color32::from_black_alpha(((1.0 - arrived) * 200.0) as u8),
        );
    }
    let hovering = response.hovered() && !response.dragged();
    if !hovering {
        app.extras.hover_since = None;
        return;
    }
    let since = *app.extras.hover_since.get_or_insert_with(Instant::now);
    let Some(url) = song.art_url.as_deref().or(song.art_small.as_deref()) else {
        return;
    };
    if since.elapsed() < Duration::from_millis(550) {
        theme::repaint_after(ui.ctx(), Duration::from_millis(100));
        return;
    }
    let side = 300.0;
    let palette = app.palette;
    let at = pos2(rect.left(), rect.top() - side - 16.0);
    egui::Area::new(Id::unique("spotify-rust-cover-preview"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(at)
        .show(ui.ctx(), |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
            ui.painter().rect_filled(rect.expand(6.0), 18.0, palette.shadow);
            super::widgets::paint_cover_with_thumbnail(
                ui,
                &palette,
                super::widgets::CoverSources { requested: Some(url), ..Default::default() },
                rect,
                14.0,
                theme::Icon::Music,
                Some(app.backend.art()),
            );
        });
}

/// A hairline round the player island that swells with the bass.
pub fn island_glow(app: &App, ui: &egui::Ui, island: Rect, radius: f32) {
    if !matches!(app.settings.player_bar_vis, crate::settings::PlayerBarVis::Spectrum)
        || crate::motion::reduced(ui.ctx())
    {
        return;
    }
    let peaks = app.player_bar_analyser.peaks();
    let low = (peaks.len() / 8).max(1);
    let bass = peaks.iter().take(low).sum::<f32>() / low as f32;
    if bass < 0.05 {
        return;
    }
    // One hairline that swells a few pixels with the kick; no glow.
    let grow = 1.0 + 3.0 * bass;
    ui.painter().rect_stroke(
        island.expand(grow),
        radius + grow,
        Stroke::new(1.0, app.palette.accent.gamma_multiply(0.5 * bass)),
        egui::StrokeKind::Outside,
    );
}

/// Today's listening and the streak, under the home greeting.
pub fn greeting_line(app: &App) -> Option<String> {
    let today = jiff::Zoned::now().date();
    let stats = &app.settings.stats;
    let (seconds, streak) = (stats.day(today), stats.streak(today));
    match (seconds >= 60, streak >= 2) {
        (false, false) => None,
        (true, false) => Some(format!("{} of music today", extras::long_duration(seconds))),
        (false, true) => Some(format!("{streak}-day streak, listen today to keep it")),
        (true, true) => Some(format!("{} today  \u{00b7}  {streak}-day streak", extras::long_duration(seconds))),
    }
}

/// When the queue runs out, over the queue panel's list.
pub fn queue_ends(app: &App, ui: &mut egui::Ui) {
    let (Some(song), Some(queue)) = (app.now_playing(), app.queue.get()) else {
        return;
    };
    if queue.queue.is_empty() {
        return;
    }
    let left_ms = u64::from(song.duration_ms.saturating_sub(song.position_ms))
        + queue.queue.iter().map(|item| u64::from(item.duration_ms())).sum::<u64>();
    let Ok(ends) = jiff::Zoned::now().checked_add(jiff::SignedDuration::from_millis(left_ms as i64)) else {
        return;
    };
    ui.label(
        RichText::new(format!(
            "Plays until {}  \u{00b7}  {} left",
            ends.strftime("%H:%M"),
            extras::long_duration(left_ms / 1000)
        ))
        .font(theme::regular(12.0))
        .color(app.palette.dim),
    );
    ui.add_space(6.0);
}
