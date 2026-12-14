//! Whether the desktop asks for less motion: Windows' "Animation effects",
//! macOS's "Reduce motion" and GNOME's "Animations". When it does, the
//! interface shows where each animation ends at once: egui's own easing and
//! scrolling to a place, the reveal of a new theme, the fades that follow
//! the song, the lyrics, and rows making room for a drag.

use std::time::{Duration, Instant};

/// How long an answer is trusted before the system is asked again.
const RECHECK: Duration = Duration::from_secs(1);

/// egui's easing time for hover, expansion and similar state changes.
pub const ANIMATION_TIME: f32 = 0.12;

/// The system's preference, asked at most once a second.
#[derive(Default)]
pub struct Motion {
    reduced: bool,
    checked: Option<Instant>,
    /// What the Linux desktop portal said at the last check.
    desktop: Option<bool>,
}

impl Motion {
    /// Whether less motion is asked for, as of the last check.
    pub fn reduced(&self) -> bool {
        self.reduced
    }

    /// Asks the system again when the last answer is a second old, and
    /// answers whether the preference changed. `desktop_animations` is what
    /// the Linux desktop portal last said about animations, if anything.
    /// The portal wakes the app when that changes, and nothing asks again
    /// a second later, so a new answer from it applies at once.
    pub fn refresh(&mut self, now: Instant, desktop_animations: Option<bool>) -> bool {
        if desktop_animations == self.desktop
            && self
                .checked
                .is_some_and(|checked| now.duration_since(checked) < RECHECK)
        {
            return false;
        }
        self.checked = Some(now);
        self.desktop = desktop_animations;
        self.set(system_reduced(desktop_animations))
    }

    /// Takes `reduced` as the preference, and answers whether it changed.
    pub fn set(&mut self, reduced: bool) -> bool {
        let changed = self.reduced != reduced;
        self.reduced = reduced;
        changed
    }
}

/// Sets egui's easing and scrolling for `reduced`, none when less motion is
/// asked for, and keeps it for the views' own animations to read.
pub fn apply(ctx: &egui::Context, reduced: bool) {
    let time = if reduced { 0.0 } else { ANIMATION_TIME };
    let scroll = if reduced {
        egui::style::ScrollAnimation::none()
    } else {
        egui::style::ScrollAnimation::default()
    };
    ctx.all_styles_mut(|style| {
        style.animation_time = time;
        style.scroll_animation = scroll;
    });
    ctx.data_mut(|data| data.insert_temp(reduced_id(), reduced));
}

fn reduced_id() -> egui::Id {
    egui::Id::unique("spotifast-reduced-motion")
}

/// Whether less motion is asked for, as last applied to `ctx`.
pub fn reduced(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp(reduced_id()))
        .unwrap_or(false)
}

/// How long an animation of `seconds` takes: none when less motion is asked
/// for, so it shows where it ends at once.
pub fn seconds(ctx: &egui::Context, seconds: f32) -> f32 {
    if reduced(ctx) { 0.0 } else { seconds }
}

/// A scroll to a place over `seconds`, or at once when less motion is asked
/// for.
pub fn scroll(ctx: &egui::Context, seconds: f32) -> egui::style::ScrollAnimation {
    if reduced(ctx) {
        egui::style::ScrollAnimation::none()
    } else {
        egui::style::ScrollAnimation::duration(seconds)
    }
}

/// Whether the views' own easing runs: not with less motion, and not in
/// tests, whose frames carry no clock and would stop every animation at
/// its start.
fn eases(ctx: &egui::Context) -> bool {
    !cfg!(test) && !reduced(ctx)
}

/// `t` in 0..=1 starting fast and settling, as a lift or a slide wants.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// How far a state change toward `on` has come, 0..=1, easing over
/// `seconds` and asking for frames until it settles. With less motion it
/// is where it ends at once.
pub fn toward(ctx: &egui::Context, id: egui::Id, on: bool, seconds: f32) -> f32 {
    if !eases(ctx) {
        return if on { 1.0 } else { 0.0 };
    }
    ease_out(ctx.animate_bool_with_time(id, on, seconds))
}

/// How far an entrance of `seconds` has come since `key` last changed under
/// `id`, eased, 0..=1. A new page, a new song: whatever `key` stands for
/// arrives over `seconds`, and the frames it needs are asked for.
pub fn entrance(ctx: &egui::Context, id: egui::Id, key: u64, seconds: f32) -> f32 {
    if !eases(ctx) {
        return 1.0;
    }
    let now = ctx.input(|input| input.time);
    let start = ctx.data_mut(|data| {
        let seen = data.get_temp_mut_or(id, (key, now));
        if seen.0 != key {
            *seen = (key, now);
        }
        seen.1
    });
    let t = progress(now - start, seconds);
    if t < 1.0 {
        ctx.request_repaint();
    }
    ease_out(t)
}

/// How far `elapsed` seconds go into a span of `seconds`, 0..=1.
fn progress(elapsed: f64, seconds: f32) -> f32 {
    if seconds <= 0.0 {
        return 1.0;
    }
    (elapsed as f32 / seconds).clamp(0.0, 1.0)
}

/// How long a click's ripple runs.
const RIPPLE: f32 = 0.45;

/// A ring that spreads from `centre` to `reach` and fades after `response`
/// is clicked, in `colour`.
pub fn ripple(ui: &egui::Ui, response: &egui::Response, centre: egui::Pos2, reach: f32, colour: egui::Color32) {
    if !eases(ui.ctx()) {
        return;
    }
    let id = response.id.with("ripple");
    let now = ui.input(|input| input.time);
    if response.clicked() {
        ui.ctx().data_mut(|data| data.insert_temp(id, now));
    }
    let Some(start) = ui.ctx().data(|data| data.get_temp::<f64>(id)) else {
        return;
    };
    let t = progress(now - start, RIPPLE);
    if t >= 1.0 {
        ui.ctx().data_mut(|data| data.remove::<f64>(id));
        return;
    }
    let (radius, alpha) = ripple_at(t, reach);
    let painter = ui.painter();
    painter.circle_filled(centre, radius, colour.gamma_multiply(alpha * 0.18));
    painter.circle_stroke(centre, radius, egui::Stroke::new(1.5, colour.gamma_multiply(alpha * 0.6)));
    ui.ctx().request_repaint();
}

/// The ripple's radius and strength `t` of the way through: it spreads
/// from a third of `reach` and fades as it goes.
fn ripple_at(t: f32, reach: f32) -> (f32, f32) {
    let spread = ease_out(t);
    (reach * (0.35 + 0.65 * spread), (1.0 - t).powi(2))
}

#[cfg(windows)]
fn system_reduced(_desktop_animations: Option<bool>) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut enabled: windows_sys::core::BOOL = 1;
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut windows_sys::core::BOOL).cast(),
            0,
        )
    };
    read != 0 && enabled == 0
}

#[cfg(target_os = "macos")]
fn system_reduced(_desktop_animations: Option<bool>) -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_reduced(desktop_animations: Option<bool>) -> bool {
    desktop_animations == Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_is_asked_at_most_once_a_second() {
        let mut motion = Motion::default();
        let start = Instant::now();
        motion.refresh(start, None);
        motion.set(true);
        assert!(!motion.refresh(start + Duration::from_millis(500), None));
        assert!(motion.reduced(), "a fresh answer is kept");
    }

    #[test]
    fn easing_starts_fast_and_settles_at_the_ends() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert!(ease_out(0.5) > 0.8, "most of the way by half time");
        assert_eq!(ease_out(2.0), 1.0, "past the end stays there");
    }

    #[test]
    fn a_ripple_spreads_and_fades() {
        let (start, strong) = ripple_at(0.0, 30.0);
        let (end, faint) = ripple_at(0.99, 30.0);
        assert!(start < end && end <= 30.0);
        assert!(strong > 0.99 && faint < 0.01);
        assert_eq!(progress(0.2, 0.0), 1.0, "a span of nothing is done");
        assert_eq!(progress(0.1, 0.2), 0.5);
    }

    #[test]
    fn tests_and_less_motion_show_where_animations_end() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("x");
        assert_eq!(toward(&ctx, id, true, 0.2), 1.0);
        assert_eq!(toward(&ctx, id, false, 0.2), 0.0);
        assert_eq!(entrance(&ctx, id, 7, 0.3), 1.0);
    }

    #[test]
    fn a_change_is_reported_once() {
        let mut motion = Motion::default();
        assert!(motion.set(true));
        assert!(!motion.set(true));
        assert!(motion.set(false));
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn linux_follows_the_desktops_animations_setting() {
        assert!(system_reduced(Some(false)));
        assert!(!system_reduced(Some(true)));
        assert!(!system_reduced(None));
    }

    /// The portal wakes the app once when its switch changes; that answer
    /// applies then, even within a second of the last check.
    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn a_portal_change_applies_within_the_second() {
        let mut motion = Motion::default();
        let start = Instant::now();
        assert!(!motion.refresh(start, Some(true)));
        assert!(motion.refresh(start + Duration::from_millis(100), Some(false)));
        assert!(motion.reduced());
        assert!(
            !motion.refresh(start + Duration::from_millis(200), Some(false)),
            "an unchanged answer waits out the second"
        );
        assert!(motion.refresh(start + Duration::from_millis(300), Some(true)));
        assert!(!motion.reduced());
    }

    #[test]
    fn reduced_motion_turns_egui_easing_off() {
        let ctx = egui::Context::default();
        apply(&ctx, true);
        assert_eq!(ctx.global_style().animation_time, 0.0);
        assert_eq!(
            ctx.global_style().scroll_animation,
            egui::style::ScrollAnimation::none()
        );
        apply(&ctx, false);
        assert_eq!(ctx.global_style().animation_time, ANIMATION_TIME);
        assert_eq!(
            ctx.global_style().scroll_animation,
            egui::style::ScrollAnimation::default()
        );
    }

    /// The views' own animations read the same preference: none with less
    /// motion, their own length otherwise.
    #[test]
    fn the_views_own_animations_follow_the_preference() {
        let ctx = egui::Context::default();
        assert_eq!(seconds(&ctx, 0.3), 0.3, "motion until told otherwise");
        apply(&ctx, true);
        assert_eq!(seconds(&ctx, 0.3), 0.0);
        assert_eq!(scroll(&ctx, 0.45), egui::style::ScrollAnimation::none());
        apply(&ctx, false);
        assert_eq!(seconds(&ctx, 0.3), 0.3);
        assert_eq!(
            scroll(&ctx, 0.45),
            egui::style::ScrollAnimation::duration(0.45)
        );
    }
}
