//! Verse: the line being sung in very large, mixed type, its words arriving
//! one under another as they are sung, over slow glows in the cover's
//! colours and a light around the edges.

use egui::epaint::TextShape;
use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Align2, Color32, FontFamily, FontId, Mesh, Painter, Pos2, Rect, Vec2, pos2, vec2};

use crate::app::App;
use crate::lyrics::{Lyrics, Word};
use crate::model::Loadable;
use crate::settings::VerseStyle;
use crate::theme::{VERSE_HEAVY, VERSE_ITALIC, VERSE_SERIF};

/// A line's words with their roles and seeds, worked out once per line
/// rather than every frame.
pub(crate) struct Prepared {
    pub words: Vec<Word>,
    roles: Vec<Role>,
    seeds: Vec<u64>,
}

/// A line's index, start time and text hash.
type LineKey = (usize, Option<u32>, u64);

thread_local! {
    /// The last few lines prepared, keyed by index, start time and text.
    static PREPARED: std::cell::RefCell<Vec<(LineKey, std::rc::Rc<Prepared>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Line `index` of `lyrics`, prepared, from the cache when it is there.
pub(crate) fn prepared(lyrics: &Lyrics, index: usize) -> std::rc::Rc<Prepared> {
    let line = lyrics.lines.get(index);
    let key = (index, line.and_then(|line| line.at_ms), line.map_or(0, |line| hash(&line.text)));
    PREPARED.with_borrow_mut(|cache| {
        if let Some((_, found)) = cache.iter().find(|(at, _)| *at == key) {
            return found.clone();
        }
        let words = lyrics.words(index);
        let seeds: Vec<u64> = words.iter().map(|word| hash(&word.text)).collect();
        let roles = roles(&words, &seeds, index);
        let made = std::rc::Rc::new(Prepared { words, roles, seeds });
        // The line before, this one and the next are all that are drawn.
        if cache.len() >= 4 {
            cache.remove(0);
        }
        cache.push((key, made.clone()));
        made
    })
}

/// How long a word takes to arrive, in milliseconds.
const ARRIVE_MS: f32 = 140.0;
/// How long the last line takes to clear when a new one starts.
const CLEAR_MS: f32 = 200.0;
/// How far ahead of the song the words are drawn, so each one has landed by
/// the time it is heard rather than starting to move then.
pub const LEAD_MS: u32 = 150;
/// How long a line takes to rise into place, in milliseconds.
const RISE_MS: f32 = 420.0;
/// The most words shown at once; older ones drift off the top.
const MAX_WORDS: usize = 5;

pub struct Colours {
    /// The word being sung.
    pub sung: Color32,
    /// Words already sung.
    pub done: Color32,
    /// Lines around the sung one, and the heading.
    pub quiet: Color32,
    /// The cover's two strongest colours, for the big words, tiles and glow.
    pub glow: [Color32; 2],
}

pub fn colours(app: &App) -> Colours {
    let art = app.now_playing_art_colours();
    let pick = |index: usize, fallback: Color32| {
        art.get(index).map_or(fallback, |[r, g, b]| Color32::from_rgb(*r, *g, *b))
    };
    let accent = pick(0, app.palette.accent);
    colours_from(accent, pick(1, accent))
}

pub fn colours_from(first: Color32, second: Color32) -> Colours {
    Colours {
        sung: Color32::WHITE,
        done: second.lerp_to_gamma(Color32::WHITE, 0.35),
        quiet: Color32::from_white_alpha(90),
        glow: [first.lerp_to_gamma(Color32::WHITE, 0.15), second],
    }
}

/// Everything one frame of Verse needs, so it draws the same in the app and
/// in a test.
pub struct Frame<'a> {
    pub lyrics: &'a Lyrics,
    pub position: u32,
    pub heading: String,
    pub colours: Colours,
    /// How hard the bass hits, 0..=1.
    pub beat: f32,
    /// Seconds, for the glows' drift.
    pub time: f64,
    pub reduced: bool,
    pub style: VerseStyle,
}

/// This frame of Verse for the playing song, or `None` without timed words.
pub fn frame_for<'a>(app: &'a App, ctx: &egui::Context, style: VerseStyle) -> Option<Frame<'a>> {
    let Loadable::Loaded(Some(lyrics)) = &app.lyrics else {
        return None;
    };
    if !lyrics.synced || lyrics.instrumental {
        return None;
    }
    let now = app.now_playing()?;
    let reduced = crate::motion::reduced(ctx);
    Some(Frame {
        lyrics,
        position: now.position_ms.saturating_add(LEAD_MS),
        heading: if now.subtitle.is_empty() {
            now.title.clone()
        } else {
            format!("{} · {}", now.title, now.subtitle)
        },
        colours: colours(app),
        beat: if reduced { 0.0 } else { app.extras.beat() },
        time: if reduced { 0.0 } else { ctx.input(|input| input.time) },
        reduced,
        style,
    })
}

/// Draws Verse over `rect`. False when there are no timed words to show, so
/// the scrolling lyrics show instead.
pub fn show(app: &App, ui: &egui::Ui, rect: Rect, top: f32, style: VerseStyle) -> bool {
    let Some(frame) = frame_for(app, ui.ctx(), style) else {
        return false;
    };
    draw(&ui.painter().with_clip_rect(rect), rect, top, &frame);
    // Paused, the words hold still; egui still finishes any easing.
    if app.now_playing().is_some_and(|now| now.playing) {
        ui.ctx().request_repaint();
    }
    true
}

pub fn draw(painter: &Painter, rect: Rect, top: f32, frame: &Frame<'_>) {
    let colours = &frame.colours;
    backdrop(painter, rect, colours.glow, frame.beat, frame.time);
    paint_edge_glow(painter, rect, colours.glow, if frame.reduced { 0.3 } else { frame.beat }, frame.time);
    painter.text(
        pos2(rect.center().x, rect.top() + top),
        Align2::CENTER_TOP,
        &frame.heading,
        FontId::proportional(14.0),
        colours.quiet,
    );
    let base = (rect.height() * 0.11).clamp(40.0, 150.0);
    let area = rect.shrink2(vec2(rect.width() * 0.08, rect.height() * 0.14));
    words(painter, area, base, frame);
}

/// The words alone, fitted into `area`, as TV mode shows them beside the
/// cover. `base` is the size of an ordinary word.
pub fn words(painter: &Painter, area: Rect, base: f32, frame: &Frame<'_>) {
    let Some(index) = frame.lyrics.active_line(frame.position) else {
        return;
    };
    // Choosing a Verse style asks for its motion, so it plays even when the
    // system asks for less; `reduced` only stills the glows and the pulse.
    if frame.style == VerseStyle::Rise {
        rise(painter, area, frame, index, base);
    } else {
        // The line before clears upwards as this one starts.
        let at = frame.lyrics.lines[index].at_ms.unwrap_or(frame.position);
        let clearing = frame.position.saturating_sub(at) as f32 / CLEAR_MS;
        if clearing < 1.0 && index > 0 {
            let before = prepared(frame.lyrics, index - 1);
            let fade = 1.0 - clearing;
            stack(painter, area, &before, u32::MAX, base, frame, fade, -base * clearing);
        }
        stack(painter, area, &prepared(frame.lyrics, index), frame.position, base, frame, 1.0, 0.0);
    }
}

/// Slow glows in the cover's colours, swelling a little with the bass, over
/// a darkening that keeps the words clear.
fn backdrop(painter: &Painter, rect: Rect, glow: [Color32; 2], beat: f32, time: f64) {
    painter.rect_filled(rect, 0.0, Color32::from_black_alpha(110));
    let t = time as f32;
    let size = rect.width().max(rect.height());
    let spots = [
        (glow[0], vec2(-0.22 + 0.06 * (t * 0.13).sin(), -0.12 + 0.05 * (t * 0.11).cos()), 0.55),
        (glow[1], vec2(0.24 + 0.05 * (t * 0.09).cos(), 0.18 + 0.06 * (t * 0.12).sin()), 0.5),
    ];
    for (colour, offset, radius) in spots {
        let centre = rect.center() + offset * rect.size();
        blob(painter, centre, size * radius * (1.0 + 0.08 * beat), colour.gamma_multiply(0.55 + 0.25 * beat));
    }
}

/// A soft round glow fading out to its edge.
fn blob(painter: &Painter, centre: Pos2, radius: f32, colour: Color32) {
    const STEPS: u32 = 48;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(centre, colour);
    for step in 0..=STEPS {
        let angle = step as f32 / STEPS as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(centre + vec2(angle.cos(), angle.sin()) * radius, Color32::TRANSPARENT);
    }
    for step in 0..STEPS {
        mesh.add_triangle(0, step + 1, step + 2);
    }
    painter.add(mesh);
}

/// A soft glow along the inside of `rect`'s edges, as strong as `strength`
/// (0..=1), drifting between its two colours with `time`: rings of fading
/// light with rounded corners.
pub fn paint_edge_glow(painter: &Painter, rect: Rect, glow: [Color32; 2], strength: f32, time: f64) {
    const RINGS: u32 = 32;
    let width = (rect.width().min(rect.height()) * 0.045 * (0.7 + strength)).max(10.0);
    let drift = ((time * 0.25).sin() as f32 + 1.0) / 2.0;
    let colour = glow[0].lerp_to_gamma(glow[1], drift);
    let step = width / RINGS as f32;
    for ring in 0..RINGS {
        let t = ring as f32 / RINGS as f32;
        let fade = (1.0 - t).powi(2) * (0.15 + 0.55 * strength);
        let edge = rect.shrink(step * (ring as f32 + 0.5));
        painter.rect_stroke(
            edge,
            width * (0.6 + t),
            egui::Stroke::new(step * 2.0, colour.gamma_multiply(fade * 0.5)),
            egui::StrokeKind::Middle,
        );
    }
}

/// How a word is set: the line's longest word is the giant, short words go
/// small or on a tile, and the rest take turns in heavy and serif italic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Giant,
    Heavy,
    Italic,
    Small,
    Tile,
}

fn roles(words: &[Word], seeds: &[u64], line: usize) -> Vec<Role> {
    let longest = words
        .iter()
        .enumerate()
        .max_by_key(|(index, word)| (word.text.chars().count(), usize::MAX - index))
        .map(|(index, _)| index);
    words
        .iter()
        .enumerate()
        .map(|(index, word)| {
            let seed = seeds[index] ^ (line as u64).wrapping_mul(0x9e37_79b9);
            let length = word.text.chars().filter(|c| c.is_alphanumeric()).count();
            if Some(index) == longest && length >= 3 {
                Role::Giant
            } else if length <= 3 {
                if seed.is_multiple_of(3) { Role::Tile } else { Role::Small }
            } else if seed.is_multiple_of(2) {
                Role::Italic
            } else {
                Role::Heavy
            }
        })
        .collect()
}

fn hash(text: &str) -> u64 {
    text.to_lowercase()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

fn font(role: Role, base: f32) -> FontId {
    let family = |name: &str| FontFamily::Name(name.into());
    match role {
        Role::Giant => FontId::new(base * 1.7, family(VERSE_HEAVY)),
        Role::Heavy => FontId::new(base * 1.0, family(VERSE_HEAVY)),
        Role::Italic => FontId::new(base * 1.05, family(VERSE_ITALIC)),
        Role::Small => FontId::new(base * 0.5, family(VERSE_SERIF)),
        Role::Tile => FontId::new(base * 0.46, family(VERSE_HEAVY)),
    }
}

fn colour(role: Role, colours: &Colours) -> Color32 {
    match role {
        Role::Giant => colours.glow[0],
        Role::Heavy => colours.sung,
        Role::Italic => colours.done,
        Role::Small => Color32::from_white_alpha(200),
        Role::Tile => Color32::from_rgb(20, 16, 24),
    }
}

/// The words sung so far, one under another in mixed type, the newest
/// arriving in the line's style. `fade` and `lift` clear a finished line.
#[allow(clippy::too_many_arguments)]
fn stack(
    painter: &Painter,
    area: Rect,
    line: &Prepared,
    position: u32,
    base: f32,
    frame: &Frame<'_>,
    fade: f32,
    lift: f32,
) {
    // Nothing to set in a sliver of room; the shrinking below also ends here.
    if area.width() < 8.0 || area.height() < 8.0 || base < 4.0 {
        return;
    }
    let (words, roles) = (&line.words, &line.roles);
    let sung: Vec<usize> = (0..words.len()).filter(|&index| words[index].at_ms <= position).collect();
    let shown = &sung[sung.len().saturating_sub(MAX_WORDS)..];
    if shown.is_empty() {
        return;
    }
    let ease_of = |index: usize| {
        let t = position.saturating_sub(words[index].at_ms) as f32 / ARRIVE_MS;
        1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
    };
    let sizes: Vec<Vec2> = shown
        .iter()
        .map(|&index| {
            let font = font(roles[index], base);
            let size = painter.layout_no_wrap(words[index].text.clone(), font, Color32::WHITE).size();
            let pad = if roles[index] == Role::Tile { vec2(base * 0.36, base * 0.16) } else { Vec2::ZERO };
            size + pad
        })
        .collect();
    let gap = base * 0.04;
    // Too big for the room (a long word, or TV mode's space beside the
    // cover): set the whole stack smaller. Sizes follow `base`, so one pass
    // fits.
    let widest = sizes.iter().map(|size| size.x).fold(0.0, f32::max);
    let tallest: f32 = sizes.iter().map(|size| size.y * 0.86 + gap).sum();
    let fit = (area.width() / widest).min(area.height() / tallest);
    if fit < 0.98 {
        return stack(painter, area, line, position, base * fit, frame, fade, lift * fit);
    }
    // A row grows in as its word arrives, so the stack glides up instead of
    // jumping.
    let heights: Vec<f32> = shown.iter().zip(&sizes).map(|(&index, size)| (size.y * 0.86 + gap) * ease_of(index)).collect();
    let total: f32 = heights.iter().sum();
    let mut y = area.center().y - total / 2.0 + lift;
    for (slot, &index) in shown.iter().enumerate() {
        let word = &words[index];
        let role = roles[index];
        let row = heights[slot];
        let ease = ease_of(index);
        // Rows sway left and right a little, the giant stays centred.
        let sway = match role {
            Role::Giant => 0.0,
            _ => ((line.seeds[index] % 5) as f32 - 2.0) * base * 0.22,
        };
        let centre = pos2(area.center().x + sway, y + row / 2.0);
        y += row;
        let current = position < word.end_ms;
        let punch = if current { 1.0 + 0.08 * frame.beat } else { 1.0 };
        let opacity = fade * if current || position == u32::MAX { 1.0 } else { 0.85 };
        let tilt = if role == Role::Tile { if line.seeds[index].is_multiple_of(2) { -0.07 } else { 0.06 } } else { 0.0 };
        let (scale, angle, offset, shown_text) = match frame.style {
            VerseStyle::Stack => ((1.4 - 0.4 * ease) * punch, tilt, Vec2::ZERO, None),
            VerseStyle::Lean => (punch, tilt - 0.4 * (1.0 - ease), vec2((1.0 - ease) * base * 1.4, 0.0), None),
            VerseStyle::Ghost => (punch, tilt, Vec2::ZERO, None),
            VerseStyle::Type | VerseStyle::Rise => {
                let length = word.text.chars().count();
                let span = word.end_ms.saturating_sub(word.at_ms).max(1) as f32;
                let letters = if current {
                    ((position - word.at_ms) as f32 / span * length as f32).ceil().max(1.0) as usize
                } else {
                    length
                };
                (punch, tilt, Vec2::ZERO, Some(word.text.chars().take(letters).collect::<String>()))
            }
        };
        if frame.style == VerseStyle::Ghost && current {
            for echo in 1..=3 {
                let step = vec2(-0.8, -0.5) * (echo as f32 * base * 0.1 * (0.5 + frame.beat));
                let ghost = frame.colours.glow[1].gamma_multiply(0.3 / echo as f32);
                set_word(painter, &word.text, role, base, centre + step, ghost, opacity * ease, angle, 1.0, frame);
            }
        }
        let text = shown_text.as_deref().unwrap_or(&word.text);
        // A word typed letter by letter starts where the whole word will, so
        // it grows to the right instead of shifting with each letter.
        let mut offset = offset;
        if text.len() < word.text.len() {
            let mut face = font(role, base);
            face.size *= scale;
            let whole = painter.layout_no_wrap(word.text.clone(), face.clone(), Color32::WHITE).size().x;
            let part = painter.layout_no_wrap(text.to_owned(), face, Color32::WHITE).size().x;
            offset.x -= (whole - part) / 2.0;
        }
        set_word(painter, text, role, base, centre + offset, colour(role, &frame.colours), opacity * ease, angle, scale, frame);
    }
}

/// One word in its role's face, centred on `centre`, turned `angle`
/// radians; a tile word sits on a rounded block of the cover's colour.
#[allow(clippy::too_many_arguments)]
fn set_word(
    painter: &Painter,
    text: &str,
    role: Role,
    base: f32,
    centre: Pos2,
    colour: Color32,
    opacity: f32,
    angle: f32,
    scale: f32,
    frame: &Frame<'_>,
) {
    let mut font = font(role, base);
    font.size *= scale;
    let galley = painter.layout_no_wrap(text.to_owned(), font, colour);
    let size = galley.size();
    if role == Role::Tile {
        let block = Rect::from_center_size(centre, size + vec2(base * 0.36, base * 0.16) * scale);
        let fill = frame.colours.glow[0].gamma_multiply(opacity);
        painter.add(egui::Shape::Rect(
            egui::epaint::RectShape::filled(block, base * 0.08, fill).with_angle_and_pivot(angle, centre),
        ));
    }
    let shape = TextShape::new(centre - size / 2.0, galley, colour)
        .with_angle_and_anchor(angle, Align2::CENTER_CENTER)
        .with_opacity_factor(opacity);
    painter.add(shape);
}

/// A line wrapped and centred, words up to `position` in `lit`, the rest in `dim`.
fn line_job(words: &[Word], position: u32, font: FontId, width: f32, lit: Color32, dim: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for word in words {
        let colour = if word.at_ms <= position { lit } else { dim };
        job.append(&format!("{} ", word.text), 0.0, TextFormat::simple(font.clone(), colour));
    }
    job.wrap.max_width = width;
    job.halign = Align::Center;
    job
}

/// Rise: the sung line large in the middle, the one before above it in serif
/// italic and the next below, all floating up as a new line starts.
fn rise(painter: &Painter, area: Rect, frame: &Frame<'_>, index: usize, base: f32) {
    let lyrics = frame.lyrics;
    let colours = &frame.colours;
    let at = lyrics.lines[index].at_ms.unwrap_or(frame.position);
    let t = (frame.position.saturating_sub(at) as f32 / RISE_MS).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - t).powi(3);
    let gap = base * 1.5;
    let lift = (1.0 - ease) * gap;
    let centre = area.center();
    let heavy = FamilyOf(VERSE_HEAVY);
    let italic = FamilyOf(VERSE_ITALIC);
    let line = |which: usize, y: f32, font: FontId, lit: Color32, dim: Color32, opacity: f32| {
        let job = line_job(&prepared(lyrics, which).words, frame.position, font, area.width(), lit, dim);
        let galley = painter.layout_job(job);
        let pos = pos2(centre.x, y - galley.size().y / 2.0);
        painter.add(TextShape::new(pos, galley, lit).with_opacity_factor(opacity));
    };
    if index > 0 {
        line(index - 1, centre.y - gap + lift, italic.at(base * 0.5), colours.done, colours.done, 0.5 * ease);
    }
    line(index, centre.y + lift, heavy.at(base * 0.8 * (1.0 + 0.05 * frame.beat)), colours.glow[0], colours.quiet, 1.0);
    if index + 1 < lyrics.lines.len() {
        line(index + 1, centre.y + gap + lift, italic.at(base * 0.45), colours.quiet, colours.quiet, 0.7 * ease);
    }
}

struct FamilyOf(&'static str);

impl FamilyOf {
    fn at(&self, size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(self.0.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::Line;

    fn lyrics() -> Lyrics {
        Lyrics {
            lines: vec![
                Line { at_ms: Some(0), text: "I see you in the leopard light".into() },
                Line { at_ms: Some(4_000), text: "look into my soul".into() },
                Line { at_ms: Some(7_000), text: "and tell me what you find".into() },
            ],
            synced: true,
            instrumental: false,
        }
    }

    #[test]
    fn the_longest_word_is_the_giant_and_short_words_go_small() {
        let lyrics = lyrics();
        let roles = prepared(&lyrics, 0).roles.clone();
        assert_eq!(roles[5], Role::Giant, "leopard");
        assert!(matches!(roles[0], Role::Small | Role::Tile), "I");
        assert_eq!(roles.iter().filter(|role| **role == Role::Giant).count(), 1);
    }

    /// Renders Verse frames to PNG files, to look at by eye:
    /// `VERSE_OUT=<folder> cargo test --lib verse::tests::render -- --ignored`.
    #[test]
    #[ignore]
    fn render() {
        let out = std::path::PathBuf::from(std::env::var("VERSE_OUT").expect("VERSE_OUT"));
        std::fs::create_dir_all(&out).unwrap();
        let lyrics = lyrics();
        let shots: &[(VerseStyle, u32)] = &[
            (VerseStyle::Stack, 900),
            (VerseStyle::Stack, 2_600),
            (VerseStyle::Stack, 5_600),
            (VerseStyle::Lean, 4_350),
            (VerseStyle::Ghost, 5_300),
            (VerseStyle::Type, 7_900),
            (VerseStyle::Rise, 4_200),
        ];
        for (number, (style, position)) in shots.iter().enumerate() {
            let frame = Frame {
                lyrics: &lyrics,
                position: *position,
                heading: "Leopard Light · The Example Band".into(),
                colours: colours_from(Color32::from_rgb(196, 64, 52), Color32::from_rgb(214, 170, 72)),
                beat: 0.6,
                time: f64::from(*position) / 1000.0,
                reduced: false,
                style: *style,
            };
            let image = raster::render(1280, 720, |painter, rect| draw(painter, rect, 24.0, &frame));
            let name = format!("{number:02}-{}-{position}.png", style.name().to_lowercase());
            image.save(out.join(name)).unwrap();
        }
        // TV mode's room beside the cover.
        let frame = Frame {
            lyrics: &lyrics,
            position: 2_600,
            heading: String::new(),
            colours: colours_from(Color32::from_rgb(196, 64, 52), Color32::from_rgb(214, 170, 72)),
            beat: 0.6,
            time: 2.6,
            reduced: false,
            style: VerseStyle::Stack,
        };
        let image = raster::render(1280, 720, |painter, rect| {
            paint_edge_glow(painter, rect, frame.colours.glow, 0.6, 2.6);
            let cover = Rect::from_min_size(pos2(48.0, 120.0), vec2(400.0, 400.0));
            painter.rect_filled(cover, 16.0, Color32::from_gray(70));
            painter.text(pos2(500.0, 128.0), Align2::LEFT_TOP, "Leopard Light", FontId::proportional(48.0), Color32::WHITE);
            let area = Rect::from_min_max(pos2(500.0, 230.0), pos2(1232.0, 544.0));
            painter.rect_stroke(area, 0.0, egui::Stroke::new(1.0, Color32::from_white_alpha(40)), egui::StrokeKind::Inside);
            words(painter, area, 43.0, &frame);
        });
        image.save(out.join("07-tv.png")).unwrap();
    }
}

/// A small software renderer for egui's triangles, so tests can look at
/// what Verse draws without a window.
#[cfg(test)]
pub(crate) mod raster {
    use egui::epaint::{ImageDelta, Primitive};
    use egui::{Color32, Painter, Rect, TextureId};
    use std::collections::HashMap;

    pub fn render(width: u32, height: u32, paint: impl Fn(&Painter, Rect)) -> image::RgbaImage {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        crate::theme::verse_fonts(&mut fonts);
        ctx.set_fonts(fonts);
        let screen = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width as f32, height as f32));
        let input = || egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        // The first pass loads the fonts; the second draws with them.
        let mut textures: HashMap<TextureId, image::RgbaImage> = HashMap::new();
        let mut output = None;
        for _ in 0..2 {
            let done = ctx.run_ui(input(), |ui| {
                let painter = ui.ctx().layer_painter(egui::LayerId::background());
                painter.rect_filled(screen, 0.0, Color32::from_rgb(14, 12, 18));
                paint(&painter, screen);
            });
            for (id, deltas) in &done.textures_delta.set {
                for delta in deltas {
                    apply(&mut textures, *id, delta);
                }
            }
            let mut done = done;
            done.textures_delta.clear();
            output = Some(done);
        }
        let output = output.unwrap();
        let primitives = ctx.tessellate(output.shapes, 1.0);
        let mut canvas = vec![[0.0f32; 4]; (width * height) as usize];
        for clipped in primitives {
            let Primitive::Mesh(mesh) = clipped.primitive else { continue };
            let texture = textures.get(&mesh.texture_id);
            for triangle in mesh.indices.as_chunks::<3>().0 {
                let v = [0, 1, 2].map(|i| &mesh.vertices[triangle[i] as usize]);
                fill(&mut canvas, width, height, clipped.clip_rect, v, texture);
            }
        }
        image::RgbaImage::from_fn(width, height, |x, y| {
            let [r, g, b, _] = canvas[(y * width + x) as usize];
            image::Rgba([(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8, 255])
        })
    }

    fn apply(textures: &mut HashMap<TextureId, image::RgbaImage>, id: TextureId, delta: &ImageDelta) {
        let egui::ImageData::Color(colours) = &delta.image;
        let [w, h] = colours.resolution();
        let patch = image::RgbaImage::from_fn(w as u32, h as u32, |x, y| {
            image::Rgba(colours.pixels()[y as usize * w + x as usize].to_array())
        });
        match delta.pos {
            None => {
                textures.insert(id, patch);
            }
            Some([x, y]) => {
                if let Some(texture) = textures.get_mut(&id) {
                    image::imageops::replace(texture, &patch, x as i64, y as i64);
                }
            }
        }
    }

    fn fill(
        canvas: &mut [[f32; 4]],
        width: u32,
        height: u32,
        clip: Rect,
        v: [&egui::epaint::Vertex; 3],
        texture: Option<&image::RgbaImage>,
    ) {
        let [a, b, c] = v.map(|v| v.pos);
        let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
        if area.abs() < 1e-6 {
            return;
        }
        let left = a.x.min(b.x).min(c.x).max(clip.left()).max(0.0).floor() as u32;
        let right = (a.x.max(b.x).max(c.x).min(clip.right()).ceil() as u32).min(width);
        let top = a.y.min(b.y).min(c.y).max(clip.top()).max(0.0).floor() as u32;
        let bottom = (a.y.max(b.y).max(c.y).min(clip.bottom()).ceil() as u32).min(height);
        for y in top..bottom {
            for x in left..right {
                let p = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((b.x - p.x) * (c.y - p.y) - (c.x - p.x) * (b.y - p.y)) / area;
                let w1 = ((c.x - p.x) * (a.y - p.y) - (a.x - p.x) * (c.y - p.y)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let mix = |f: fn(&egui::epaint::Vertex) -> f32| w0 * f(v[0]) + w1 * f(v[1]) + w2 * f(v[2]);
                let colour = [0, 1, 2, 3].map(|i| {
                    w0 * f32::from(v[0].color.to_array()[i]) + w1 * f32::from(v[1].color.to_array()[i]) + w2 * f32::from(v[2].color.to_array()[i])
                });
                let texel = texture.map_or([255.0; 4], |texture| {
                    let u = (mix(|v| v.uv.x) * texture.width() as f32) as u32;
                    let t = (mix(|v| v.uv.y) * texture.height() as f32) as u32;
                    let pixel = texture.get_pixel(u.min(texture.width() - 1), t.min(texture.height() - 1)).0;
                    pixel.map(f32::from)
                });
                // Both are premultiplied, so the source lands over the canvas.
                let src = [0, 1, 2, 3].map(|i| colour[i] * texel[i] / 65_025.0);
                let dst = &mut canvas[(y * width + x) as usize];
                for i in 0..4 {
                    dst[i] = src[i] + dst[i] * (1.0 - src[3]);
                }
            }
        }
    }
}
