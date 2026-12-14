//! Ferrite practice mode: playback speed without a change of key.
//!
//! WSOLA (waveform-similarity overlap-add): the output is built from Hann
//! windowed pieces of the input laid half a window apart. The input is read
//! at `speed` times that hop, and each piece is nudged, within a small
//! search range, to where it best continues the piece before it, so the
//! waves line up and nothing warbles.
//!
//! It runs on librespot's player thread, not a realtime one, so it may
//! allocate. A slower song makes more samples than it was given; the sink's
//! queue then fills sooner and holds the decoder back, which keeps the song
//! and the clock in step.

/// Window length in frames, about 46 ms at 44.1 kHz.
const WINDOW: usize = 2048;
const HOP: usize = WINDOW / 2;
/// How far a piece may move to line up with the last, in frames.
const SEARCH: usize = 192;
/// Frames compared when lining up, every second one.
const COMPARE: usize = 512;

pub struct Stretch {
    channels: usize,
    window: Vec<f64>,
    /// Input frames not yet passed, interleaved.
    input: Vec<f64>,
    /// Where the next piece is meant to start, in input frames.
    read: f64,
    /// Where the last piece started, in input frames; `None` before the first.
    last: Option<usize>,
    /// The second half of the last windowed piece, waiting for the next.
    tail: Vec<f64>,
}

impl Stretch {
    pub fn new(channels: usize) -> Self {
        let window = (0..WINDOW)
            .map(|i| (std::f64::consts::PI * i as f64 / WINDOW as f64).sin().powi(2))
            .collect();
        Self { channels: channels.max(1), window, input: Vec::new(), read: 0.0, last: None, tail: vec![0.0; HOP * channels.max(1)] }
    }

    /// Drops everything held, after a seek or a new song.
    pub fn reset(&mut self) {
        self.input.clear();
        self.read = 0.0;
        self.last = None;
        self.tail.fill(0.0);
    }

    /// Whether anything is held from before.
    pub fn is_idle(&self) -> bool {
        self.input.is_empty() && self.last.is_none()
    }

    fn frames(&self) -> usize {
        self.input.len() / self.channels
    }

    fn mono(&self, frame: usize) -> f64 {
        let at = frame * self.channels;
        self.input[at..at + self.channels].iter().sum::<f64>()
    }

    /// Where near `wanted` a piece best continues the one at `last`.
    fn line_up(&self, wanted: usize, last: usize) -> usize {
        let natural = last + HOP;
        let from = wanted.saturating_sub(SEARCH);
        let to = wanted + SEARCH;
        let mut best = (f64::MIN, wanted);
        for start in from..=to {
            let mut sum = 0.0;
            let mut energy = 1e-9;
            for i in (0..COMPARE).step_by(2) {
                let candidate = self.mono(start + i);
                sum += self.mono(natural + i) * candidate;
                energy += candidate * candidate;
            }
            let score = sum / energy.sqrt();
            if score > best.0 {
                best = (score, start);
            }
        }
        best.1
    }

    /// Feeds `samples` (interleaved) and returns what is ready at `speed`.
    pub fn process(&mut self, samples: &[f64], speed: f64) -> Vec<f64> {
        let channels = self.channels;
        let speed = speed.clamp(0.25, 4.0);
        self.input.extend_from_slice(samples);
        let mut out = Vec::with_capacity((samples.len() as f64 / speed) as usize + HOP * channels);
        loop {
            let wanted = self.read.round() as usize;
            let start = match self.last {
                None => wanted,
                Some(last) => {
                    let need = (wanted + SEARCH + WINDOW).max(last + HOP + COMPARE);
                    if self.frames() < need {
                        break;
                    }
                    self.line_up(wanted, last)
                }
            };
            if self.frames() < start + WINDOW {
                break;
            }
            for i in 0..HOP {
                let weight = self.window[i];
                for c in 0..channels {
                    out.push(self.tail[i * channels + c] + self.input[(start + i) * channels + c] * weight);
                }
            }
            for i in 0..HOP {
                let weight = self.window[HOP + i];
                for c in 0..channels {
                    self.tail[i * channels + c] = self.input[(start + HOP + i) * channels + c] * weight;
                }
            }
            self.last = Some(start);
            self.read += HOP as f64 * speed;
            // Let go of input no later piece can reach.
            let keep_from = (self.read as usize).saturating_sub(SEARCH).min(start);
            if keep_from > 4 * WINDOW {
                self.input.drain(..keep_from * channels);
                self.read -= keep_from as f64;
                self.last = Some(start - keep_from);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64, frames: usize) -> Vec<f64> {
        (0..frames)
            .flat_map(|i| {
                let sample = 0.3 * (std::f64::consts::TAU * hz * i as f64 / 44_100.0).sin();
                [sample, sample]
            })
            .collect()
    }

    fn crossings(samples: &[f64]) -> usize {
        let left: Vec<f64> = samples.iter().step_by(2).copied().collect();
        left.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
    }

    #[test]
    fn half_speed_doubles_the_length_and_keeps_the_note() {
        let mut stretch = Stretch::new(2);
        let input = tone(440.0, 44_100 * 2);
        let mut out = Vec::new();
        for piece in input.chunks(4096) {
            out.extend(stretch.process(piece, 0.5));
        }
        let ratio = out.len() as f64 / input.len() as f64;
        assert!((ratio - 2.0).abs() < 0.1, "length ratio {ratio:.2}");
        let steady = &out[8192..out.len() - 8192];
        let hz = crossings(steady) as f64 / (steady.len() as f64 / 2.0 / 44_100.0);
        assert!((hz - 440.0).abs() < 12.0, "{hz:.0} Hz");
    }

    #[test]
    fn normal_speed_passes_the_sound_through_at_its_length() {
        let mut stretch = Stretch::new(2);
        let input = tone(220.0, 44_100);
        let mut out = Vec::new();
        for piece in input.chunks(1000) {
            out.extend(stretch.process(piece, 1.0));
        }
        assert!((out.len() as f64 / input.len() as f64 - 1.0).abs() < 0.1);
        assert!(out.iter().all(|sample| sample.abs() < 0.32));
    }
}
