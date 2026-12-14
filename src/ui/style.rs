//! Ferrite's player bar styles: the progress bar, the volume and the cover,
//! each chosen in Settings > Appearance or from Ctrl+K.

use std::collections::HashMap;

use egui::{Color32, Id, Rect, Shape, Stroke, Ui, pos2, vec2};

use super::widgets::{SliderEvent, slider_input, thin_slider_at};
use crate::app::{App, NowPlaying};
use crate::model::Loadable;
use crate::settings::{BarStyle, CoverStyle, VolumeStyle};
use crate::theme::{self, Palette};

/// How many columns the Wave bar keeps a song's loudness in.
const WAVE_COLUMNS: usize = 96;
/// How many songs' shapes are kept while Ferrite runs.
const WAVE_SONGS: usize = 64;

fn track(palette: &Palette) -> Color32 {
    if palette.dark { Color32::from_white_alpha(50) } else { Color32::from_black_alpha(40) }
}

fn fill(palette: &Palette, active: bool) -> Color32 {
    if active { palette.accent } else { palette.text }
}

// ---------------------------------------------------------------- progress

/// The progress bar in the chosen style. Takes the same input as the plain
/// thin slider.
pub fn seek(app: &mut App, ui: &Ui, id: Id, label: &str, fraction: f32, rect: Rect, now: Option<&NowPlaying>) -> SliderEvent {
    let palette = app.palette;
    let style = app.settings.bar_style;
    if let (Some(now), BarStyle::Wave) = (now, style) {
        learn_shape(app, ui, now);
    }
    if style == BarStyle::Line {
        return thin_slider_at(ui, &palette, id, label, fraction, rect, None);
    }
    let (event, shown, active) = slider_input(ui, id, label, fraction, rect, None);
    if !ui.is_rect_visible(rect) {
        return event;
    }
    let shown = shown.clamp(0.0, 1.0);
    match style {
        BarStyle::Line => {}
        BarStyle::Wave => wave(ui, &palette, rect, shown, active, now.and_then(|now| shape(app, &now.uri))),
        BarStyle::Groove => groove(ui, &palette, rect, shown, active, now.is_some_and(|now| now.playing)),
        BarStyle::Pulse => pulse(ui, &palette, rect, shown, active, app.extras.beat()),
        BarStyle::Lyrics => lyric_ticks(app, ui, &palette, rect, shown, active, now),
    }
    event
}

/// Each song's loudness by column, with the frame it was last heard.
pub type Shapes = HashMap<String, (u64, Vec<f32>)>;

fn shape<'a>(app: &'a App, uri: &str) -> Option<&'a [f32]> {
    app.extras.shapes.get(uri).map(|(_, columns)| columns.as_slice()).filter(|columns| columns.iter().any(|level| *level > 0.0))
}

/// Where the loudest part heard so far falls, in milliseconds.
pub fn loudest_ms(app: &App, now: &NowPlaying) -> Option<u32> {
    let columns = shape(app, &now.uri)?;
    let (index, _) = columns.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    Some(((index as f32 + 0.5) / WAVE_COLUMNS as f32 * now.duration_ms as f32) as u32)
}

/// A word for how loud the song runs, from what has been heard of it.
pub fn energy(app: &App, now: &NowPlaying) -> Option<&'static str> {
    let heard: Vec<f32> = shape(app, &now.uri)?.iter().copied().filter(|level| *level > 0.0).collect();
    if heard.len() < WAVE_COLUMNS / 4 {
        return None;
    }
    let average = heard.iter().sum::<f32>() / heard.len() as f32;
    Some(match average {
        a if a < 0.08 => "calm",
        a if a < 0.16 => "steady",
        a if a < 0.24 => "lively",
        _ => "full on",
    })
}

/// Adds what is heard now to the playing song's shape.
fn learn_shape(app: &mut App, ui: &Ui, now: &NowPlaying) {
    if !now.playing || now.duration_ms == 0 || !app.visualizer_sounding(Some(now)) {
        return;
    }
    let samples = app.winamp.tap.window(1024, app.visualizer_lag());
    if samples.is_empty() {
        return;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    let column = ((now.position_ms as f32 / now.duration_ms as f32) * WAVE_COLUMNS as f32) as usize;
    let column = column.min(WAVE_COLUMNS - 1);
    let frame = ui.ctx().cumulative_frame_nr();
    let shapes = &mut app.extras.shapes;
    let entry = shapes.entry(now.uri.clone()).or_insert_with(|| (frame, vec![0.0; WAVE_COLUMNS]));
    entry.0 = frame;
    let kept = &mut entry.1[column];
    // Loud moments win; a column remembers its peak level.
    *kept = kept.max(rms);
    if shapes.len() > WAVE_SONGS
        && let Some(oldest) = shapes.iter().min_by_key(|(_, (seen, _))| *seen).map(|(uri, _)| uri.clone())
    {
        shapes.remove(&oldest);
    }
}

/// The song's loudness as bars, bright where it has played. Parts not yet
/// heard sit as a dotted line.
fn wave(ui: &Ui, palette: &Palette, rect: Rect, shown: f32, active: bool, columns: Option<&[f32]>) {
    let painter = ui.painter();
    let empty = [0.0; WAVE_COLUMNS];
    let columns = columns.unwrap_or(&empty);
    let peak = columns.iter().copied().fold(0.0f32, f32::max).max(0.02);
    let loudest = columns.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).filter(|(_, level)| **level > 0.0).map(|(index, _)| index);
    let step = rect.width() / WAVE_COLUMNS as f32;
    let width = (step * 0.62).max(1.0);
    let (played, rest) = (fill(palette, active), track(palette));
    for (index, level) in columns.iter().enumerate() {
        let x = rect.left() + (index as f32 + 0.5) * step;
        let colour = if (index as f32 + 0.5) / WAVE_COLUMNS as f32 <= shown { played } else { rest };
        let height = if *level <= 0.0 { 2.0 } else { 3.0 + (level / peak).powf(0.8) * (rect.height() - 3.0) };
        // The drop: the loudest column heard, in the accent.
        let colour = if Some(index) == loudest { palette.accent } else { colour };
        painter.rect_filled(Rect::from_center_size(pos2(x, rect.center().y), vec2(width, height)), width / 2.0, colour);
    }
    if active {
        let x = rect.left() + rect.width() * shown;
        painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(2.0, palette.text));
    }
}

/// A thin groove with a small record rolling at the playhead.
fn groove(ui: &Ui, palette: &Palette, rect: Rect, shown: f32, active: bool, playing: bool) {
    let painter = ui.painter();
    let y = rect.center().y;
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), 2.0));
    painter.rect_filled(bar, 1.0, track(palette));
    let x = rect.left() + rect.width() * shown;
    painter.rect_filled(Rect::from_min_max(bar.min, pos2(x, bar.max.y)), 1.0, fill(palette, active));
    // Fine groove marks along the played part.
    let mut mark = rect.left() + 3.0;
    while mark < x - 8.0 {
        painter.line_segment([pos2(mark, y - 2.5), pos2(mark, y + 2.5)], Stroke::new(1.0, fill(palette, active).gamma_multiply(0.35)));
        mark += 6.0;
    }
    // The record: dark vinyl, an accent label and a turning highlight.
    let radius = if active { 8.0 } else { 6.5 };
    let centre = pos2(x.clamp(rect.left() + radius, rect.right() - radius), y);
    painter.circle_filled(centre, radius, Color32::from_rgb(18, 18, 20));
    painter.circle_stroke(centre, radius * 0.72, Stroke::new(0.6, Color32::from_white_alpha(28)));
    painter.circle_filled(centre, radius * 0.38, palette.accent);
    let time = ui.input(|input| input.time) as f32;
    let angle = if playing && !crate::motion::reduced(ui.ctx()) { time * 3.2 } else { 0.0 };
    let (sin, cos) = angle.sin_cos();
    painter.line_segment(
        [centre + vec2(cos, sin) * radius * 0.45, centre + vec2(cos, sin) * radius * 0.92],
        Stroke::new(1.2, Color32::from_white_alpha(120)),
    );
    if playing {
        theme::repaint_after(ui.ctx(), std::time::Duration::from_millis(33));
    }
}

/// A bar whose played part swells with the beat.
fn pulse(ui: &Ui, palette: &Palette, rect: Rect, shown: f32, active: bool, beat: f32) {
    let painter = ui.painter();
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), 3.0));
    painter.rect_filled(bar, 1.5, track(palette));
    let thickness = 3.0 + 6.0 * beat.clamp(0.0, 1.0);
    let x = rect.left() + rect.width() * shown;
    let filled = Rect::from_min_max(pos2(rect.left(), rect.center().y - thickness / 2.0), pos2(x, rect.center().y + thickness / 2.0));
    painter.rect_filled(filled, thickness / 2.0, fill(palette, active));
    painter.circle_filled(pos2(x, rect.center().y), 4.0 + 3.0 * beat, palette.text);
}

/// The plain line with a tick where each lyric line starts. Lines that come
/// back, usually the chorus, stand taller in the accent. Hovering shows the
/// nearest line.
fn lyric_ticks(app: &App, ui: &Ui, palette: &Palette, rect: Rect, shown: f32, active: bool, now: Option<&NowPlaying>) {
    let painter = ui.painter();
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), 4.0));
    painter.rect_filled(bar, 2.0, track(palette));
    painter.rect_filled(Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * shown, bar.max.y)), 2.0, fill(palette, active));
    let (Some(now), Loadable::Loaded(Some(lyrics))) = (now, &app.lyrics) else {
        return;
    };
    if app.lyrics_uri.as_deref() != Some(now.uri.as_str()) || !lyrics.synced || now.duration_ms == 0 {
        return;
    }
    let mut counts: HashMap<String, u32> = HashMap::new();
    for line in &lyrics.lines {
        let text = line.text.trim().to_lowercase();
        if !text.is_empty() {
            *counts.entry(text).or_default() += 1;
        }
    }
    let pointer = ui.input(|input| input.pointer.hover_pos()).filter(|pos| rect.expand(4.0).contains(*pos));
    let mut nearest: Option<(f32, &str, f32)> = None;
    for line in &lyrics.lines {
        let (Some(at), text) = (line.at_ms, line.text.trim()) else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        let x = rect.left() + rect.width() * (at as f32 / now.duration_ms as f32).min(1.0);
        let chorus = counts.get(&text.to_lowercase()).copied().unwrap_or(1) > 1;
        let (height, colour) = if chorus { (10.0, palette.accent) } else { (6.0, palette.dim) };
        painter.line_segment([pos2(x, rect.center().y - height / 2.0), pos2(x, rect.center().y + height / 2.0)], Stroke::new(1.0, colour));
        if let Some(pos) = pointer {
            let distance = (pos.x - x).abs();
            if nearest.is_none_or(|(best, _, _)| distance < best) {
                nearest = Some((distance, text, x));
            }
        }
    }
    if let Some((distance, text, x)) = nearest
        && distance < 12.0
    {
        let galley = painter.layout_no_wrap(text.to_string(), theme::regular(11.5), palette.text);
        let size = galley.size() + vec2(12.0, 6.0);
        let left = (x - size.x / 2.0).clamp(rect.left() - 40.0, rect.right() + 40.0 - size.x);
        let chip = Rect::from_min_size(pos2(left, rect.top() - size.y - 6.0), size);
        painter.rect_filled(chip, 6.0, palette.surface);
        painter.galley(chip.min + vec2(6.0, 3.0), galley, palette.text);
    }
}

// ---------------------------------------------------------------- volume

/// The volume in the chosen style, in `width` points of `ui`'s layout.
pub fn volume(app: &App, ui: &mut Ui, id: Id, label: &str, value: f32, width: f32) -> SliderEvent {
    let palette = app.palette;
    let style = app.settings.volume_style;
    let (_, rect) = ui.allocate_space(vec2(width, 16.0));
    if style == VolumeStyle::Line {
        return thin_slider_at(ui, &palette, id, label, value, rect, Some(0.05));
    }
    let (event, shown, active) = slider_input(ui, id, label, value, rect, Some(0.05));
    if !ui.is_rect_visible(rect) {
        return event;
    }
    let shown = shown.clamp(0.0, 1.0);
    let painter = ui.painter();
    let (on, off) = (fill(&palette, active), track(&palette));
    match style {
        VolumeStyle::Line => {}
        VolumeStyle::Steps => {
            const STEPS: usize = 10;
            let gap = 2.0;
            let width = (rect.width() - gap * (STEPS - 1) as f32) / STEPS as f32;
            for step in 0..STEPS {
                let height = 4.0 + (rect.height() - 4.0) * step as f32 / (STEPS - 1) as f32;
                let x = rect.left() + step as f32 * (width + gap);
                let lit = (step as f32 + 0.5) / STEPS as f32 <= shown;
                painter.rect_filled(Rect::from_min_max(pos2(x, rect.bottom() - height), pos2(x + width, rect.bottom())), 1.5, if lit { on } else { off });
            }
        }
        VolumeStyle::Ramp => {
            let wedge = |to: f32| {
                let x = rect.left() + rect.width() * to;
                let top = rect.bottom() - rect.height() * to;
                vec![pos2(rect.left(), rect.bottom()), pos2(x, rect.bottom()), pos2(x, top)]
            };
            painter.add(Shape::convex_polygon(wedge(1.0), off, Stroke::NONE));
            if shown > 0.0 {
                painter.add(Shape::convex_polygon(wedge(shown), on, Stroke::NONE));
            }
        }
    }
    event
}

// ---------------------------------------------------------------- cover

/// The playing cover in the chosen style.
pub fn cover(app: &App, ui: &Ui, url: Option<&str>, rect: Rect, playing: bool) {
    let palette = app.palette;
    let art = app.backend.art();
    match app.settings.cover_style {
        CoverStyle::Disc => super::widgets::spinning_cover(ui, &palette, art, url, rect, playing),
        CoverStyle::Square => super::widgets::playing_cover(ui, &palette, art, "player-bar", url, rect, 8.0),
        CoverStyle::Pulse => {
            let grow = 1.0 + 0.06 * app.extras.beat();
            let rect = Rect::from_center_size(rect.center(), rect.size() * grow);
            super::widgets::playing_cover(ui, &palette, art, "player-bar", url, rect, 8.0);
        }
        CoverStyle::Vinyl => vinyl(ui, &palette, art, url, rect, playing),
    }
}

/// A black record with fine grooves, the cover as its label, turning while
/// it plays. The light on the grooves stays put, as on a real record.
fn vinyl(ui: &Ui, palette: &Palette, art: &crate::images::ArtLoader, url: Option<&str>, rect: Rect, playing: bool) {
    const SPIN_SECONDS: f32 = 1.8; // 33⅓ rpm
    let id = Id::unique("ferrite-vinyl-angle");
    let still = crate::motion::reduced(ui.ctx());
    let mut angle = ui.ctx().data(|data| data.get_temp::<f32>(id)).unwrap_or(0.0);
    if playing && !still {
        let dt = ui.input(|input| input.stable_dt).min(0.1);
        angle = (angle + dt * std::f32::consts::TAU / SPIN_SECONDS) % std::f32::consts::TAU;
        ui.ctx().data_mut(|data| data.insert_temp(id, angle));
        theme::repaint_after(ui.ctx(), std::time::Duration::from_millis(33));
    }
    let painter = ui.painter();
    let centre = rect.center();
    let radius = rect.width().min(rect.height()) / 2.0;
    painter.circle_filled(centre, radius, Color32::from_rgb(14, 14, 16));
    let mut groove = radius * 0.96;
    while groove > radius * 0.58 {
        painter.circle_stroke(centre, groove, Stroke::new(0.5, Color32::from_white_alpha(14)));
        groove -= 2.2;
    }
    // Two fixed glints across the grooves.
    for (from, to) in [(-0.9f32, -0.55f32), (2.25, 2.6)] {
        let points: Vec<_> = (0..=8)
            .map(|step| {
                let a = from + (to - from) * step as f32 / 8.0;
                centre + vec2(a.cos(), a.sin()) * radius * 0.8
            })
            .collect();
        painter.add(Shape::line(points, Stroke::new(radius * 0.32, Color32::from_white_alpha(10))));
    }
    let label = Rect::from_center_size(centre, rect.size() * 0.56);
    match super::widgets::cover_texture(ui, art, url, label) {
        Some(texture) => {
            painter.add(super::widgets::disc_mesh(texture.id, label, angle));
        }
        None => {
            painter.circle_filled(centre, label.width() / 2.0, palette.accent);
        }
    }
    painter.circle_filled(centre, radius * 0.05, Color32::from_rgb(14, 14, 16));
}
