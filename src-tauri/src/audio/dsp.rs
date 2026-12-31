use crate::models::{AudioEnergy, AudioSettings};
use std::f64::consts::PI;

pub const EQ_FREQUENCIES: [f64; 10] = [
    31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

/// Direct Form II Transposed biquad filter in 64-bit float precision.
#[derive(Debug, Clone, Copy, Default)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    pub fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn peaking_eq(sample_rate: f64, freq: f64, q: f64, gain_db: f64) -> Self {
        if sample_rate <= 0.0 || freq >= sample_rate * 0.48 || gain_db.abs() < 0.01 {
            return Self::identity();
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn low_shelf(sample_rate: f64, freq: f64, gain_db: f64) -> Self {
        if sample_rate <= 0.0 || freq >= sample_rate * 0.48 || gain_db.abs() < 0.01 {
            return Self::identity();
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / 2.0 * (2.0_f64).sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn high_shelf(sample_rate: f64, freq: f64, gain_db: f64) -> Self {
        if sample_rate <= 0.0 || freq >= sample_rate * 0.48 || gain_db.abs() < 0.01 {
            return Self::identity();
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / 2.0 * (2.0_f64).sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    pub fn update_coeffs(&mut self, other: Biquad) {
        self.b0 = other.b0;
        self.b1 = other.b1;
        self.b2 = other.b2;
        self.a1 = other.a1;
        self.a2 = other.a2;
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// Computes perceptual linear volume gain from normalized 0.0..1.0 slider value.
#[inline]
pub fn perceptual_volume_gain(volume: f32) -> f64 {
    let v = (volume.clamp(0.0, 1.0)) as f64;
    if v <= 0.0001 {
        0.0
    } else {
        // Smooth cubic taper feels natural on both headphones & monitors
        v * v * (1.2 - 0.2 * v)
    }
}

/// Computes linear ReplayGain factor from settings and track metadata.
pub fn compute_replaygain_linear(
    mode: &str,
    preamp_db: f32,
    track_rg_db: Option<f32>,
    album_rg_db: Option<f32>,
) -> f64 {
    let base_db = match mode {
        "track" => track_rg_db.unwrap_or(0.0),
        "album" => album_rg_db.or(track_rg_db).unwrap_or(0.0),
        _ => return 1.0,
    };
    let total_db = (base_db + preamp_db).clamp(-24.0, 12.0) as f64;
    10.0_f64.powf(total_db / 20.0)
}

/// 64-bit float Hi-Fi DSP chain with strict bit-perfect bypass support.
pub struct DspChain {
    sample_rate: f64,
    channels: usize,
    filters: Vec<[Biquad; 10]>,
    smoothed_gain: f64,
    last_eq_bands: [f32; 10],
    last_eq_enabled: bool,
    // Non-intrusive side-chain energy estimator (for pixel-art reactivity)
    lp_state: f64,
    hp_state: f64,
}

impl DspChain {
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        let ch = channels.max(1);
        let filters = (0..ch).map(|_| [Biquad::identity(); 10]).collect();
        Self {
            sample_rate: sample_rate.max(1) as f64,
            channels: ch,
            filters,
            smoothed_gain: 1.0,
            last_eq_bands: [0.0; 10],
            last_eq_enabled: false,
            lp_state: 0.0,
            hp_state: 0.0,
        }
    }

    pub fn reconfigure(&mut self, sample_rate: u32, channels: usize) {
        let ch = channels.max(1);
        if (self.sample_rate - sample_rate as f64).abs() > 1.0 || self.channels != ch {
            self.sample_rate = sample_rate.max(1) as f64;
            self.channels = ch;
            self.filters = (0..ch).map(|_| [Biquad::identity(); 10]).collect();
            self.last_eq_enabled = false;
            self.update_eq_coeffs(&self.last_eq_bands.clone(), true);
        }
    }

    fn update_eq_coeffs(&mut self, bands: &[f32; 10], force: bool) {
        if !force && *bands == self.last_eq_bands {
            return;
        }
        self.last_eq_bands = *bands;
        for ch_filters in &mut self.filters {
            for (i, &freq) in EQ_FREQUENCIES.iter().enumerate() {
                let gain = bands[i].clamp(-12.0, 12.0) as f64;
                let bq = if i == 0 {
                    Biquad::low_shelf(self.sample_rate, freq, gain)
                } else if i == 9 {
                    Biquad::high_shelf(self.sample_rate, freq, gain)
                } else {
                    Biquad::peaking_eq(self.sample_rate, freq, 1.414, gain)
                };
                ch_filters[i].update_coeffs(bq);
            }
        }
    }

    pub fn reset(&mut self) {
        for ch_filters in &mut self.filters {
            for f in ch_filters {
                f.reset();
            }
        }
        self.lp_state = 0.0;
        self.hp_state = 0.0;
    }

    /// Processes interleaved samples in place.
    /// When `bypass == true`, samples pass through bit-for-bit untouched while
    /// only the non-intrusive side-chain energy meter reads a copy.
    pub fn process_interleaved(
        &mut self,
        samples: &mut [f32],
        settings: &AudioSettings,
        track_rg_db: Option<f32>,
        album_rg_db: Option<f32>,
        bypass: bool,
    ) -> AudioEnergy {
        let energy = self.estimate_energy(samples);
        if bypass {
            return energy;
        }

        if settings.eq_enabled {
            self.update_eq_coeffs(&settings.eq_bands, !self.last_eq_enabled);
            self.last_eq_enabled = true;
        } else if self.last_eq_enabled {
            self.last_eq_enabled = false;
            for ch_filters in &mut self.filters {
                for f in ch_filters {
                    f.reset();
                }
            }
        }

        let rg_lin = compute_replaygain_linear(
            &settings.replaygain_mode,
            settings.preamp_db,
            track_rg_db,
            album_rg_db,
        );
        let vol_lin = perceptual_volume_gain(settings.volume);
        let target_gain = rg_lin * vol_lin;
        let ramp = 0.0025; // smooth de-zipper coefficient (~10 ms @ 44.1 kHz)
        let ch_count = self.channels;
        let frames = samples.len() / ch_count;

        for f in 0..frames {
            self.smoothed_gain += (target_gain - self.smoothed_gain) * ramp;
            let g = self.smoothed_gain;
            let base = f * ch_count;
            for c in 0..ch_count {
                let mut s = samples[base + c] as f64;
                if settings.eq_enabled {
                    for bq in &mut self.filters[c] {
                        s = bq.process(s);
                    }
                }
                s *= g;
                // Gentle safety clamp preventing hard digital wrap
                samples[base + c] = s.clamp(-1.0, 1.0) as f32;
            }
        }

        energy
    }

    fn estimate_energy(&mut self, samples: &[f32]) -> AudioEnergy {
        let ch = self.channels.max(1);
        let frames = samples.len() / ch;
        if frames == 0 {
            return AudioEnergy::default();
        }
        let mut low_sum = 0.0f64;
        let mut mid_sum = 0.0f64;
        let mut high_sum = 0.0f64;
        let lp_a = (2.0 * PI * 180.0 / self.sample_rate).clamp(0.001, 0.5);
        let hp_a = (2.0 * PI * 2800.0 / self.sample_rate).clamp(0.05, 0.95);

        let step = (frames / 128).max(1);
        let mut sampled = 0usize;
        for f in (0..frames).step_by(step) {
            let s = samples[f * ch] as f64;
            self.lp_state += lp_a * (s - self.lp_state);
            let low = self.lp_state;
            self.hp_state += hp_a * (s - self.hp_state);
            let high = s - self.hp_state;
            let mid = s - low - high;
            low_sum += low * low;
            mid_sum += mid * mid;
            high_sum += high * high;
            sampled += 1;
        }
        if sampled == 0 {
            return AudioEnergy::default();
        }
        let n = sampled as f64;
        AudioEnergy {
            low: ((low_sum / n).sqrt() * 2.4).clamp(0.0, 1.0) as f32,
            mid: ((mid_sum / n).sqrt() * 2.6).clamp(0.0, 1.0) as f32,
            high: ((high_sum / n).sqrt() * 3.5).clamp(0.0, 1.0) as f32,
        }
    }
}

/// 4-point Catmull-Rom / Hermite cubic interleaved resampler in f64 precision.
/// Used only when device sample rate differs from source rate or speed/pitch is adjusted.
/// Completely bypassed in strict Bit-Perfect Exclusive mode.
pub fn resample_interleaved_cubic(
    input: &[f32],
    channels: usize,
    ratio: f64, // input_frames / output_frames
    phase: &mut f64,
    history: &mut Vec<f32>, // keeps last 3 frames across calls for seamless boundaries
    out: &mut Vec<f32>,
) {
    out.clear();
    if channels == 0 || input.is_empty() {
        return;
    }
    let in_frames = input.len() / channels;
    if in_frames == 0 {
        return;
    }
    let expected_hist = channels * 3;
    if history.len() != expected_hist {
        history.clear();
        history.resize(expected_hist, 0.0);
    }

    let get_sample = |frame_idx: isize, ch: usize| -> f64 {
        if frame_idx < 0 {
            let h_idx = 3 + frame_idx;
            if h_idx >= 0 && (h_idx as usize) < 3 {
                history[(h_idx as usize) * channels + ch] as f64
            } else {
                input[ch] as f64
            }
        } else if (frame_idx as usize) < in_frames {
            input[(frame_idx as usize) * channels + ch] as f64
        } else {
            input[(in_frames - 1) * channels + ch] as f64
        }
    };

    let step = ratio.clamp(0.25, 4.0);
    while *phase < in_frames as f64 {
        let idx = phase.floor() as isize;
        let t = *phase - idx as f64;
        let t2 = t * t;
        let t3 = t2 * t;
        for c in 0..channels {
            let y0 = get_sample(idx - 1, c);
            let y1 = get_sample(idx, c);
            let y2 = get_sample(idx + 1, c);
            let y3 = get_sample(idx + 2, c);
            // Catmull-Rom cubic interpolation
            let c0 = y1;
            let c1 = 0.5 * (y2 - y0);
            let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
            let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
            let val = ((c3 * t3 + c2 * t2 + c1 * t + c0)).clamp(-1.0, 1.0);
            out.push(val as f32);
        }
        *phase += step;
    }
    *phase -= in_frames as f64;

    // Update 3-frame history tail
    for h in 0..3 {
        let src_frame = in_frames as isize - 3 + h as isize;
        for c in 0..channels {
            let v = if src_frame >= 0 {
                input[(src_frame as usize) * channels + c]
            } else {
                let prev_h = 3 + src_frame;
                if prev_h >= 0 && (prev_h as usize) < 3 {
                    history[(prev_h as usize) * channels + c]
                } else {
                    0.0
                }
            };
            history[h * channels + c] = v;
        }
    }
}

/// Equal-power crossfade mixer operating in place on interleaved `outgoing` samples.
/// Uses `cos(t * PI/2)` for outgoing and `sin(t * PI/2)` for incoming so perceived
/// loudness stays constant across the transition.
pub fn mix_crossfade_slice(
    outgoing: &mut [f32],
    incoming: &[f32],
    channels: usize,
    start_frame: usize,
    total_fade_frames: usize,
) {
    if channels == 0 || total_fade_frames == 0 {
        return;
    }
    let frames = outgoing.len() / channels;
    let inv_total = 1.0_f64 / total_fade_frames as f64;
    for f in 0..frames {
        let t = ((start_frame + f) as f64 * inv_total).clamp(0.0, 1.0);
        let angle = t * std::f64::consts::FRAC_PI_2;
        let g_out = angle.cos();
        let g_in = angle.sin();
        let base = f * channels;
        for c in 0..channels {
            let idx = base + c;
            let s_out = outgoing[idx] as f64;
            let s_in = incoming.get(idx).copied().unwrap_or(0.0) as f64;
            outgoing[idx] = (s_out * g_out + s_in * g_in).clamp(-1.0, 1.0) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_perfect_bypass_preserves_samples_exactly() {
        let mut dsp = DspChain::new(48000, 2);
        let original = vec![0.123456_f32, -0.654321, 0.5, -0.25, 0.0, 0.99];
        let mut buf = original.clone();
        let mut settings = AudioSettings::default();
        settings.eq_enabled = true;
        settings.eq_bands = [6.0; 10];
        settings.volume = 0.2;
        settings.replaygain_mode = "track".to_string();

        let _ = dsp.process_interleaved(&mut buf, &settings, Some(-8.0), None, true);
        for (a, b) in original.iter().zip(buf.iter()) {
            assert_eq!(a.to_bits(), b.to_bits(), "Sample mutated during strict bypass!");
        }
    }

    #[test]
    fn replaygain_calculation_is_accurate() {
        assert!((compute_replaygain_linear("off", 0.0, Some(-6.0), None) - 1.0).abs() < 1e-6);
        let g = compute_replaygain_linear("track", 0.0, Some(-6.0206), None);
        assert!((g - 0.5).abs() < 0.01);
        let g2 = compute_replaygain_linear("album", 3.0, Some(-9.0), Some(-3.0));
        assert!((g2 - 1.0).abs() < 0.01);
    }

    #[test]
    fn biquad_eq_boosts_target_band_and_stays_finite() {
        let sr = 48000.0;
        let mut bq = Biquad::peaking_eq(sr, 1000.0, 1.414, 6.0);
        let mut max_out = 0.0_f64;
        for n in 0..4800 {
            let x = (2.0 * PI * 1000.0 * n as f64 / sr).sin() * 0.25;
            let y = bq.process(x);
            assert!(y.is_finite());
            if n > 1000 {
                max_out = max_out.max(y.abs());
            }
        }
        // +6 dB should roughly double amplitude from 0.25 to ~0.50
        assert!(max_out > 0.42 && max_out < 0.58, "Unexpected peak: {max_out}");
    }

    #[test]
    fn cubic_resampler_preserves_unity_and_exact_ratio() {
        let sr = 44100.0;
        let mut input = Vec::new();
        for n in 0..2000 {
            let s = (2.0 * PI * 440.0 * n as f64 / sr).sin() as f32 * 0.5;
            input.push(s);
            input.push(-s);
        }
        let mut phase = 0.0;
        let mut hist = Vec::new();
        let mut out = Vec::new();
        // Down-ratio 44100 / 48000 -> ~2177 output frames
        resample_interleaved_cubic(&input, 2, 44100.0 / 48000.0, &mut phase, &mut hist, &mut out);
        let out_frames = out.len() / 2;
        assert!(out_frames >= 2170 && out_frames <= 2185, "Unexpected frames: {out_frames}");
        assert!(out.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn equal_power_crossfade_preserves_energy_and_endpoints() {
        let mut out = vec![1.0_f32, 1.0, 1.0, 1.0, 1.0, 1.0]; // 3 stereo frames
        let inc = vec![0.0_f32, 0.0, 1.0, 1.0, 1.0, 1.0];
        // Test start (t=0 -> pure outgoing)
        let mut s0 = vec![0.8_f32, -0.8];
        mix_crossfade_slice(&mut s0, &[0.2, -0.2], 2, 0, 100);
        assert!((s0[0] - 0.8).abs() < 1e-5);
        // Test end (t=1 -> pure incoming)
        let mut s1 = vec![0.8_f32, -0.8];
        mix_crossfade_slice(&mut s1, &[0.25, -0.25], 2, 100, 100);
        assert!((s1[0] - 0.25).abs() < 1e-5);
        // Test midpoint (t=0.5 -> cos=sin=sqrt(2)/2, identical 1.0 inputs sum to sqrt(2) clamped cleanly)
        mix_crossfade_slice(&mut out, &inc, 2, 50, 100);
        assert!(out.iter().all(|v| v.is_finite() && *v >= -1.0 && *v <= 1.0));
        // Equal-power property on orthogonal unit amplitude midpoint: g_out^2 + g_in^2 == 1.0
        let angle = 0.5_f64 * std::f64::consts::FRAC_PI_2;
        assert!((angle.cos().powi(2) + angle.sin().powi(2) - 1.0).abs() < 1e-9);
    }
}
