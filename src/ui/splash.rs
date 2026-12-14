//! Ferrite's launch animation: the logo pops in over a dark field with a
//! green ring, the name fades up, and the lot fades into the app. A click or
//! any key skips it; reduced motion skips it altogether.

use egui::{Align2, Color32, Id, Order, Rect, Sense, pos2, vec2};

const LOGO: &[u8] = include_bytes!("../../assets/ferrite/logo.png");
/// When the logo has landed, the name is in, and the fade-out ends, in seconds.
const LANDED: f32 = 0.7;
const NAMED: f32 = 1.3;
const GONE: f32 = 2.3;

#[derive(Clone, Copy, Default)]
struct State {
    /// The time the animation began, or that it is over.
    start: Option<f64>,
    done: bool,
}

pub fn show(ctx: &egui::Context) {
    // Interface tests click from the first frame; the splash would take those clicks.
    if cfg!(test) {
        return;
    }
    let id = Id::unique("spotify-rust-splash");
    let mut state = ctx.data(|data| data.get_temp::<State>(id)).unwrap_or_default();
    if state.done {
        return;
    }
    let now = ctx.input(|input| input.time);
    let start = *state.start.get_or_insert(now);
    let t = (now - start) as f32;
    let skipped = ctx.input(|input| {
        input.pointer.any_pressed() || input.events.iter().any(|event| matches!(event, egui::Event::Key { pressed: true, .. }))
    });
    if t >= GONE || skipped || crate::motion::reduced(ctx) {
        state.done = true;
        ctx.data_mut(|data| data.insert_temp(id, state));
        ctx.request_repaint();
        return;
    }
    ctx.data_mut(|data| data.insert_temp(id, state));

    let screen = ctx.content_rect();
    let fade = 1.0 - smooth((t - (GONE - 0.6)) / 0.6);
    egui::Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            // Take the clicks so nothing beneath reacts while it shows.
            ui.allocate_rect(Rect::from_min_size(screen.min, screen.size()), Sense::click());
            let painter = ui.painter();
            painter.rect_filled(screen, 0.0, Color32::from_rgb(8, 14, 11).gamma_multiply(fade));

            let centre = screen.center() - vec2(0.0, 30.0);
            let pop = back_out((t / LANDED).clamp(0.0, 1.0));
            let side = 168.0 * pop;
            // A green ring spreads out from behind the logo as it lands.
            let ring = smooth((t - 0.3) / 1.2);
            if ring > 0.0 && ring < 1.0 {
                painter.circle_stroke(
                    centre,
                    90.0 + 260.0 * ring,
                    egui::Stroke::new(3.0, Color32::from_rgb(30, 215, 96).gamma_multiply((1.0 - ring) * fade)),
                );
            }
            if let Some(texture) = texture(ctx) {
                painter.image(
                    texture,
                    Rect::from_center_size(centre, vec2(side, side)),
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE.gamma_multiply(smooth(t / 0.3) * fade),
                );
            }
            let named = smooth((t - LANDED) / (NAMED - LANDED));
            painter.text(
                centre + vec2(0.0, 112.0 + 12.0 * (1.0 - named)),
                Align2::CENTER_TOP,
                "Ferrite",
                crate::theme::bold(34.0),
                Color32::from_rgb(230, 240, 233).gamma_multiply(named * fade),
            );
        });
    ctx.request_repaint();
}

/// The logo, uploaded once.
fn texture(ctx: &egui::Context) -> Option<egui::TextureId> {
    let id = Id::unique("spotify-rust-splash-texture");
    if let Some(handle) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id)) {
        return Some(handle.id());
    }
    let image = image::load_from_memory(LOGO).ok()?.into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let handle = ctx.load_texture(
        "spotify-rust-logo",
        egui::ColorImage::from_rgba_unmultiplied(size, &image),
        egui::TextureOptions::LINEAR,
    );
    let texture = handle.id();
    ctx.data_mut(|data| data.insert_temp(id, handle));
    Some(texture)
}

/// Eases 0..=1 in and out.
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Overshoots a little before settling at 1, so the logo pops.
fn back_out(x: f32) -> f32 {
    const C: f32 = 1.70158;
    let x = x - 1.0;
    1.0 + (C + 1.0) * x * x * x + C * x * x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curves_start_at_zero_and_land_on_one() {
        assert_eq!(smooth(-1.0), 0.0);
        assert_eq!(smooth(2.0), 1.0);
        assert!(back_out(0.0).abs() < 1e-6);
        assert!((back_out(1.0) - 1.0).abs() < 1e-6);
        assert!((0..100).any(|i| back_out(i as f32 / 100.0) > 1.0), "it overshoots");
    }

    #[test]
    fn the_logo_decodes() {
        assert!(image::load_from_memory(LOGO).is_ok());
    }
}
