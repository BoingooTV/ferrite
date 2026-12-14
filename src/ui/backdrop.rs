//! Ferrite's animated background: the blurred art drifts slowly, and
//! soft glows in the art's colours swell with the music.

use egui::{Color32, Pos2, Rect, pos2, vec2};

use crate::app::App;

/// How loud the music is now and how strongly a beat is landing, each 0..=1.
#[derive(Clone, Copy, Default)]
pub struct Pulse {
    pub level: f32,
    pub beat: f32,
}

#[derive(Clone, Copy, Default)]
struct Envelope {
    fast: f32,
    slow: f32,
}

impl Envelope {
    /// Follows `rms`: `fast` jumps up with each hit and falls quickly, `slow`
    /// tracks the song's loudness, and a beat is fast rising above slow.
    fn step(&mut self, rms: f32) -> Pulse {
        let attack = if rms > self.fast { 0.6 } else { 0.12 };
        self.fast += (rms - self.fast) * attack;
        self.slow += (rms - self.slow) * 0.02;
        let beat = ((self.fast - self.slow * 1.15) / (self.slow + 0.02)).clamp(0.0, 1.0);
        Pulse {
            level: (self.slow * 4.0).clamp(0.0, 1.0),
            beat,
        }
    }
}

/// The music's pulse this frame. With no audio to hear (another device, or
/// a player that does not share its sound), a slow breath stands in.
pub fn pulse(app: &App, ctx: &egui::Context, time: f64) -> Pulse {
    let now = app.now_playing();
    if !now.as_ref().is_some_and(|now| now.playing) {
        return Pulse::default();
    }
    if !app.visualizer_sounding(now.as_ref()) {
        let breath = (0.5 + 0.5 * (time * std::f64::consts::TAU / 4.0).sin()) as f32;
        return Pulse { level: 0.4, beat: breath * 0.25 };
    }
    let samples = app.winamp.tap.window(1024, app.visualizer_lag());
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt();
    let id = egui::Id::unique("spotify-rust-backdrop-envelope");
    ctx.data_mut(|data| data.get_temp_mut_or_default::<Envelope>(id).step(rms))
}

/// `uv` zoomed in a little and wandering, so the art drifts behind the app.
pub fn drift(uv: Rect, time: f64) -> Rect {
    let zoom = 1.12 + 0.03 * (time / 17.0).sin() as f32;
    let size = uv.size() / zoom;
    let room = (uv.size() - size) * 0.5;
    let wander = vec2((time / 23.0).sin() as f32, (time / 31.0).cos() as f32);
    Rect::from_center_size(uv.center() + room * wander, size)
}

/// Paints soft glows in `colours` over `rect`, swelling with `pulse`.
pub fn glows(painter: &egui::Painter, rect: Rect, colours: &[Color32], time: f64, pulse: Pulse) {
    let reach = rect.size().max_elem();
    for (index, colour) in colours.iter().take(3).enumerate() {
        let phase = index as f64 * 2.1;
        let centre = pos2(
            rect.left() + rect.width() * (0.5 + 0.38 * (time / (19.0 + phase * 3.0) + phase).sin() as f32),
            rect.top() + rect.height() * (0.5 + 0.34 * (time / (27.0 + phase * 2.0) + phase).cos() as f32),
        );
        let radius = reach * (0.32 + 0.06 * pulse.level + 0.08 * pulse.beat);
        let alpha = 0.10 + 0.08 * pulse.level + 0.22 * pulse.beat;
        painter.add(glow(centre, radius, colour.gamma_multiply(alpha)));
    }
}

/// How many motes float over the backdrop.
const MOTES: usize = 36;

/// Paints motes of light rising slowly through `rect`, swaying as they go,
/// twinkling, and brightening on a beat.
pub fn motes(painter: &egui::Painter, rect: Rect, colour: Color32, time: f64, pulse: Pulse) {
    let scale = rect.size().min_elem() / 1080.0;
    for index in 0..MOTES {
        let (centre, size, glow_alpha) = mote(index, rect, time);
        let alpha = glow_alpha * (0.35 + 0.65 * pulse.level.max(0.3)) + 0.35 * pulse.beat;
        let radius = (size * (1.0 + 0.4 * pulse.beat)) * scale.max(0.6);
        painter.add(glow(centre, radius * 4.0, colour.gamma_multiply(alpha * 0.25)));
        painter.circle_filled(centre, radius, Color32::WHITE.gamma_multiply(alpha * 0.55));
    }
}

/// Where mote `index` is at `time` in `rect`, its size and how bright it
/// twinkles. Each has its own speed, lane and phase, from its index alone,
/// and rises from the bottom edge to the top before starting again.
fn mote(index: usize, rect: Rect, time: f64) -> (Pos2, f32, f32) {
    let seed = index as f64 * 12.9898;
    let unit = |salt: f64| ((seed + salt).sin() * 43_758.545).fract().abs();
    let speed = 0.012 + 0.02 * unit(1.0);
    let rise = (unit(2.0) + time * speed).fract() as f32;
    let lane = unit(3.0) as f32;
    let sway = 0.03 * (time * (0.2 + 0.3 * unit(4.0)) + seed).sin() as f32;
    let centre = pos2(
        rect.left() + rect.width() * (lane + sway).rem_euclid(1.0),
        rect.bottom() - rect.height() * rise,
    );
    // Fades in from the bottom and out at the top, so none pops.
    let edges = (rise * 6.0).min((1.0 - rise) * 6.0).min(1.0);
    let twinkle = 0.6 + 0.4 * (time * (0.8 + unit(5.0)) + seed * 3.0).sin() as f32;
    let size = 1.2 + 2.6 * unit(6.0) as f32;
    (centre, size, edges * twinkle)
}

/// A disc fading from `colour` at its centre to clear at `radius`.
fn glow(centre: Pos2, radius: f32, colour: Color32) -> egui::Mesh {
    const SEGMENTS: u32 = 48;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(centre, colour);
    for step in 0..=SEGMENTS {
        let angle = step as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(centre + radius * vec2(angle.cos(), angle.sin()), Color32::TRANSPARENT);
    }
    for step in 1..=SEGMENTS {
        mesh.add_triangle(0, step, step + 1);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hit_after_quiet_reads_as_a_beat_and_fades() {
        let mut envelope = Envelope::default();
        for _ in 0..200 {
            envelope.step(0.05);
        }
        assert!(envelope.step(0.05).beat < 0.05, "steady music is no beat");
        assert!(envelope.step(0.4).beat > 0.5, "a hit is");
        let mut after = 1.0;
        for _ in 0..30 {
            after = envelope.step(0.05).beat;
        }
        assert!(after < 0.1, "and it fades: {after}");
    }

    #[test]
    fn motes_stay_in_view_and_move() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1080.0, 1920.0));
        for index in 0..MOTES {
            let (start, size, alpha) = mote(index, rect, 10.0);
            let (later, _, _) = mote(index, rect, 12.0);
            assert!(rect.expand(1.0).contains(start), "{start:?}");
            assert!((0.0..=1.0).contains(&alpha) && size > 0.0);
            assert_ne!(start, later, "mote {index} moves");
        }
    }

    #[test]
    fn drift_stays_inside_the_art() {
        let uv = Rect::from_min_max(pos2(0.0, 0.1), pos2(1.0, 0.9));
        for second in 0..600 {
            let drifted = drift(uv, f64::from(second) * 0.7);
            assert!(uv.contains_rect(drifted.shrink(1e-4)), "{drifted:?}");
        }
    }
}
