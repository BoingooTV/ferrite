//! Ferrite's TV mode: a 10-foot view of what is playing, readable from
//! the couch and driven by arrow keys or a remote (see `keys::handle`).

use egui::{Align2, Color32, Rect, Sense, pos2, vec2};

use crate::app::App;
use crate::model::Action;
use crate::theme::{self, Icon};

/// How long the pointer may rest before it and the key hints hide.
const IDLE_SECONDS: f64 = 3.0;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let rect = ui.max_rect();
    super::lyrics::app_backdrop(app, ui);
    let painter = ui.painter().with_clip_rect(rect);
    // Darken the edges so big white type reads over any cover.
    painter.rect_filled(rect, 0.0, Color32::from_black_alpha(90));

    let palette = app.palette;
    // Laid out for the window's shape: the cover beside the words when wide,
    // above them when tall, as on a 1080x1920 portrait monitor.
    let portrait = super::layout::is_portrait(rect.size());
    let unit = super::layout::unit(rect.size());
    let margin = 72.0 * unit;
    let now = app.now_playing();

    let clock = jiff::Zoned::now().strftime("%H:%M").to_string();
    painter.text(
        pos2(rect.right() - margin, rect.top() + margin * 0.6),
        Align2::RIGHT_TOP,
        clock,
        theme::bold(34.0 * unit),
        palette.text.gamma_multiply(0.8),
    );

    let Some(now) = now else {
        painter.text(rect.center(), Align2::CENTER_CENTER, "Nothing playing", theme::bold(56.0 * unit), palette.text);
        hints(app, ui, rect, unit);
        return;
    };

    let cover = if portrait {
        // A big square across the top, under the clock.
        let side = (rect.width() - 2.0 * margin).min(rect.height() * 0.42);
        Rect::from_min_size(pos2(rect.center().x - side / 2.0, rect.top() + margin * 1.6), vec2(side, side))
    } else {
        // A big rounded square on the left.
        let side = (rect.height() - 2.0 * margin - 160.0 * unit).min(rect.width() * 0.42);
        Rect::from_min_size(pos2(rect.left() + margin, rect.center().y - side / 2.0 - 40.0 * unit), vec2(side, side))
    };
    painter.rect_filled(cover.translate(vec2(0.0, 18.0 * unit)).expand(6.0 * unit), 28.0 * unit, Color32::from_black_alpha(80));
    super::widgets::paint_cover(
        ui,
        &palette,
        app.small_art(&now, cover.width()).or(now.art_url.as_deref()),
        cover,
        24.0 * unit,
        Icon::Music,
        Some(app.backend.art()),
    );

    // The words: to the right of the cover, or centred under it.
    let (x, width, align, mut y) = if portrait {
        (rect.center().x, rect.width() - 2.0 * margin, egui::Align::Center, cover.bottom() + 48.0 * unit)
    } else {
        let left = cover.right() + margin;
        (left, rect.right() - margin - left, egui::Align::LEFT, cover.top() + 10.0 * unit)
    };
    let line = |text: &str, size: f32, color: Color32, bold: bool, y: &mut f32| {
        let font = if bold { theme::bold(size * unit) } else { theme::regular(size * unit) };
        let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, width);
        job.halign = align;
        let galley = painter.layout_job(job);
        painter.galley(pos2(x, *y), galley.clone(), color);
        *y += galley.size().y + 12.0 * unit;
    };
    let title_size = if portrait { 60.0 } else { 72.0 };
    line(&now.title, title_size, palette.text, true, &mut y);
    let artists = now.artists.iter().map(|artist| artist.name.as_str()).collect::<Vec<_>>().join(", ");
    line(&artists, 40.0, palette.secondary, false, &mut y);
    line(&now.album_name, 28.0, palette.dim, false, &mut y);

    // Verse, when a style is chosen: the words stacked in the room beside
    // or under the cover, down to the progress bar, with the edge light.
    let verse = app.settings.verse.and_then(|style| super::verse::frame_for(app, ui.ctx(), style));
    if let Some(frame) = &verse {
        let strength = if frame.reduced { 0.3 } else { frame.beat };
        super::verse::paint_edge_glow(&painter, rect, frame.colours.glow, strength, frame.time);
        let bottom = if portrait { rect.bottom() - 320.0 * unit } else { cover.bottom() + 24.0 * unit };
        let left = if portrait { rect.left() + margin } else { x };
        let area = Rect::from_min_max(pos2(left, y + 24.0 * unit), pos2(left + width, bottom));
        if area.height() > 60.0 * unit {
            super::verse::words(&painter, area, 64.0 * unit, frame);
        }
        if now.playing {
            ui.ctx().request_repaint();
        }
    }
    // The line being sung, and the next one.
    if verse.is_none()
        && let crate::model::Loadable::Loaded(Some(lyrics)) = &app.lyrics
        && lyrics.synced
        && let Some(active) = lyrics.active_line(now.position_ms)
    {
        y += 24.0 * unit;
        let sung = lyrics.lines[active].text.as_str();
        line(if sung.is_empty() { "\u{266a}" } else { sung }, 44.0, palette.accent, true, &mut y);
        // Tall windows drop the next line when the words already reach the
        // controls' room, so the progress bar never lands on them.
        let room = !portrait || y < rect.bottom() - 380.0 * unit;
        if room && let Some(next) = lyrics.lines.get(active + 1) {
            line(&next.text, 34.0, palette.text.gamma_multiply(0.45), true, &mut y);
        }
    }

    // A thick progress bar and the times under the cover row.
    // Wide: under the cover row. Tall: under the words, kept clear of the
    // controls and hints at the bottom.
    let bar_top = if portrait {
        (y + 40.0 * unit).min(rect.bottom() - 300.0 * unit)
    } else {
        cover.bottom() + 56.0 * unit
    };
    let bar = Rect::from_min_max(pos2(rect.left() + margin, bar_top), pos2(rect.right() - margin, bar_top + 10.0 * unit));
    // A click or drag along the bar seeks; the target is taller than the bar
    // so it is easy to hit from the couch.
    let seek = ui.interact(bar.expand2(vec2(0.0, 18.0 * unit)), ui.scope_id().with("tv-seek"), Sense::click_and_drag());
    let dragged_to = seek
        .interact_pointer_pos()
        .filter(|_| (seek.dragged() || seek.drag_stopped() || seek.clicked()) && now.duration_ms > 0)
        .map(|pointer| ((pointer.x - bar.left()) / bar.width()).clamp(0.0, 1.0));
    if let Some(to) = dragged_to
        && (seek.drag_stopped() || seek.clicked())
    {
        app.actions.push(Action::Seek((to * now.duration_ms as f32) as u32));
    }
    if seek.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fraction = dragged_to.unwrap_or(if now.duration_ms > 0 { now.position_ms as f32 / now.duration_ms as f32 } else { 0.0 });
    painter.rect_filled(bar, 5.0 * unit, Color32::from_white_alpha(40));
    painter.rect_filled(
        Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * fraction.clamp(0.0, 1.0), bar.bottom())),
        5.0 * unit,
        palette.accent,
    );
    super::sprite::paint(ui, app.settings.progress_sprite, bar, fraction, now.playing);
    for (text, x, align) in [
        (crate::util::format_duration_ms(now.position_ms), bar.left(), Align2::LEFT_TOP),
        (crate::util::format_duration_ms(now.duration_ms), bar.right(), Align2::RIGHT_TOP),
    ] {
        painter.text(pos2(x, bar.bottom() + 12.0 * unit), align, text, theme::regular(26.0 * unit), palette.secondary);
    }

    // Big round controls, centred under the bar, hidden until the pointer
    // comes near them, then popping up together.
    let size = 96.0 * unit;
    let centre = pos2(rect.center().x, bar.bottom() + 40.0 * unit + size / 2.0);
    let zone = Rect::from_center_size(centre, vec2(size * 5.0, size * 2.2));
    // Paused, they stay up, so a touch screen or remote can always reach play.
    let near = !now.playing || ui.input(|input| input.pointer.hover_pos()).is_some_and(|pointer| zone.contains(pointer));
    let shown = ui.ctx().animate_bool_with_time(ui.scope_id().with("tv-controls"), near, 0.18);
    let controls = [
        (Icon::SkipBackFilled, Action::Previous, -1.6),
        (if now.playing { Icon::PauseFilled } else { Icon::PlayFilled }, Action::TogglePlay, 0.0),
        (Icon::SkipForwardFilled, Action::Next, 1.6),
    ];
    for (icon, action, offset) in controls {
        if shown <= 0.0 {
            break;
        }
        let main = offset == 0.0;
        let pop = 0.8 + 0.2 * shown;
        let rise = vec2(0.0, (1.0 - shown) * 16.0 * unit);
        let button = Rect::from_center_size(
            centre + vec2(offset * size, 0.0) + rise,
            vec2(size, size) * if main { 1.0 } else { 0.78 } * pop,
        );
        let response = ui.interact(button, ui.scope_id().with(("tv-control", offset.to_bits())), Sense::click());
        let fill = if main { palette.accent } else { Color32::from_white_alpha(if response.hovered() { 60 } else { 30 }) };
        painter.circle_filled(button.center(), button.width() / 2.0, fill.gamma_multiply(shown));
        let colour = if main { palette.on_accent } else { palette.text };
        theme::paint_icon(ui, icon, button, button.width() * 0.42, colour.gamma_multiply(shown));
        if response.clicked() {
            app.actions.push(action);
        }
    }

    hints(app, ui, rect, unit);
    // The clock and the bar move; a paused song still ticks the clock.
    theme::repaint_after(ui.ctx(), std::time::Duration::from_millis(if now.playing { 250 } else { 1000 }));
}

/// Key hints along the bottom, and the pointer, hidden once it rests.
fn hints(app: &App, ui: &egui::Ui, rect: Rect, unit: f32) {
    let resting = ui.input(|input| f64::from(input.pointer.time_since_last_movement())) > IDLE_SECONDS;
    if resting {
        ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        return;
    }
    ui.painter().text(
        pos2(rect.center().x, rect.bottom() - 36.0 * unit),
        Align2::CENTER_BOTTOM,
        "\u{2190} \u{2192} skip    Space play/pause    \u{2191} \u{2193} volume    Esc exit",
        theme::regular(24.0 * unit),
        app.palette.text.gamma_multiply(0.55),
    );
    theme::repaint_after(ui.ctx(), std::time::Duration::from_millis(500));
}
