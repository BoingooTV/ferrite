//! The window's shape, read every frame, so each screen lays itself out for
//! a tall portrait monitor (such as 1080x1920) as well as a wide one, and
//! follows a resize or a move to another monitor at once.

use egui::{Context, Vec2, vec2};

/// Taller than this many times its width, a window is laid out as portrait.
const PORTRAIT_RATIO: f32 = 1.15;

/// Whether a window of `size` is portrait: tall and narrow.
pub fn is_portrait(size: Vec2) -> bool {
    size.y > size.x * PORTRAIT_RATIO
}

/// Whether the window is portrait this frame.
pub fn portrait(ctx: &Context) -> bool {
    is_portrait(ctx.content_rect().size())
}

/// The scale of screens drawn to fill the window, such as TV mode: 1 at
/// 1080 points on the window's short side, so a 1080x1920 portrait window
/// and a 1920x1080 one get the same size of type.
pub fn unit(size: Vec2) -> f32 {
    (size.x.min(size.y) / 1080.0).clamp(0.6, 2.0)
}

/// A side panel's place: docked right in a wide window, and along the
/// bottom, under the page, in a portrait one, where a right column would
/// leave the page too narrow.
pub struct Dock {
    pub panel: egui::Panel,
    /// The panel is along the bottom; its size is a height, not the width
    /// kept in the settings.
    pub bottom: bool,
}

/// Docks the panel `id` for the window's shape. `width` and `range` are its
/// width beside the page; along the bottom it takes a share of the height,
/// split between the `open` panels docked there.
pub fn dock(
    ctx: &Context,
    id: &str,
    width: f32,
    range: std::ops::RangeInclusive<f32>,
    open: usize,
) -> Dock {
    if portrait(ctx) {
        let height = ctx.content_rect().height();
        let (min, max) = bottom_range(height, open);
        Dock {
            panel: egui::Panel::bottom(format!("{id}-bottom"))
                .default_size((height * 0.4 / open.max(1) as f32).clamp(min, max))
                .size_range(min..=max),
            bottom: true,
        }
    } else {
        Dock {
            panel: egui::Panel::right(id.to_owned())
                .default_size(width)
                .size_range(range),
            bottom: false,
        }
    }
}

/// The heights a bottom-docked panel may take in a window `height` tall,
/// with `open` panels sharing the bottom.
fn bottom_range(height: f32, open: usize) -> (f32, f32) {
    let open = open.max(1) as f32;
    let min = 140.0_f32.min(height * 0.3 / open);
    (min, (height * 0.65 / open).max(min))
}

/// How many side panels are open, and so share the bottom in portrait.
pub fn open_panels(app: &crate::app::App) -> usize {
    [app.show_queue_panel, app.show_lyrics_panel, app.show_friends_panel]
        .into_iter()
        .filter(|open| *open)
        .count()
}

/// Shrinks the window to fit its monitor when it is bigger, as after a move
/// from a big monitor to a small one, or a first start on a portrait one.
/// A window that fits is left alone, and so is a maximised or full-screen
/// one, which the system already sizes.
pub fn fit_to_monitor(ctx: &Context) {
    let (monitor, inner, whole) = ctx.input(|input| {
        let viewport = input.viewport();
        (
            viewport.monitor_size,
            viewport.inner_rect,
            viewport.fullscreen.unwrap_or(false) || viewport.maximized.unwrap_or(false),
        )
    });
    if whole {
        return;
    }
    if let (Some(monitor), Some(inner)) = (monitor, inner)
        && let Some(size) = fitted(inner.size(), monitor)
    {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    }
}

/// Leaves a full screen that nothing in the app asked for: `asked` is
/// whether TV mode or fullscreen lyrics is on. On Windows only those make
/// the frameless window full screen. eframe remembers that the window was
/// full screen, but not why, so after the app closed in TV mode it would
/// come back full screen, without its caption buttons and with nothing to
/// leave it by.
pub fn leave_stray_fullscreen(ctx: &Context, asked: bool) {
    let fullscreen = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
    if stray_fullscreen(cfg!(windows), fullscreen, asked) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    }
}

/// Whether a window that is `fullscreen` is so with nothing having `asked`
/// for it, where the platform makes it so only on request (`windows`).
const fn stray_fullscreen(windows: bool, fullscreen: bool, asked: bool) -> bool {
    windows && fullscreen && !asked
}

/// Room kept for the taskbar and the title bar when fitting a window.
const MONITOR_MARGIN: Vec2 = vec2(0.0, 64.0);

/// The size a window of `size` should take to fit `monitor`, if it does not.
fn fitted(size: Vec2, monitor: Vec2) -> Option<Vec2> {
    let room = (monitor - MONITOR_MARGIN).max(vec2(320.0, 240.0));
    (size.x > room.x + 1.0 || size.y > room.y + 1.0).then(|| size.min(room))
}

/// The narrowest minimum width the window may ask for on this monitor, so a
/// portrait monitor narrower than the panels' minimum still holds it.
pub fn cap_to_monitor(ctx: &Context, width: f32) -> f32 {
    match ctx.input(|input| input.viewport().monitor_size) {
        Some(monitor) => width.min(monitor.x).max(320.0),
        None => width,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_full_screen_nothing_asked_for_is_left() {
        assert!(stray_fullscreen(true, true, false), "restored after closing in TV mode");
        assert!(!stray_fullscreen(true, true, true), "TV mode or fullscreen lyrics");
        assert!(!stray_fullscreen(true, false, false), "an ordinary window");
        assert!(!stray_fullscreen(false, true, false), "macOS's own full screen");
    }

    #[test]
    fn a_tall_window_is_portrait_and_a_wide_or_square_one_is_not() {
        assert!(is_portrait(vec2(1080.0, 1920.0)));
        // 125% scaling of the same monitor, in points
        assert!(is_portrait(vec2(864.0, 1536.0)));
        assert!(!is_portrait(vec2(1920.0, 1080.0)));
        assert!(!is_portrait(vec2(1000.0, 1100.0)));
    }

    #[test]
    fn portrait_and_landscape_monitors_of_one_size_get_one_scale() {
        assert_eq!(unit(vec2(1080.0, 1920.0)), unit(vec2(1920.0, 1080.0)));
        assert_eq!(unit(vec2(1920.0, 1080.0)), 1.0);
        assert_eq!(unit(vec2(3840.0, 2160.0)), 2.0);
        assert_eq!(unit(vec2(400.0, 300.0)), 0.6);
    }

    #[test]
    fn a_window_too_big_for_its_monitor_shrinks_and_one_that_fits_stays() {
        let portrait = vec2(1080.0, 1920.0);
        assert_eq!(
            fitted(vec2(1240.0, 800.0), portrait),
            Some(vec2(1080.0, 800.0))
        );
        assert_eq!(fitted(vec2(1000.0, 1700.0), portrait), None);
        assert_eq!(
            fitted(vec2(1000.0, 1900.0), portrait),
            Some(vec2(1000.0, 1856.0))
        );
    }

    #[test]
    fn a_bottom_panel_takes_a_share_of_the_height() {
        let (min, max) = bottom_range(1800.0, 1);
        assert_eq!(min, 140.0);
        assert_eq!(max, 1170.0);
        // Two open panels split it.
        assert_eq!(bottom_range(1800.0, 2).1, 585.0);
        let (min, max) = bottom_range(300.0, 1);
        assert!(min <= max);
    }
}
