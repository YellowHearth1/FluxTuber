//! Which vowel the voice makes, for avatars with mouths drawn for vowels: the same way as the
//! microphone page's `assets/vowel-ear.js`, so both hear alike. Each frame gets its two lowest
//! resonances of the mouth (formants, F1 and F2) from a linear prediction of the voice, and the
//! vowel is the one whose usual F1 and F2 are nearest.

use fluxtuber_format::manifest::Vowel;

/// Usual F1 and F2 in Hz, between a grown man's and a grown woman's voice; the order of
/// [`Vowel::ALL`].
const DEFAULTS: [(Vowel, f64, f64); 5] = [
    (Vowel::A, 760.0, 1150.0),
    (Vowel::I, 290.0, 2350.0),
    (Vowel::U, 330.0, 880.0),
    (Vowel::E, 540.0, 1850.0),
    (Vowel::O, 580.0, 880.0),
];
/// The voice is looked at at about this rate: formants of vowels lie below 3500 Hz.
const RATE: f64 = 12000.0;
/// How many past samples the prediction uses; 12 finds about five resonances at 12 kHz.
const ORDER: usize = 12;
/// A frame further than this from every vowel (in the natural log of F1 and F2) is no vowel.
const FURTHEST: f64 = 0.45;
/// Quieter than this (RMS) is no voice, so no formants are looked for.
pub const VOICE_RMS: f32 = 0.003;

/// The voice taken down to about 12 kHz, its higher tones lifted a little and a smooth window
/// on top; and the rate it is at now.
fn prepared(samples: &[f32], rate: f64) -> (Vec<f64>, f64) {
    let step = ((rate / RATE).round() as usize).max(1);
    let n = samples.len() / step;
    let mut x: Vec<f64> = (0..n)
        .map(|i| {
            samples[i * step..(i + 1) * step]
                .iter()
                .map(|v| f64::from(*v))
                .sum::<f64>()
                / step as f64
        })
        .collect();
    for i in (1..n).rev() {
        x[i] -= 0.9 * x[i - 1];
    }
    let last = (n.max(2) - 1) as f64;
    for (i, v) in x.iter_mut().enumerate() {
        *v *= 0.54 - 0.46 * (2.0 * std::f64::consts::PI * i as f64 / last).cos();
    }
    (x, rate / step as f64)
}

/// The prediction's numbers (Levinson-Durbin over the frame's autocorrelation), or `None` for
/// silence.
fn predictor(x: &[f64]) -> Option<[f64; ORDER + 1]> {
    let mut r = [0.0; ORDER + 1];
    for (k, rk) in r.iter_mut().enumerate() {
        *rk = (k..x.len()).map(|i| x[i] * x[i - k]).sum();
    }
    if r[0] <= 1e-9 {
        return None;
    }
    r[0] *= 1.0001;
    let mut a = [0.0; ORDER + 1];
    a[0] = 1.0;
    let mut error = r[0];
    for i in 1..=ORDER {
        let acc = r[i] + (1..i).map(|j| a[j] * r[i - j]).sum::<f64>();
        let k = -acc / error;
        let before = a;
        for j in 1..i {
            a[j] = before[j] + k * before[i - j];
        }
        a[i] = k;
        error *= 1.0 - k * k;
    }
    Some(a)
}

/// F1 and F2 in Hz of one frame of samples at `rate`, or `None` with no clear voice: the peaks
/// of the prediction's curve, looked at every 10 Hz.
pub fn formants(samples: &[f32], rate: f64) -> Option<(f64, f64)> {
    let (x, r) = prepared(samples, rate);
    let a = predictor(&x)?;
    let mut peaks = Vec::new();
    let (mut before, mut at) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for hz in (150..=3500).step_by(10) {
        let w = 2.0 * std::f64::consts::PI * f64::from(hz) / r;
        let (mut re, mut im) = (0.0, 0.0);
        for (j, aj) in a.iter().enumerate() {
            re += aj * (w * j as f64).cos();
            im -= aj * (w * j as f64).sin();
        }
        let height = -(re * re + im * im).ln();
        if at > before && at >= height {
            peaks.push(f64::from(hz - 10));
        }
        before = at;
        at = height;
    }
    let f1 = *peaks.iter().find(|hz| (200.0..=1100.0).contains(*hz))?;
    let f2 = *peaks
        .iter()
        .find(|hz| **hz > f1 + 150.0 && **hz <= 3000.0)?;
    Some((f1, f2))
}

/// The streamer's own F1 and F2 for the vowels they stored, as the microphone page keeps them.
pub type Mine = std::collections::BTreeMap<Vowel, [f64; 2]>;

/// The vowel nearest to F1 and F2, or `None` when none is near enough.
pub fn nearest(f: (f64, f64)) -> Option<Vowel> {
    nearest_with(f, &Mine::new())
}

/// [`nearest`], with the streamer's own F1 and F2 in place of the usual ones where stored.
pub fn nearest_with(f: (f64, f64), mine: &Mine) -> Option<Vowel> {
    let mut best = None;
    let mut best_distance = FURTHEST;
    for (v, t1, t2) in DEFAULTS {
        let [t1, t2] = mine.get(&v).copied().unwrap_or([t1, t2]);
        let d = (f.0 / t1).ln().hypot((f.1 / t2).ln());
        if d < best_distance {
            best = Some(v);
            best_distance = d;
        }
    }
    best
}

/// The middle F1 and the middle F2 of many frames, for storing one vowel of the streamer's.
pub fn middle(frames: &[(f64, f64)]) -> Option<[f64; 2]> {
    if frames.is_empty() {
        return None;
    }
    let mid = |mut list: Vec<f64>| {
        list.sort_by(f64::total_cmp);
        list[list.len() / 2]
    };
    Some([
        mid(frames.iter().map(|f| f.0).collect()),
        mid(frames.iter().map(|f| f.1).collect()),
    ])
}

/// Whether stored F1 and F2 are ones [`formants`] can hear.
pub fn plausible([f1, f2]: [f64; 2]) -> bool {
    (200.0..=1100.0).contains(&f1) && f2 > f1 && f2 <= 3000.0
}

/// A vowel counts once two frames in a row agree, so one odd frame does not flick the mouth.
#[derive(Debug, Default)]
pub struct Ear {
    last: Option<Option<Vowel>>,
    heard: Option<Vowel>,
}

impl Ear {
    /// One frame while the person talks; the vowel heard when it changed.
    pub fn hear(&mut self, frame: Option<Vowel>) -> Option<Option<Vowel>> {
        let agreed = self.last == Some(frame);
        self.last = Some(frame);
        (agreed && frame != self.heard).then(|| {
            self.heard = frame;
            frame
        })
    }

    /// Talking stopped; `true` when a vowel was heard until now.
    pub fn quiet(&mut self) -> bool {
        self.last = None;
        self.heard.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The made-up voice of tools/overlay/vowel_ear_check.js: a buzz at 120 Hz through the
    /// formants of one vowel, at 48 kHz.
    fn voice(formants: [f64; 3]) -> Vec<f32> {
        const R: f64 = 48000.0;
        let mut x = vec![0.0_f64; 48000];
        let mut t = 0.0;
        while (t as usize) < x.len() {
            x[t as usize] = 1.0;
            t += R / 120.0;
        }
        for (i, hz) in formants.iter().enumerate() {
            let r = (-std::f64::consts::PI * [60.0, 90.0, 120.0][i] / R).exp();
            let turn = 2.0 * std::f64::consts::PI * hz / R;
            let mut y = vec![0.0; x.len()];
            for n in 0..x.len() {
                let y1 = if n >= 1 { y[n - 1] } else { 0.0 };
                let y2 = if n >= 2 { y[n - 2] } else { 0.0 };
                y[n] = (1.0 - r) * x[n] + 2.0 * r * turn.cos() * y1 - r * r * y2;
            }
            x = y;
        }
        let peak = x.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        x.iter().map(|v| (0.5 * v / peak) as f32).collect()
    }

    #[test]
    fn stored_vowels_take_the_place_of_the_usual_ones() {
        // A low voice whose "a" sits where the usual "o" is.
        let low_a = (520.0, 880.0);
        assert_eq!(nearest(low_a), Some(Vowel::O));
        let mine = Mine::from([(Vowel::A, [520.0, 900.0])]);
        assert_eq!(nearest_with(low_a, &mine), Some(Vowel::A));
        assert_eq!(
            middle(&[(1.0, 9.0), (3.0, 7.0), (2.0, 8.0)]),
            Some([2.0, 8.0])
        );
        assert_eq!(middle(&[]), None);
        assert!(plausible([650.0, 1100.0]));
        assert!(!plausible([650.0, 600.0]));
        assert!(!plausible([f64::NAN, 1100.0]));
    }

    #[test]
    fn made_up_vowels_are_heard() {
        for (mouth, want) in [
            ([730.0, 1090.0, 2440.0], Vowel::A),
            ([270.0, 2290.0, 3010.0], Vowel::I),
            ([570.0, 840.0, 2410.0], Vowel::O),
        ] {
            let samples = voice(mouth);
            let frame = &samples[24000..24000 + 1024];
            let f = formants(frame, 48000.0).expect("formants");
            assert_eq!(nearest(f), Some(want), "{f:?}");
        }
        assert_eq!(formants(&[0.0; 1024], 48000.0), None, "silence");
    }

    /// Prints what the made-up vowels give, to compare with `assets/vowel-ear.js` by hand.
    #[test]
    fn prints_the_formants_of_made_up_vowels() {
        for mouth in [
            [730.0, 1090.0, 2440.0],
            [270.0, 2290.0, 3010.0],
            [570.0, 840.0, 2410.0],
            [540.0, 1850.0, 2500.0],
            [330.0, 880.0, 2200.0],
        ] {
            let samples = voice(mouth);
            println!("{:?}", formants(&samples[24000..24000 + 1024], 48000.0));
        }
    }

    #[test]
    fn two_frames_must_agree() {
        let mut ear = Ear::default();
        assert_eq!(ear.hear(Some(Vowel::A)), None);
        assert_eq!(ear.hear(Some(Vowel::A)), Some(Some(Vowel::A)));
        assert_eq!(ear.hear(Some(Vowel::A)), None, "no change");
        assert_eq!(ear.hear(Some(Vowel::O)), None, "one odd frame");
        assert_eq!(ear.hear(Some(Vowel::A)), None);
        assert_eq!(ear.hear(None), None);
        assert_eq!(ear.hear(None), Some(None));
        assert!(!ear.quiet());
    }
}
