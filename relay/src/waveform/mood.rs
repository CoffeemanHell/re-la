//! A song's colours and its real bandwidth, from the decode its levels come from (the file's own rate and channels).
//!
//! - Mood (as Strawberry's moodbar): `MOOD_BINS` colours along the song. Each part's power in a low (below 250 Hz), a
//!   middle (250 Hz to 2.5 kHz) and a high (above 2.5 kHz) band, in dB, each band stretched over the song (between
//!   its 5th and 95th percentile): the colour says how the song's sound moves, not how bright its master is. Parts
//!   60 dB under the song's loudest are silence: 0, 0, 0.
//! - Cutoff: where the song's average spectrum falls off a cliff, as a lossy encoder's low-pass leaves it (MP3 at
//!   128 kbps near 16 kHz) or a song made at a lower rate and upsampled does (44.1 kHz in a 96 kHz file, near 21 kHz).
//!   0: none; the content goes on to the top, or fades out gently as an old recording's does.
use super::loudness::Format;
use super::sound::{Fft, hann};

/// Colours a song gets, whatever its length.
pub const MOOD_BINS: usize = 1024;
/// Frames kept at most; when full, neighbours merge (as the levels' blocks do), so memory stays bounded.
const MAX_FRAMES: usize = 1 << 15;
const LOW_HZ: f64 = 250.0;
/// Colours smoothed over this many neighbours on each side.
const SMOOTH: usize = 4;
const HIGH_HZ: f64 = 2500.0;
/// The cutoff search's bands.
const BAND_HZ: f64 = 200.0;
/// Content: a band within this many dB of the loudest band between 200 Hz and 5 kHz.
const CONTENT_DB: f64 = 70.0;
/// A cliff: the kHz under the last content band this many dB above the kHz over it.
const CLIFF_DB: f64 = 25.0;
/// A 44.1 or 48 kHz master's own anti-alias filter falls off from about 20 kHz: only a cliff under this is a lossy
/// encoder's (MP3 at 320 kbps, low-passed at 20.5 kHz, looks like a CD and is not told apart).
const CD_HZ: f64 = 19_800.0;
/// A high-rate file whose 20..22 kHz is this many dB over its 26..28 kHz was made at 44.1 or 48 kHz.
const UPPER_HZ: f64 = 26_000.0;
const STEP_DB: f64 = 30.0;
/// Under this a cliff is the music's own (a few pure tones, a chiptune), not an encoder's: even 64 kbps keeps 11 kHz.
const MIN_HZ: f64 = 10_000.0;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Mood {
    /// `MOOD_BINS` × (low, middle, high), 0..255; empty: too short to tell
    pub rgb: Vec<u8>,
    /// Hz; 0: none
    pub cutoff: u32,
}

pub struct Spectrum {
    channels: usize,
    rate: f64,
    fft: Fft,
    window: Vec<f32>,
    frame: Vec<f32>, // interleaved, as it fills: each channel's power is its own (summed, opposite channels would cancel)
    one: Vec<f32>,   // one channel of it
    edges: [usize; 2], // first FFT bin of the middle and of the high band
    power: Vec<f64>,   // per FFT bin, summed over the song
    frames: Vec<([f64; 3], u32)>, // band powers summed, FFT frames
    cur: ([f64; 3], u32),
    per: u32, // FFT frames per kept frame now
    bufs: (Vec<f32>, Vec<f32>, Vec<f32>),
}

impl Spectrum {
    pub fn new(f: Format) -> Spectrum {
        let rate = f64::from(f.rate.max(1));
        // about 20 frames a second, about 20 Hz apart, at every rate
        let n = ((f.rate / 32).max(64) as usize).next_power_of_two();
        let bin = |hz: f64| ((hz * n as f64 / rate).round() as usize).min(n / 2 + 1);
        Spectrum {
            channels: usize::from(f.channels.max(1)),
            rate,
            fft: Fft::new(n),
            window: hann(n),
            frame: Vec::with_capacity(n * usize::from(f.channels.max(1))),
            one: Vec::with_capacity(n),
            edges: [bin(LOW_HZ), bin(HIGH_HZ)],
            power: vec![0.0; n / 2 + 1],
            frames: Vec::with_capacity(MAX_FRAMES),
            cur: Default::default(),
            per: 1,
            bufs: Default::default(),
        }
    }

    /// Interleaved samples; a sample frame may be split across calls.
    pub fn push(&mut self, samples: &[f32]) {
        for &x in samples {
            self.frame.push(if x.is_finite() { x } else { 0.0 });
            if self.frame.len() == self.window.len() * self.channels {
                self.analyse();
                self.frame.clear();
            }
        }
    }

    fn analyse(&mut self) {
        let (re, im, mag) = &mut self.bufs;
        let mut bands = [0f64; 3];
        for c in 0..self.channels {
            self.one.clear();
            self.one.extend(self.frame.iter().skip(c).step_by(self.channels));
            self.fft.magnitudes(&self.one, &self.window, re, im, mag);
            for (k, &m) in mag.iter().enumerate().skip(1) {
                let p = f64::from(m) * f64::from(m);
                self.power[k] += p;
                bands[usize::from(k >= self.edges[0]) + usize::from(k >= self.edges[1])] += p;
            }
        }
        for (s, b) in self.cur.0.iter_mut().zip(bands) {
            *s += b;
        }
        self.cur.1 += 1;
        if self.cur.1 >= self.per {
            self.frames.push(std::mem::take(&mut self.cur));
            if self.frames.len() == MAX_FRAMES {
                let half = self.frames.len().div_ceil(2);
                for i in 0..half {
                    let (a, b) = (self.frames[2 * i], self.frames.get(2 * i + 1).copied().unwrap_or_default());
                    self.frames[i] = ([a.0[0] + b.0[0], a.0[1] + b.0[1], a.0[2] + b.0[2]], a.1 + b.1);
                }
                self.frames.truncate(half);
                self.per *= 2;
            }
        }
    }

    pub fn finish(mut self) -> Mood {
        if self.cur.1 > 0 {
            self.frames.push(self.cur);
        }
        Mood { rgb: colours(&self.frames), cutoff: cutoff(&self.power, self.rate) }
    }
}

fn db(p: f64) -> f64 {
    10.0 * (p + 1e-30).log10()
}

fn colours(frames: &[([f64; 3], u32)]) -> Vec<u8> {
    let n = frames.len();
    if n == 0 {
        return vec![];
    }
    let parts: Vec<[f64; 3]> = (0..MOOD_BINS)
        .map(|i| {
            let (lo, hi) = (i * n / MOOD_BINS, ((i + 1) * n / MOOD_BINS).max(i * n / MOOD_BINS + 1)); // a short song repeats frames
            let (mut s, mut c) = ([0f64; 3], 0u32);
            for f in &frames[lo..hi] {
                (0..3).for_each(|b| s[b] += f.0[b]);
                c += f.1;
            }
            s.map(|v| v / f64::from(c.max(1)))
        })
        .collect();
    let total: Vec<f64> = parts.iter().map(|p| db(p.iter().sum())).collect();
    let loudest = total.iter().copied().fold(f64::MIN, f64::max);
    let live: Vec<bool> = total.iter().map(|&t| t > loudest - 60.0 && t > db(0.0)).collect();
    // each band in dB, smoothed over its live neighbours (about 1 % of the song): a colour per beat flickers
    let level: Vec<[f64; 3]> = (0..MOOD_BINS)
        .map(|i| {
            let near = (i.saturating_sub(SMOOTH)..(i + SMOOTH + 1).min(MOOD_BINS)).filter(|&j| live[j]);
            let (mut s, mut n) = ([0f64; 3], 0.0);
            for j in near {
                (0..3).for_each(|b| s[b] += db(parts[j][b]));
                n += 1.0;
            }
            s.map(|v| v / f64::max(n, 1.0))
        })
        .collect();
    let mut rgb = vec![0u8; 3 * MOOD_BINS];
    for b in 0..3 {
        let mut v: Vec<f64> = level.iter().zip(&live).filter(|(_, l)| **l).map(|(p, _)| p[b]).collect();
        if v.is_empty() {
            continue;
        }
        v.sort_by(f64::total_cmp);
        let (lo, hi) = (v[v.len() * 5 / 100], v[(v.len() * 95 / 100).min(v.len() - 1)]);
        // a band that hardly moves stays near the middle, not swung over its noise
        let (mid, span) = ((lo + hi) / 2.0, (hi - lo).max(12.0));
        for (i, p) in level.iter().enumerate().filter(|(i, _)| live[*i]) {
            rgb[3 * i + b] = ((0.5 + (p[b] - mid) / span).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    rgb
}

/// Hz, rounded to 100; 0: none (see the module's comment).
fn cutoff(power: &[f64], rate: f64) -> u32 {
    if power.len() < 2 {
        return 0;
    }
    let hz_per_bin = rate / (2.0 * (power.len() - 1) as f64);
    let width = ((BAND_HZ / hz_per_bin).round() as usize).max(1);
    let band_hz = width as f64 * hz_per_bin;
    let bands: Vec<f64> = power.chunks(width).map(|c| db(c.iter().sum::<f64>() / c.len() as f64)).collect();
    let reference = bands
        .iter()
        .enumerate()
        .filter(|(j, _)| (200.0..5000.0).contains(&((*j as f64 + 0.5) * band_hz)))
        .map(|(_, &b)| b)
        .fold(f64::MIN, f64::max);
    if reference <= db(0.0) {
        return 0; // silence
    }
    let per_khz = ((1000.0 / band_hz).round() as usize).max(1);
    let mean = |s: &[f64]| s.iter().sum::<f64>() / s.len() as f64;
    let round = |hz: f64| ((hz / 100.0).round() * 100.0) as u32;
    let Some(last) = bands.iter().rposition(|&b| b > reference - CONTENT_DB) else { return 0 };
    if last + per_khz < bands.len() {
        let under = mean(&bands[last.saturating_sub(per_khz - 1)..=last]);
        let over = mean(&bands[last + 1..(last + 1 + per_khz).min(bands.len())]);
        let hz = (last + 1) as f64 * band_hz;
        let limit = if rate > 50_000.0 { 0.45 * rate } else { CD_HZ };
        if under - over >= CLIFF_DB && hz < limit && hz >= MIN_HZ {
            return round(hz);
        }
    }
    if rate > 50_000.0 {
        // upsampled: a resampler's filter may fall off gently, but between 22 and 26 kHz everything goes, down to a
        // floor (dither, often shaped to rise again higher up); a real high-rate recording's air goes on smoothly
        let khz: Vec<f64> = power.chunks(width * per_khz).map(|c| db(c.iter().sum::<f64>() / c.len() as f64)).collect();
        // the first whole band from `hz` on: one that starts under it would hold the fall itself
        let at = |hz: f64| ((hz / (band_hz * per_khz as f64)).ceil() as usize).min(khz.len());
        let (before, after) = (&khz[at(20_000.0)..at(22_000.0)], &khz[at(UPPER_HZ)..at(UPPER_HZ + 2_000.0)]);
        if before.is_empty() || after.is_empty() {
            return 0;
        }
        let floor = after.iter().copied().fold(f64::MIN, f64::max);
        // and 26..28 kHz is the floor already (the lowest up to 34 kHz: higher, a shaped dither may rise or a filter
        // fall): a high-rate master's own low-pass may fall as fast, but its air goes on
        let bottom = khz[at(UPPER_HZ)..at(UPPER_HZ + 8_000.0)].iter().copied().fold(f64::MAX, f64::min);
        if mean(before) - floor > STEP_DB && floor - bottom < 10.0 {
            let last = khz[..at(UPPER_HZ)].iter().rposition(|&b| b > floor + 10.0).unwrap_or(0);
            return round((last + 1) as f64 * band_hz * per_khz as f64);
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `secs` of mono at `rate`: sines every 97 Hz from 100 Hz to `top`, each `db_per_khz` quieter per kHz.
    fn comb(rate: u32, secs: f64, top: f64, db_per_khz: f64) -> Vec<f32> {
        let tones: Vec<(f64, f64, f64)> = (0..)
            .map(|i| 100.0 + 97.0 * f64::from(i))
            .take_while(|&f| f < top)
            .enumerate()
            .map(|(i, f)| (f, 0.02 * 10f64.powf(-db_per_khz * f / 1000.0 / 20.0), (i * 7919 % 628) as f64 / 100.0))
            .collect();
        (0..(secs * f64::from(rate)) as usize)
            .map(|n| {
                let t = n as f64 / f64::from(rate);
                tones.iter().map(|(f, a, ph)| a * (2.0 * std::f64::consts::PI * f * t + ph).sin()).sum::<f64>() as f32
            })
            .collect()
    }

    fn run(rate: u32, x: &[f32]) -> Mood {
        let mut s = Spectrum::new(Format { rate, channels: 1, mask: 0 });
        for c in x.chunks(1000) {
            s.push(c);
        }
        s.finish()
    }

    #[test]
    fn a_lossy_low_pass_is_found() {
        let m = run(44_100, &comb(44_100, 2.0, 16_000.0, 0.0));
        assert!((15_800..=16_200).contains(&m.cutoff), "{}", m.cutoff);
    }

    #[test]
    fn content_to_the_top_has_none() {
        assert_eq!(run(44_100, &comb(44_100, 2.0, 22_000.0, 0.0)).cutoff, 0);
    }

    #[test]
    fn a_gentle_fade_is_no_cliff() {
        // 6 dB quieter each kHz: under the content line near 12 kHz, but no encoder cut it there
        assert_eq!(run(44_100, &comb(44_100, 2.0, 22_000.0, 6.0)).cutoff, 0);
    }

    #[test]
    fn a_few_low_tones_are_the_music() {
        assert_eq!(run(44_100, &comb(44_100, 1.0, 3_000.0, 0.0)).cutoff, 0);
    }

    #[test]
    fn upsampled_is_found() {
        let m = run(96_000, &comb(96_000, 1.0, 21_000.0, 0.0));
        assert!((20_800..=21_200).contains(&m.cutoff), "{}", m.cutoff);
        // a gentle fall to a flat floor, as a resampler leaves it
        let noise = |n: usize| ((n as u64).wrapping_mul(6_364_136_223_846_793_005) >> 40) as f32 / (1u64 << 24) as f32 - 0.5;
        let soft: Vec<f32> = comb(96_000, 1.0, 24_000.0, 2.0).iter().enumerate().map(|(n, v)| v + 1e-6 * noise(n)).collect();
        let m = run(96_000, &soft);
        assert!((20_000..=25_000).contains(&m.cutoff), "{}", m.cutoff);
    }

    #[test]
    fn real_high_rate_air_is_kept() {
        assert_eq!(run(96_000, &comb(96_000, 1.0, 47_000.0, 1.5)).cutoff, 0);
        // a master's steep low-pass from 21 kHz, 8 dB a kHz: 40 dB down by 26 kHz, but its air goes on to 30 kHz
        let rate = 96_000.0;
        let x: Vec<f32> = (0..96_000)
            .map(|n| {
                let t = f64::from(n) / rate;
                let tone = |i: u32| {
                    let f = 100.0 + 97.0 * f64::from(i);
                    0.02 * 10f64.powf(-((f - 21_000.0).max(0.0) / 1000.0 * 8.0) / 20.0) * (2.0 * std::f64::consts::PI * f * t + f64::from(i % 63)).sin()
                };
                (0..400).map(tone).sum::<f64>() as f32
            })
            .collect();
        assert_eq!(run(96_000, &x).cutoff, 0);
    }

    #[test]
    fn colours_follow_the_sound() {
        // a bass tone, then a high one: red first, blue last
        let rate = 22_050;
        let mut x: Vec<f32> = (0..rate * 2).map(|n| 0.5 * (2.0 * std::f32::consts::PI * 80.0 * n as f32 / rate as f32).sin()).collect();
        x.extend((0..rate * 2).map(|n| 0.5 * (2.0 * std::f32::consts::PI * 6000.0 * n as f32 / rate as f32).sin()));
        let m = run(rate, &x);
        assert_eq!(m.rgb.len(), 3 * MOOD_BINS);
        let first = &m.rgb[3 * 100..3 * 101];
        let last = &m.rgb[3 * 900..3 * 901];
        assert!(first[0] > first[2] && last[2] > last[0], "{first:?} {last:?}");
    }

    #[test]
    fn opposite_channels_are_heard() {
        // stereo with the right channel the left one inverted: as loud as the same signal on both channels
        let mono = comb(44_100, 1.0, 16_000.0, 0.0);
        let stereo = |sign: f32| -> Vec<f32> { mono.iter().flat_map(|&v| [v, sign * v]).collect() };
        let run2 = |x: &[f32]| {
            let mut s = Spectrum::new(Format { rate: 44_100, channels: 2, mask: 0 });
            s.push(x);
            s.finish()
        };
        let (same, opposite) = (run2(&stereo(1.0)), run2(&stereo(-1.0)));
        assert!((15_800..=16_200).contains(&same.cutoff), "{}", same.cutoff);
        assert_eq!(opposite, same);
    }

    #[test]
    fn silence_and_nothing() {
        let m = run(44_100, &vec![0.0; 44_100]);
        assert_eq!(m.cutoff, 0);
        assert!(m.rgb.iter().all(|&v| v == 0));
        assert_eq!(run(44_100, &[]), Mood::default());
    }

    #[test]
    fn long_songs_stay_bounded() {
        let mut s = Spectrum::new(Format { rate: 8000, channels: 2, mask: 0 });
        let chunk = vec![0.1f32; 2 * 8000];
        for _ in 0..4 * 3600 {
            s.push(&chunk); // four hours
        }
        assert!(s.frames.len() < MAX_FRAMES);
        assert_eq!(s.finish().rgb.len(), 3 * MOOD_BINS);
    }
}
