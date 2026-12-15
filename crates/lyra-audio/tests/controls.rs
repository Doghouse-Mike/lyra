//! Equalizer and volume mapping, without a sound server.
use lyra_audio::{EQ_BANDS_HZ, EqFilter, Equalizer, Output, volume_gain};

fn sine(rate: u32, freq: f64, amplitude: f64, frames: usize) -> Vec<i32> {
    (0..frames)
        .flat_map(|i| {
            let x = (2.0 * std::f64::consts::PI * freq * i as f64 / f64::from(rate)).sin();
            let s = (x * amplitude * 2_147_483_648.0).round() as i32;
            [s, -s]
        })
        .collect()
}

/// RMS of each channel over the second half (after the filter settles), in dB.
fn rms_db(samples: &[i32]) -> [f64; 2] {
    let tail = &samples[samples.len() / 2..];
    [0, 1].map(|c| {
        let n = tail.len() / 2;
        let sum: f64 = tail
            .iter()
            .skip(c)
            .step_by(2)
            .map(|&s| (f64::from(s) / 2_147_483_648.0).powi(2))
            .sum();
        10.0 * (sum / n as f64).log10()
    })
}

fn ramp() -> Vec<i32> {
    // Full-scale extremes included: the bypass must not clip or round them.
    let mut v: Vec<i32> = (0..20_000)
        .map(|i: i64| ((i * 7_919_993) % (1 << 32) - (1 << 31)) as i32)
        .collect();
    v.extend([i32::MIN, i32::MAX, 0, -1]);
    v
}

#[test]
fn none_and_flat_are_exact_bypasses() {
    for eq in [None, Some(Equalizer::default())] {
        let mut filter = EqFilter::new(44100);
        filter.set(eq.as_ref());
        assert!(filter.is_bypassed());
        let mut samples = ramp();
        filter.process(&mut samples);
        assert_eq!(samples, ramp());
    }
    // Back to bypass after an active setting.
    let mut filter = EqFilter::new(48000);
    let mut loud = Equalizer::default();
    loud.bands_db[3] = 6.0;
    filter.set(Some(&loud));
    assert!(!filter.is_bypassed());
    filter.set(None);
    let mut samples = ramp();
    filter.process(&mut samples);
    assert_eq!(samples, ramp());
}

#[test]
fn band_boost_raises_its_frequency_by_its_gain() {
    for (rate, band) in [(44100, 0), (48000, 5), (96000, 9), (192000, 2)] {
        let freq = EQ_BANDS_HZ[band];
        let mut eq = Equalizer::default();
        eq.bands_db[band] = 6.0;
        let mut filter = EqFilter::new(rate);
        filter.set(Some(&eq));
        let dry = sine(rate, freq, 0.1, rate as usize);
        let mut wet = dry.clone();
        filter.process(&mut wet);
        let [l0, r0] = rms_db(&dry);
        let [l1, r1] = rms_db(&wet);
        assert!(
            (l1 - l0 - 6.0).abs() < 0.1,
            "{rate} Hz band {band}: {}",
            l1 - l0
        );
        assert!(
            (r1 - r0 - 6.0).abs() < 0.1,
            "{rate} Hz band {band}: {}",
            r1 - r0
        );
    }
}

#[test]
fn boost_leaves_distant_frequencies_alone() {
    let mut eq = Equalizer::default();
    eq.bands_db[0] = 12.0;
    let mut filter = EqFilter::new(48000);
    filter.set(Some(&eq));
    let dry = sine(48000, 4000.0, 0.1, 48000);
    let mut wet = dry.clone();
    filter.process(&mut wet);
    assert!((rms_db(&wet)[0] - rms_db(&dry)[0]).abs() < 0.05);
}

#[test]
fn preamp_scales_and_clips_at_full_scale() {
    let eq = Equalizer {
        preamp_db: -6.020_6,
        bands_db: [0.0; 10],
    };
    let mut filter = EqFilter::new(44100);
    filter.set(Some(&eq));
    let mut samples = vec![1 << 30, -(1 << 30)];
    filter.process(&mut samples);
    assert!((samples[0] - (1 << 29)).abs() < 1000, "{}", samples[0]);

    let boost = Equalizer {
        preamp_db: 12.0,
        bands_db: [0.0; 10],
    };
    filter.set(Some(&boost));
    let mut samples = vec![i32::MAX / 2, i32::MIN / 2];
    filter.process(&mut samples);
    assert_eq!(samples, [i32::MAX, i32::MIN]);
}

#[test]
fn bands_above_nyquist_are_skipped() {
    let mut eq = Equalizer::default();
    eq.bands_db[9] = 12.0; // 16 kHz at an 8 kHz rate
    let mut filter = EqFilter::new(8000);
    filter.set(Some(&eq));
    let mut samples = ramp();
    filter.process(&mut samples);
    assert_eq!(samples, ramp());
}

#[test]
fn live_changes_keep_the_filter_stable() {
    let mut filter = EqFilter::new(44100);
    let mut samples = sine(44100, 1000.0, 0.5, 44100);
    for (i, chunk) in samples.chunks_mut(2048).enumerate() {
        let eq = Equalizer {
            preamp_db: 0.0,
            bands_db: [(i % 25) as f32 - 12.0; 10],
        };
        filter.set(Some(&eq));
        filter.process(chunk);
    }
    // No blow-up: still a bounded, non-silent signal.
    let [l, _] = rms_db(&samples);
    assert!(l.is_finite() && l > -40.0 && l < 20.0, "{l}");
}

#[test]
fn volume_is_cubic_and_untouched_at_full() {
    assert_eq!(volume_gain(1.0), 1.0);
    assert_eq!(volume_gain(0.0), 0.0);
    assert_eq!(volume_gain(0.5), 0.125);
    assert!((20.0 * f64::from(volume_gain(0.5)).log10() + 18.06).abs() < 0.01);
    assert_eq!(volume_gain(2.0), 1.0);
    assert_eq!(volume_gain(-1.0), 0.0);
    let mut last = 0.0;
    for i in 1..=100 {
        let g = volume_gain(i as f32 / 100.0);
        assert!(g > last);
        last = g;
    }
}

#[test]
fn output_defaults_are_bit_perfect() {
    let output = Output::default();
    assert_eq!(output.volume, 1.0);
    assert_eq!(output.equalizer, None);
}
