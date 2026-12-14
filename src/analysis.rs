//! Ferrite: a song's tempo and key, worked out from the sound heard.
//!
//! Both read a dozen seconds of the mono mix at a quarter of the sample
//! rate (`crate::vis::LONG_RATE`). Tempo comes from how often the sound's
//! energy jumps; key from which notes sound most, matched against the
//! Krumhansl-Kessler key profiles.

/// Note names from C, for showing a key.
pub const NOTES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

/// The tempo in beats per minute and how sure the guess is, 0..=1, and
/// where the beat falls: seconds from the start of `samples` to the first
/// beat.
pub fn tempo(samples: &[f32], rate: f32) -> Option<(f32, f32, f32)> {
    let hop = (rate / 100.0).round().max(1.0) as usize; // 10 ms steps
    let steps = samples.len() / hop;
    if steps < 400 {
        return None;
    }
    // Onset strength: the rise in log energy from one step to the next.
    let energy: Vec<f32> = samples.chunks(hop).map(|chunk| (chunk.iter().map(|s| s * s).sum::<f32>() / hop as f32 + 1e-9).ln()).collect();
    if energy.iter().all(|e| *e < -16.0) {
        return None;
    }
    let mut onset: Vec<f32> = energy.windows(2).map(|w| (w[1] - w[0]).max(0.0)).collect();
    let mean = onset.iter().sum::<f32>() / onset.len() as f32;
    for value in &mut onset {
        *value -= mean;
    }
    let step_seconds = hop as f32 / rate;
    let lag_for = |bpm: f32| 60.0 / bpm / step_seconds;
    let (shortest, longest) = (lag_for(190.0).floor() as usize, lag_for(60.0).ceil() as usize);
    let correlate = |lag: usize| -> f32 {
        onset.iter().zip(&onset[lag.min(onset.len())..]).map(|(a, b)| a * b).sum::<f32>() / (onset.len() - lag.min(onset.len())).max(1) as f32
    };
    let zero = correlate(0).max(1e-9);
    let mut best = (f32::MIN, shortest);
    for lag in shortest..=longest.min(onset.len() / 2) {
        // A gentle lean towards 120 BPM, where most songs sit, and half
        // credit from twice the lag so a half-time pulse helps its tempo.
        let bpm = 60.0 / (lag as f32 * step_seconds);
        let lean = (-((bpm / 120.0).log2().powi(2)) / 0.5).exp();
        let score = (correlate(lag) + 0.5 * correlate(lag * 2)) * (0.6 + 0.4 * lean);
        if score > best.0 {
            best = (score, lag);
        }
    }
    let lag = best.1;
    // A finer lag from the peak's neighbours.
    let (left, mid, right) = (correlate(lag - 1), correlate(lag), correlate(lag + 1));
    let shift = {
        let curve = left - 2.0 * mid + right;
        if curve.abs() > 1e-12 { (0.5 * (left - right) / curve).clamp(-0.5, 0.5) } else { 0.0 }
    };
    let period = lag as f32 + shift;
    let bpm = 60.0 / (period * step_seconds);
    let confidence = (mid / zero).clamp(0.0, 1.0);
    // Phase: the offset whose comb of beats lands on the most onset.
    let mut phase = (f32::MIN, 0usize);
    for offset in 0..lag {
        let mut sum = 0.0;
        let mut at = offset as f32;
        while (at as usize) < onset.len() {
            sum += onset[at as usize];
            at += period;
        }
        if sum > phase.0 {
            phase = (sum, offset);
        }
    }
    Some((bpm, confidence, (phase.1 + 1) as f32 * step_seconds))
}

/// The key as a pitch class from C and whether it is minor.
pub fn key(samples: &[f32], rate: f32) -> Option<(u8, bool)> {
    const N: usize = 4096;
    if samples.len() < N * 4 {
        return None;
    }
    let mut chroma = [0f64; 12];
    let window: Vec<f32> = (0..N).map(|i| (std::f32::consts::PI * i as f32 / N as f32).sin().powi(2)).collect();
    let mut real = vec![0f32; N];
    let mut imaginary = vec![0f32; N];
    for frame in samples.chunks_exact(N).step_by(1) {
        for i in 0..N {
            real[i] = frame[i] * window[i];
            imaginary[i] = 0.0;
        }
        fft(&mut real, &mut imaginary);
        for bin in 1..N / 2 {
            let hz = bin as f32 * rate / N as f32;
            if !(65.0..=2000.0).contains(&hz) {
                continue;
            }
            let magnitude = (real[bin] * real[bin] + imaginary[bin] * imaginary[bin]).sqrt();
            let note = (12.0 * (hz / 440.0).log2() + 69.0).round() as i32;
            chroma[note.rem_euclid(12) as usize] += f64::from(magnitude).sqrt();
        }
    }
    if chroma.iter().sum::<f64>() < 1e-6 {
        return None;
    }
    const MAJOR: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MINOR: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let mut best = (f64::MIN, 0u8, false);
    for tonic in 0..12 {
        for (profile, minor) in [(&MAJOR, false), (&MINOR, true)] {
            let rotated: Vec<f64> = (0..12).map(|i| profile[(i + 12 - tonic) % 12]).collect();
            let score = pearson(&chroma, &rotated);
            if score > best.0 {
                best = (score, tonic as u8, minor);
            }
        }
    }
    Some((best.1, best.2))
}

/// The key's name, such as "A minor".
pub fn key_name(tonic: u8, minor: bool) -> String {
    format!("{} {}", NOTES[usize::from(tonic % 12)], if minor { "minor" } else { "major" })
}

/// Camelot wheel position (1..=12, A for minor, B for major), for picking
/// songs that mix well: the same number, or one step either way.
pub fn camelot(tonic: u8, minor: bool) -> (u8, bool) {
    // Major keys from C: 8B, 3B, 10B, 5B, 12B, 7B, 2B, 9B, 4B, 11B, 6B, 1B.
    const MAJOR: [u8; 12] = [8, 3, 10, 5, 12, 7, 2, 9, 4, 11, 6, 1];
    let relative_major = if minor { (tonic + 3) % 12 } else { tonic % 12 };
    (MAJOR[usize::from(relative_major)], !minor)
}

/// Whether two keys sit next to each other on the wheel.
pub fn keys_mix(a: (u8, bool), b: (u8, bool)) -> bool {
    let (wa, ma) = camelot(a.0, a.1);
    let (wb, mb) = camelot(b.0, b.1);
    let step = (i16::from(wa) - i16::from(wb)).rem_euclid(12);
    (wa == wb) || (ma == mb && (step == 1 || step == 11))
}

fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut top, mut sa, mut sb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        top += (x - ma) * (y - mb);
        sa += (x - ma).powi(2);
        sb += (y - mb).powi(2);
    }
    top / (sa * sb).sqrt().max(1e-12)
}

/// In-place radix-2 FFT; `real.len()` must be a power of two.
fn fft(real: &mut [f32], imaginary: &mut [f32]) {
    let n = real.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            real.swap(i, j);
            imaginary.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= n {
        let theta = -std::f32::consts::TAU / size as f32;
        let (wpr, wpi) = (theta.cos(), theta.sin());
        for start in (0..n).step_by(size) {
            let (mut wr, mut wi) = (1.0f32, 0.0f32);
            for k in 0..size / 2 {
                let (a, b) = (start + k, start + k + size / 2);
                let tr = wr * real[b] - wi * imaginary[b];
                let ti = wr * imaginary[b] + wi * real[b];
                real[b] = real[a] - tr;
                imaginary[b] = imaginary[a] - ti;
                real[a] += tr;
                imaginary[a] += ti;
                let next = wr * wpr - wi * wpi;
                wi = wr * wpi + wi * wpr;
                wr = next;
            }
        }
        size <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 11_025.0;

    /// A click track: a short burst of noise on every beat.
    fn clicks(bpm: f32, seconds: f32) -> Vec<f32> {
        let mut seed = 1u32;
        let period = (60.0 / bpm * RATE) as usize;
        (0..(seconds * RATE) as usize)
            .map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let noise = seed as f32 / u32::MAX as f32 - 0.5;
                if i % period < 300 { noise } else { noise * 0.01 }
            })
            .collect()
    }

    #[test]
    fn a_click_track_gives_its_tempo() {
        for bpm in [92.0, 120.0, 128.0, 150.0] {
            let (found, _, _) = tempo(&clicks(bpm, 12.0), RATE).unwrap();
            assert!((found - bpm).abs() < 2.5, "{bpm} BPM read as {found:.1}");
        }
        assert!(tempo(&vec![0.0; 50_000], RATE).is_none());
    }

    #[test]
    fn a_chord_gives_its_key() {
        // A minor triad held, with a little of its fifth below.
        let notes = [220.0f32, 261.63, 329.63, 440.0, 164.81];
        let samples: Vec<f32> = (0..(RATE * 6.0) as usize)
            .map(|i| notes.iter().map(|hz| (std::f32::consts::TAU * hz * i as f32 / RATE).sin()).sum::<f32>() * 0.1)
            .collect();
        let (tonic, minor) = key(&samples, RATE).unwrap();
        assert_eq!(key_name(tonic, minor), "A minor");
    }

    #[test]
    fn the_wheel_pairs_relative_and_neighbouring_keys() {
        assert_eq!(camelot(9, true), (8, false)); // A minor is 8A
        assert_eq!(camelot(0, false), (8, true)); // C major is 8B
        assert!(keys_mix((9, true), (0, false)));
        assert!(keys_mix((0, false), (7, false))); // C and G
        assert!(!keys_mix((0, false), (6, false))); // C and F#
    }
}
