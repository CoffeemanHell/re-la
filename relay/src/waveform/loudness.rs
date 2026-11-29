//! A song's loudness for normalization (ReplayGain 2.0 style): BS.1770-4 at the file's own rate and channels
//! (K-weighting, 400 ms blocks every 100 ms, LFE left out, surrounds +1.5 dB, mono counted as dual mono since it
//! plays on both speakers). The blocks past the -70 LUFS gate are kept as a histogram, so an album's loudness gates
//! all its songs' blocks together, as one programme (not a mean of its songs). The true peak is measured 4x
//! oversampled below 96 kHz, 2x below 192 kHz. The gain never lets that peak pass `CEILING`: no limiter, ever.
use super::sound::{Biquad, k_weighting, lufs};

/// Bump when the measurement changes: older files are made again.
pub const VERSION: u8 = 1;
/// ReplayGain 2.0's reference level.
pub const TARGET: f64 = -18.0;
/// dBTP the gain may lift the true peak to, at most.
pub const CEILING: f64 = -1.0;
/// Histogram: 0.1 LU steps from -70 to +10 LUFS.
const LO: f64 = -70.0;
const STEP: f64 = 0.1;
pub const HIST: usize = 800;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Loudness {
    /// Gated blocks per 0.1 LU step; empty: nothing loud enough to measure (silence, under 400 ms).
    pub hist: Vec<u32>,
    /// Linear true peak, the loudest channel.
    pub peak: f32,
}

fn center(i: usize) -> f64 {
    LO + (i as f64 + 0.5) * STEP
}

fn energy(l: f64) -> f64 {
    10f64.powf((l + 0.691) / 10.0)
}

impl Loudness {
    /// Integrated loudness (LUFS) of these songs played as one programme; None when none has a gated block.
    pub fn integrated<'a>(songs: impl IntoIterator<Item = &'a Loudness> + Clone) -> Option<f64> {
        let mut h = [0u64; HIST];
        for s in songs {
            for (a, &b) in h.iter_mut().zip(&s.hist) {
                *a += u64::from(b);
            }
        }
        let sum = |from: usize| {
            let (mut e, mut n) = (0.0, 0u64);
            for (i, &c) in h.iter().enumerate().skip(from) {
                e += c as f64 * energy(center(i));
                n += c;
            }
            (n > 0).then(|| lufs(e / n as f64))
        };
        let rel = sum(0)? - 10.0;
        let from = h.iter().enumerate().position(|(i, _)| center(i) > rel).unwrap_or(HIST);
        sum(from)
    }

    /// The gain in dB that brings these songs to `TARGET`, held down so their true peak stays under `CEILING`.
    pub fn gain<'a>(songs: impl IntoIterator<Item = &'a Loudness> + Clone) -> Option<f64> {
        let l = Self::integrated(songs.clone())?;
        let peak = songs.into_iter().map(|s| s.peak).fold(0f32, f32::max);
        let room = CEILING - 20.0 * f64::from(peak).max(1e-9).log10();
        Some((TARGET - l).min(room))
    }

    /// `peak i:count i:count…` (only the steps with blocks).
    pub fn to_text(&self) -> String {
        let mut s = self.peak.to_string();
        for (i, &c) in self.hist.iter().enumerate().filter(|(_, c)| **c > 0) {
            s.push_str(&format!(" {i}:{c}"));
        }
        s
    }

    pub fn from_text<'a>(mut f: impl Iterator<Item = &'a str>) -> Option<Loudness> {
        let peak = f.next()?.parse::<f32>().ok().filter(|p| p.is_finite() && *p >= 0.0)?;
        let mut hist = vec![];
        for p in f {
            let (i, c) = p.split_once(':')?;
            let (i, c) = (i.parse::<usize>().ok().filter(|&i| i < HIST)?, c.parse::<u32>().ok()?);
            hist.resize(HIST, 0);
            hist[i] = c;
        }
        Some(Loudness { hist, peak })
    }
}

/// The channel layout as WAV gives it: channel count and, for WAVE_FORMAT_EXTENSIBLE, the speaker mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Format {
    pub rate: u32,
    pub channels: u16,
    pub mask: u32,
}

/// BS.1770's weight for each channel.
fn weights(f: Format) -> Vec<f64> {
    let n = usize::from(f.channels);
    if n == 1 {
        return vec![2.0]; // dual mono
    }
    let mut w = vec![1.0; n];
    let bits = (0..32).filter(|b| f.mask & (1 << b) != 0);
    for (c, b) in bits.take(n).enumerate() {
        w[c] = match b {
            3 => 0.0,                      // LFE
            4 | 5 | 9 | 10 => 1.412_537_5, // back and side surrounds: +1.5 dB
            _ => 1.0,
        };
    }
    w
}

/// Polyphase interpolator for the true peak: windowed sinc, 12 taps per phase.
struct TruePeak {
    phases: Vec<[f64; TAPS]>,
    hist: Vec<[f64; TAPS]>, // per channel, newest first
    peak: f64,
}

const TAPS: usize = 12;

impl TruePeak {
    fn new(rate: u32, channels: usize) -> TruePeak {
        let up = if rate < 96_000 { 4 } else if rate < 192_000 { 2 } else { 1 };
        let n = up * TAPS;
        let mid = (n as f64 - 1.0) / 2.0;
        let pi = std::f64::consts::PI;
        let h = |i: usize| {
            let t = (i as f64 - mid) / up as f64;
            let sinc = if t == 0.0 { 1.0 } else { (pi * t).sin() / (pi * t) };
            let x = 2.0 * pi * i as f64 / (n as f64 - 1.0);
            sinc * (0.42 - 0.5 * x.cos() + 0.08 * (2.0 * x).cos()) // Blackman
        };
        let phases = (0..up)
            .map(|p| {
                let mut c = [0.0; TAPS];
                for (k, v) in c.iter_mut().enumerate() {
                    *v = h(p + k * up);
                }
                let s: f64 = c.iter().sum();
                c.map(|v| v / s) // each phase passes DC at 1
            })
            .collect();
        TruePeak { phases, hist: vec![[0.0; TAPS]; channels], peak: 0.0 }
    }

    fn push(&mut self, ch: usize, x: f64) {
        let h = &mut self.hist[ch];
        h.copy_within(0..TAPS - 1, 1);
        h[0] = x;
        self.peak = self.peak.max(x.abs());
        for p in &self.phases {
            let y: f64 = p.iter().zip(h.iter()).map(|(a, b)| a * b).sum();
            self.peak = self.peak.max(y.abs());
        }
    }
}

/// Takes the decoded audio as it comes (interleaved f32, any chunking) and measures it.
pub struct Meter {
    w: Vec<f64>,
    k: Vec<[Biquad; 2]>,
    tp: TruePeak,
    ch: usize,     // the channel the next sample is for
    sub_len: usize, // frames in 100 ms
    sub_n: usize,
    sub: f64,       // weighted sum of squares of this 100 ms
    last: [f64; 3], // the three 100 ms before it (mean squares), oldest first
    have: usize,    // 100 ms parts so far, up to 3
    hist: Vec<u32>,
}

impl Meter {
    pub fn new(f: Format) -> Meter {
        let n = usize::from(f.channels.max(1));
        let rate = f.rate.max(1);
        Meter {
            w: weights(Format { channels: n as u16, ..f }),
            k: vec![k_weighting(f64::from(rate)); n],
            tp: TruePeak::new(rate, n),
            ch: 0,
            sub_len: (rate as usize / 10).max(1),
            sub_n: 0,
            sub: 0.0,
            last: [0.0; 3],
            have: 0,
            hist: vec![0; HIST],
        }
    }

    pub fn push(&mut self, samples: &[f32]) {
        for &x in samples {
            let x = if x.is_finite() { f64::from(x) } else { 0.0 };
            let c = self.ch;
            self.tp.push(c, x);
            let [a, b] = &mut self.k[c];
            let y = b.run(a.run(x));
            self.sub += self.w[c] * y * y;
            self.ch += 1;
            if self.ch == self.w.len() {
                self.ch = 0;
                self.sub_n += 1;
                if self.sub_n == self.sub_len {
                    self.end_sub();
                }
            }
        }
    }

    fn end_sub(&mut self) {
        let z = self.sub / self.sub_len as f64;
        if self.have == 3 {
            let block = (self.last.iter().sum::<f64>() + z) / 4.0;
            let l = lufs(block);
            if l > LO {
                self.hist[(((l - LO) / STEP) as usize).min(HIST - 1)] += 1;
            }
        }
        self.last = [self.last[1], self.last[2], z];
        self.have = (self.have + 1).min(3);
        (self.sub, self.sub_n) = (0.0, 0);
    }

    pub fn finish(mut self) -> Loudness {
        // the last sample intervals are only interpolated once later samples come: zeros, past the gating path
        for ch in 0..self.tp.hist.len() {
            for _ in 1..TAPS {
                self.tp.push(ch, 0.0);
            }
        }
        let hist = if self.hist.iter().any(|&c| c > 0) { self.hist } else { vec![] };
        Loudness { hist, peak: self.tp.peak as f32 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stereo() -> Format {
        Format { rate: 48_000, channels: 2, mask: 0b11 }
    }

    fn sine(f: Format, amp: f64, hz: f64, secs: f64, phase: f64) -> Vec<f32> {
        let n = (f64::from(f.rate) * secs) as usize;
        (0..n)
            .flat_map(|i| {
                let x = (amp * (2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(f.rate) + phase).sin()) as f32;
                std::iter::repeat_n(x, usize::from(f.channels))
            })
            .collect()
    }

    fn measure(f: Format, s: &[f32]) -> Loudness {
        let mut m = Meter::new(f);
        for c in s.chunks(1001) {
            m.push(c); // odd chunks: frames split across calls
        }
        m.finish()
    }

    #[test]
    fn ebu_1k_sine_at_minus_23_reads_minus_23() {
        let amp = 10f64.powf(-23.0 / 20.0);
        let l = measure(stereo(), &sine(stereo(), amp, 1000.0, 20.0, 0.0));
        let i = Loudness::integrated([&l]).unwrap();
        assert!((i + 23.0).abs() < 0.1, "{i}");
        // the gain to -18: +5 dB, well under the ceiling
        assert!((Loudness::gain([&l]).unwrap() - 5.0).abs() < 0.1);
    }

    #[test]
    fn mono_reads_as_dual_mono() {
        let mono = Format { rate: 44_100, channels: 1, mask: 0 };
        let amp = 10f64.powf(-20.0 / 20.0);
        let i = Loudness::integrated([&measure(mono, &sine(mono, amp, 1000.0, 10.0, 0.0))]).unwrap();
        assert!((i + 20.0).abs() < 0.1, "{i}");
    }

    #[test]
    fn lfe_is_left_out() {
        // 3 channels: L, R, LFE; a loud LFE must not count
        let f = Format { rate: 48_000, channels: 3, mask: 0b1011 };
        let amp = 10f64.powf(-23.0 / 20.0);
        let s: Vec<f32> = sine(stereo(), amp, 1000.0, 10.0, 0.0).chunks(2).flat_map(|c| [c[0], c[1], 0.9]).collect();
        let i = Loudness::integrated([&measure(f, &s)]).unwrap();
        assert!((i + 23.0).abs() < 0.1, "{i}");
    }

    #[test]
    fn true_peak_finds_the_peak_between_samples() {
        // a quarter of the rate, 45° off: every sample is at 0.707 of the wave's real peak
        let f = Format { rate: 44_100, channels: 1, mask: 0 };
        let l = measure(f, &sine(f, 0.5, 44_100.0 / 4.0, 2.0, std::f64::consts::FRAC_PI_4));
        let db = 20.0 * f64::from(l.peak / 0.5).log10();
        assert!(db > -0.3 && db < 0.3, "{db} dB from the real peak");
    }

    #[test]
    fn true_peak_measures_the_last_samples() {
        // a burst at the very end: its peaks between samples count as if silence followed
        let f = Format { rate: 44_100, channels: 1, mask: 0 };
        let burst: Vec<f32> = sine(f, 0.5, 44_100.0 / 4.0, 0.001, std::f64::consts::FRAC_PI_4).into_iter().take(4).collect();
        let end: Vec<f32> = [vec![0.0; 1000], burst].concat();
        let padded: Vec<f32> = [end.clone(), vec![0.0; 100]].concat();
        let (a, b) = (measure(f, &end).peak, measure(f, &padded).peak);
        assert!(a > 0.4 && (a - b).abs() < 1e-6, "{a} vs {b}");
    }

    #[test]
    fn gain_is_held_by_the_ceiling() {
        // a quiet song with a loud peak: -30 LUFS asks for +12 dB, but a 0.9 peak leaves only ~-0.08 dB
        let l = Loudness { hist: { let mut h = vec![0; HIST]; h[400] = 10; h }, peak: 0.9 };
        let g = Loudness::gain([&l]).unwrap();
        assert!((g - (CEILING - 20.0 * 0.9f64.log10())).abs() < 1e-6, "{g}");
    }

    #[test]
    fn album_gates_all_blocks_together() {
        // a loud song and a quiet one: the album is not the mean of their loudness
        let amp = |db: f64| 10f64.powf(db / 20.0);
        let loud = measure(stereo(), &sine(stereo(), amp(-10.0), 1000.0, 10.0, 0.0));
        let quiet = measure(stereo(), &sine(stereo(), amp(-30.0), 1000.0, 10.0, 0.0));
        let album = Loudness::integrated([&loud, &quiet]).unwrap();
        // the quiet blocks fall under the -10 LU relative gate: the album reads as the loud song alone
        assert!((album + 10.0).abs() < 0.1, "{album}");
    }

    #[test]
    fn silence_and_short_have_no_loudness() {
        assert!(measure(stereo(), &vec![0.0; 96_000]).hist.is_empty());
        let short = measure(stereo(), &sine(stereo(), 0.5, 1000.0, 0.3, 0.0));
        assert!(short.hist.is_empty() && Loudness::gain([&short]).is_none());
    }

    #[test]
    fn text_round_trip() {
        let l = measure(stereo(), &sine(stereo(), 0.3, 440.0, 3.0, 0.0));
        let back = Loudness::from_text(l.to_text().split_whitespace()).unwrap();
        assert_eq!(back, l);
        assert_eq!(Loudness::from_text("0.5".split_whitespace()), Some(Loudness { hist: vec![], peak: 0.5 }));
        assert!(Loudness::from_text("0.5 900:1".split_whitespace()).is_none());
        assert!(Loudness::from_text("x".split_whitespace()).is_none());
    }
}
