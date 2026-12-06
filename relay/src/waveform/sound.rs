//! What a song sounds like, for the DJ's flow from one song to the next: tempo, key, loudness and energy (over the
//! whole song and its first and last 30 s), how steady the tempo is from one 30 s section to the next, and a sound
//! print to tell which songs sound alike. Worked out from the decoded audio (stereo, `RATE` Hz) as it streams in.
//!
//! - Loudness: EBU R128 integrated loudness (K-weighting, 400 ms blocks, absolute and relative gates).
//! - Tempo: onset strength from the spectral flux of 40 log-spaced bands, its autocorrelation over the whole song, a
//!   harmonic comb (a beat also shows at 2, 3 and 4 periods) with a mild preference around 115 BPM, then a fine
//!   search over 8 periods for a precise value.
//! - Key: a chroma vector over the song (tuning corrected), matched against Temperley's major and minor profiles;
//!   given as a Camelot number.
//! - Energy: how often onsets come, how bright and how noisy (distorted guitars, cymbals) the sound is, how little
//!   its loudness moves, and a little of the loudness itself (mastering makes that a weak sign), 0..1.
//! - Steady: the share of 30 s sections whose own tempo agrees with the song's (half and double time agree).
//! - Print: the spectrum's shape in 12 bands, brightness, noisiness, onset rate, loudness range, major or minor,
//!   pulse strength, how much the energy moves between sections, and the tempo (see `PRINT_NAMES`).

/// The rate the audio is decoded at: enough for loudness (content to 11 kHz), tempo and key.
pub const RATE: u32 = 22_050;
/// Bumped when the analysis changes: older results are made again.
pub const VERSION: u8 = 2;
/// The audio kept for tempo and key: the first 30 minutes (a long mix's later part says little more).
const KEEP: usize = 30 * 60 * RATE as usize;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sound {
    pub bpm: f32,
    /// Camelot number: 1-12 minor ("A"), 13-24 major ("B", 12 + the number); 0 unknown
    pub key: u8,
    pub energy: f32,
    pub intro: f32,
    pub outro: f32,
    /// integrated loudness, LUFS
    pub lufs: f32,
    /// the share of 30 s sections whose tempo agrees with `bpm`, 0..1 (1 for a song of one section)
    pub steady: f32,
    /// what it sounds like, for likeness between songs (see `PRINT_NAMES`); raw values, each on its own scale
    pub print: [f32; PRINT],
}

/// How many numbers a sound print has.
pub const PRINT: usize = 20;
/// What each number of a print is: 12 bands' share of the power (log10, 30 Hz to 11 kHz), the spectral centroid
/// (kHz), spectral flatness (0..1), onsets a second, loudness range (LU, EBU Tech 3342), major minus minor key fit,
/// pulse strength (ln(1 + comb peak over mean)), the spread of the sections' energy, and log2 of the tempo over 100
/// BPM.
pub const PRINT_NAMES: [&str; PRINT] = [
    "band0", "band1", "band2", "band3", "band4", "band5", "band6", "band7", "band8", "band9", "band10", "band11", "bright", "flat", "onsets",
    "range", "major", "pulse", "moves", "tempo",
];

// ------------------------------------------------------------------------------------------------ FFT

/// A radix-2 FFT of one size, with its twiddles.
pub(super) struct Fft {
    n: usize,
    cos: Vec<f32>,
    sin: Vec<f32>,
}

impl Fft {
    pub(super) fn new(n: usize) -> Fft {
        assert!(n.is_power_of_two());
        let (cos, sin) = (0..n / 2).map(|i| (-2.0 * std::f64::consts::PI * i as f64 / n as f64).sin_cos()).map(|(s, c)| (c as f32, s as f32)).unzip();
        Fft { n, cos, sin }
    }

    /// In place, forward.
    fn run(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.n;
        let mut j = 0;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let step = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (c, s) = (self.cos[k * step], self.sin[k * step]);
                    let (a, b) = (start + k, start + k + len / 2);
                    let (xr, xi) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    re[b] = re[a] - xr;
                    im[b] = im[a] - xi;
                    re[a] += xr;
                    im[a] += xi;
                }
            }
            len <<= 1;
        }
    }

    /// Magnitudes of bins 0..=n/2 of a real frame under a Hann window.
    pub(super) fn magnitudes(&self, frame: &[f32], window: &[f32], re: &mut Vec<f32>, im: &mut Vec<f32>, out: &mut Vec<f32>) {
        re.clear();
        re.extend(frame.iter().zip(window).map(|(x, w)| x * w));
        im.clear();
        im.resize(self.n, 0.0);
        self.run(re, im);
        out.clear();
        out.extend((0..=self.n / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()));
    }
}

pub(super) fn hann(n: usize) -> Vec<f32> {
    (0..n).map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos()) as f32).collect()
}

// ------------------------------------------------------------------------------------------------ loudness

/// A biquad, direct form I.
#[derive(Clone, Copy, Default)]
pub(super) struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    pub(super) fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// The two stages of BS.1770's K-weighting at `rate` (libebur128's design, so any rate works).
pub(super) fn k_weighting(rate: f64) -> [Biquad; 2] {
    let (f0, g, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (std::f64::consts::PI * f0 / rate).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b: [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        ..Biquad::default()
    };
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (std::f64::consts::PI * f0 / rate).tan();
    let d = 1.0 + k / q + k * k;
    let high = Biquad { b: [1.0, -2.0, 1.0], a: [2.0 * (k * k - 1.0) / d, (1.0 - k / q + k * k) / d], ..Biquad::default() };
    [shelf, high]
}

const SUB: usize = RATE as usize / 10; // 100 ms

pub(super) fn lufs(z: f64) -> f64 {
    -0.691 + 10.0 * z.max(1e-12).log10()
}

/// Gated loudness (BS.1770) of 400 ms blocks made of 4 consecutive 100 ms parts (75 % overlap) of `subs`.
fn gated(subs: &[f64]) -> Option<f64> {
    let blocks: Vec<f64> = subs.windows(4).map(|w| w.iter().sum::<f64>() / 4.0).filter(|&z| lufs(z) > -70.0).collect();
    if blocks.is_empty() {
        return None;
    }
    let rel = lufs(blocks.iter().sum::<f64>() / blocks.len() as f64) - 10.0;
    let kept: Vec<f64> = blocks.into_iter().filter(|&z| lufs(z) > rel).collect();
    (!kept.is_empty()).then(|| lufs(kept.iter().sum::<f64>() / kept.len() as f64))
}

// ------------------------------------------------------------------------------------------------ the analyzer

/// Takes the decoded audio as it comes (interleaved stereo f32 at RATE), then works the song out.
pub struct Analyzer {
    k: [[Biquad; 2]; 2],
    sub_sum: f64,
    sub_n: usize,
    /// K-weighted mean square (both channels summed) of every 100 ms
    subs: Vec<f64>,
    mono: Vec<f32>,
    odd: Option<f32>, // a left sample whose right one is in the next push
}

impl Default for Analyzer {
    fn default() -> Analyzer {
        Analyzer::new()
    }
}

impl Analyzer {
    pub fn new() -> Analyzer {
        let k = k_weighting(f64::from(RATE));
        Analyzer { k: [k, k], sub_sum: 0.0, sub_n: 0, subs: vec![], mono: Vec::with_capacity(RATE as usize * 300), odd: None }
    }

    pub fn push(&mut self, stereo: &[f32]) {
        let mut it = stereo.iter().copied();
        if let Some(l) = self.odd.take() {
            match it.next() {
                Some(r) => self.frame(l, r),
                None => {
                    self.odd = Some(l);
                    return;
                }
            }
        }
        loop {
            match (it.next(), it.next()) {
                (Some(l), Some(r)) => self.frame(l, r),
                (Some(l), None) => {
                    self.odd = Some(l);
                    break;
                }
                _ => break,
            }
        }
    }

    fn frame(&mut self, l: f32, r: f32) {
        for (c, x) in [l, r].into_iter().enumerate() {
            let [a, b] = &mut self.k[c];
            let y = b.run(a.run(f64::from(x)));
            self.sub_sum += y * y;
        }
        self.sub_n += 1;
        if self.sub_n == SUB {
            self.subs.push(self.sub_sum / SUB as f64);
            (self.sub_sum, self.sub_n) = (0.0, 0);
        }
        if self.mono.len() < KEEP {
            self.mono.push(0.5 * (l + r));
        }
    }

    /// None when there is less than 3 s of sound or it is all silence.
    pub fn finish(self) -> Option<Sound> {
        if self.subs.len() < 30 {
            return None;
        }
        let lufs = gated(&self.subs)?;
        let f = Frames::of(&self.mono);
        let (bpm, pulse) = tempo(&f.onset, f.fps);
        let (key, major) = key(&self.mono);
        let secs = |s: f64| (s * 10.0) as usize;
        let n = self.subs.len();
        let edge = secs(30.0).min(n);
        let total = f.onset.len();
        let whole_feel = Feel::of(&f, 0..total);
        let whole_range = range(&self.subs);
        let whole = energy(lufs, whole_range, &whole_feel);
        let part = |subs: &[f64], frames: std::ops::Range<usize>| gated(subs).map_or(0.0, |l| energy(l, range(subs), &Feel::of(&f, frames)));
        let fe = (30.0 * f.fps) as usize;
        let intro = part(&self.subs[..edge], 0..fe.min(total));
        // the last 30 s of sound (of the part kept, for the frames)
        let outro = part(&self.subs[n - edge..], total.saturating_sub(fe)..total);
        // 30 s sections (a short last one joins the one before): each one's own tempo and energy
        let mut sections: Vec<std::ops::Range<usize>> = (0..total).step_by(fe.max(1)).map(|a| a..(a + fe).min(total)).collect();
        if sections.len() > 1 && sections.last().is_some_and(|r| r.len() < fe / 2) {
            let last = sections.pop().unwrap();
            sections.last_mut().unwrap().end = last.end;
        }
        let sub_of = |frame: usize| ((frame as f64 / f.fps * 10.0) as usize).min(n);
        let (mut agree, mut beats, mut energies) = (0usize, 0usize, vec![]);
        for r in &sections {
            let (b, _) = tempo(&f.onset[r.clone()], f.fps);
            if b > 0.0 && bpm > 0.0 {
                beats += 1;
                let q = b / bpm;
                agree += usize::from([1.0, 2.0, 0.5].iter().any(|m| (q / m - 1.0).abs() < 0.04));
            }
            energies.push(f64::from(part(&self.subs[sub_of(r.start)..sub_of(r.end).max(sub_of(r.start) + 1).min(n)], r.clone())));
        }
        let steady = if beats == 0 { 0.0 } else { agree as f32 / beats as f32 };
        let mean = energies.iter().sum::<f64>() / energies.len().max(1) as f64;
        let moves = (energies.iter().map(|e| (e - mean).powi(2)).sum::<f64>() / energies.len().max(1) as f64).sqrt();
        let mut print = [0f32; PRINT];
        let mut bands = [0f64; COARSE];
        for c in &f.coarse {
            for (b, p) in bands.iter_mut().zip(c) {
                *b += f64::from(*p);
            }
        }
        let sum: f64 = bands.iter().sum();
        for (i, b) in bands.iter().enumerate() {
            print[i] = (b / sum.max(1e-12)).max(1e-6).log10() as f32;
        }
        let tempo_print = if bpm > 0.0 { (bpm / 100.0).log2() } else { 0.0 };
        // pulse: its log, as a near-silent comb mean can make the ratio huge
        let rest = [whole_feel.centroid / 1000.0, whole_feel.flat, whole_feel.rate, whole_range, major, pulse.clamp(0.0, 1e4).ln_1p(), moves, tempo_print];
        for (i, v) in rest.into_iter().enumerate() {
            print[COARSE + i] = v as f32;
        }
        Some(Sound { bpm: bpm as f32, key, energy: whole, intro, outro, lufs: lufs as f32, steady, print })
    }
}

// ------------------------------------------------------------------------------------------------ frames

const WIN: usize = 1024;
const HOP: usize = 256;
const BANDS: usize = 40;
/// The coarse bands of a print: every 40/12 of the fine ones.
const COARSE: usize = 12;

/// What the short-time spectrum gives, per frame.
struct Frames {
    fps: f64,
    /// onset strength
    onset: Vec<f32>,
    /// spectral centroid, Hz
    centroid: Vec<f32>,
    /// frame energy (for weighting the centroid)
    power: Vec<f32>,
    /// spectral flatness (geometric over arithmetic mean of the magnitudes, 30 Hz to 11 kHz): noise near 1, a tone near 0
    flat: Vec<f32>,
    /// power in each coarse band
    coarse: Vec<[f32; COARSE]>,
}

impl Frames {
    fn of(x: &[f32]) -> Frames {
        let fft = Fft::new(WIN);
        let window = hann(WIN);
        let bin_hz = f64::from(RATE) / WIN as f64;
        // 40 bands, log-spaced from 30 Hz to 11 kHz: band of each bin
        let (lo, hi) = (30f64.ln(), 11_000f64.ln());
        let band: Vec<Option<usize>> = (0..=WIN / 2)
            .map(|k| {
                let f = k as f64 * bin_hz;
                (30.0..11_000.0).contains(&f).then(|| (((f.ln() - lo) / (hi - lo)) * BANDS as f64) as usize)
            })
            .collect();
        let (mut re, mut im, mut mag) = (vec![], vec![], vec![]);
        let mut prev = [0f32; BANDS];
        let (mut onset, mut centroid, mut power, mut flat, mut coarse) = (vec![], vec![], vec![], vec![], vec![]);
        let mut at = 0;
        while at + WIN <= x.len() {
            fft.magnitudes(&x[at..at + WIN], &window, &mut re, &mut im, &mut mag);
            let mut bands = [0f32; BANDS];
            let mut c = [0f32; COARSE];
            let (mut num, mut den) = (0f64, 0f64);
            let (mut logs, mut lin, mut count) = (0f64, 0f64, 0usize);
            for (k, m) in mag.iter().enumerate() {
                if let Some(b) = band[k] {
                    bands[b] += m;
                    c[b * COARSE / BANDS] += m * m;
                    logs += f64::from(*m).max(1e-10).ln();
                    lin += f64::from(*m);
                    count += 1;
                }
                num += k as f64 * bin_hz * f64::from(*m);
                den += f64::from(*m);
            }
            let mean = lin / count.max(1) as f64;
            flat.push(if mean > 1e-9 { ((logs / count.max(1) as f64).exp() / mean) as f32 } else { 0.0 });
            coarse.push(c);
            let mut flux = 0.0;
            for b in 0..BANDS {
                let c = (1.0 + 100.0 * bands[b]).ln();
                flux += (c - prev[b]).max(0.0);
                prev[b] = c;
            }
            onset.push(if at == 0 { 0.0 } else { flux });
            centroid.push(if den > 0.0 { (num / den) as f32 } else { 0.0 });
            power.push(mag.iter().map(|m| m * m).sum());
            at += HOP;
        }
        // minus the local mean (±0.25 s), half-wave rectified: the onsets stand out of a busy texture
        let fps = f64::from(RATE) / HOP as f64;
        let w = (0.25 * fps) as usize;
        let mut prefix = vec![0f64; onset.len() + 1];
        for (i, v) in onset.iter().enumerate() {
            prefix[i + 1] = prefix[i] + f64::from(*v);
        }
        let onset = (0..onset.len())
            .map(|i| {
                let (a, b) = (i.saturating_sub(w), (i + w + 1).min(onset.len()));
                (f64::from(onset[i]) - (prefix[b] - prefix[a]) / (b - a) as f64).max(0.0) as f32
            })
            .collect();
        Frames { fps, onset, centroid, power, flat, coarse }
    }
}

// ------------------------------------------------------------------------------------------------ tempo

/// The autocorrelation of `x` at a fractional lag (linear between whole lags), from whole lags in `r`.
fn at(r: &[f64], lag: f64) -> f64 {
    let i = lag.floor() as usize;
    if i + 1 >= r.len() {
        return 0.0;
    }
    let t = lag - i as f64;
    r[i] * (1.0 - t) + r[i + 1] * t
}

/// Tempo in BPM (60-200; 0 when there is no beat to speak of) and how clear it is (peak over the mean comb score).
fn tempo(onset: &[f32], fps: f64) -> (f64, f64) {
    let n = onset.len();
    let max_lag = (8.0 * 60.0 * fps / 55.0).ceil() as usize; // 8 periods of the slowest tempo
    if n < max_lag / 2 {
        return (0.0, 0.0); // under 4 beats of the slowest tempo
    }
    let mean = onset.iter().map(|v| f64::from(*v)).sum::<f64>() / n as f64;
    let x: Vec<f64> = onset.iter().map(|v| f64::from(*v) - mean).collect();
    let max_lag = max_lag.min(n / 2);
    // unbiased: each lag by its own overlap
    let r: Vec<f64> = (0..=max_lag).map(|l| x[..n - l].iter().zip(&x[l..]).map(|(a, b)| a * b).sum::<f64>() / (n - l) as f64).collect();
    if r[0] <= 0.0 {
        return (0.0, 0.0);
    }
    let comb = |bpm: f64, periods: usize| {
        let tau = 60.0 * fps / bpm;
        (1..=periods).map(|k| at(&r, k as f64 * tau) / k as f64).sum::<f64>()
    };
    // coarse: the strongest comb picks the beat's family; a log-normal preference around 115 BPM then picks its
    // octave (a beat felt there more often than at half or double)
    let prior = |bpm: f64| (-0.5 * ((bpm / 115.0).log2() / 0.9).powi(2)).exp();
    let (mut raw, mut sum, mut count) = ((0.0, f64::MIN), 0.0, 0.0);
    let mut b = 60.0;
    while b <= 200.0 {
        let s = comb(b, 4);
        sum += s;
        count += 1.0;
        if s > raw.1 {
            raw = (b, s);
        }
        b += 0.5;
    }
    if raw.1 <= 0.0 {
        return (0.0, 0.0);
    }
    let mut best = (raw.0, f64::MIN);
    for m in [0.5, 1.0, 2.0] {
        let b = raw.0 * m;
        if (55.0..=210.0).contains(&b) {
            let w = comb(b, 4).max(0.0) * prior(b);
            if w > best.1 {
                best = (b, w);
            }
        }
    }
    // fine: 8 periods pin the period down to a fraction of a frame
    let (mut fine, mut top) = (best.0, f64::MIN);
    let mut b = best.0 * 0.98;
    while b <= best.0 * 1.02 {
        let s = comb(b, 8);
        if s > top {
            (fine, top) = (b, s);
        }
        b += 0.01;
    }
    let clarity = comb(best.0, 4) / (sum / count).max(1e-12);
    ((fine * 10.0).round() / 10.0, clarity)
}

// ------------------------------------------------------------------------------------------------ key

/// Temperley's key profiles (Kostka-Payne corpus), from the tonic up.
const MAJOR: [f64; 12] = [0.748, 0.060, 0.488, 0.082, 0.670, 0.460, 0.096, 0.715, 0.104, 0.366, 0.057, 0.400];
const MINOR: [f64; 12] = [0.712, 0.084, 0.474, 0.618, 0.049, 0.460, 0.105, 0.747, 0.404, 0.067, 0.133, 0.330];

/// Camelot number of a key: tonic pitch class (C = 0) and mode.
pub fn camelot(tonic: usize, major: bool) -> u8 {
    let relative_major = if major { tonic } else { (tonic + 3) % 12 };
    let n = ((7 * relative_major) % 12 + 7) % 12 + 1;
    (if major { 12 + n } else { n }) as u8
}

fn pearson(a: &[f64; 12], b: &[f64; 12]) -> f64 {
    let (ma, mb) = (a.iter().sum::<f64>() / 12.0, b.iter().sum::<f64>() / 12.0);
    let (mut num, mut da, mut db) = (0.0, 0.0, 0.0);
    for i in 0..12 {
        num += (a[i] - ma) * (b[i] - mb);
        da += (a[i] - ma).powi(2);
        db += (b[i] - mb).powi(2);
    }
    num / (da * db).sqrt().max(1e-12)
}

const KWIN: usize = 8192;

/// The song's chroma (C = 0), tuning corrected. Each frame: a semitone spectrum from C2 to B6 (the loudest bin of each
/// semitone, so high semitones with many bins weigh no more than low ones), log-compressed against the frame's
/// loudest, minus its mean (what every semitone has is noise, not harmony), folded into 12 and normalized.
fn chroma(x: &[f32]) -> [f64; 12] {
    let fft = Fft::new(KWIN);
    let window = hann(KWIN);
    let bin_hz = f64::from(RATE) / KWIN as f64;
    let (lo, hi) = (36i64, 95i64); // C2 .. B6
    let freq = |m: f64| 440.0 * 2f64.powf((m - 69.0) / 12.0);
    let (first, last) = ((freq(lo as f64 - 0.5) / bin_hz) as usize, (freq(hi as f64 + 0.5) / bin_hz).ceil() as usize);
    let (mut re, mut im, mut mag) = (vec![], vec![], vec![]);
    let mut frames: Vec<Vec<f32>> = vec![];
    let mut at = 0;
    while at + KWIN <= x.len() {
        fft.magnitudes(&x[at..at + KWIN], &window, &mut re, &mut im, &mut mag);
        frames.push(mag[first..=last].to_vec());
        at += KWIN / 2;
    }
    let pitch = |k: usize| 12.0 * ((first + k) as f64 * bin_hz / 440.0).log2() + 69.0;
    // tuning: where the strong spectral peaks sit between semitones, as a circular mean
    let (mut s, mut c) = (0.0, 0.0);
    for f in &frames {
        let top = f.iter().copied().fold(0f32, f32::max);
        for k in 1..f.len() - 1 {
            if f[k] > 0.1 * top && f[k] > f[k - 1] && f[k] >= f[k + 1] {
                let (a, b, g) = (f64::from(f[k - 1]), f64::from(f[k]), f64::from(f[k + 1]));
                let d = 0.5 * (a - g) / (a - 2.0 * b + g).min(-1e-12); // the peak between bins (parabola)
                let p = 12.0 * ((first as f64 + k as f64 + d) * bin_hz / 440.0).log2() + 69.0;
                let off = (p - p.round()) * 2.0 * std::f64::consts::PI;
                s += b * off.sin();
                c += b * off.cos();
            }
        }
    }
    let tuning = s.atan2(c) / (2.0 * std::f64::consts::PI); // semitones, -0.5..0.5
    let semis = (hi - lo + 1) as usize;
    let mut out = [0f64; 12];
    for f in &frames {
        let mut semi = vec![0f64; semis];
        for (k, m) in f.iter().enumerate() {
            let p = (pitch(k) - tuning).round() as i64;
            if (lo..=hi).contains(&p) {
                let v = &mut semi[(p - lo) as usize];
                *v = v.max(f64::from(*m));
            }
        }
        let top = semi.iter().copied().fold(0f64, f64::max);
        if top <= 0.0 {
            continue;
        }
        semi.iter_mut().for_each(|v| *v = (1.0 + 100.0 * *v / top).ln());
        let mean = semi.iter().sum::<f64>() / semis as f64;
        let mut frame = [0f64; 12];
        for (i, v) in semi.iter().enumerate() {
            frame[(lo as usize + i) % 12] += (v - mean).max(0.0);
        }
        let norm = frame.iter().map(|v| v * v).sum::<f64>().sqrt();
        if norm > 0.0 {
            frame.iter().enumerate().for_each(|(i, v)| out[i] += v / norm);
        }
    }
    out
}

/// The best matching key as a Camelot number (0 when there is too little to tell), and how much better the best major
/// key fits than the best minor one (−1..1: above 0 sounds major).
fn key(x: &[f32]) -> (u8, f64) {
    if x.len() < KWIN * 4 {
        return (0, 0.0);
    }
    let ch = chroma(x);
    let mut best = (0u8, f64::MIN);
    let mut fit = [f64::MIN; 2]; // minor, major
    for tonic in 0..12 {
        let rotated: [f64; 12] = std::array::from_fn(|i| ch[(i + tonic) % 12]);
        for (major, profile) in [(true, &MAJOR), (false, &MINOR)] {
            let r = pearson(&rotated, profile);
            fit[usize::from(major)] = fit[usize::from(major)].max(r);
            if r > best.1 {
                best = (camelot(tonic, major), r);
            }
        }
    }
    if best.1 > 0.0 { (best.0, fit[1] - fit[0]) } else { (0, 0.0) }
}

// ------------------------------------------------------------------------------------------------ energy

/// Loudness range (EBU Tech 3342): the 10th to the 95th percentile of 3 s short-term loudness, gated at −70 LUFS and
/// at 20 LU under their mean, in LU; 0 for under 3 s.
fn range(subs: &[f64]) -> f64 {
    let mut st: Vec<f64> = subs.windows(30).step_by(10).map(|w| lufs(w.iter().sum::<f64>() / 30.0)).filter(|&l| l > -70.0).collect();
    if st.is_empty() {
        return 0.0;
    }
    let rel = lufs(st.iter().map(|l| 10f64.powf((l + 0.691) / 10.0)).sum::<f64>() / st.len() as f64) - 20.0;
    st.retain(|&l| l > rel);
    st.sort_by(f64::total_cmp);
    let at = |p: f64| st[((st.len() - 1) as f64 * p).round() as usize];
    at(0.95) - at(0.10)
}

/// What some frames of the song feel like, whatever its mastering: onsets a second, spectral centroid (Hz) and
/// flatness (both weighted by each frame's power).
struct Feel {
    rate: f64,
    centroid: f64,
    flat: f64,
}

impl Feel {
    fn of(f: &Frames, frames: std::ops::Range<usize>) -> Feel {
        if frames.is_empty() {
            return Feel { rate: 0.0, centroid: 0.0, flat: 0.0 };
        }
        let o = &f.onset[frames.clone()];
        let mean = o.iter().map(|v| f64::from(*v)).sum::<f64>() / o.len() as f64;
        let sd = (o.iter().map(|v| (f64::from(*v) - mean).powi(2)).sum::<f64>() / o.len() as f64).sqrt();
        // onsets: local peaks above mean + sd, at least 60 ms apart
        let gap = (0.06 * f.fps) as usize;
        let mut last = 0usize;
        let mut peaks = 0usize;
        for i in 1..o.len().saturating_sub(1) {
            let v = f64::from(o[i]);
            if v > mean + sd && o[i] >= o[i - 1] && o[i] >= o[i + 1] && (peaks == 0 || i - last >= gap) {
                peaks += 1;
                last = i;
            }
        }
        let rate = peaks as f64 / (o.len() as f64 / f.fps);
        let (mut c, mut fl, mut den) = (0.0, 0.0, 0.0);
        for i in frames {
            let p = f64::from(f.power[i]);
            c += f64::from(f.centroid[i]) * p;
            fl += f64::from(f.flat[i]) * p;
            den += p;
        }
        let w = |v: f64| if den > 0.0 { v / den } else { 0.0 };
        Feel { rate, centroid: w(c), flat: w(fl) }
    }
}

/// How energetic some of the song is, 0..1: onset rate (to 6 a second), brightness (spectral centroid, 800 to 3500
/// Hz), noisiness (flatness), a loudness that stays put (small loudness range) and, a little, the loudness itself
/// (LUFS, −30 to −8: a loud master of a ballad is still a ballad).
fn energy(lufs: f64, range: f64, feel: &Feel) -> f32 {
    let loud = ((lufs + 30.0) / 22.0).clamp(0.0, 1.0);
    let density = (feel.rate / 6.0).clamp(0.0, 1.0);
    let bright = ((feel.centroid - 800.0) / 2700.0).clamp(0.0, 1.0);
    let noisy = ((feel.flat - NOISY.0) / (NOISY.1 - NOISY.0)).clamp(0.0, 1.0);
    let still = (1.0 - range / 20.0).clamp(0.0, 1.0);
    let [wl, wd, wb, wn, ws] = WEIGHTS;
    ((wl * loud + wd * density + wb * bright + wn * noisy + ws * still - SPREAD.0) / (SPREAD.1 - SPREAD.0)).clamp(0.0, 1.0) as f32
}

/// Energy's weights (loud, density, bright, noisy, still), the flatness taken as quiet and as noisy, and the raw span
/// real songs cover (2nd to 98th percentile); fitted on ~1500 songs of a real library against their mood tags (Calm,
/// Mellow… against Energetic, Aggressive…).
/// Brightness and noisiness tell those apart best, loudness next (but a loud master is not an energetic song, so it
/// is held to 0.15), onset rate a little, loudness range least.
const WEIGHTS: [f64; 5] = [0.15, 0.25, 0.3, 0.2, 0.1];
const NOISY: (f64, f64) = (0.131, 0.466);
const SPREAD: (f64, f64) = (0.31, 0.843);

#[cfg(test)]
mod tests {
    use super::*;

    const R: f64 = RATE as f64;

    fn run(mono: &[f32]) -> Option<Sound> {
        let mut a = Analyzer::new();
        let stereo: Vec<f32> = mono.iter().flat_map(|&x| [x, x]).collect();
        for chunk in stereo.chunks(4097) {
            a.push(chunk); // odd chunks: a sample pair split across pushes
        }
        a.finish()
    }

    /// Drum-like clicks at `bpm` for `secs`: a decaying noise burst on each beat, a softer one between.
    fn clicks(bpm: f64, secs: f64) -> Vec<f32> {
        let mut rng = fastrand_lite(1);
        let n = (secs * R) as usize;
        let beat = 60.0 / bpm * R;
        let mut v = vec![0f32; n];
        let mut b = 0.0;
        let mut i = 0;
        while b < n as f64 {
            let amp = if i % 2 == 0 { 0.8 } else { 0.35 };
            let at = b as usize;
            for k in 0..(0.08 * R) as usize {
                if at + k < n {
                    v[at + k] += amp * (rng() - 0.5) * (-(k as f64) / (0.015 * R)).exp() as f32;
                }
            }
            b += beat / 2.0;
            i += 1;
        }
        v
    }

    fn fastrand_lite(seed: u64) -> impl FnMut() -> f32 {
        let mut s = seed;
        move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 40) as f32 / (1u64 << 24) as f32
        }
    }

    /// A chord of these MIDI notes (with a few harmonics), held for `secs`.
    fn chord(notes: &[f64], secs: f64) -> Vec<f32> {
        let n = (secs * R) as usize;
        (0..n)
            .map(|i| {
                let t = i as f64 / R;
                notes
                    .iter()
                    .map(|m| {
                        let f = 440.0 * 2f64.powf((m - 69.0) / 12.0);
                        (1..=4).map(|h| (2.0 * std::f64::consts::PI * f * h as f64 * t).sin() / h as f64).sum::<f64>()
                    })
                    .sum::<f64>() as f32
                    * 0.05
            })
            .collect()
    }

    #[test]
    fn tempo_of_clicks() {
        for bpm in [72.0, 93.0, 107.0, 124.0, 128.0, 140.0, 174.0] {
            let s = run(&clicks(bpm, 40.0)).unwrap();
            let r = f64::from(s.bpm) / bpm;
            let near = [1.0, 2.0, 0.5].iter().any(|m| (r - m).abs() / m < 0.01);
            assert!(near, "{bpm}: {}", s.bpm);
            assert!((r - 1.0).abs() < 0.01 || bpm > 160.0 || bpm < 75.0, "{bpm}: {} (octave)", s.bpm);
        }
    }

    #[test]
    fn steady_and_print() {
        let one = run(&clicks(120.0, 90.0)).unwrap();
        assert_eq!(one.steady, 1.0, "{one:?}");
        let mut two = clicks(100.0, 60.0);
        two.extend(clicks(140.0, 60.0));
        let two = run(&two).unwrap();
        assert!(two.steady <= 0.5, "{two:?}");
        assert!(one.print.iter().all(|v| v.is_finite()));
        // the bands are shares of the power: their sum (as powers of ten) is the whole
        let sum: f32 = one.print[..COARSE].iter().map(|v| 10f32.powf(*v)).sum();
        assert!((sum - 1.0).abs() < 0.01, "{sum}");
        // a held major chord against a minor one
        let major = run(&chord(&[60.0, 64.0, 67.0], 20.0)).unwrap();
        let minor = run(&chord(&[57.0, 60.0, 64.0], 20.0)).unwrap();
        assert!(major.print[16] > minor.print[16], "{} {}", major.print[16], minor.print[16]);
    }

    #[test]
    fn camelot_numbers() {
        assert_eq!(camelot(0, true), 20); // C major 8B
        assert_eq!(camelot(9, false), 8); // A minor 8A
        assert_eq!(camelot(7, true), 21); // G major 9B
        assert_eq!(camelot(4, false), 9); // E minor 9A
        assert_eq!(camelot(5, true), 19); // F major 7B
        assert_eq!(camelot(11, true), 13); // B major 1B
    }

    #[test]
    fn key_of_chords() {
        // I-IV-V-I in C major and i-iv-V-i in A minor (A harmonic minor), a little out of tune
        let off = 0.3; // 30 cents sharp: the tuning correction finds it
        let c: Vec<f32> = [[60.0, 64.0, 67.0], [65.0, 69.0, 72.0], [67.0, 71.0, 74.0], [60.0, 64.0, 67.0]]
            .iter()
            .flat_map(|ch| chord(&ch.map(|m| m + off), 4.0))
            .collect();
        assert_eq!(run(&c).unwrap().key, camelot(0, true));
        let a: Vec<f32> = [[57.0, 60.0, 64.0], [62.0, 65.0, 69.0], [64.0, 68.0, 71.0], [57.0, 60.0, 64.0]]
            .iter()
            .flat_map(|ch| chord(ch, 4.0))
            .collect();
        assert_eq!(run(&a).unwrap().key, camelot(9, false));
    }

    // a 1 kHz sine at -20 dBFS (one channel... both here) reads near BS.1770's figure: 1 kHz has K-weighting ~+0.7 dB
    #[test]
    fn loudness_of_a_sine() {
        let amp = 10f32.powf(-20.0 / 20.0);
        let x: Vec<f32> = (0..(10.0 * R) as usize).map(|i| amp * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / RATE as f32).sin()).collect();
        let s = run(&x).unwrap();
        // stereo, both channels: -20 dBFS sine = -23 dB mean square per channel, +3 for two channels, -0.691, +~0.69
        assert!((s.lufs - -20.0).abs() < 0.3, "{}", s.lufs);
        assert!(run(&vec![0.0; (10.0 * R) as usize]).is_none(), "silence");
        assert!(run(&vec![0.1; RATE as usize]).is_none(), "too short");
    }

    #[test]
    fn energy_orders() {
        let quiet: Vec<f32> = chord(&[60.0, 64.0, 67.0], 30.0).iter().map(|x| x * 0.2).collect();
        let busy: Vec<f32> = clicks(150.0, 30.0).iter().zip(chord(&[60.0, 64.0, 67.0], 30.0)).map(|(a, b)| a * 1.5 + b).collect();
        let (q, b) = (run(&quiet).unwrap(), run(&busy).unwrap());
        assert!(q.energy + 0.3 < b.energy, "{q:?} {b:?}");
        // calm intro, loud rest: the intro says so
        let mut song = quiet[..(30.0 * R) as usize].to_vec();
        song.extend(&busy);
        song.extend(&busy);
        let s = run(&song).unwrap();
        assert!(s.intro + 0.3 < s.outro, "{s:?}");
    }
}
